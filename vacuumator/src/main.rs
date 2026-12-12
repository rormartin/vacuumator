mod http;
mod mock;
mod updater;

use http::{maybe_autostart_matter, serve_http, spawn_fds_receiver, HttpContext};
use miio_v1::{
    load_device_conf, load_device_token, load_device_token_with_retry, spawn_dummycloud,
    DummycloudConfig, MapData, MiioLocalClient, RobotController, DEFAULT_DEVICE_CONF_PATH,
    DEFAULT_DEVICE_TOKEN_PATH, DEFAULT_TOKEN_POLL_INTERVAL, DEFAULT_TOKEN_WAIT_TIMEOUT,
    DUMMYCLOUD_PORT, LOCAL_MIIO_PORT,
};
use mock::MockRobot;
use std::env;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

fn main() {
    let mut mock_mode = false;
    let mut listen_addr: Option<String> = None;
    let mut fds_addr: Option<String> = None;
    let mut dummycloud_addr = format!("127.0.0.1:{}", DUMMYCLOUD_PORT);
    let mut device_conf_path = PathBuf::from(DEFAULT_DEVICE_CONF_PATH);
    let mut device_token_path = PathBuf::from(DEFAULT_DEVICE_TOKEN_PATH);
    let mut spoofed_ip = "203.0.113.1".to_string();
    let mut matter_bin = PathBuf::from("/tmp/matter-service");
    let mut matter_store = PathBuf::from("/tmp/vacuumator-matter");

    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--mock" => mock_mode = true,
            "--listen" => listen_addr = args.next(),
            "--fds-listen" => fds_addr = args.next(),
            "--dummycloud" => {
                if let Some(v) = args.next() {
                    dummycloud_addr = v;
                }
            }
            "--device-conf" => {
                if let Some(v) = args.next() {
                    device_conf_path = PathBuf::from(v);
                }
            }
            "--device-token" => {
                if let Some(v) = args.next() {
                    device_token_path = PathBuf::from(v);
                }
            }
            "--spoofed-ip" => {
                if let Some(v) = args.next() {
                    spoofed_ip = v;
                }
            }
            "--matter-bin" => {
                if let Some(v) = args.next() {
                    matter_bin = PathBuf::from(v);
                }
            }
            "--matter-store" => {
                if let Some(v) = args.next() {
                    matter_store = PathBuf::from(v);
                }
            }
            "--help" | "-h" => {
                eprintln!(
                    "Usage: vacuumator [--mock] [--listen ADDR] [--fds-listen ADDR] \
                     [--dummycloud ADDR] [--device-conf PATH] [--device-token PATH] [--spoofed-ip IP]"
                );
                return;
            }
            other => {
                eprintln!("Unknown argument: {}", other);
                std::process::exit(2);
            }
        }
    }

    let map: Arc<Mutex<Option<MapData>>> = Arc::new(Mutex::new(None));

    if mock_mode {
        let listen = listen_addr.unwrap_or_else(|| "127.0.0.1:8080".to_string());
        if !matter_bin.exists() {
            let local_bin = PathBuf::from("matter-service/target/debug/matter-service");
            if local_bin.exists() {
                matter_bin = local_bin;
            }
        }
        eprintln!("[vacuumator] starting in MOCK mode (no robot connection)");
        let robot = Arc::new(MockRobot::new(Arc::clone(&map)));
        let ctx = HttpContext {
            robot,
            map,
            cloud_secret: *b"0123456789abcdef",
            spoofed_ip: "127.0.0.1".to_string(),
            mock_mode: true,
            matter_bin,
            matter_store,
            matter_child: Arc::new(Mutex::new(None)),
        };
        maybe_autostart_matter(&ctx);
        if let Err(e) = serve_http(&listen, ctx) {
            eprintln!("HTTP server error: {}", e);
            std::process::exit(1);
        }
        return;
    }

    let conf = match load_device_conf(&device_conf_path) {
        Ok(c) => c,
        Err(e) => {
            eprintln!(
                "Failed to read {}: {}. Use --mock for local PC testing.",
                device_conf_path.display(),
                e
            );
            std::process::exit(1);
        }
    };
    let token = match load_device_token(&device_token_path) {
        Ok(t) => t,
        Err(e)
            if matches!(
                e.kind(),
                std::io::ErrorKind::NotFound | std::io::ErrorKind::InvalidData
            ) =>
        {
            eprintln!(
                "[vacuumator] waiting for {} (up to {}s)...",
                device_token_path.display(),
                DEFAULT_TOKEN_WAIT_TIMEOUT.as_secs()
            );
            match load_device_token_with_retry(
                &device_token_path,
                DEFAULT_TOKEN_WAIT_TIMEOUT,
                DEFAULT_TOKEN_POLL_INTERVAL,
            ) {
                Ok(t) => t,
                Err(e) => {
                    eprintln!("Failed to read {}: {}", device_token_path.display(), e);
                    std::process::exit(1);
                }
            }
        }
        Err(e) => {
            eprintln!("Failed to read {}: {}", device_token_path.display(), e);
            std::process::exit(1);
        }
    };

    eprintln!("[vacuumator] loaded model={} did={}", conf.model, conf.did);

    let _dc = match spawn_dummycloud(DummycloudConfig {
        bind_addr: dummycloud_addr,
        spoofed_ip: spoofed_ip.clone(),
        map_upload_url_prefix: "http://127.0.0.1:8079".to_string(),
        device_id: conf.did,
        cloud_secret: conf.cloud_secret,
    }) {
        Ok(h) => h,
        Err(e) => {
            eprintln!("Failed to bind Dummycloud: {}", e);
            std::process::exit(1);
        }
    };

    let target: SocketAddr = format!("127.0.0.1:{}", LOCAL_MIIO_PORT).parse().unwrap();
    let client: Arc<dyn RobotController> = match MiioLocalClient::new(
        target,
        conf.did,
        token,
        Some(device_token_path),
    ) {
        Ok(c) => Arc::new(c),
        Err(e) => {
            eprintln!("Failed to open local MiIO socket: {}", e);
            std::process::exit(1);
        }
    };

    let ctx = HttpContext {
        robot: client,
        map,
        cloud_secret: conf.cloud_secret,
        spoofed_ip,
        mock_mode: false,
        matter_bin,
        matter_store,
        matter_child: Arc::new(Mutex::new(None)),
    };

    let fds = fds_addr.unwrap_or_else(|| "127.0.0.1:8079".to_string());
    if let Err(e) = spawn_fds_receiver(fds, ctx.clone()) {
        eprintln!("Warning: failed to bind FDS receiver: {}", e);
    }
    // Dustfab DNATs TCP 203.0.113.1:80 (/gslb) to TCP 127.0.0.1:8053.
    if let Err(e) = spawn_fds_receiver(format!("127.0.0.1:{}", DUMMYCLOUD_PORT), ctx.clone()) {
        eprintln!("Warning: failed to bind TCP /gslb listener on 8053: {}", e);
    }

    maybe_autostart_matter(&ctx);
    let listen = listen_addr.unwrap_or_else(|| "0.0.0.0:80".to_string());
    if let Err(e) = serve_http(&listen, ctx) {
        eprintln!("HTTP server error: {}", e);
        std::process::exit(1);
    }
}
