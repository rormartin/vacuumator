use core::pin::pin;
use std::env;
use std::fs;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use log::info;
use matter_service::mock::MockRvcRobot;
use matter_service::rvc::{
    rvc_op_state_adapt, RvcCleanModeLogic, RvcOpStateHandler, RvcRunModeLogic, RVC_ENDPOINT_ID,
    RVC_OP_STATE_CLUSTER,
};
use miio_v1::{
    load_device_conf, load_device_token, load_device_token_with_retry, MiioLocalClient,
    RobotController, DEFAULT_DEVICE_CONF_PATH, DEFAULT_DEVICE_TOKEN_PATH,
    DEFAULT_TOKEN_POLL_INTERVAL, DEFAULT_TOKEN_WAIT_TIMEOUT, LOCAL_MIIO_PORT,
};
use rand::rngs::StdRng;
use rand::RngExt;
use rs_matter::crypto::{default_crypto, Crypto};
use rs_matter::dm::clusters::basic_info::BasicInfoConfig;
use rs_matter::dm::clusters::desc::{self, ClusterHandler as _};
use rs_matter::dm::clusters::identify::{self, IdentifyHandler};
use rs_matter::dm::clusters::mode::{rvc_clean_mode, rvc_run_mode, ModeHandler};
use rs_matter::dm::devices::test::{DAC_PRIVKEY, TEST_DEV_ATT, TEST_DEV_DET};
use rs_matter::dm::devices::DEV_TYPE_ROBOTIC_VACUUM_CLEANER;
use rs_matter::dm::endpoints::ROOT_ENDPOINT_ID;
use rs_matter::dm::networks::eth::EthNetwork;
use rs_matter::dm::networks::SysNetifs;
use rs_matter::dm::{Async, Dataver, EmptyHandler, Endpoint, Node};
use rs_matter::error::Error;
use rs_matter::pairing::qr::{no_optional_data, CommFlowType, Qr, QrPayload};
use rs_matter::pairing::{
    BasicCommData, DiscoveryCapabilities, Spake2pVerifierPassword, Spake2pVerifierPasswordRef,
};
use rs_matter::persist::{DirKvBlobStore, VENDOR_KEYS_START};
use rs_matter::DevCommData;
use rs_matter::stack::eth::PreexistingEthernet;
use rs_matter::stack::net::std::StdNetStack;
use rs_matter::stack::MatterStack;
use rs_matter::transport::network::mdns::builtin::BuiltinMdns;
use rs_matter::utils::init::InitMaybeUninit;
use rs_matter::{clusters, devices, root_endpoint};
use static_cell::StaticCell;

const BUMP_SIZE: usize = 32 * 1024;
static MATTER_STACK: StaticCell<MatterStack<BUMP_SIZE, EthNetwork>> = StaticCell::new();

const VACUUMATOR_DEV_DET_BASE: BasicInfoConfig<'static> = BasicInfoConfig {
    hw_ver: 1,
    hw_ver_str: "rockrobo.vacuum.v1 (R16)",
    sw_ver: 100,
    sw_ver_str: "0.1.0",
    serial_no: "VACUUMATOR-V1",
    product_name: "Xiaomi Vacuum V1",
    vendor_name: "Vacuumator",
    device_name: "Xiaomi Vacuum V1",
    ..TEST_DEV_DET
};

fn detect_local_ipv4() -> Option<String> {
    let sock = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    sock.connect("192.0.2.1:80")
        .or_else(|_| sock.connect("8.8.8.8:80"))
        .ok()?;
    Some(sock.local_addr().ok()?.ip().to_string())
}

const NODE: Node<'static> = Node {
    endpoints: &[
        root_endpoint!(eth),
        Endpoint::new(
            RVC_ENDPOINT_ID,
            devices!(DEV_TYPE_ROBOTIC_VACUUM_CLEANER),
            clusters!(
                desc::DescHandler::CLUSTER,
                identify::CLUSTER,
                rvc_run_mode::CLUSTER,
                rvc_clean_mode::CLUSTER,
                RVC_OP_STATE_CLUSTER
            ),
        ),
    ],
};

