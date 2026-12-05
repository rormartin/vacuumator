# Matter Service Scaffold (`matter-service`)

This crate is a placeholder binary and library for a future native Rust Matter service on the Xiaomi Mi Robot Vacuum Gen1 (`rockrobo.vacuum.v1`).

## Dependency Configuration

- `Cargo.toml` adds `rs-matter` as a **local path dependency** (`path = "../vendor/rs-matter/rs-matter"`).
- That checkout is pinned to commit `90e078a2bd1c4c9293e95248ae1bd6ad0afd3985` (version `0.5.1`).
- **MSRV requirement**: `vendor/rs-matter/Cargo.toml` sets `rust-version = "1.92"`. This host currently has Debian `rustc 1.85.1` without `rustup`.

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

- Target candidate: `armv7-unknown-linux-musleabihf` for static linking against musl, avoiding glibc version mismatches with Ubuntu 14.04 on the robot.
- Current host status: `rustup` and ARM cross-linkers are not installed yet. Ask before installing `rustup`, the `armv7-unknown-linux-musleabihf` target, and a musl cross-linker (such as `zig` or an ARM musl toolchain).
