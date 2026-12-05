use core::pin::pin;
use std::env;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;

use log::info;
use matter_service::mock::MockRvcRobot;
use matter_service::rvc::{
    rvc_op_state_adapt, RvcCleanModeLogic, RvcOpStateHandler, RvcRunModeLogic, RVC_ENDPOINT_ID,
    RVC_OP_STATE_CLUSTER,
};
use miio_v1::{
    load_device_conf, load_device_token, MiioLocalClient, RobotController,
    DEFAULT_DEVICE_CONF_PATH, DEFAULT_DEVICE_TOKEN_PATH, LOCAL_MIIO_PORT,
};
use rand::rngs::StdRng;
use rs_matter::crypto::{default_crypto, Crypto};
use rs_matter::dm::clusters::basic_info::BasicInfoConfig;
use rs_matter::dm::clusters::desc::{self, ClusterHandler as _};
use rs_matter::dm::clusters::identify::{self, IdentifyHandler};
use rs_matter::dm::clusters::mode::{rvc_clean_mode, rvc_run_mode, ModeHandler};
use rs_matter::dm::devices::test::{DAC_PRIVKEY, TEST_DEV_ATT, TEST_DEV_COMM, TEST_DEV_DET};
use rs_matter::dm::devices::DEV_TYPE_ROBOTIC_VACUUM_CLEANER;
use rs_matter::dm::endpoints::ROOT_ENDPOINT_ID;
use rs_matter::dm::networks::eth::EthNetwork;
use rs_matter::dm::networks::SysNetifs;
use rs_matter::dm::{Async, Dataver, EmptyHandler, Endpoint, Node};
use rs_matter::error::Error;
use rs_matter::persist::{DirKvBlobStore, VENDOR_KEYS_START};
use rs_matter::stack::eth::PreexistingEthernet;
use rs_matter::stack::net::std::StdNetStack;
use rs_matter::stack::MatterStack;
use rs_matter::transport::network::mdns::builtin::BuiltinMdns;
use rs_matter::utils::init::InitMaybeUninit;
use rs_matter::{clusters, devices, root_endpoint};
use static_cell::StaticCell;

const BUMP_SIZE: usize = 32 * 1024;
static MATTER_STACK: StaticCell<MatterStack<BUMP_SIZE, EthNetwork>> = StaticCell::new();

const VACUUMATOR_DEV_DET: BasicInfoConfig<'static> = BasicInfoConfig {
    serial_no: "VACUUMATOR-V1",
    product_name: "Xiaomi Vacuum V1",
    vendor_name: "Vacuumator",
    device_name: "Xiaomi Vacuum V1",
    ..TEST_DEV_DET
};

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
        let token = load_device_token(&device_token_path).unwrap_or_else(|e| {
            eprintln!("Failed to read {}: {}", device_token_path.display(), e);
            std::process::exit(1);
        });
        info!("Loaded robot model={} did={}", conf.model, conf.did);
        let target: SocketAddr = format!("127.0.0.1:{}", LOCAL_MIIO_PORT).parse().unwrap();
        let client = MiioLocalClient::new(target, conf.did, token, Some(device_token_path))
            .unwrap_or_else(|e| {
                eprintln!("Failed to open local MiIO socket: {}", e);
                std::process::exit(1);
            });
        Arc::new(client)
    };

    let stack = MATTER_STACK.uninit().init_with(MatterStack::init(
        &VACUUMATOR_DEV_DET,
        TEST_DEV_COMM,
        &TEST_DEV_ATT,
    ));

    let mut store = DirKvBlobStore::new(store_dir);
    let crypto = default_crypto(rand::make_rng::<StdRng>(), DAC_PRIVKEY);
    let mut rand = crypto.rand()?;

    futures_lite::future::block_on(stack.startup(&crypto, &mut store))?;
    let kv = stack.kv(store);

    let run_mode = ModeHandler::new(
        Dataver::new_rand(&mut rand),
        VENDOR_KEYS_START + 0x10,
        RvcRunModeLogic::new(Arc::clone(&robot)),
    );
    let clean_mode = ModeHandler::new(
        Dataver::new_rand(&mut rand),
        VENDOR_KEYS_START + 0x11,
        RvcCleanModeLogic::new(Arc::clone(&robot)),
    );
    let op_state = RvcOpStateHandler::new(Dataver::new_rand(&mut rand), Arc::clone(&robot));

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

    let matter = pin!(stack.run_eth(
        PreexistingEthernet::new(StdNetStack::new(), SysNetifs, &(), BuiltinMdns::new()),
        &crypto,
        (NODE, handler),
        kv,
        (),
    ));

    futures_lite::future::block_on(matter)
}
