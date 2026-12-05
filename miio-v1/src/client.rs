use crate::codec::{decode_packet, encode_packet, HELLO_PACKET};
use crate::config::load_device_token;
use crate::types::{Consumables, FanSpeed, RobotController, RobotStatus};
use serde_json::{json, Value};
use std::io;
use std::net::{SocketAddr, UdpSocket};
use std::path::PathBuf;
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
        self.socket.set_read_timeout(Some(Duration::from_millis(300)))?;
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
                    if e.kind() == io::ErrorKind::WouldBlock
                        || e.kind() == io::ErrorKind::TimedOut =>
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
        // Match Valetudo MiioSocket: 100 IDs/sec when clock is synced.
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
                    if e.kind() == io::ErrorKind::WouldBlock
                        || e.kind() == io::ErrorKind::TimedOut =>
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

        Err(format!("MiIO RPC '{}' timed out after {} attempts", method, MAX_RETRIES))
    }
}

/// Mutex-serialized local MiIO UDP client (default `127.0.0.1:54321`).
pub struct MiioLocalClient {
    inner: Mutex<ClientInner>,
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
        })
    }

    pub fn call(&self, method: &str, params: Value) -> Result<Value, String> {
        let mut guard = self.inner.lock().map_err(|_| "client mutex poisoned".to_string())?;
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

    fn start(&self) -> Result<(), String> {
        self.call("app_start", json!([]))?;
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
        assert_eq!(st.fan_preset, FanSpeed::Medium);
        client.set_fan_speed(FanSpeed::High).unwrap();

        handle.join().unwrap();
    }
}
