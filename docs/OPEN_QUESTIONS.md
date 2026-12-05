# Open Questions

This document tracks unverified technical questions, missing cluster work, and local toolchain blockers.

## Robot Environment and Runtime Questions

1. **Multicast, mDNS, and IPv6 link-local on the robot (ANSWERED)**:
   Verified live on `wlan0` (`192.168.10.174`): `MULTICAST` is enabled (`224.0.0.1`, `ff02::1`) and IPv6 is compiled into kernel 3.4.39, but Dustfab sets `/proc/sys/net/ipv6/conf/wlan0/disable_ipv6=1` and `ip6tables` `INPUT`/`OUTPUT` to `DROP`. `vacuumator` now automatically enables `disable_ipv6=0` and adds idempotent link-local-only `ip6tables` rules (`fe80::/10` and `ff02::/16` on `wlan0`) when starting `matter-service`, keeping global IPv6 internet traffic blocked.
2. **Free RAM during cleaning (ANSWERED)**:
   Verified live on `rockrobo.vacuum.v1` during active cleaning: **214 MB** available with Valetudo (58 MB RSS) vs **256 MB** available with `vacuumator` (< 1 MB RSS). Plenty of headroom for `rs-matter`.
3. **Static musl binary on Ubuntu 14.04 / kernel 3.4.x (ANSWERED)**:
   Verified live on `Linux rockrobo 3.4.39 armv7l`: static `armv7-unknown-linux-musleabihf` binary built with `rustc 1.100.1` + `rust-lld` runs cleanly with no syscall errors.
4. **Autostart mechanism (ANSWERED)**:
   The robot uses **Upstart** (`/etc/init/valetudo.conf`, `start on started network-interface INTERFACE=wlan0`, `exec /usr/local/bin/valetudo`). Permanent deployment can replace the binary or add an Upstart service after backing up `/usr/local/bin/valetudo`.
5. **Uncertified Matter RVC in Google Home (ANSWERED)**:
   Verified live on Android Google Home: Google Home discovers and accepts an uncertified custom Matter Robot Vacuum Cleaner (`0x0074`, `VID=0xFFF1`, `PID=0x8001`) after the user accepts the "Uncertified device" prompt (**Continue / Add anyway**). Because `RTL8189ETV` drops incoming Wi-Fi multicast queries, `matter-service` periodically re-announces mDNS every 2 seconds while the commissioning window is open (covering both `_matterc._udp` and operational `_matter._tcp` after `AddNOC`).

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

## Local Toolchain Notes (Verified on Host)

1. **Valetudo Node.js build (skipped by choice)**:
   Building Valetudo's Node.js software is not part of the current goal. Note for future work: `npm install` is blocked by the host's `EALLOWGIT` policy (`Fetching packages of type "git" have been disabled`), and `.github/workflows/release.yml` uses Node `22.x` while the host has Node `v20.19.2`.
2. **Rust ARMv7 musl cross-compilation (verified)**:
   `rustup` stable `rustc 1.100.1` with target `armv7-unknown-linux-musleabihf` and bundled `rust-lld` (`matter-service/.cargo/config.toml`) compiles and statically links `matter-service` with `rs-matter` cleanly on this host. Runtime execution on the robot's Ubuntu 14.04 / kernel 3.4.x remains unverified (see Question 3 above).
