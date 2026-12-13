use crate::codec::{create_time_sync_header, decode_packet, encode_packet};
use crate::types::RobotStatus;
use serde_json::{json, Value};
use std::io;
use std::net::{SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const DUMMYCLOUD_PORT: u16 = 8053;

#[derive(Debug, Clone)]
pub struct DummycloudConfig {
    pub bind_addr: String,
    pub spoofed_ip: String,
    pub map_upload_url_prefix: String,
    pub device_id: u32,
    pub cloud_secret: [u8; 16],
}

pub struct DummycloudHandle {
    pub local_addr: SocketAddr,
    connected: Arc<AtomicBool>,
    last_status: Arc<Mutex<Option<RobotStatus>>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl DummycloudHandle {
    pub fn is_connected(&self) -> bool {
        self.connected.load(Ordering::Relaxed)
    }

    pub fn last_status(&self) -> Option<RobotStatus> {
        self.last_status.lock().ok().and_then(|g| g.clone())
    }

    pub fn shutdown(mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

impl Drop for DummycloudHandle {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// Start the Dummycloud UDP server thread (default `127.0.0.1:8053`).
pub fn spawn_dummycloud(cfg: DummycloudConfig) -> io::Result<DummycloudHandle> {
    let socket = UdpSocket::bind(&cfg.bind_addr)?;
    socket.set_read_timeout(Some(Duration::from_millis(200)))?;
    let local_addr = socket.local_addr()?;

    let connected = Arc::new(AtomicBool::new(false));
    let last_status = Arc::new(Mutex::new(None));
    let stop = Arc::new(AtomicBool::new(false));

    let c_conn = Arc::clone(&connected);
    let c_status = Arc::clone(&last_status);
    let c_stop = Arc::clone(&stop);

    let thread = thread::spawn(move || {
        let mut buf = [0u8; 8192];
        let mut last_stamp: Option<u32> = None;

        while !c_stop.load(Ordering::Relaxed) {
            let (len, peer) = match socket.recv_from(&mut buf) {
                Ok(v) => v,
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
                Err(e) => {
                    eprintln!("[dummycloud] recv_from error (continuing): {}", e);
                    thread::sleep(Duration::from_millis(50));
                    continue;
                }
            };

            let raw = &buf[..len];
            let decoded = match decode_packet(&cfg.cloud_secret, raw) {
                Ok(d) => d,
                Err(_) => continue,
            };

            // Empty keepalive / handshake packet from miio_client
            if decoded.payload.is_none() {
                if decoded.stamp == 0 {
                    let hdr = create_time_sync_header(now_secs());
                    let _ = socket.send_to(&hdr, peer);
                } else if last_stamp.map_or(true, |prev| prev < decoded.stamp) {
                    last_stamp = Some(decoded.stamp);
                    c_conn.store(true, Ordering::Relaxed);
                    let _ = socket.send_to(raw, peer);
                }
                continue;
            }

            if decoded.stamp > 0 {
                last_stamp = Some(decoded.stamp);
            }
            c_conn.store(true, Ordering::Relaxed);

            let msg = decoded.payload.unwrap();
            if let Some(reply) = handle_cloud_message(&cfg, &msg, &c_status) {
                let stamp = last_stamp.unwrap_or_else(now_secs);
                if let Ok(pkt) = encode_packet(&cfg.cloud_secret, cfg.device_id, stamp, &reply) {
                    let _ = socket.send_to(&pkt, peer);
                }
            }
        }
    });

    Ok(DummycloudHandle {
        local_addr,
        connected,
        last_status,
        stop,
        thread: Some(thread),
    })
}

fn handle_cloud_message(
    cfg: &DummycloudConfig,
    msg: &Value,
    last_status: &Arc<Mutex<Option<RobotStatus>>>,
) -> Option<Value> {
    let id = msg.get("id")?.clone();
    let method = msg.get("method").and_then(Value::as_str)?;

    match method {
        "_otc.info" => Some(json!({
            "id": id,
            "result": {
                "otc_list": [{"ip": cfg.spoofed_ip, "port": DUMMYCLOUD_PORT}],
                "otc_test": {
                    "list": [{"ip": cfg.spoofed_ip, "port": DUMMYCLOUD_PORT}],
                    "interval": 1800,
                    "firsttest": 1193
                }
            }
        })),
        "_async.stat" | "_otc.ncinfo" | "_otc.ncstat" => Some(json!({
            "id": id,
            "result": "ok"
        })),
        "_sync.getctrycode" => Some(json!({
            "id": id,
            "result": { "ctry_code": "DE" }
        })),
        "_sync.getAppData" => Some(json!({
            "id": id,
            "error": { "code": -6, "message": "not set app data" }
        })),
        "_sync.gen_tmp_presigned_url"
        | "_sync.gen_presigned_url"
        | "_sync.batch_gen_room_up_url" => {
            let filename = if method == "_sync.batch_gen_room_up_url" {
                "room_map"
            } else {
                "map"
            };
            let indexes: Vec<u64> = msg
                .get("params")
                .and_then(|p| p.get("indexes"))
                .and_then(Value::as_array)
                .map(|arr| arr.iter().filter_map(Value::as_u64).collect())
                .filter(|v: &Vec<u64>| !v.is_empty())
                .unwrap_or_else(|| vec![0, 1, 2, 3]);
            let ts = now_secs();
            let urls: Vec<String> = indexes
                .into_iter()
                .map(|idx| {
                    format!(
                        "{}/api/miio/fds_upload_handler/{}_{}?{}",
                        cfg.map_upload_url_prefix, filename, idx, ts
                    )
                })
                .collect();
            Some(json!({ "id": id, "result": urls }))
        }
        "props" => {
            if let Some(params) = msg.get("params") {
                if let Some(st) = RobotStatus::from_miio_value(params) {
                    if let Ok(mut guard) = last_status.lock() {
                        *guard = Some(st);
                    }
                }
            }
            Some(json!({ "id": id, "result": "ok" }))
        }
        "event.status" => {
            if let Some(params) = msg.get("params") {
                if let Some(st) = RobotStatus::from_miio_value(params) {
                    if let Ok(mut guard) = last_status.lock() {
                        *guard = Some(st);
                    }
                }
            }
            Some(json!({ "id": id, "result": "ok" }))
        }
        m if m.starts_with("event.") => Some(json!({ "id": id, "result": "ok" })),
        _ => None,
    }
}

fn now_secs() -> u32 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as u32)
        .unwrap_or(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dummycloud_responds_to_keepalive_and_otc_info() {
        let secret = *b"0123456789abcdef";
        let dc = spawn_dummycloud(DummycloudConfig {
            bind_addr: "127.0.0.1:0".to_string(),
            spoofed_ip: "127.0.0.1".to_string(),
            map_upload_url_prefix: "http://127.0.0.1:8079".to_string(),
            device_id: 4242,
            cloud_secret: secret,
        })
        .unwrap();

        let client = UdpSocket::bind("127.0.0.1:0").unwrap();
        client.set_read_timeout(Some(Duration::from_secs(2))).unwrap();

        // 1. Keepalive with non-zero stamp should be echoed back.
        let keepalive = create_time_sync_header(100);
        client.send_to(&keepalive, dc.local_addr).unwrap();
        let mut buf = [0u8; 1024];
        let (n, _) = client.recv_from(&mut buf).unwrap();
        assert_eq!(&buf[..n], &keepalive);
        assert!(dc.is_connected());

        // 2. _otc.info should return spoofed IP and port 8053.
        let req = json!({"id": 1, "method": "_otc.info", "params": {}});
        let pkt = encode_packet(&secret, 4242, 101, &req).unwrap();
        client.send_to(&pkt, dc.local_addr).unwrap();
        let (n, _) = client.recv_from(&mut buf).unwrap();
        let resp = decode_packet(&secret, &buf[..n]).unwrap();
        let body = resp.payload.unwrap();
        assert_eq!(body["id"], 1);
        assert_eq!(body["result"]["otc_list"][0]["port"], 8053);

        // 3. event.clean_complete should be acked with "ok".
        let evt = json!({"id": 2, "method": "event.clean_complete", "params": []});
        let pkt = encode_packet(&secret, 4242, 102, &evt).unwrap();
        client.send_to(&pkt, dc.local_addr).unwrap();
        let (n, _) = client.recv_from(&mut buf).unwrap();
        let resp = decode_packet(&secret, &buf[..n]).unwrap();
        assert_eq!(resp.payload.unwrap()["result"], "ok");

        dc.shutdown();
    }
}
