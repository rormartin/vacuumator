use miio_v1::{
    build_gslb_response, md5_hex, parse_rrmap, px_to_mm, ConsumableKind, DndConfig, FanSpeed,
    MapData, RobotController, ZoneRect, DUMMYCLOUD_PORT,
};
use serde::Deserialize;
use serde_json::json;
use std::fs;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const UI_HTML: &str = include_str!("ui.html");

#[derive(Clone)]
pub struct HttpContext {
    pub robot: Arc<dyn RobotController>,
    pub map: Arc<Mutex<Option<MapData>>>,
    pub cloud_secret: [u8; 16],
    pub spoofed_ip: String,
    pub mock_mode: bool,
    pub matter_bin: PathBuf,
    pub matter_store: PathBuf,
    pub matter_child: Arc<Mutex<Option<Child>>>,
}

#[derive(Deserialize)]
struct GotoReq {
    x_px: f32,
    y_px: f32,
}

#[derive(Deserialize)]
struct ZonePx {
    x1_px: f32,
    y1_px: f32,
    x2_px: f32,
    y2_px: f32,
    #[serde(default = "default_iters")]
    iterations: u8,
}

fn default_iters() -> u8 {
    1
}

#[derive(Deserialize)]
struct ZonesReq {
    zones: Vec<ZonePx>,
}

#[derive(Deserialize)]
struct ManualMoveReq {
    velocity: f64,
    angle_deg: f64,
}

#[derive(Deserialize)]
struct CarpetReq {
    enabled: bool,
}

#[derive(Deserialize)]
struct VolumeReq {
    volume: u8,
}

#[derive(Deserialize)]
struct AddTimerReq {
    hour: u8,
    minute: u8,
    #[serde(default)]
    days: Vec<u8>,
}

#[derive(Deserialize)]
struct ToggleTimerReq {
    id: String,
    enabled: bool,
}

#[derive(Deserialize)]
struct DeleteTimerReq {
    id: String,
}

#[derive(Deserialize)]
struct WifiReq {
    ssid: String,
    password: String,
}

#[derive(Deserialize)]
struct VoiceInstallReq {
    #[serde(default = "default_voice_sid")]
    sid: u32,
    default_lang: Option<String>,
    url: Option<String>,
    md5: Option<String>,
}

fn default_voice_sid() -> u32 {
    10000
}

/// Start a blocking HTTP/1.1 server loop on `bind_addr`.
pub fn serve_http(bind_addr: &str, ctx: HttpContext) -> io::Result<()> {
    let listener = TcpListener::bind(bind_addr)?;
    eprintln!("[http] listening on http://{}", listener.local_addr()?);

    for stream in listener.incoming() {
        let Ok(stream) = stream else { continue };
        let ctx = ctx.clone();
        thread::spawn(move || {
            let _ = handle_connection(stream, &ctx);
        });
    }
    Ok(())
}

/// Start the companion port-8079 FDS map upload receiver in a background thread.
pub fn spawn_fds_receiver(bind_addr: String, ctx: HttpContext) -> io::Result<()> {
    let listener = TcpListener::bind(&bind_addr)?;
    eprintln!("[fds] listening on http://{}", listener.local_addr()?);
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(stream) = stream else { continue };
            let ctx = ctx.clone();
            thread::spawn(move || {
                let _ = handle_connection(stream, &ctx);
            });
        }
    });
    Ok(())
}

