# Matter Service Scaffold (`matter-service`)

This crate is a placeholder binary and library for a future native Rust Matter service on the Xiaomi Mi Robot Vacuum Gen1 (`rockrobo.vacuum.v1`).

## Dependency Configuration

- `Cargo.toml` adds `rs-matter` as a **local path dependency** (`path = "../vendor/rs-matter/rs-matter"`).
- That checkout is pinned to commit `90e078a2bd1c4c9293e95248ae1bd6ad0afd3985` (version `0.5.1`).
- **MSRV requirement**: `vendor/rs-matter/Cargo.toml` sets `rust-version = "1.92"`. Verified on this host with `rustup` stable `rustc 1.100.1`.

## RVC Cluster Support in `rs-matter`

From `vendor/rs-matter/docs/Matter_clusters-Implementation_usage_and_support.md` and `vendor/rs-matter/rs-matter-dm/src/clusters/mode.rs`:

- **RVC Run Mode (`0x0054`)**: Implemented via `ModeHandler` + `ModeHooks` (`rs_matter::dm::clusters::mode::rvc_run_mode`).
- **RVC Clean Mode (`0x0055`)**: Implemented via `ModeHandler` + `ModeHooks` (`rs_matter::dm::clusters::mode::rvc_clean_mode`).
- **RVC Operational State (`0x0061`)**: Only IDL-generated types and traits (Pattern A: `rs_matter::dm::clusters::decl::rvc_operational_state`) exist. No reusable `RvcOperationalStateHandler` (Pattern B/B1) or Matter event emission exists yet.
- See `docs/OPEN_QUESTIONS.md` for what must be written for `RvcOperationalState` and Valetudo state mapping.

## Building and Running `rs-matter` Examples

`vendor/rs-matter/examples/Cargo.toml` defines standalone binaries such as `onoff_light` (`vendor/rs-matter/examples/src/bin/onoff_light.rs`).

Once a Rust `>= 1.92` toolchain is installed, build and run the On/Off Light example on the host with:

```sh
cargo run --manifest-path vendor/rs-matter/Cargo.toml --bin onoff_light
```

Optional mDNS / crypto features are defined in `vendor/rs-matter/examples/Cargo.toml` (for example `--features zbus`, `--features zeroconf`, or `--features astro-dnssd`).

## ARM Cross-Compilation Target

- Target: `armv7-unknown-linux-musleabihf` with static musl linking (`+crt-static`) to avoid glibc version mismatches with Ubuntu 14.04 on the robot.
- Linker configuration lives in `.cargo/config.toml` and uses Rust's bundled `rust-lld` (`-C linker-flavor=ld.lld`).
- Verified build command (run from `matter-service/` so Cargo reads `.cargo/config.toml`):

```sh
cd matter-service
cargo build --target armv7-unknown-linux-musleabihf
```

- Verified output: `ELF 32-bit LSB executable, ARM, EABI5 version 1 (SYSV), statically linked` (hard-float ABI).
