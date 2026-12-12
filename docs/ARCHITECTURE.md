# Architecture

This document describes the on-device architecture of Vacuumator on the Xiaomi Mi Robot Vacuum Gen1 (`rockrobo.vacuum.v1`, Allwinner R16 ARMv7, 512 MB RAM, Ubuntu 14.04 userland, Linux kernel 3.4.39, Realtek RTL8189ETV Wi-Fi).

## Overview

Vacuumator replaces Node.js Valetudo with **two small, statically linked ARMv7 musl Rust binaries** supervised by Upstart ([vacuumator.conf](../scripts/vacuumator.conf)):

1. **`/usr/local/bin/vacuumator`** (~1.7 MB, ~540 KB RSS): Runs the MiIO Dummycloud, local FDS map receiver, local MiIO RPC client, HTTP API, embedded Web UI, pure-Rust TLS self-updater, and `matter-service` process supervisor.
2. **`/usr/local/bin/matter-service`** (~2.2 MB, ~1.4 MB RSS): Runs the Matter 1.6 Robot Vacuum Cleaner (`0x0074`) endpoint using `rs-matter` and controls the robot over local MiIO UDP.

Combined memory use is **~1.8 MB RSS** (~256 MB RAM free on the robot), compared to **~58 MB RSS** under Node.js Valetudo.

## Component Flow

```text
+----------------------------------------------------------------------+
|  Xiaomi Mi Robot Vacuum Gen1 (rockrobo.vacuum.v1, kernel 3.4.39)     |
|                                                                      |
|  miio_client (stock)                                                 |
|    |-- UDP :8053 (keepalive / otc_info) --> vacuumator (Dummycloud)  |
|    |-- TCP :8053 (/gslb DNAT)           --> vacuumator (HTTP)        |
|    |-- TCP :8079 (/map upload)          --> vacuumator (FDS parser)  |
|    +-- UDP 127.0.0.1:54321 (local RPC)  <-- vacuumator & matter-svc  |
|                                                                      |
|  LAN Clients                                                         |
|    |-- HTTP :80 (Browser / PWA)         --> vacuumator (Web UI/API)  |
|    +-- UDP :5540 / mDNS :5353 (Matter)  --> matter-service           |
+----------------------------------------------------------------------+
```

## Core Subsystems

### 1. Local Cloud Interception (`miio-v1`)
- **Cloud blocking**: `/etc/hosts` redirects Xiaomi and Roborock cloud hostnames to `203.0.113.1` and `2001:db8::1`.
- **Firewall DNAT**: `/etc/rc.local` redirects `TCP 203.0.113.1:80` and `UDP *:8053` to `127.0.0.1:8053`, and rejects all other traffic to those addresses.
- **Dummycloud**: `vacuumator` answers `miio_client` UDP keepalives and `_otc.info` on `127.0.0.1:8053` and `/gslb` requests on `TCP 127.0.0.1:8053` so `miio_client` never resets Wi-Fi.
- **Map receiver**: `vacuumator` receives gzipped `RRMap` payloads on `TCP 127.0.0.1:8079` and parses walls, floor, charger, robot position, and paths.

### 2. Local MiIO Control (`miio-v1`)
- Both `vacuumator` and `matter-service` read `/mnt/default/device.conf` and `/mnt/data/miio/device.token` and send encrypted AES-128-CBC MiIO JSON-RPC commands to `127.0.0.1:54321`.
- Fan speed presets map to the four official Xiaomi V1 values: **Quiet** (`38`), **Balanced** (`60`), **Turbo** (`75`), and **Max** (`100`).

### 3. Embedded Web UI (`vacuumator`)
- Served directly from a single compiled binary on `TCP :80` with no external assets, MQTT broker, or Node.js runtime.
- Features:
  - Live `RRMap` canvas with zoom, pan, 90° rotation, initial loading spinner, and 5-second auto-refresh while running.
  - Controls: Start, Spot (`app_spot`), Pause, Stop, Home, Locate, Fan Speed, Go-To point, and Zoned Clean.
  - Manual press-and-hold D-pad remote control.
  - Scheduled Runs (with robot clock), Cleaning History (`get_clean_summary` / `get_clean_record`), Consumables (with reset), Voice Pack management (`get_current_sound` / `dnld_install_sound` + offline `.pkg` upload), Carpet Mode, DND, Speaker Volume, Wi-Fi status & 2.4 GHz scan (`wpa_cli`) + config (`miIO.config_router`), Software Updates (one-click pure-Rust TLS + offline `.tar.gz` upload with SHA-256 and ARMv7 ELF checks), Clean Stats, System Info (clock, version, reboot), and Matter controls.

### 4. Upstart Supervision (`scripts/vacuumator.conf`)
- Starts on `filesystem and started network-interface INTERFACE=wlan0` and stops on `runlevel [06]`.
- Uses `oom score 1000`, `respawn limit 10 90`, `limit as 209715200 209715200` (200 MB), and a `post-stop` script to stop `matter-service` cleanly.

## Related Documentation

- [Matter 1.6 & Google Home Guide](MATTER.md) — Matter clusters, IPv6 firewall rules, mDNS beacon, and pairing.
- [Replacing Valetudo with Vacuumator](MIGRATION.md) — Full deployment, cleanup, and rollback steps.
- [Development Guide](DEVELOPMENT.md) — Building, `--mock` mode, CLI flags, and tests.
- [Upstream Resources](RESOURCES.md) — Upstream reference repositories and documentation links.
- [Open Questions](OPEN_QUESTIONS.md) — Remaining future enhancements.
