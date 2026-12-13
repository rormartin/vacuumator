use crate::codec::{decode_packet, encode_packet, HELLO_PACKET};
use crate::config::load_device_token;
use crate::types::{
    CarpetMode, CleanRecord, CleanSummary, ConsumableKind, Consumables, DndConfig, FanSpeed,
    RobotController, RobotStatus, TimerEntry, VoiceInfo, VoiceProgress, ZoneRect,
};
use serde_json::{json, Value};
use std::f64::consts::PI;
use std::io;
use std::net::{SocketAddr, UdpSocket};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub const LOCAL_MIIO_PORT: u16 = 54321;
const STAMP_MAX_AGE: Duration = Duration::from_secs(120);
const RPC_TIMEOUT: Duration = Duration::from_millis(500);
const MAX_RETRIES: u32 = 10;

struct ClientInner {
    socket: UdpSocket,
    target: SocketAddr,
    device_id: u32,
    token: [u8; 16],
    token_path: Option<PathBuf>,
    stamp: Option<(u32, Instant)>,
    next_id: u32,
}

impl ClientInner {
    fn current_stamp(&self) -> Option<u32> {
        let (val, at) = self.stamp?;
        if val == 0 || at.elapsed() >= STAMP_MAX_AGE {
            return None;
        }
        Some(val.saturating_add(at.elapsed().as_secs() as u32))
    }

    fn handshake(&mut self) -> io::Result<()> {
        self.socket
            .set_read_timeout(Some(Duration::from_millis(300)))?;
        let mut buf = [0u8; 2048];
        for _ in 0..5 {
            self.socket.send_to(&HELLO_PACKET, self.target)?;
            match self.socket.recv_from(&mut buf) {
                Ok((len, _)) => {
                    if let Ok(decoded) = decode_packet(&self.token, &buf[..len]) {
                        if decoded.device_id != 0xffffffff && decoded.device_id != 0 {
                            self.device_id = decoded.device_id;
                        }
                        if decoded.stamp > 0 {
                            self.stamp = Some((decoded.stamp, Instant::now()));
                            return Ok(());
                        }
                    }
                }
                Err(e)
                    if matches!(
                        e.kind(),
                        io::ErrorKind::WouldBlock
                            | io::ErrorKind::TimedOut
                            | io::ErrorKind::Interrupted
                    ) =>
                {
                    continue;
                }
                Err(e) => return Err(e),
            }
        }
        Err(io::Error::new(
            io::ErrorKind::TimedOut,
            "MiIO local handshake timed out",
        ))
    }

    fn alloc_id(&mut self) -> u32 {
        let now_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        if now_ms > 2_678_400_000 {
            let candidate = 86_400 + ((now_ms / 10) % (0x7fff_ffff - 86_400)) as u32;
            self.next_id = if candidate <= self.next_id {
                self.next_id.wrapping_add(1)
            } else {
                candidate
            };
        } else {
            self.next_id = self.next_id.wrapping_add(1).max(1);
        }
        self.next_id
    }

    fn send_rpc(&mut self, method: &str, params: Value) -> Result<Value, String> {
        let mut buf = [0u8; 8192];

        for attempt in 0..MAX_RETRIES {
            if self.current_stamp().is_none() {
                if let Err(e) = self.handshake() {
                    if attempt + 1 == MAX_RETRIES {
                        return Err(format!("MiIO handshake failed: {}", e));
                    }
                    continue;
                }
            }

            let id = self.alloc_id();
            let stamp = self.current_stamp().unwrap_or(1);
            let req = json!({
                "id": id,
                "method": method,
                "params": params,
            });

            let pkt = encode_packet(&self.token, self.device_id, stamp, &req)
                .map_err(|e| format!("encode error: {}", e))?;

            self.socket
                .set_read_timeout(Some(RPC_TIMEOUT))
                .map_err(|e| e.to_string())?;
            self.socket
                .send_to(&pkt, self.target)
                .map_err(|e| format!("UDP send failed: {}", e))?;

            match self.socket.recv_from(&mut buf) {
                Ok((len, _)) => {
                    let decoded = match decode_packet(&self.token, &buf[..len]) {
                        Ok(d) => d,
                        Err(_) => continue,
                    };
                    if decoded.stamp > 0 {
                        self.stamp = Some((decoded.stamp, Instant::now()));
                    }
                    if let Some(body) = decoded.payload {
                        if body.get("id").and_then(Value::as_u64) == Some(id as u64) {
                            if let Some(err) = body.get("error") {
                                return Err(format!("robot firmware error: {}", err));
                            }
                            return Ok(body.get("result").cloned().unwrap_or(Value::Null));
                        }
                    }
                }
                Err(e)
                    if matches!(
                        e.kind(),
                        io::ErrorKind::WouldBlock
                            | io::ErrorKind::TimedOut
                            | io::ErrorKind::Interrupted
                    ) =>
                {
                    if attempt == 4 {
                        if let Some(path) = &self.token_path {
                            if let Ok(new_tok) = load_device_token(path) {
                                self.token = new_tok;
                            }
                        }
                        self.stamp = None;
                    }
                }
                Err(e) => return Err(format!("UDP recv failed: {}", e)),
            }
        }

        Err(format!(
            "MiIO RPC '{}' timed out after {} attempts",
            method, MAX_RETRIES
        ))
    }
}

