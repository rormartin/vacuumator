# Open Questions

This document tracks unverified technical questions, missing cluster work, and local toolchain blockers.

## Robot Environment and Runtime Questions

1. **Multicast, mDNS, and IPv6 link-local on the robot**:
   Does Valetudo's Wi-Fi setup on the Gen1 V1 (Realtek RTL8189ETV, Linux kernel 3.4.x) leave multicast, mDNS, and IPv6 link-local usable for Matter commissioning and operational discovery?
2. **Free RAM during cleaning**:
   How much RAM is free on the 512 MB robot while cleaning and running Valetudo (`valetudo-armv7`)? Can `matter-service` run safely inside that budget without OOM kills?
3. **Static musl binary on Ubuntu 14.04 / kernel 3.4.x**:
   Can a static `armv7-unknown-linux-musleabihf` binary built with modern Rust and musl run cleanly on the robot's Ubuntu 14.04 userland and Linux kernel 3.4.x without hitting unsupported syscalls (for example `getrandom` or `statx` fallback behavior)?
4. **Autostart mechanism**:
   Where should `matter-service` autostart on boot: via a Valetudo hook or via a firmware init script (similar to `/etc/init/S11valetudo`, cited in https://valetudo.cloud/pages/usage/upgrading/)?
5. **Uncertified Matter RVC in Google Home**:
   Does Google Home accept an uncertified custom Matter Robot Vacuum Cleaner (`0x0074`) device during local commissioning (for example with test vendor ID / Google Home Developer Console integration, or without developer mode)?

## Missing RVC Cluster Implementation in `rs-matter`

Based on `vendor/rs-matter/docs/Matter_clusters-Implementation_usage_and_support.md` (commit `90e078a2bd1c4c9293e95248ae1bd6ad0afd3985`):

- **Already implemented in `rs-matter`**:
  - `RvcRunMode` (`0x0054`): Reusable `ModeHandler` + `ModeHooks` in `rs_matter::dm::clusters::mode::rvc_run_mode`.
  - `RvcCleanMode` (`0x0055`): Reusable `ModeHandler` + `ModeHooks` in `rs_matter::dm::clusters::mode::rvc_clean_mode`.
- **Must be written for `matter-service`**:
  1. **`RvcOperationalState` (`0x0061`) handler**: `rs-matter` only provides IDL-generated types and traits (Pattern A: `rs_matter::dm::clusters::decl::rvc_operational_state`). We must implement `ClusterHandler` / `AsyncClusterHandler` for `OperationalState`, `OperationalError`, `PhaseList`, `CurrentPhase`, `CountdownTime`, and commands `Pause`, `Resume`, and `GoHome`.
  2. **Matter Event emission**: `rs-matter` notes that Matter events (`OperationalError` / `OperationCompletion` events) are not yet supported (upstream issue https://github.com/project-chip/rs-matter/issues/36). We must verify whether Google Home requires these events for RVC devices.
  3. **Valetudo REST client and state mapping**: Implement `ModeHooks` for `RvcRunMode` and `RvcCleanMode`, plus state polling against Valetudo's localhost REST API (`BasicControlCapability`, `FanSpeedControlCapability`, `StatusStateAttribute`).
  4. **Device descriptor and endpoint composition**: Wire Endpoint 1 with device type `0x0074` (Robotic Vacuum Cleaner), `Identify`, `RvcRunMode`, `RvcCleanMode`, `RvcOperationalState`, and optional `PowerSource` (battery).

## Local Toolchain and Build Blockers (Verified on Host)

1. **Valetudo `npm install` blocked by `EALLOWGIT`**:
   The host npm configuration disables git dependencies (`Fetching packages of type "git" have been disabled`). `vendor/Valetudo` depends on `upx`, `hashlru`, `eslint-plugin-sort-requires`, and `swagger-jsdoc` via `git+https://` URLs. Decide whether to allow git fetches in npm or build inside an isolated container.
2. **Valetudo Node.js version**:
   Host has Node `v20.19.2` and npm `9.2.0`. Root `vendor/Valetudo/package.json` requires `node >= 20`, while `.github/workflows/release.yml` builds release binaries with Node `22.x` (`@yao-pkg/pkg` targeting `node22-linuxstatic-armv7`). Verify whether `build_armv7` succeeds on Node 20 or requires Node 22.
3. **Rust MSRV and ARM cross-compilation**:
   Host has Debian `rustc 1.85.1` (`x86_64-unknown-linux-gnu` only) and no `rustup` or ARM cross-linker. `vendor/rs-matter/Cargo.toml` requires `rust-version = "1.92"`. Decide whether to install `rustup` (Rust >= 1.92), add target `armv7-unknown-linux-musleabihf`, and choose a musl cross-linker (such as `zig` or an ARM musl GCC toolchain).