fn handle_connection(mut stream: TcpStream, ctx: &HttpContext) -> io::Result<()> {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));

    let mut reader = BufReader::new(stream.try_clone()?);
    let mut request_line = String::new();
    if reader.read_line(&mut request_line)? == 0 {
        return Ok(());
    }
    let parts: Vec<&str> = request_line.split_whitespace().collect();
    if parts.len() < 2 {
        return write_response(&mut stream, "400 Bad Request", "text/plain", b"bad request");
    }
    let method = parts[0];
    let target = parts[1];

    let mut content_len: usize = 0;
    let mut line = String::new();
    loop {
        line.clear();
        let n = reader.read_line(&mut line)?;
        if n == 0 || line == "\r\n" || line == "\n" {
            break;
        }
        if let Some((k, v)) = line.split_once(':') {
            if k.eq_ignore_ascii_case("content-length") {
                content_len = v.trim().parse().unwrap_or(0);
            }
        }
    }

    let mut body = Vec::new();
    if content_len > 0 && content_len <= 16 * 1024 * 1024 {
        body.reserve(content_len.min(65536));
        let mut limited = reader.take(content_len as u64);
        limited.read_to_end(&mut body)?;
    }

    let (path, query) = target.split_once('?').unwrap_or((target, ""));

    match (method, path) {
        ("GET", "/") => {
            write_response(&mut stream, "200 OK", "text/html; charset=utf-8", UI_HTML.as_bytes())
        }
        ("GET", "/manifest.webmanifest") => {
            let manifest = json!({
                "name": "Vacuumator — Xiaomi V1",
                "short_name": "Vacuumator",
                "start_url": "/",
                "display": "standalone",
                "background_color": "#12151c",
                "theme_color": "#12151c"
            });
            write_response(
                &mut stream,
                "200 OK",
                "application/manifest+json",
                serde_json::to_string(&manifest).unwrap().as_bytes(),
            )
        }
        ("GET", "/api/status") => match ctx.robot.status() {
            Ok(st) => write_json(&mut stream, "200 OK", &serde_json::to_value(st).unwrap()),
            Err(e) => write_json(&mut stream, "502 Bad Gateway", &json!({ "error": e })),
        },
        ("GET", "/api/map") => {
            let map_opt = ctx.map.lock().ok().and_then(|g| g.clone());
            match map_opt {
                Some(m) => write_json(&mut stream, "200 OK", &serde_json::to_value(m).unwrap()),
                None => write_json(&mut stream, "200 OK", &json!({ "empty": true })),
            }
        }
        ("POST", "/api/map/poll") => write_cmd(&mut stream, ctx.robot.poll_map()),
        ("POST", "/api/goto") => match serde_json::from_slice::<GotoReq>(&body) {
            Ok(req) => {
                let (x_mm, y_mm) = px_to_mm(req.x_px, req.y_px);
                write_cmd(&mut stream, ctx.robot.goto(x_mm, y_mm))
            }
            Err(e) => write_json(&mut stream, "400 Bad Request", &json!({ "error": e.to_string() })),
        },
        ("POST", "/api/zones") => match serde_json::from_slice::<ZonesReq>(&body) {
            Ok(req) => {
                let zones: Vec<ZoneRect> = req
                    .zones
                    .into_iter()
                    .map(|z| {
                        let (x1_mm, y1_mm) = px_to_mm(z.x1_px, z.y1_px);
                        let (x2_mm, y2_mm) = px_to_mm(z.x2_px, z.y2_px);
                        ZoneRect {
                            x1_mm,
                            y1_mm,
                            x2_mm,
                            y2_mm,
                            iterations: z.iterations,
                        }
                    })
                    .collect();
                write_cmd(&mut stream, ctx.robot.zoned_clean(&zones))
            }
            Err(e) => write_json(&mut stream, "400 Bad Request", &json!({ "error": e.to_string() })),
        },
        ("POST", "/api/control/start") => write_cmd(&mut stream, ctx.robot.start()),
        ("POST", "/api/control/spot") => write_cmd(&mut stream, ctx.robot.spot()),
        ("POST", "/api/control/pause") => write_cmd(&mut stream, ctx.robot.pause()),
        ("POST", "/api/control/stop") => write_cmd(&mut stream, ctx.robot.stop()),
        ("POST", "/api/control/home") => write_cmd(&mut stream, ctx.robot.home()),
        ("POST", "/api/control/locate") => write_cmd(&mut stream, ctx.robot.locate()),
        ("POST", p) if p.starts_with("/api/fan/") => {
            let preset = &p["/api/fan/".len()..];
            match FanSpeed::from_str_name(preset) {
                Some(speed) => write_cmd(&mut stream, ctx.robot.set_fan_speed(speed)),
                None => write_json(
                    &mut stream,
                    "400 Bad Request",
                    &json!({ "error": format!("unknown fan preset '{}'", preset) }),
                ),
            }
        }
        ("POST", "/api/manual/start") => write_cmd(&mut stream, ctx.robot.rc_start()),
        ("POST", "/api/manual/move") => match serde_json::from_slice::<ManualMoveReq>(&body) {
            Ok(req) => write_cmd(&mut stream, ctx.robot.rc_move(req.velocity, req.angle_deg)),
            Err(e) => write_json(&mut stream, "400 Bad Request", &json!({ "error": e.to_string() })),
        },
        ("POST", "/api/manual/end") => write_cmd(&mut stream, ctx.robot.rc_end()),
        ("GET", "/api/consumables") => match ctx.robot.consumables() {
            Ok(c) => write_json(&mut stream, "200 OK", &serde_json::to_value(c).unwrap()),
            Err(e) => write_json(&mut stream, "502 Bad Gateway", &json!({ "error": e })),
        },
        ("POST", p) if p.starts_with("/api/consumables/reset/") => {
            let name = &p["/api/consumables/reset/".len()..];
            match ConsumableKind::from_str_name(name) {
                Some(kind) => write_cmd(&mut stream, ctx.robot.reset_consumable(kind)),
                None => write_json(
                    &mut stream,
                    "400 Bad Request",
                    &json!({ "error": format!("unknown consumable '{}'", name) }),
                ),
            }
        }
        ("GET", "/api/settings") => {
            let carpet = ctx.robot.carpet_mode().ok();
            let dnd = ctx.robot.dnd().ok();
            let volume = ctx.robot.volume().ok();
            write_json(
                &mut stream,
                "200 OK",
                &json!({
                    "carpet": carpet,
                    "dnd": dnd,
                    "volume": volume,
                }),
            )
        }
        ("POST", "/api/settings/carpet") => match serde_json::from_slice::<CarpetReq>(&body) {
            Ok(req) => write_cmd(&mut stream, ctx.robot.set_carpet_mode(req.enabled)),
            Err(e) => write_json(&mut stream, "400 Bad Request", &json!({ "error": e.to_string() })),
        },
        ("POST", "/api/settings/dnd") => match serde_json::from_slice::<DndConfig>(&body) {
            Ok(cfg) => write_cmd(&mut stream, ctx.robot.set_dnd(&cfg)),
            Err(e) => write_json(&mut stream, "400 Bad Request", &json!({ "error": e.to_string() })),
        },
        ("POST", "/api/settings/volume") => match serde_json::from_slice::<VolumeReq>(&body) {
            Ok(req) => write_cmd(&mut stream, ctx.robot.set_volume(req.volume)),
            Err(e) => write_json(&mut stream, "400 Bad Request", &json!({ "error": e.to_string() })),
        },
        ("POST", "/api/settings/volume/test") => write_cmd(&mut stream, ctx.robot.test_volume()),
        ("POST", "/api/settings/wifi") => match serde_json::from_slice::<WifiReq>(&body) {
            Ok(req) => write_cmd(&mut stream, ctx.robot.set_wifi(&req.ssid, &req.password)),
            Err(e) => write_json(&mut stream, "400 Bad Request", &json!({ "error": e.to_string() })),
        },
        ("GET", "/api/timers") => match ctx.robot.timers() {
            Ok(list) => write_json(&mut stream, "200 OK", &serde_json::to_value(list).unwrap()),
            Err(e) => write_json(&mut stream, "502 Bad Gateway", &json!({ "error": e })),
        },
        ("POST", "/api/timers") => match serde_json::from_slice::<AddTimerReq>(&body) {
            Ok(req) => match ctx.robot.add_timer(req.hour.min(23), req.minute.min(59), &req.days) {
                Ok(entry) => write_json(&mut stream, "200 OK", &serde_json::to_value(entry).unwrap()),
                Err(e) => write_json(&mut stream, "502 Bad Gateway", &json!({ "error": e })),
            },
            Err(e) => write_json(&mut stream, "400 Bad Request", &json!({ "error": e.to_string() })),
        },
        ("POST", "/api/timers/toggle") => match serde_json::from_slice::<ToggleTimerReq>(&body) {
            Ok(req) => write_cmd(&mut stream, ctx.robot.toggle_timer(&req.id, req.enabled)),
            Err(e) => write_json(&mut stream, "400 Bad Request", &json!({ "error": e.to_string() })),
        },
        ("POST", "/api/timers/delete") => match serde_json::from_slice::<DeleteTimerReq>(&body) {
            Ok(req) => write_cmd(&mut stream, ctx.robot.delete_timer(&req.id)),
            Err(e) => write_json(&mut stream, "400 Bad Request", &json!({ "error": e.to_string() })),
        },
        ("GET", "/api/stats") => match ctx.robot.clean_summary() {
            Ok(sum) => write_json(&mut stream, "200 OK", &serde_json::to_value(sum).unwrap()),
            Err(e) => write_json(&mut stream, "502 Bad Gateway", &json!({ "error": e })),
        },
        ("GET", "/api/history") => match ctx.robot.clean_history() {
            Ok(records) => write_json(&mut stream, "200 OK", &serde_json::to_value(records).unwrap()),
            Err(e) => write_json(&mut stream, "502 Bad Gateway", &json!({ "error": e })),
        },
        ("GET", "/api/sysinfo") => write_json(&mut stream, "200 OK", &read_sysinfo()),
        ("GET", "/api/wifi") => write_json(&mut stream, "200 OK", &read_wifi_status(ctx)),
        ("GET", "/api/wifi/scan") => write_json(&mut stream, "200 OK", &scan_wifi_networks(ctx)),
        ("GET", "/api/voice") => {
            let current = ctx.robot.voice_info().ok();
            let progress = ctx.robot.voice_progress().ok();
            write_json(
                &mut stream,
                "200 OK",
                &json!({
                    "current": current,
                    "progress": progress,
                    "catalog": voice_catalog(),
                }),
            )
        }
        ("GET", "/api/voice/progress") => match ctx.robot.voice_progress() {
            Ok(p) => write_json(&mut stream, "200 OK", &serde_json::to_value(p).unwrap()),
            Err(e) => write_json(&mut stream, "502 Bad Gateway", &json!({ "error": e })),
        },
        ("POST", "/api/voice/install") => match serde_json::from_slice::<VoiceInstallReq>(&body) {
            Ok(req) => write_cmd(
                &mut stream,
                ctx.robot.install_voice_pack(
                    req.url.as_deref(),
                    req.md5.as_deref(),
                    req.sid,
                    req.default_lang.as_deref(),
                ),
            ),
            Err(e) => write_json(&mut stream, "400 Bad Request", &json!({ "error": e.to_string() })),
        },
        ("POST", "/api/voice/upload") => {
            if body.is_empty() {
                write_json(&mut stream, "400 Bad Request", &json!({ "error": "empty voice pack file" }))
            } else {
                let pkg_path = "/tmp/vacuumator-voicepack.pkg";
                let hash = md5_hex(&body);
                match fs::write(pkg_path, &body) {
                    Ok(()) => {
                        let res = ctx.robot.install_voice_pack(
                            Some("http://127.0.0.1/api/voice/pkg"),
                            Some(&hash),
                            10000,
                            None,
                        );
                        write_cmd(&mut stream, res)
                    }
                    Err(e) => write_json(&mut stream, "500 Internal Server Error", &json!({ "error": e.to_string() })),
                }
            }
        }
        ("GET", "/api/voice/pkg") => match fs::read("/tmp/vacuumator-voicepack.pkg") {
            Ok(bytes) => write_response(&mut stream, "200 OK", "application/octet-stream", &bytes),
            Err(_) => write_json(&mut stream, "404 Not Found", &json!({ "error": "no uploaded voice pack" })),
        },
        ("GET", "/api/update/check") => match crate::updater::check_latest_release() {
            Ok(info) => write_json(&mut stream, "200 OK", &serde_json::to_value(info).unwrap()),
            Err(e) => write_json(&mut stream, "502 Bad Gateway", &json!({ "error": e })),
        },
        ("POST", "/api/update/install") => match crate::updater::install_from_github(ctx) {
            Ok(msg) => write_json(&mut stream, "200 OK", &json!({ "ok": true, "message": msg })),
            Err(e) => write_json(&mut stream, "502 Bad Gateway", &json!({ "error": e })),
        },
        ("POST", "/api/update/upload") => {
            if body.is_empty() {
                write_json(&mut stream, "400 Bad Request", &json!({ "error": "empty update archive" }))
            } else {
                match crate::updater::install_from_tarball(ctx, &body, None) {
                    Ok(msg) => write_json(&mut stream, "200 OK", &json!({ "ok": true, "message": msg })),
                    Err(e) => write_json(&mut stream, "400 Bad Request", &json!({ "error": e })),
                }
            }
        }
        ("POST", "/api/reboot") => {
            if ctx.mock_mode {
                write_json(&mut stream, "200 OK", &json!({ "ok": true, "mock": true }))
            } else {
                let res = write_json(&mut stream, "200 OK", &json!({ "ok": true }));
                thread::spawn(|| {
                    thread::sleep(Duration::from_millis(500));
                    let _ = Command::new("reboot").status();
                });
                res
            }
        }
        ("GET", "/api/matter") => write_json(&mut stream, "200 OK", &read_matter_status(ctx)),
        ("POST", "/api/matter/start") => write_cmd(&mut stream, start_matter(ctx)),
        ("POST", "/api/matter/stop") => write_cmd(&mut stream, stop_matter(ctx)),
        ("POST", "/api/matter/reset") => write_cmd(&mut stream, reset_matter(ctx)),
        ("POST", "/api/matter/autostart") => match serde_json::from_slice::<CarpetReq>(&body) {
            Ok(req) => write_cmd(&mut stream, set_matter_autostart(ctx, req.enabled)),
            Err(e) => write_json(&mut stream, "400 Bad Request", &json!({ "error": e.to_string() })),
        },
        ("GET", "/gslb") => {
            if query.contains("dm=ott.io.mi.com") {
                write_response(&mut stream, "501 Not Implemented", "text/plain", b"not implemented")
            } else {
                let ts = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                let body = build_gslb_response(&ctx.cloud_secret, &ctx.spoofed_ip, DUMMYCLOUD_PORT, ts);
                write_json(&mut stream, "200 OK", &body)
            }
        }
        ("PUT", p) if p.starts_with("/api/miio/fds_upload_handler") => {
            if let Ok(parsed) = parse_rrmap(&body) {
                if let Ok(mut guard) = ctx.map.lock() {
                    *guard = Some(parsed);
                }
            }
            write_response(&mut stream, "200 OK", "text/plain", b"ok")
        }
        _ => write_json(&mut stream, "404 Not Found", &json!({ "error": "not found" })),
    }
}