/// Mutex-serialized local MiIO UDP client (default `127.0.0.1:54321`).
pub struct MiioLocalClient {
    inner: Mutex<ClientInner>,
    rc_seqnum: AtomicU32,
}

impl MiioLocalClient {
    pub fn new(
        target: SocketAddr,
        device_id: u32,
        token: [u8; 16],
        token_path: Option<PathBuf>,
    ) -> io::Result<Self> {
        let socket = UdpSocket::bind("127.0.0.1:0")?;
        Ok(Self {
            inner: Mutex::new(ClientInner {
                socket,
                target,
                device_id,
                token,
                token_path,
                stamp: None,
                next_id: 1,
            }),
            rc_seqnum: AtomicU32::new(0),
        })
    }

    pub fn call(&self, method: &str, params: Value) -> Result<Value, String> {
        let mut guard = self
            .inner
            .lock()
            .map_err(|_| "client mutex poisoned".to_string())?;
        guard.send_rpc(method, params)
    }
}

impl RobotController for MiioLocalClient {
    fn status(&self) -> Result<RobotStatus, String> {
        let res = self.call("get_status", json!({}))?;
        RobotStatus::from_miio_value(&res)
            .ok_or_else(|| format!("unexpected get_status payload: {}", res))
    }

    fn consumables(&self) -> Result<Consumables, String> {
        let res = self.call("get_consumable", json!([]))?;
        Consumables::from_miio_value(&res)
            .ok_or_else(|| format!("unexpected get_consumable payload: {}", res))
    }

    fn reset_consumable(&self, kind: ConsumableKind) -> Result<(), String> {
        self.call("reset_consumable", json!([kind.miio_field()]))?;
        Ok(())
    }

    fn start(&self) -> Result<(), String> {
        self.call("app_start", json!([]))?;
        Ok(())
    }

    fn spot(&self) -> Result<(), String> {
        self.call("app_spot", json!([]))?;
        Ok(())
    }

    fn pause(&self) -> Result<(), String> {
        self.call("app_pause", json!([]))?;
        Ok(())
    }

    fn stop(&self) -> Result<(), String> {
        self.call("app_stop", json!([]))?;
        Ok(())
    }

    fn home(&self) -> Result<(), String> {
        self.call("app_charge", json!([]))?;
        Ok(())
    }

    fn locate(&self) -> Result<(), String> {
        self.call("find_me", json!([]))?;
        Ok(())
    }

    fn set_fan_speed(&self, speed: FanSpeed) -> Result<(), String> {
        self.call("set_custom_mode", json!([speed.as_v1_value()]))?;
        Ok(())
    }

    fn goto(&self, x_mm: i32, y_mm: i32) -> Result<(), String> {
        self.call("app_goto_target", json!([x_mm, y_mm]))?;
        Ok(())
    }

    fn zoned_clean(&self, zones: &[ZoneRect]) -> Result<(), String> {
        if zones.is_empty() || zones.len() > 5 {
            return Err("zoned_clean requires 1 to 5 zones".to_string());
        }
        let params: Vec<Value> = zones
            .iter()
            .map(|z| {
                let x1 = z.x1_mm.min(z.x2_mm);
                let x2 = z.x1_mm.max(z.x2_mm);
                let y1 = z.y1_mm.min(z.y2_mm);
                let y2 = z.y1_mm.max(z.y2_mm);
                let iters = z.iterations.clamp(1, 3);
                json!([x1, y1, x2, y2, iters])
            })
            .collect();
        self.call("app_zoned_clean", Value::Array(params))?;
        Ok(())
    }

    fn poll_map(&self) -> Result<(), String> {
        self.call("get_map_v1", json!([]))?;
        Ok(())
    }

