use aes::cipher::{block_padding::Pkcs7, BlockDecryptMut, BlockEncryptMut, KeyIvInit};
use base64::{engine::general_purpose::STANDARD as BASE64, Engine};
use hmac::{Hmac, Mac};
use md5::{Digest, Md5};
use serde_json::{json, Value};
use sha2::Sha256;
use std::fmt;

type Aes128CbcEnc = cbc::Encryptor<aes::Aes128>;
type Aes128CbcDec = cbc::Decryptor<aes::Aes128>;
type HmacSha256 = Hmac<Sha256>;

pub const MIIO_MAGIC: [u8; 2] = [0x21, 0x31];
pub const HEADER_LEN: usize = 32;

/// 32-byte MiIO hello / handshake packet.
pub const HELLO_PACKET: [u8; HEADER_LEN] = [
    0x21, 0x31, 0x00, 0x20, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
    0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CodecError {
    PacketTooShort(usize),
    BadMagic([u8; 2]),
    LengthMismatch { declared: usize, actual: usize },
    ChecksumMismatch,
    DecryptFailed,
    JsonError(String),
}

impl fmt::Display for CodecError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CodecError::PacketTooShort(n) => write!(f, "MiIO packet too short: {} bytes", n),
            CodecError::BadMagic(m) => write!(f, "invalid MiIO magic: {:02x}{:02x}", m[0], m[1]),
            CodecError::LengthMismatch { declared, actual } => {
                write!(f, "packet length mismatch: header={} actual={}", declared, actual)
            }
            CodecError::ChecksumMismatch => write!(f, "MiIO MD5 checksum mismatch"),
            CodecError::DecryptFailed => write!(f, "AES-128-CBC decrypt or PKCS7 unpad failed"),
            CodecError::JsonError(e) => write!(f, "JSON parse error: {}", e),
        }
    }
}

impl std::error::Error for CodecError {}

#[derive(Debug, Clone, PartialEq)]
pub struct DecodedPacket {
    pub unknown: u32,
    pub device_id: u32,
    pub stamp: u32,
    pub checksum: [u8; 16],
    /// Extracted token if this is an empty handshake packet carrying a non-zero/non-0xff token.
    pub token: Option<[u8; 16]>,
    /// Decrypted JSON payload, or `None` for empty handshake/keepalive packets.
    pub payload: Option<Value>,
}

/// Derive AES-128-CBC key and IV from a 16-byte MiIO token or cloud secret.
pub fn derive_key_iv(token: &[u8; 16]) -> ([u8; 16], [u8; 16]) {
    let key: [u8; 16] = Md5::digest(token).into();
    let mut iv_hasher = Md5::new();
    iv_hasher.update(key);
    iv_hasher.update(token);
    let iv: [u8; 16] = iv_hasher.finalize().into();
    (key, iv)
}

/// Build a 32-byte time-sync / handshake header (matches Valetudo `createMiioHeader`).
pub fn create_time_sync_header(timestamp: u32) -> [u8; HEADER_LEN] {
    let mut hdr = HELLO_PACKET;
    hdr[12..16].copy_from_slice(&timestamp.to_be_bytes());
    hdr
}

/// Encode a JSON payload into an encrypted MiIO packet.
pub fn encode_packet(
    token: &[u8; 16],
    device_id: u32,
    stamp: u32,
    payload: &Value,
) -> Result<Vec<u8>, CodecError> {
    let json_bytes = serde_json::to_vec(payload).map_err(|e| CodecError::JsonError(e.to_string()))?;
    let (key, iv) = derive_key_iv(token);
    let encrypted = Aes128CbcEnc::new(&key.into(), &iv.into()).encrypt_padded_vec_mut::<Pkcs7>(&json_bytes);

    let total_len = HEADER_LEN + encrypted.len();
    let mut out = Vec::with_capacity(total_len);
    out.extend_from_slice(&MIIO_MAGIC);
    out.extend_from_slice(&(total_len as u16).to_be_bytes());
    out.extend_from_slice(&0u32.to_be_bytes()); // unknown = 0 for outgoing encrypted packets
    out.extend_from_slice(&device_id.to_be_bytes());
    out.extend_from_slice(&stamp.to_be_bytes());

    let mut md5 = Md5::new();
    md5.update(&out[0..16]);
    md5.update(token);
    md5.update(&encrypted);
    let checksum: [u8; 16] = md5.finalize().into();

    out.extend_from_slice(&checksum);
    out.extend_from_slice(&encrypted);
    Ok(out)
}