fn read_sysinfo() -> serde_json::Value {
    let mut mem_total_kb = 0u64;
    let mut mem_free_kb = 0u64;
    let mut mem_avail_kb = 0u64;
    if let Ok(meminfo) = fs::read_to_string("/proc/meminfo") {
        for line in meminfo.lines() {
            let mut parts = line.split_whitespace();
            let Some(k) = parts.next() else { continue };
            let v: u64 = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
            match k {
                "MemTotal:" => mem_total_kb = v,
                "MemFree:" => mem_free_kb = v,
                "MemAvailable:" => mem_avail_kb = v,
                _ => {}
            }
        }
    }
    let uptime_sec: u64 = fs::read_to_string("/proc/uptime")
        .ok()
        .and_then(|s| s.split_whitespace().next()?.parse::<f64>().ok())
        .map(|v| v as u64)
        .unwrap_or(0);

    let clock = Command::new("date")
        .arg("+%Y-%m-%d %H:%M:%S %Z")
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_string())
        .unwrap_or_default();

    json!({
        "version": env!("VACUUMATOR_BUILD_VERSION"),
        "mem_total_mb": mem_total_kb / 1024,
        "mem_free_mb": if mem_avail_kb > 0 { mem_avail_kb / 1024 } else { mem_free_kb / 1024 },
        "uptime_sec": uptime_sec,
        "clock": clock,
    })
}