    fn rc_start(&self) -> Result<(), String> {
        self.rc_seqnum.store(0, Ordering::Relaxed);
        self.call("app_rc_start", json!([]))?;
        Ok(())
    }

    fn rc_move(&self, velocity: f64, angle_deg: f64) -> Result<(), String> {
        // V1 firmware ignores velocities >= 0.3 or <= -0.3.
        let clamped_v = velocity.clamp(-0.29, 0.29);
        let omega = -(angle_deg * PI / 180.0);
        let seqnum = self.rc_seqnum.fetch_add(1, Ordering::Relaxed) + 1;
        self.call(
            "app_rc_move",
            json!([{
                "omega": omega,
                "velocity": clamped_v,
                "seqnum": seqnum,
            }]),
        )?;
        Ok(())
    }

    fn rc_end(&self) -> Result<(), String> {
        self.call("app_rc_end", json!([]))?;
        Ok(())
    }

    fn carpet_mode(&self) -> Result<CarpetMode, String> {
        let res = self.call("get_carpet_mode", json!([]))?;
        CarpetMode::from_miio_value(&res)
            .ok_or_else(|| format!("unexpected get_carpet_mode payload: {}", res))
    }

    fn set_carpet_mode(&self, enabled: bool) -> Result<(), String> {
        let cur = self.carpet_mode().unwrap_or(CarpetMode {
            enabled,
            stall_time: 10,
            current_low: 400,
            current_high: 500,
            current_integral: 450,
        });
        self.call(
            "set_carpet_mode",
            json!([{
                "enable": if enabled { 1 } else { 0 },
                "stall_time": cur.stall_time,
                "current_low": cur.current_low,
                "current_high": cur.current_high,
                "current_integral": cur.current_integral,
            }]),
        )?;
        Ok(())
    }

    fn dnd(&self) -> Result<DndConfig, String> {
        let res = self.call("get_dnd_timer", json!([]))?;
        DndConfig::from_miio_value(&res)
            .ok_or_else(|| format!("unexpected get_dnd_timer payload: {}", res))
    }

    fn set_dnd(&self, cfg: &DndConfig) -> Result<(), String> {
        if cfg.enabled {
            self.call(
                "set_dnd_timer",
                json!([cfg.start_hour, cfg.start_minute, cfg.end_hour, cfg.end_minute]),
            )?;
        } else {
            self.call("close_dnd_timer", json!([]))?;
        }
        Ok(())
    }

    fn volume(&self) -> Result<u8, String> {
        let res = self.call("get_sound_volume", json!([]))?;
        res.as_array()
            .and_then(|a| a.first())
            .and_then(Value::as_u64)
            .map(|v| v.min(100) as u8)
            .ok_or_else(|| format!("unexpected get_sound_volume payload: {}", res))
    }

    fn set_volume(&self, volume: u8) -> Result<(), String> {
        self.call("change_sound_volume", json!([volume.min(100)]))?;
        Ok(())
    }

    fn test_volume(&self) -> Result<(), String> {
        self.call("test_sound_volume", json!([]))?;
        Ok(())
    }

    fn timers(&self) -> Result<Vec<TimerEntry>, String> {
        let res = self.call("get_timer", json!([]))?;
        Ok(TimerEntry::from_miio_list(&res))
    }