/// Decode a raw MiIO UDP packet.
pub fn decode_packet(token: &[u8; 16], raw: &[u8]) -> Result<DecodedPacket, CodecError> {
    if raw.len() < HEADER_LEN {
        return Err(CodecError::PacketTooShort(raw.len()));
    }
    if raw[0..2] != MIIO_MAGIC {
        return Err(CodecError::BadMagic([raw[0], raw[1]]));
    }

    let declared_len = u16::from_be_bytes([raw[2], raw[3]]) as usize;
    if declared_len > raw.len() || declared_len < HEADER_LEN {
        return Err(CodecError::LengthMismatch {
            declared: declared_len,
            actual: raw.len(),
        });
    }

    let unknown = u32::from_be_bytes([raw[4], raw[5], raw[6], raw[7]]);
    let device_id = u32::from_be_bytes([raw[8], raw[9], raw[10], raw[11]]);
    let stamp = u32::from_be_bytes([raw[12], raw[13], raw[14], raw[15]]);
    let mut checksum = [0u8; 16];
    checksum.copy_from_slice(&raw[16..32]);

    let encrypted = &raw[HEADER_LEN..declared_len];

    if encrypted.is_empty() {
        let all_zero = checksum.iter().all(|&b| b == 0x00);
        let all_ff = checksum.iter().all(|&b| b == 0xff);
        let extracted_token = if !all_zero && !all_ff {
            Some(checksum)
        } else {
            None
        };
        return Ok(DecodedPacket {
            unknown,
            device_id,
            stamp,
            checksum,
            token: extracted_token,
            payload: None,
        });
    }

    let mut md5 = Md5::new();
    md5.update(&raw[0..16]);
    md5.update(token);
    md5.update(encrypted);
    let expected: [u8; 16] = md5.finalize().into();
    if expected != checksum {
        return Err(CodecError::ChecksumMismatch);
    }

    let (key, iv) = derive_key_iv(token);
    let mut decrypted = Aes128CbcDec::new(&key.into(), &iv.into())
        .decrypt_padded_vec_mut::<Pkcs7>(encrypted)
        .map_err(|_| CodecError::DecryptFailed)?;

    // Strip trailing null bytes sent by Xiaomi/Roborock firmware.
    while decrypted.last() == Some(&0u8) {
        decrypted.pop();
    }

    let payload: Value =
        serde_json::from_slice(&decrypted).map_err(|e| CodecError::JsonError(e.to_string()))?;

    Ok(DecodedPacket {
        unknown,
        device_id,
        stamp,
        checksum,
        token: None,
        payload: Some(payload),
    })
}

/// Build the signed JSON body for Dummycloud's `GET /gslb` companion endpoint.
pub fn build_gslb_response(
    cloud_secret: &[u8; 16],
    spoofed_ip: &str,
    port: u16,
    timestamp: u64,
) -> Value {
    let info = json!({
        "host_list": [{"ip": spoofed_ip, "port": port}],
        "enable": 1
    });
    let info_str = serde_json::to_string(&info).expect("valid JSON");
    let mut mac = HmacSha256::new_from_slice(cloud_secret).expect("HMAC accepts any key size");
    mac.update(info_str.as_bytes());
    let sign = BASE64.encode(mac.finalize().into_bytes());

    json!({
        "info": info,
        "timestamp": timestamp,
        "sign": sign
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_encrypted_packet() {
        let token = [0x11u8; 16];
        let payload = json!({"id": 42, "method": "get_status", "params": []});
        let raw = encode_packet(&token, 12345678, 1700000000, &payload).unwrap();
        let decoded = decode_packet(&token, &raw).unwrap();
        assert_eq!(decoded.device_id, 12345678);
        assert_eq!(decoded.stamp, 1700000000);
        assert_eq!(decoded.payload, Some(payload));
    }

    #[test]
    fn detects_checksum_corruption() {
        let token = [0x22u8; 16];
        let payload = json!({"id": 1, "method": "app_start", "params": []});
        let mut raw = encode_packet(&token, 99, 1000, &payload).unwrap();
        let last = raw.len() - 1;
        raw[last] ^= 0x01;
        assert_eq!(decode_packet(&token, &raw), Err(CodecError::ChecksumMismatch));
    }

    #[test]
    fn decodes_hello_and_extracts_token() {
        let dummy = [0u8; 16];
        let hello = decode_packet(&dummy, &HELLO_PACKET).unwrap();
        assert_eq!(hello.payload, None);
        assert_eq!(hello.token, None);

        let mut resp = create_time_sync_header(12345);
        let tok = [0xab; 16];
        resp[16..32].copy_from_slice(&tok);
        let decoded = decode_packet(&dummy, &resp).unwrap();
        assert_eq!(decoded.stamp, 12345);
        assert_eq!(decoded.token, Some(tok));
    }

    #[test]
    fn strips_trailing_null_byte_in_payload() {
        let token = [0x33u8; 16];
        let (key, iv) = derive_key_iv(&token);
        let mut raw_json = br#"{"id":7,"result":["ok"]}"#.to_vec();
        raw_json.push(0x00);
        let enc = Aes128CbcEnc::new(&key.into(), &iv.into()).encrypt_padded_vec_mut::<Pkcs7>(&raw_json);
        let total = (HEADER_LEN + enc.len()) as u16;
        let mut pkt = Vec::new();
        pkt.extend_from_slice(&MIIO_MAGIC);
        pkt.extend_from_slice(&total.to_be_bytes());
        pkt.extend_from_slice(&0u32.to_be_bytes());
        pkt.extend_from_slice(&123u32.to_be_bytes());
        pkt.extend_from_slice(&456u32.to_be_bytes());
        let mut md5 = Md5::new();
        md5.update(&pkt[0..16]);
        md5.update(token);
        md5.update(&enc);
        pkt.extend_from_slice(&md5.finalize());
        pkt.extend_from_slice(&enc);

        let decoded = decode_packet(&token, &pkt).unwrap();
        assert_eq!(decoded.payload, Some(json!({"id": 7, "result": ["ok"]})));
    }

    #[test]
    fn builds_gslb_response_with_signature() {
        let secret = *b"0123456789abcdef";
        let body = build_gslb_response(&secret, "127.0.0.1", 8053, 1700000000);
        assert_eq!(body["info"]["enable"], 1);
        assert_eq!(body["info"]["host_list"][0]["port"], 8053);
        assert!(body["sign"].as_str().unwrap().len() > 20);
    }
}