fn voice_catalog() -> serde_json::Value {
    json!([
        {
            "id": "stock_en",
            "name": "English (Stock Default)",
            "kind": "builtin",
            "sid": 3,
            "default_lang": "en",
            "note": "Built into robot firmware (offline)"
        },
        {
            "id": "stock_prc",
            "name": "Chinese Mandarin (Stock Default)",
            "kind": "builtin",
            "sid": 1,
            "default_lang": "prc",
            "note": "Built into robot firmware (offline)"
        },
        {
            "id": "stock_tw",
            "name": "Chinese Traditional (Stock Default)",
            "kind": "builtin",
            "sid": 2,
            "default_lang": "tw",
            "note": "Built into robot firmware (offline)"
        },
        {
            "id": "community_phil",
            "name": "English — Phil (British Butler)",
            "kind": "url",
            "sid": 10000,
            "url": "https://raw.githubusercontent.com/fredless/RoborockVoicePacks/master/Phil/en_phil.pkg",
            "note": "Community .pkg from fredless/RoborockVoicePacks"
        }
    ])
}

fn read_wifi_status(ctx: &HttpContext) -> serde_json::Value {
    if ctx.mock_mode {
        return json!({
            "ssid": "HomeWiFi-2.4G",
            "ip": "192.168.1.42",
            "bssid": "aa:bb:cc:dd:ee:ff",
            "security": "WPA2-PSK",
            "state": "COMPLETED",
            "link_quality": 74,
            "signal_level": -56
        });
    }
    let mut ssid = String::new();
    let mut ip = String::new();
    let mut bssid = String::new();
    let mut security = String::new();
    let mut state = String::new();

    if let Ok(out) = Command::new("/sbin/wpa_cli")
        .args(["-i", "wlan0", "status"])
        .output()
        .or_else(|_| Command::new("wpa_cli").args(["-i", "wlan0", "status"]).output())
    {
        if let Ok(text) = String::from_utf8(out.stdout) {
            for line in text.lines() {
                if let Some((k, v)) = line.split_once('=') {
                    match k.trim() {
                        "ssid" => ssid = v.trim().to_string(),
                        "ip_address" => ip = v.trim().to_string(),
                        "bssid" => bssid = v.trim().to_string(),
                        "key_mgmt" => security = v.trim().to_string(),
                        "wpa_state" => state = v.trim().to_string(),
                        _ => {}
                    }
                }
            }
        }
    }

    let mut link_quality: Option<i32> = None;
    let mut signal_level: Option<i32> = None;
    if let Ok(wireless) = fs::read_to_string("/proc/net/wireless") {
        for line in wireless.lines() {
            if line.trim_start().starts_with("wlan0:") {
                let parts: Vec<&str> = line.split_whitespace().collect();
                if parts.len() >= 4 {
                    link_quality = parts[2].trim_end_matches('.').parse::<i32>().ok();
                    signal_level = parts[3].trim_end_matches('.').parse::<i32>().ok();
                }
            }
        }
    }

    json!({
        "ssid": ssid,
        "ip": ip,
        "bssid": bssid,
        "security": security,
        "state": state,
        "link_quality": link_quality,
        "signal_level": signal_level,
    })
}

