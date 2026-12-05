//! Pure-Rust MiIO codec, Dummycloud UDP server, and local RPC client
//! for Xiaomi Mi Robot Vacuum Gen1 (`rockrobo.vacuum.v1`).

pub mod client;
pub mod codec;
pub mod config;
pub mod dummycloud;
pub mod types;

pub use client::{MiioLocalClient, LOCAL_MIIO_PORT};
pub use codec::{build_gslb_response, decode_packet, encode_packet, HELLO_PACKET};
pub use config::{
    load_device_conf, load_device_token, DeviceConf, DEFAULT_DEVICE_CONF_PATH,
    DEFAULT_DEVICE_TOKEN_PATH, EXPECTED_V1_MODEL,
};
pub use dummycloud::{spawn_dummycloud, DummycloudConfig, DummycloudHandle, DUMMYCLOUD_PORT};
pub use types::{Consumables, FanSpeed, RobotController, RobotState, RobotStatus};
