use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::Path;

pub const DEFAULT_DEVICE_CONF_PATH: &str = "/mnt/default/device.conf";
pub const DEFAULT_DEVICE_TOKEN_PATH: &str = "/mnt/data/miio/device.token";
pub const EXPECTED_V1_MODEL: &str = "rockrobo.vacuum.v1";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceConf {
    pub did: u32,
    pub cloud_secret: [u8; 16],
    pub model: String,
    pub mac: Option<String>,
}

/// Parse 16-byte secret/token from raw file bytes (32-char hex OR 16 raw bytes).
pub fn parse_token_bytes(raw: &[u8]) -> io::Result<[u8; 16]> {
    let trimmed = trim_trailing_newlines(raw);
    if trimmed.len() >= 32 {
        if let Ok(s) = std::str::from_utf8(&trimmed[..32]) {
            if let Ok(hex_bytes) = decode_hex_16(s) {
                return Ok(hex_bytes);
            }
        }
    }
    if raw.len() >= 16 {
        let mut out = [0u8; 16];
        out.copy_from_slice(&raw[..16]);
        return Ok(out);
    }
    Err(io::Error::new(
        io::ErrorKind::InvalidData,
        format!("token too short: {} bytes", raw.len()),
    ))
}

/// Parse `/mnt/default/device.conf` text (`key=value` per line).
pub fn parse_device_conf(text: &str) -> io::Result<DeviceConf> {
    let mut map = HashMap::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            map.insert(k.trim().to_string(), v.trim().to_string());
        }
    }

    let did_str = map.get("did").ok_or_else(|| {
        io::Error::new(io::ErrorKind::InvalidData, "missing 'did' in device.conf")
    })?;
    let did: u32 = did_str.parse::<i64>().map(|v| v as u32).map_err(|e| {
        io::Error::new(io::ErrorKind::InvalidData, format!("invalid did '{}': {}", did_str, e))
    })?;

    let key_str = map.get("key").ok_or_else(|| {
        io::Error::new(io::ErrorKind::InvalidData, "missing 'key' in device.conf")
    })?;
    let cloud_secret = parse_token_bytes(key_str.as_bytes())?;

    let model = map
        .get("model")
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "missing 'model' in device.conf"))?
        .clone();

    let mac = map.get("mac").cloned();

    Ok(DeviceConf {
        did,
        cloud_secret,
        model,
        mac,
    })
}

pub fn load_device_conf(path: impl AsRef<Path>) -> io::Result<DeviceConf> {
    let text = fs::read_to_string(path)?;
    parse_device_conf(&text)
}

pub fn load_device_token(path: impl AsRef<Path>) -> io::Result<[u8; 16]> {
    let raw = fs::read(path)?;
    parse_token_bytes(&raw)
}

fn trim_trailing_newlines(bytes: &[u8]) -> &[u8] {
    let mut end = bytes.len();
    while end > 0 && (bytes[end - 1] == b'\n' || bytes[end - 1] == b'\r' || bytes[end - 1] == b' ') {
        end -= 1;
    }
    &bytes[..end]
}

fn decode_hex_16(s: &str) -> Result<[u8; 16], ()> {
    if s.len() != 32 {
        return Err(());
    }
    let mut out = [0u8; 16];
    let bytes = s.as_bytes();
    for i in 0..16 {
        let hi = hex_nibble(bytes[i * 2])?;
        let lo = hex_nibble(bytes[i * 2 + 1])?;
        out[i] = (hi << 4) | lo;
    }
    Ok(out)
}

fn hex_nibble(b: u8) -> Result<u8, ()> {
    match b {
        b'0'..=b'9' => Ok(b - b'0'),
        b'a'..=b'f' => Ok(b - b'a' + 10),
        b'A'..=b'F' => Ok(b - b'A' + 10),
        _ => Err(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_device_conf_raw_and_hex() {
        let raw_conf = "did=12345678\nkey=0123456789abcdef\nmodel=rockrobo.vacuum.v1\nmac=AA:BB:CC:DD:EE:FF\n";
        let conf = parse_device_conf(raw_conf).unwrap();
        assert_eq!(conf.did, 12345678);
        assert_eq!(&conf.cloud_secret, b"0123456789abcdef");
        assert_eq!(conf.model, EXPECTED_V1_MODEL);
        assert_eq!(conf.mac.as_deref(), Some("AA:BB:CC:DD:EE:FF"));

        let hex_token = b"00112233445566778899aabbccddeeff\n";
        let tok = parse_token_bytes(hex_token).unwrap();
        assert_eq!(
            tok,
            [0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0xaa, 0xbb, 0xcc, 0xdd, 0xee, 0xff]
        );
    }
}