fn scan_wifi_networks(ctx: &HttpContext) -> serde_json::Value {
    if ctx.mock_mode {
        return json!([
            { "ssid": "HomeWiFi-2.4G", "signal": -52, "freq": 2437, "security": "WPA2-PSK" },
            { "ssid": "Guest-IoT", "signal": -67, "freq": 2412, "security": "WPA2-PSK" },
            { "ssid": "NeighborNet", "signal": -81, "freq": 2462, "security": "WPA2-PSK" }
        ]);
    }
    let _ = Command::new("/sbin/wpa_cli")
        .args(["-i", "wlan0", "scan"])
        .output()
        .or_else(|_| Command::new("wpa_cli").args(["-i", "wlan0", "scan"]).output());
    thread::sleep(Duration::from_millis(1200));

    let out = Command::new("/sbin/wpa_cli")
        .args(["-i", "wlan0", "scan_results"])
        .output()
        .or_else(|_| {
            Command::new("wpa_cli")
                .args(["-i", "wlan0", "scan_results"])
                .output()
        });

    let mut best: std::collections::HashMap<String, (i32, u32, String)> =
        std::collections::HashMap::new();
    if let Ok(o) = out {
        if let Ok(text) = String::from_utf8(o.stdout) {
            for line in text.lines().skip(1) {
                let cols: Vec<&str> = line.split('\t').collect();
                if cols.len() >= 5 {
                    let freq: u32 = cols[1].trim().parse().unwrap_or(0);
                    let signal: i32 = cols[2].trim().parse().unwrap_or(-100);
                    let flags = cols[3].trim();
                    let ssid = cols[4].trim();
                    if ssid.is_empty() || ssid.starts_with("\\x00") {
                        continue;
                    }
                    let security = if flags.contains("WPA2") {
                        "WPA2"
                    } else if flags.contains("WPA") {
                        "WPA"
                    } else if flags.contains("WEP") {
                        "WEP"
                    } else {
                        "Open"
                    }
                    .to_string();
                    match best.get(ssid) {
                        Some((prev_sig, _, _)) if *prev_sig >= signal => {}
                        _ => {
                            best.insert(ssid.to_string(), (signal, freq, security));
                        }
                    }
                }
            }
        }
    }

    let mut list: Vec<(String, i32, u32, String)> = best
        .into_iter()
        .map(|(ssid, (sig, freq, sec))| (ssid, sig, freq, sec))
        .collect();
    list.sort_by(|a, b| b.1.cmp(&a.1));
    let arr: Vec<serde_json::Value> = list
        .into_iter()
        .map(|(ssid, signal, freq, security)| {
            json!({
                "ssid": ssid,
                "signal": signal,
                "freq": freq,
                "security": security,
            })
        })
        .collect();
    json!(arr)
}

