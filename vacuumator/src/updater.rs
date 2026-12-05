use crate::http::{stop_matter, HttpContext};
use flate2::read::GzDecoder;
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs;
use std::io::{Cursor, Read};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;
use std::sync::Once;
use std::thread;
use std::time::Duration;
use tar::Archive;

const RELEASES_LATEST_API: &str =
    "https://api.github.com/repos/rormartin/vacuumator/releases/latest";
const MAX_DOWNLOAD_BYTES: u64 = 16 * 1024 * 1024;
const MAX_DECOMPRESSED_TAR_BYTES: u64 = 24 * 1024 * 1024;

static INIT_CRYPTO: Once = Once::new();

#[derive(Debug, Clone, Serialize)]
pub struct ReleaseInfo {
    pub current: String,
    pub latest: String,
    pub update_available: bool,
    pub release_url: String,
    pub notes: String,
    pub bundle_url: Option<String>,
    pub vacuumator_url: Option<String>,
    pub matter_url: Option<String>,
    pub sums_url: Option<String>,
}

fn https_agent() -> ureq::Agent {
    INIT_CRYPTO.call_once(|| {
        let _ = rustls_rustcrypto::provider().install_default();
    });
    let tls = ureq::tls::TlsConfig::builder()
        .provider(ureq::tls::TlsProvider::Rustls)
        .root_certs(ureq::tls::RootCerts::WebPki)
        .build();
    let cfg = ureq::Agent::config_builder()
        .tls_config(tls)
        .timeout_global(Some(Duration::from_secs(60)))
        .user_agent(format!("vacuumator/{}", env!("VACUUMATOR_BUILD_VERSION")))
        .build();
    ureq::Agent::new_with_config(cfg)
}

fn download_bytes(agent: &ureq::Agent, url: &str) -> Result<Vec<u8>, String> {
    let mut resp = agent
        .get(url)
        .call()
        .map_err(|e| format!("HTTPS GET {} failed: {}", url, e))?;
    let mut out = Vec::new();
    resp.body_mut()
        .as_reader()
        .take(MAX_DOWNLOAD_BYTES + 1)
        .read_to_end(&mut out)
        .map_err(|e| format!("failed reading response body: {}", e))?;
    if (out.len() as u64) > MAX_DOWNLOAD_BYTES {
        return Err("downloaded file exceeds 16 MiB limit".to_string());
    }
    Ok(out)
}

pub fn check_latest_release() -> Result<ReleaseInfo, String> {
    let agent = https_agent();
    let raw = download_bytes(&agent, RELEASES_LATEST_API)?;
    let v: Value =
        serde_json::from_slice(&raw).map_err(|e| format!("invalid GitHub API JSON: {}", e))?;

    let latest = v
        .get("tag_name")
        .and_then(Value::as_str)
        .ok_or_else(|| "missing tag_name in GitHub release".to_string())?
        .to_string();
    let release_url = v
        .get("html_url")
        .and_then(Value::as_str)
        .unwrap_or("https://github.com/rormartin/vacuumator/releases")
        .to_string();
    let notes = v
        .get("body")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();

    let mut bundle_url = None;
    let mut vacuumator_url = None;
    let mut matter_url = None;
    let mut sums_url = None;

    if let Some(assets) = v.get("assets").and_then(Value::as_array) {
        for a in assets {
            let name = a.get("name").and_then(Value::as_str).unwrap_or("");
            let dl = a
                .get("browser_download_url")
                .and_then(Value::as_str)
                .map(str::to_string);
            if name.ends_with("-armv7.tar.gz") {
                bundle_url = dl;
            } else if name == "vacuumator-armv7-musl" {
                vacuumator_url = dl;
            } else if name == "matter-service-armv7-musl" {
                matter_url = dl;
            } else if name == "SHA256SUMS.txt" {
                sums_url = dl;
            }
        }
    }

    let current = env!("VACUUMATOR_BUILD_VERSION").to_string();
    let update_available = current != latest;

    Ok(ReleaseInfo {
        current,
        latest,
        update_available,
        release_url,
        notes,
        bundle_url,
        vacuumator_url,
        matter_url,
        sums_url,
    })
}

pub fn install_from_github(ctx: &HttpContext) -> Result<String, String> {
    let info = check_latest_release()?;
    let agent = https_agent();

    if let Some(bundle) = info.bundle_url.as_deref() {
        let tar_gz = download_bytes(&agent, bundle)?;
        return install_from_tarball(ctx, &tar_gz, Some(&info.latest));
    }

    let sums_url = info
        .sums_url
        .as_deref()
        .ok_or_else(|| "release is missing SHA256SUMS.txt".to_string())?;
    let vac_url = info
        .vacuumator_url
        .as_deref()
        .ok_or_else(|| "release is missing vacuumator-armv7-musl".to_string())?;
    let matter_url = info
        .matter_url
        .as_deref()
        .ok_or_else(|| "release is missing matter-service-armv7-musl".to_string())?;

    let sums_bytes = download_bytes(&agent, sums_url)?;
    let sums_txt =
        String::from_utf8(sums_bytes).map_err(|_| "SHA256SUMS.txt is not UTF-8".to_string())?;
    let vac_bytes = download_bytes(&agent, vac_url)?;
    let matter_bytes = download_bytes(&agent, matter_url)?;

    verify_and_install(ctx, &vac_bytes, &matter_bytes, &sums_txt, Some(&info.latest))
}