    fn add_timer(&self, hour: u8, minute: u8, days: &[u8]) -> Result<TimerEntry, String> {
        let id = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis().to_string())
            .unwrap_or_else(|_| "1000001".to_string());
        let cron = TimerEntry::build_cron(hour, minute, days);
        self.call(
            "set_timer",
            json!([[id, [cron, ["start_clean", {}]]]]),
        )?;
        Ok(TimerEntry {
            id,
            enabled: true,
            cron,
            hour,
            minute,
            days: days.to_vec(),
        })
    }

    fn toggle_timer(&self, id: &str, enabled: bool) -> Result<(), String> {
        let status = if enabled { "on" } else { "off" };
        self.call("upd_timer", json!([[id, status]]))?;
        Ok(())
    }

    fn delete_timer(&self, id: &str) -> Result<(), String> {
        self.call("del_timer", json!([id]))?;
        Ok(())
    }

    fn clean_summary(&self) -> Result<CleanSummary, String> {
        let res = self.call("get_clean_summary", json!([]))?;
        CleanSummary::from_miio_value(&res)
            .ok_or_else(|| format!("unexpected get_clean_summary payload: {}", res))
    }

    fn clean_history(&self) -> Result<Vec<CleanRecord>, String> {
        let summary = self.clean_summary()?;
        let mut ids = summary.records;
        ids.sort_unstable_by(|a, b| b.cmp(a));
        ids.truncate(20);
        let mut out = Vec::with_capacity(ids.len());
        for id in ids {
            if let Ok(res) = self.call("get_clean_record", json!([id])) {
                if let Some(rec) = CleanRecord::from_miio_value(id, &res) {
                    out.push(rec);
                }
            }
        }
        Ok(out)
    }

    fn voice_info(&self) -> Result<VoiceInfo, String> {
        let res = self.call("get_current_sound", json!([]))?;
        VoiceInfo::from_miio_value(&res)
            .ok_or_else(|| format!("unexpected get_current_sound payload: {}", res))
    }

    fn voice_progress(&self) -> Result<VoiceProgress, String> {
        let res = self.call("get_sound_progress", json!([]))?;
        VoiceProgress::from_miio_value(&res)
            .ok_or_else(|| format!("unexpected get_sound_progress payload: {}", res))
    }

    fn install_voice_pack(
        &self,
        url: Option<&str>,
        md5: Option<&str>,
        sid: u32,
        default_lang: Option<&str>,
    ) -> Result<(), String> {
        let mut obj = serde_json::Map::new();
        obj.insert("sid".to_string(), json!(sid));
        if let Some(lang) = default_lang {
            obj.insert("default".to_string(), json!(lang));
        } else {
            let u = url.ok_or_else(|| "missing voice pack url".to_string())?;
            obj.insert("url".to_string(), json!(u));
            if let Some(hash) = md5 {
                if !hash.is_empty() {
                    obj.insert("md5".to_string(), json!(hash));
                }
            }
        }
        self.call("dnld_install_sound", Value::Object(obj))?;
        Ok(())
    }

    fn set_wifi(&self, ssid: &str, password: &str) -> Result<(), String> {
        const FORBIDDEN: &[char] = &[';', '\\', '/', '#', '\'', '"'];
        if ssid.is_empty() {
            return Err("SSID cannot be empty".to_string());
        }
        if ssid.chars().any(|c| FORBIDDEN.contains(&c))
            || password.chars().any(|c| FORBIDDEN.contains(&c))
        {
            return Err(
                "SSID and password must not contain ; \\ / # ' or \"".to_string(),
            );
        }
        self.call(
            "miIO.config_router",
            json!({
                "ssid": ssid,
                "passwd": password,
                "uid": 1337,
                "cc": "de",
                "country_domain": "de",
                "config_type": "app"
            }),
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codec::create_time_sync_header;
    use std::thread;

    #[test]
    fn local_client_handshake_and_rpc_roundtrip() {
        let token = *b"fedcba9876543210";
        let did = 7777u32;
        let server = UdpSocket::bind("127.0.0.1:0").unwrap();
        let addr = server.local_addr().unwrap();

        let handle = thread::spawn(move || {
            let mut buf = [0u8; 4096];
            for _ in 0..3 {
                let (len, peer) = server.recv_from(&mut buf).unwrap();
                let decoded = decode_packet(&token, &buf[..len]).unwrap();
                if decoded.payload.is_none() {
                    let mut hdr = create_time_sync_header(500);
                    hdr[8..12].copy_from_slice(&did.to_be_bytes());
                    server.send_to(&hdr, peer).unwrap();
                } else {
                    let msg = decoded.payload.unwrap();
                    let id = msg["id"].clone();
                    let method = msg["method"].as_str().unwrap();
                    let reply = match method {
                        "get_status" => json!({
                            "id": id,
                            "result": [{
                                "state": 8,
                                "in_cleaning": 0,
                                "error_code": 0,
                                "battery": 100,
                                "fan_power": 60,
                                "clean_area": 0,
                                "clean_time": 0
                            }]
                        }),
                        "set_custom_mode" => json!({"id": id, "result": ["ok"]}),
                        _ => json!({"id": id, "result": ["ok"]}),
                    };
                    let pkt = encode_packet(&token, did, 501, &reply).unwrap();
                    server.send_to(&pkt, peer).unwrap();
                }
            }
        });

        let client = MiioLocalClient::new(addr, 0, token, None).unwrap();
        let st = client.status().unwrap();
        assert_eq!(st.battery, 100);
        assert_eq!(st.fan_preset, FanSpeed::Balanced);
        client.set_fan_speed(FanSpeed::Turbo).unwrap();

        handle.join().unwrap();
    }
}