fn is_matter_pid_alive(pid: u64) -> bool {
    let comm_path = format!("/proc/{}/comm", pid);
    let stat_path = format!("/proc/{}/stat", pid);
    let comm_ok = fs::read_to_string(&comm_path)
        .map(|s| s.trim() == "matter-service")
        .unwrap_or(false);
    if !comm_ok {
        return false;
    }
    // Check process state in /proc/<pid>/stat: "pid (comm) S ..." -> reject 'Z' (zombie).
    fs::read_to_string(&stat_path)
        .ok()
        .and_then(|s| s.rsplit_once(')').map(|(_, rest)| rest.trim_start().starts_with('Z')))
        .map(|is_zombie| !is_zombie)
        .unwrap_or(false)
}

fn reap_matter_child(child_slot: &mut Option<Child>) {
    if let Some(child) = child_slot.as_mut() {
        if matches!(child.try_wait(), Ok(Some(_))) {
            *child_slot = None;
        }
    }
}

fn read_matter_status(ctx: &HttpContext) -> serde_json::Value {
    if let Ok(mut guard) = ctx.matter_child.lock() {
        reap_matter_child(&mut guard);
    }
    let status_path = ctx.matter_store.join("status.json");
    let raw = fs::read_to_string(&status_path).ok();
    let parsed: Option<serde_json::Value> = raw.and_then(|s| serde_json::from_str(&s).ok());
    let pid = parsed
        .as_ref()
        .and_then(|v| v.get("pid"))
        .and_then(|v| v.as_u64());
    let running = pid.map(is_matter_pid_alive).unwrap_or(false);
    let ipv6_disabled = fs::read_to_string("/proc/sys/net/ipv6/conf/wlan0/disable_ipv6")
        .map(|s| s.trim() == "1")
        .unwrap_or(false);
    let binary_found = ctx.matter_bin.exists();
    let autostart = ctx.matter_store.join("autostart").exists();

    json!({
        "running": running,
        "binary_found": binary_found,
        "autostart": autostart,
        "ipv6_enabled": !ipv6_disabled,
        "pid": if running { pid } else { None },
        "pairing_code": if running { parsed.as_ref().and_then(|v| v.get("pairing_code")).cloned() } else { None },
        "qr_text": if running { parsed.as_ref().and_then(|v| v.get("qr_text")).cloned() } else { None },
        "qr_svg": if running { parsed.as_ref().and_then(|v| v.get("qr_svg")).cloned() } else { None },
        "discriminator": if running { parsed.as_ref().and_then(|v| v.get("discriminator")).cloned() } else { None },
        "vendor_id": parsed.as_ref().and_then(|v| v.get("vendor_id")).cloned(),
        "product_id": parsed.as_ref().and_then(|v| v.get("product_id")).cloned(),
    })
}