fn main() -> Result<(), Error> {
    env_logger::init_from_env(
        env_logger::Env::default().filter_or(env_logger::DEFAULT_FILTER_ENV, "info"),
    );

    let mut mock_mode = false;
    let mut store_dir = PathBuf::from("/tmp/vacuumator-matter");
    let mut device_conf_path = PathBuf::from(DEFAULT_DEVICE_CONF_PATH);
    let mut device_token_path = PathBuf::from(DEFAULT_DEVICE_TOKEN_PATH);

    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--mock" => mock_mode = true,
            "--store" => {
                if let Some(v) = args.next() {
                    store_dir = PathBuf::from(v);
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
            "--help" | "-h" => {
                eprintln!(
                    "Usage: matter-service [--mock] [--store DIR] [--device-conf PATH] [--device-token PATH]"
                );
                return Ok(());
            }
            other => {
                eprintln!("Unknown argument: {}", other);
                std::process::exit(2);
            }
        }
    }

    let robot: Arc<dyn RobotController> = if mock_mode {
        info!("Starting matter-service in MOCK mode");
        Arc::new(MockRvcRobot::new())
    } else {
        let conf = load_device_conf(&device_conf_path).unwrap_or_else(|e| {
            eprintln!(
                "Failed to read {}: {}. Use --mock for PC testing.",
                device_conf_path.display(),
                e
            );
            std::process::exit(1);
        });
        let token = match load_device_token(&device_token_path) {
            Ok(t) => t,
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::NotFound | std::io::ErrorKind::InvalidData
                ) =>
            {
                eprintln!(
                    "[matter-service] waiting for {} (up to {}s)...",
                    device_token_path.display(),
                    DEFAULT_TOKEN_WAIT_TIMEOUT.as_secs()
                );
                load_device_token_with_retry(
                    &device_token_path,
                    DEFAULT_TOKEN_WAIT_TIMEOUT,
                    DEFAULT_TOKEN_POLL_INTERVAL,
                )
                .unwrap_or_else(|e| {
                    eprintln!("Failed to read {}: {}", device_token_path.display(), e);
                    std::process::exit(1);
                })
            }
            Err(e) => {
                eprintln!("Failed to read {}: {}", device_token_path.display(), e);
                std::process::exit(1);
            }
        };
        info!("Loaded robot model={} did={}", conf.model, conf.did);
        let target: SocketAddr = format!("127.0.0.1:{}", LOCAL_MIIO_PORT).parse().unwrap();
        let client = MiioLocalClient::new(target, conf.did, token, Some(device_token_path))
            .unwrap_or_else(|e| {
                eprintln!("Failed to open local MiIO socket: {}", e);
                std::process::exit(1);
            });
        Arc::new(client)
    };

    let (passcode, discriminator) = load_or_generate_comm_params(&store_dir);
    let comm_data = BasicCommData {
        password: Spake2pVerifierPassword::new_from_ref(Spake2pVerifierPasswordRef::new(
            &passcode.to_le_bytes(),
        )),
        discriminator,
    };

    let sw_ver_str: &'static str = match detect_local_ipv4() {
        Some(ip) => Box::leak(format!("{} (http://{})", env!("VACUUMATOR_BUILD_VERSION"), ip).into_boxed_str()),
        None => env!("VACUUMATOR_BUILD_VERSION"),
    };
    let dev_det: &'static BasicInfoConfig<'static> = Box::leak(Box::new(BasicInfoConfig {
        sw_ver_str,
        ..VACUUMATOR_DEV_DET_BASE
    }));

    let stack = MATTER_STACK.uninit().init_with(MatterStack::init(
        dev_det,
        DevCommData::Passcode(comm_data.clone()),
        &TEST_DEV_ATT,
    ));

    let mut store = DirKvBlobStore::new(store_dir.clone());
    let crypto = default_crypto(rand::make_rng::<StdRng>(), DAC_PRIVKEY);
    let mut rand = crypto.rand()?;

    futures_lite::future::block_on(stack.startup(&crypto, &mut store))?;
    write_matter_status(&store_dir, &comm_data, dev_det);
    let kv = stack.kv(store);

    // Keep syncing=true during LifecycleOp::Startup so ModeHandler::apply_startup_mode
    // does not send unintended stop/start/fan commands before initial robot status sync.
    let syncing = Arc::new(AtomicBool::new(true));
    let run_mode = ModeHandler::new(
        Dataver::new_rand(&mut rand),
        VENDOR_KEYS_START + 0x10,
        RvcRunModeLogic::new(Arc::clone(&robot), Arc::clone(&syncing)),
    );
    let clean_mode = ModeHandler::new(
        Dataver::new_rand(&mut rand),
        VENDOR_KEYS_START + 0x11,
        RvcCleanModeLogic::new(Arc::clone(&robot), Arc::clone(&syncing)),
    );
    let op_state = RvcOpStateHandler::new(
        Dataver::new_rand(&mut rand),
        Arc::clone(&robot),
        &run_mode,
        &clean_mode,
        Arc::clone(&syncing),
    );

    let handler = EmptyHandler
        .chain(
            |e, _| e == ROOT_ENDPOINT_ID,
            Async(MatterStack::<0, EthNetwork>::root_handler(
                stack.matter(),
                &(),
                rand,
            )),
        )
        .chain(
            |e, c| e == RVC_ENDPOINT_ID && c == desc::DescHandler::CLUSTER.id,
            Async(desc::DescHandler::new(Dataver::new_rand(&mut rand)).adapt()),
        )
        .chain(
            |e, c| e == RVC_ENDPOINT_ID && c == identify::CLUSTER.id,
            Async(IdentifyHandler::new(Dataver::new_rand(&mut rand)).adapt()),
        )
        .chain(
            |e, c| e == RVC_ENDPOINT_ID && c == rvc_run_mode::CLUSTER.id,
            Async(rvc_run_mode::HandlerAdaptor(&run_mode)),
        )
        .chain(
            |e, c| e == RVC_ENDPOINT_ID && c == rvc_clean_mode::CLUSTER.id,
            Async(rvc_clean_mode::HandlerAdaptor(&clean_mode)),
        )
        .chain(
            |e, c| e == RVC_ENDPOINT_ID && c == RVC_OP_STATE_CLUSTER.id,
            Async(rvc_op_state_adapt(&op_state)),
        );

    let mdns_beacon = pin!(async {
        loop {
            embassy_time::Timer::after(embassy_time::Duration::from_secs(3)).await;
            stack.matter().transport().notify_mdns_changed();
        }
        #[allow(unreachable_code)]
        Ok::<(), Error>(())
    });

    let matter = pin!(stack.run_eth(
        PreexistingEthernet::new(StdNetStack::new(), SysNetifs, &(), BuiltinMdns::new()),
        &crypto,
        (NODE, handler),
        kv,
        (),
    ));

    futures_lite::future::block_on(futures_lite::future::or(matter, mdns_beacon))
}

