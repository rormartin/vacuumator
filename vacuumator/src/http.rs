use miio_v1::{build_gslb_response, FanSpeed, RobotController, DUMMYCLOUD_PORT};
use serde_json::json;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const UI_HTML: &str = include_str!("ui.html");

#[derive(Clone)]
pub struct HttpContext {
    pub robot: Arc<dyn RobotController>,
    pub cloud_secret: [u8; 16],
    pub spoofed_ip: String,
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

    // Read headers to find Content-Length (needed for PUT /api/miio/fds_upload_handler).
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

    // Drain request body (cap at 4 MiB like Valetudo).
    if content_len > 0 && content_len <= 4 * 1024 * 1024 {
        let mut limited = reader.take(content_len as u64);
        let mut sink = [0u8; 4096];
        while limited.read(&mut sink)? > 0 {}
    }

    let (path, query) = target.split_once('?').unwrap_or((target, ""));

    match (method, path) {
        ("GET", "/") => write_response(&mut stream, "200 OK", "text/html; charset=utf-8", UI_HTML.as_bytes()),
        ("GET", "/api/status") => match ctx.robot.status() {
            Ok(st) => write_json(&mut stream, "200 OK", &serde_json::to_value(st).unwrap()),
            Err(e) => write_json(&mut stream, "502 Bad Gateway", &json!({ "error": e })),
        },
        ("GET", "/api/consumables") => match ctx.robot.consumables() {
            Ok(c) => write_json(&mut stream, "200 OK", &serde_json::to_value(c).unwrap()),
            Err(e) => write_json(&mut stream, "502 Bad Gateway", &json!({ "error": e })),
        },
        ("POST", "/api/control/start") => write_cmd(&mut stream, ctx.robot.start()),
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
            write_response(&mut stream, "200 OK", "text/plain", b"ok")
        }
        _ => write_json(&mut stream, "404 Not Found", &json!({ "error": "not found" })),
    }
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

fn write_response(stream: &mut TcpStream, status: &str, content_type: &str, body: &[u8]) -> io::Result<()> {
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