fn stop_matter_locked(ctx: &HttpContext, child_slot: &mut Option<Child>) -> Result<(), String> {
    reap_matter_child(child_slot);
    if let Some(mut child) = child_slot.take() {
        let pid = child.id() as u64;
        if is_matter_pid_alive(pid) {
            let _ = Command::new("kill").arg(pid.to_string()).status();
            for _ in 0..15 {
                if matches!(child.try_wait(), Ok(Some(_))) {
                    break;
                }
                thread::sleep(Duration::from_millis(100));
            }
        }
        let _ = child.kill();
        let _ = child.wait();
    }

    let status_path = ctx.matter_store.join("status.json");
    if let Ok(raw) = fs::read_to_string(&status_path) {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) {
            if let Some(pid) = v.get("pid").and_then(|p| p.as_u64()) {
                if is_matter_pid_alive(pid) {
                    let _ = Command::new("kill").arg(pid.to_string()).status();
                    for _ in 0..15 {
                        if !is_matter_pid_alive(pid) {
                            break;
                        }
                        thread::sleep(Duration::from_millis(100));
                    }
                    if is_matter_pid_alive(pid) {
                        let _ = Command::new("kill").args(["-9", &pid.to_string()]).status();
                    }
                }
            }
        }
    }
    let _ = fs::remove_file(&status_path);
    Ok(())
}

pub fn stop_matter(ctx: &HttpContext) -> Result<(), String> {
    let mut guard = ctx
        .matter_child
        .lock()
        .map_err(|_| "matter lock poisoned".to_string())?;
    stop_matter_locked(ctx, &mut guard)
}