fn is_valid_matter_passcode(code: u32) -> bool {
    if code == 0 || code > 99_999_998 {
        return false;
    }
    !matches!(
        code,
        11_111_111
            | 22_222_222
            | 33_333_333
            | 44_444_444
            | 55_555_555
            | 66_666_666
            | 77_777_777
            | 88_888_888
            | 99_999_999
            | 12_345_678
            | 87_654_321
    )
}

fn load_or_generate_comm_params(store_dir: &Path) -> (u32, u16) {
    let comm_path = store_dir.join("comm.json");
    if let Ok(raw) = fs::read_to_string(&comm_path) {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) {
            if let (Some(p), Some(d)) = (
                v.get("passcode").and_then(|x| x.as_u64()),
                v.get("discriminator").and_then(|x| x.as_u64()),
            ) {
                let p = p as u32;
                let d = (d as u16) & 0x0FFF;
                if is_valid_matter_passcode(p) {
                    return (p, d);
                }
            }
        }
    }

    let mut rng = rand::make_rng::<StdRng>();
    let passcode = loop {
        let candidate: u32 = rng.random_range(1..=99_999_998);
        if is_valid_matter_passcode(candidate) {
            break candidate;
        }
    };
    let discriminator: u16 = rng.random_range(0..=4095);

    let _ = fs::create_dir_all(store_dir);
    let tmp_path = store_dir.join("comm.json.tmp");
    if fs::write(
        &tmp_path,
        serde_json::to_vec(&serde_json::json!({
            "passcode": passcode,
            "discriminator": discriminator,
        }))
        .unwrap_or_default(),
    )
    .is_ok()
    {
        let _ = fs::rename(&tmp_path, &comm_path);
    }
    (passcode, discriminator)
}

fn write_matter_status(store_dir: &Path, comm_data: &BasicCommData, dev_det: &BasicInfoConfig<'_>) {
    let _ = fs::create_dir_all(store_dir);
    let pairing_code = comm_data.compute_pretty_pairing_code();
    let payload = QrPayload::new(
        DiscoveryCapabilities::IP,
        CommFlowType::Standard,
        comm_data.clone(),
        dev_det.vid,
        dev_det.pid,
        dev_det.serial_no,
        no_optional_data,
    );
    let mut qr_str_buf = [0u8; 128];
    let qr_text = payload
        .as_str(&mut qr_str_buf)
        .map(|(s, _)| s.to_string())
        .unwrap_or_default();

    let mut tmp = [0u8; 2048];
    let mut out = [0u8; 2048];
    let qr_svg = Qr::compute(&qr_text, &mut tmp, &mut out)
        .map(|qr| render_qr_svg(&qr))
        .unwrap_or_default();

    let status = serde_json::json!({
        "pid": std::process::id(),
        "pairing_code": pairing_code.as_str(),
        "qr_text": qr_text,
        "qr_svg": qr_svg,
        "discriminator": comm_data.discriminator,
        "vendor_id": format!("0x{:04X}", dev_det.vid),
        "product_id": format!("0x{:04X}", dev_det.pid),
        "hw_ver": dev_det.hw_ver_str,
        "sw_ver": dev_det.sw_ver_str,
        "store_dir": store_dir.display().to_string(),
    });
    let tmp_path = store_dir.join("status.json.tmp");
    if fs::write(&tmp_path, serde_json::to_vec(&status).unwrap_or_default()).is_ok() {
        let _ = fs::rename(&tmp_path, store_dir.join("status.json"));
    }
}

fn render_qr_svg(qr: &Qr<'_>) -> String {
    let size = qr.size() as i32;
    let border = 2;
    let full = size + border * 2;
    let mut svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {0} {0}\" shape-rendering=\"crispEdges\"><rect width=\"100%\" height=\"100%\" fill=\"#fff\"/><path fill=\"#000\" d=\"",
        full
    );
    for y in 0..size {
        for x in 0..size {
            if qr.get_module(x, y) {
                svg.push_str(&format!("M{} {}h1v1h-1z", x + border, y + border));
            }
        }
    }
    svg.push_str("\"/></svg>");
    svg
}
