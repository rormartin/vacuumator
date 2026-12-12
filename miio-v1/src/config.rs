use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

pub const DEFAULT_DEVICE_CONF_PATH: &str = "/mnt/default/device.conf";
pub const DEFAULT_DEVICE_TOKEN_PATH: &str = "/mnt/data/miio/device.token";
pub const EXPECTED_V1_MODEL: &str = "rockrobo.vacuum.v1";
pub const DEFAULT_TOKEN_WAIT_TIMEOUT: Duration = Duration::from_secs(60);
pub const DEFAULT_TOKEN_POLL_INTERVAL: Duration = Duration::from_secs(1);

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

/// Wait for `device.token` to appear and contain a valid token.
/// Retries on `NotFound` and `InvalidData` (for example, while `/mnt/data`
/// mounts or `miio_client` writes the token at boot) up to `timeout`.
pub fn load_device_token_with_retry(
    path: impl AsRef<Path>,
    timeout: Duration,
    interval: Duration,
) -> io::Result<[u8; 16]> {
    let path = path.as_ref();
    let start = Instant::now();
    loop {
        match load_device_token(path) {
            Ok(tok) => return Ok(tok),
            Err(e) => {
                let retryable = matches!(
                    e.kind(),
                    io::ErrorKind::NotFound | io::ErrorKind::InvalidData
                );
                let elapsed = start.elapsed();
                if !retryable || elapsed >= timeout {
                    return Err(e);
                }
                let remaining = timeout.saturating_sub(elapsed);
                thread::sleep(interval.min(remaining));
            }
        }
    }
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

    #[test]
    fn retry_waits_until_device_token_appears() {
        let dir = std::env::temp_dir().join(format!(
            "vacuumator-token-test-{}",
            std::process::id()
        ));
        let _ = fs::create_dir_all(&dir);
        let token_path = dir.join("device.token");
        let _ = fs::remove_file(&token_path);

        let writer_path = token_path.clone();
        let writer = thread::spawn(move || {
            thread::sleep(Duration::from_millis(60));
            fs::write(&writer_path, b"0123456789abcdef\n").unwrap();
        });

        let tok = load_device_token_with_retry(
            &token_path,
            Duration::from_secs(2),
            Duration::from_millis(20),
        )
        .unwrap();
        writer.join().unwrap();
        let _ = fs::remove_file(&token_path);
        let _ = fs::remove_dir(&dir);

        assert_eq!(&tok, b"0123456789abcdef");
    }

    #[test]
    fn retry_times_out_when_token_missing() {
        let missing = std::env::temp_dir().join(format!(
            "vacuumator-missing-token-{}",
            std::process::id()
        ));
        let _ = fs::remove_file(&missing);

        let err = load_device_token_with_retry(
            &missing,
            Duration::from_millis(60),
            Duration::from_millis(20),
        )
        .unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::NotFound);
    }
}
