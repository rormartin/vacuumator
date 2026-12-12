//! Pure-Rust MiIO codec, Dummycloud UDP server, RRMap parser, and local RPC client
//! for Xiaomi Mi Robot Vacuum Gen1 (`rockrobo.vacuum.v1`).

pub mod client;
pub mod codec;
pub mod config;
pub mod dummycloud;
pub mod map;
pub mod types;

pub use client::{MiioLocalClient, LOCAL_MIIO_PORT};
pub use codec::{build_gslb_response, decode_packet, encode_packet, HELLO_PACKET};
pub use config::{
    load_device_conf, load_device_token, load_device_token_with_retry, DeviceConf,
    DEFAULT_DEVICE_CONF_PATH, DEFAULT_DEVICE_TOKEN_PATH, DEFAULT_TOKEN_POLL_INTERVAL,
    DEFAULT_TOKEN_WAIT_TIMEOUT, EXPECTED_V1_MODEL,
};
pub use dummycloud::{spawn_dummycloud, DummycloudConfig, DummycloudHandle, DUMMYCLOUD_PORT};
pub use map::{mm_to_px, parse_rrmap, px_to_mm, MapData, PointPx, RobotPosePx};
pub use types::{
    CarpetMode, CleanRecord, CleanSummary, ConsumableKind, Consumables, DndConfig, FanSpeed,
    RobotController, RobotState, RobotStatus, TimerEntry, VoiceInfo, VoiceProgress, ZoneRect,
};

pub fn md5_hex(data: &[u8]) -> String {
    use md5::{Digest, Md5};
    let digest = Md5::digest(data);
    let mut out = String::with_capacity(32);
    for b in digest {
        out.push_str(&format!("{:02x}", b));
    }
    out
}