fn ensure_matter_ipv6_firewall() {
    // Allow link-local IPv6 (fe80::/10), local ULA (fc00::/7), and link-local multicast
    // (ff02::/16) on wlan0 for Matter mDNS and PASE/CASE sessions, while keeping global IPv6 DROPped.
    let rules: &[&[&str]] = &[
        &["INPUT", "-i", "wlan0", "-s", "fe80::/10", "-j", "ACCEPT"],
        &["INPUT", "-i", "wlan0", "-s", "fc00::/7", "-j", "ACCEPT"],
        &["INPUT", "-i", "wlan0", "-d", "ff02::/16", "-j", "ACCEPT"],
        &["OUTPUT", "-o", "wlan0", "-d", "fe80::/10", "-j", "ACCEPT"],
        &["OUTPUT", "-o", "wlan0", "-d", "fc00::/7", "-j", "ACCEPT"],
        &["OUTPUT", "-o", "wlan0", "-d", "ff02::/16", "-j", "ACCEPT"],
    ];
    for rule in rules {
        let check = Command::new("ip6tables")
            .arg("-C")
            .args(*rule)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        if !matches!(check, Ok(s) if s.success()) {
            let _ = Command::new("ip6tables")
                .arg("-I")
                .args(*rule)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
    }
}

fn start_matter_locked(ctx: &HttpContext, child_slot: &mut Option<Child>) -> Result<(), String> {
    if !ctx.matter_bin.exists() {
        return Err(format!("matter-service binary not found at {}", ctx.matter_bin.display()));
    }
    let _ = stop_matter_locked(ctx, child_slot);
    // Best-effort enable IPv6 link-local and local ULA ip6tables rules on wlan0.
    let _ = fs::write("/proc/sys/net/ipv6/conf/wlan0/disable_ipv6", b"0\n");
    ensure_matter_ipv6_firewall();
    thread::sleep(Duration::from_millis(250));
    let _ = fs::create_dir_all(&ctx.matter_store);

    let mut cmd = Command::new(&ctx.matter_bin);
    if ctx.mock_mode {
        cmd.arg("--mock");
    }
    cmd.arg("--store").arg(&ctx.matter_store);
    let log_file = fs::File::create("/tmp/matter-service.log").ok();
    if let Some(f) = log_file {
        if let Ok(f2) = f.try_clone() {
            cmd.stdout(Stdio::from(f)).stderr(Stdio::from(f2));
        }
    } else {
        cmd.stdout(Stdio::null()).stderr(Stdio::null());
    }
    cmd.stdin(Stdio::null());
    let child = cmd
        .spawn()
        .map_err(|e| format!("failed to start matter-service: {}", e))?;
    *child_slot = Some(child);

    for _ in 0..15 {
        thread::sleep(Duration::from_millis(200));
        reap_matter_child(child_slot);
        if child_slot.is_none() {
            return Err("matter-service exited during startup; check /tmp/matter-service.log".to_string());
        }
        if ctx.matter_store.join("status.json").exists() {
            break;
        }
    }
    Ok(())
}

fn start_matter(ctx: &HttpContext) -> Result<(), String> {
    let mut guard = ctx
        .matter_child
        .lock()
        .map_err(|_| "matter lock poisoned".to_string())?;
    start_matter_locked(ctx, &mut guard)
}

pub fn maybe_autostart_matter(ctx: &HttpContext) {
    if ctx.matter_store.join("autostart").exists() && ctx.matter_bin.exists() {
        eprintln!("[matter] autostart enabled; launching {}", ctx.matter_bin.display());
        if let Err(e) = start_matter(ctx) {
            eprintln!("[matter] autostart failed: {}", e);
        }
    }
}

fn set_matter_autostart(ctx: &HttpContext, enabled: bool) -> Result<(), String> {
    let _ = fs::create_dir_all(&ctx.matter_store);
    let flag = ctx.matter_store.join("autostart");
    if enabled {
        fs::write(&flag, b"1\n").map_err(|e| e.to_string())?;
    } else if flag.exists() {
        fs::remove_file(&flag).map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn reset_matter(ctx: &HttpContext) -> Result<(), String> {
    let mut guard = ctx
        .matter_child
        .lock()
        .map_err(|_| "matter lock poisoned".to_string())?;
    let keep_autostart = ctx.matter_store.join("autostart").exists();
    let _ = stop_matter_locked(ctx, &mut guard);
    let _ = fs::remove_dir_all(&ctx.matter_store);
    if keep_autostart {
        let _ = set_matter_autostart(ctx, true);
    }
    start_matter_locked(ctx, &mut guard)
}

fn write_cmd(stream: &mut TcpStream, res: Result<(), String>) -> io::Result<()> {
    match res {
        Ok(()) => write_json(stream, "200 OK", &json!({ "ok": true })),
        Err(e) => write_json(stream, "502 Bad Gateway", &json!({ "error": e })),
    }
}

fn write_json(stream: &mut TcpStream, status: &str, value: &serde_json::Value) -> io::Result<()> {
    let body = serde_json::to_vec(value).unwrap_or_else(|_| b"{}".to_vec());
    write_response(stream, status, "application/json", &body)
}

fn write_response(
    stream: &mut TcpStream,
    status: &str,
    content_type: &str,
    body: &[u8],
) -> io::Result<()> {
    let header = format!(
        "HTTP/1.1 {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        status,
        content_type,
        body.len()
    );
    stream.write_all(header.as_bytes())?;
    stream.write_all(body)?;
    stream.flush()
}