pub fn install_from_tarball(
    ctx: &HttpContext,
    tar_gz_bytes: &[u8],
    label: Option<&str>,
) -> Result<String, String> {
    let (vac_bytes, matter_bytes, sums_txt) = extract_tarball(tar_gz_bytes)?;
    verify_and_install(ctx, &vac_bytes, &matter_bytes, &sums_txt, label)
}

fn extract_tarball(tar_gz_bytes: &[u8]) -> Result<(Vec<u8>, Vec<u8>, String), String> {
    let gz = GzDecoder::new(Cursor::new(tar_gz_bytes));
    let mut decompressed = Vec::new();
    gz.take(MAX_DECOMPRESSED_TAR_BYTES + 1)
        .read_to_end(&mut decompressed)
        .map_err(|e| format!("invalid .tar.gz archive: {}", e))?;
    if (decompressed.len() as u64) > MAX_DECOMPRESSED_TAR_BYTES {
        return Err("decompressed update archive exceeds 24 MiB limit".to_string());
    }

    let mut archive = Archive::new(Cursor::new(decompressed));
    let mut vac_bytes = None;
    let mut matter_bytes = None;
    let mut sums_txt = None;

    for entry in archive
        .entries()
        .map_err(|e| format!("failed reading tar entries: {}", e))?
    {
        let mut entry = entry.map_err(|e| format!("invalid tar entry: {}", e))?;
        let path = entry
            .path()
            .map_err(|e| format!("invalid tar entry path: {}", e))?;
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_string();
        match name.as_str() {
            "vacuumator-armv7-musl" => {
                let mut buf = Vec::new();
                entry
                    .read_to_end(&mut buf)
                    .map_err(|e| format!("read vacuumator binary failed: {}", e))?;
                vac_bytes = Some(buf);
            }
            "matter-service-armv7-musl" => {
                let mut buf = Vec::new();
                entry
                    .read_to_end(&mut buf)
                    .map_err(|e| format!("read matter-service binary failed: {}", e))?;
                matter_bytes = Some(buf);
            }
            "SHA256SUMS.txt" => {
                let mut s = String::new();
                entry
                    .read_to_string(&mut s)
                    .map_err(|e| format!("read SHA256SUMS.txt failed: {}", e))?;
                sums_txt = Some(s);
            }
            _ => {}
        }
    }

    let vac = vac_bytes.ok_or_else(|| "archive missing vacuumator-armv7-musl".to_string())?;
    let matter =
        matter_bytes.ok_or_else(|| "archive missing matter-service-armv7-musl".to_string())?;
    let sums = sums_txt.ok_or_else(|| "archive missing SHA256SUMS.txt".to_string())?;
    Ok((vac, matter, sums))
}

fn sha256_hex(data: &[u8]) -> String {
    let digest = Sha256::digest(data);
    let mut out = String::with_capacity(64);
    for b in digest {
        out.push_str(&format!("{:02x}", b));
    }
    out
}

fn parse_sha256sums(sums_txt: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for line in sums_txt.lines() {
        let mut parts = line.split_whitespace();
        if let (Some(hash), Some(name)) = (parts.next(), parts.next()) {
            let clean = name.trim_start_matches("./").trim_start_matches('*');
            map.insert(clean.to_string(), hash.to_ascii_lowercase());
        }
    }
    map
}

fn verify_arm_elf(name: &str, bytes: &[u8]) -> Result<(), String> {
    if bytes.len() < 20
        || &bytes[0..4] != b"\x7fELF"
        || bytes[4] != 1
        || bytes[5] != 1
        || u16::from_le_bytes([bytes[18], bytes[19]]) != 40
    {
        return Err(format!("{} is not a valid 32-bit little-endian ARM ELF binary", name));
    }
    Ok(())
}

fn verify_payloads(vac_bytes: &[u8], matter_bytes: &[u8], sums_txt: &str) -> Result<(), String> {
    let sums = parse_sha256sums(sums_txt);
    let expected_vac = sums
        .get("vacuumator-armv7-musl")
        .ok_or_else(|| "SHA256SUMS.txt missing vacuumator-armv7-musl".to_string())?;
    let expected_matter = sums
        .get("matter-service-armv7-musl")
        .ok_or_else(|| "SHA256SUMS.txt missing matter-service-armv7-musl".to_string())?;

    let actual_vac = sha256_hex(vac_bytes);
    if &actual_vac != expected_vac {
        return Err("SHA-256 mismatch for vacuumator-armv7-musl".to_string());
    }
    let actual_matter = sha256_hex(matter_bytes);
    if &actual_matter != expected_matter {
        return Err("SHA-256 mismatch for matter-service-armv7-musl".to_string());
    }

    verify_arm_elf("vacuumator-armv7-musl", vac_bytes)?;
    verify_arm_elf("matter-service-armv7-musl", matter_bytes)?;
    Ok(())
}

fn atomic_install_binary(dest: &Path, bytes: &[u8]) -> Result<(), String> {
    let parent = dest
        .parent()
        .ok_or_else(|| format!("invalid target path {}", dest.display()))?;
    let fname = dest
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| format!("invalid filename {}", dest.display()))?;
    let prev_path = parent.join(format!("{}.prev", fname));
    let new_path = parent.join(format!("{}.new", fname));

    if dest.exists() {
        let _ = fs::copy(dest, &prev_path);
    }
    fs::write(&new_path, bytes)
        .map_err(|e| format!("failed writing {}: {}", new_path.display(), e))?;
    fs::set_permissions(&new_path, fs::Permissions::from_mode(0o755))
        .map_err(|e| format!("chmod 0755 {} failed: {}", new_path.display(), e))?;
    fs::rename(&new_path, dest)
        .map_err(|e| format!("atomic replace {} failed: {}", dest.display(), e))?;
    Ok(())
}

fn verify_and_install(
    ctx: &HttpContext,
    vac_bytes: &[u8],
    matter_bytes: &[u8],
    sums_txt: &str,
    label: Option<&str>,
) -> Result<String, String> {
    verify_payloads(vac_bytes, matter_bytes, sums_txt)?;

    if ctx.mock_mode {
        return Ok(format!(
            "Verified {} (mock mode: no binaries replaced)",
            label.unwrap_or("update bundle")
        ));
    }

    let _ = stop_matter(ctx);
    let vac_dest = std::env::current_exe()
        .unwrap_or_else(|_| std::path::PathBuf::from("/usr/local/bin/vacuumator"));
    atomic_install_binary(&vac_dest, vac_bytes)?;
    atomic_install_binary(&ctx.matter_bin, matter_bytes)?;

    thread::spawn(|| {
        thread::sleep(Duration::from_millis(600));
        let ok = Command::new("initctl")
            .args(["restart", "vacuumator"])
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if !ok {
            let _ = Command::new("restart").arg("vacuumator").status();
        }
    });

    Ok(format!(
        "Installed {}; restarting Vacuumator...",
        label.unwrap_or("update")
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::write::GzEncoder;
    use flate2::Compression;
    use tar::{Builder, Header};

    fn fake_arm_elf(extra: &[u8]) -> Vec<u8> {
        let mut v = vec![0u8; 24];
        v[0..4].copy_from_slice(b"\x7fELF");
        v[4] = 1; // 32-bit
        v[5] = 1; // little-endian
        v[18] = 40; // EM_ARM
        v[19] = 0;
        v.extend_from_slice(extra);
        v
    }

    fn make_tar_gz(vac: &[u8], matter: &[u8], sums: &str) -> Vec<u8> {
        let enc = GzEncoder::new(Vec::new(), Compression::default());
        let mut tar = Builder::new(enc);
        for (name, data) in [
            ("vacuumator-armv7-musl", vac),
            ("matter-service-armv7-musl", matter),
            ("SHA256SUMS.txt", sums.as_bytes()),
        ] {
            let mut h = Header::new_gnu();
            h.set_size(data.len() as u64);
            h.set_mode(0o644);
            h.set_cksum();
            tar.append_data(&mut h, name, data).unwrap();
        }
        tar.into_inner().unwrap().finish().unwrap()
    }

    #[test]
    fn verifies_valid_tarball_and_rejects_bad_checksum_or_arch() {
        let vac = fake_arm_elf(b"vacuumator");
        let matter = fake_arm_elf(b"matter-service");
        let sums = format!(
            "{}  vacuumator-armv7-musl\n{}  matter-service-armv7-musl\n",
            sha256_hex(&vac),
            sha256_hex(&matter)
        );
        let tgz = make_tar_gz(&vac, &matter, &sums);
        let (v2, m2, s2) = extract_tarball(&tgz).unwrap();
        assert!(verify_payloads(&v2, &m2, &s2).is_ok());

        // Tampered checksum must fail
        let bad_sums = sums.replace(&sha256_hex(&vac), &"0".repeat(64));
        assert!(verify_payloads(&v2, &m2, &bad_sums).is_err());

        // x86_64 ELF (e_machine = 62) must fail
        let mut x86 = fake_arm_elf(b"x86");
        x86[18] = 62;
        let x86_sums = format!(
            "{}  vacuumator-armv7-musl\n{}  matter-service-armv7-musl\n",
            sha256_hex(&x86),
            sha256_hex(&matter)
        );
        assert!(verify_payloads(&x86, &matter, &x86_sums).is_err());
    }
}
