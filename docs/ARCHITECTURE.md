# Target Architecture

This document shows the fully local control design for the Xiaomi Mi Robot Vacuum Gen1 (`rockrobo.vacuum.v1`). No vendor cloud, no Home Assistant, no MQTT, and no companion host are required.

## Direction: Native Rust Replacement for Valetudo

Instead of running Node.js Valetudo plus a separate Matter daemon, a single static Rust binary replaces Valetudo directly on the robot.

- **Phase 1**: Talk directly to the robot via MiIO (`Dummycloud` + local RPC) and serve a minimal embedded web UI for basic operations.
- **Phase 2**: Expose a Matter Robot Vacuum Cleaner (`0x0074`) endpoint from the same Rust binary using `rs-matter`.
- **Out of scope for now**: MQTT integration and Valetudo's full map editor.

## System Diagram

```text
+----------------------------------+     +----------------------------------+
|         Google Home Hub          |     |        Local Web Browser         |
|   (Local Matter Controller)      |     |    (Phone / Laptop on LAN)       |
+----------------+-----------------+     +----------------+-----------------+
                 |                                        |
                 |  Matter over Wi-Fi [Phase 2]           |  HTTP on LAN [Phase 1]
                 |  Device Type: RVC (0x0074)             |  Minimal embedded UI
                 |  RVC Run / Clean / Operational State   |  + local JSON control
                 v                                        v
+---------------------------------------------------------------------------+
|  Xiaomi Mi Robot Vacuum Gen1 (rockrobo.vacuum.v1)                         |
|  Allwinner R16 (ARMv7) | 512 MB RAM | 4 GB eMMC                           |
|  Ubuntu 14.04 userland | Linux kernel 3.4.x | RTL8189ETV Wi-Fi            |
|                                                                           |
|  +---------------------------------------------------------------------+  |
|  |  Single Native Rust Daemon (static armv7-unknown-linux-musleabihf)  |  |
|  |                                                                     |  |
|  |  1. miio-v1     : MiIO codec, Dummycloud (127.0.0.1:8053),          |  |
|  |                   local RPC client (127.0.0.1:54321)                |  |
|  |  2. web-ui      : Minimal embedded HTML/JS UI (no MQTT)             |  |
|  |  3. matter-rvc  : rs-matter RVC endpoint (0x0074) [Phase 2]         |  |
|  +----------------------------------+----------------------------------+  |
|                                     |                                     |
|                                     |  Local MiIO UDP (127.0.0.1)         |
|                                     v                                     |
|  +---------------------------------------------------------------------+  |
|  |  Vendor Robot Daemons (miio_client) + STM32F103VCT6 MCU             |  |
|  +---------------------------------------------------------------------+  |
+---------------------------------------------------------------------------+
```

## Component Notes and Sources

- **Robot Hardware and OS**: Allwinner R16 (quad-core ARMv7), 512 MB RAM, 4 GB eMMC, STM32F103VCT6 MCU, Realtek RTL8189ETV Wi-Fi, Ubuntu 14.04 userland, Linux kernel 3.4.x (Source: https://robotinfo.dev/detail_rockrobo.vacuum.v1_0.html).
- **MiIO Local Protocol (V1)**: Valetudo communicates with `rockrobo.vacuum.v1` using a 32-byte MiIO packet header plus AES-128-CBC JSON, a `Dummycloud` UDP server on `127.0.0.1:8053`, and local UDP JSON-RPC commands (Sources: `vendor/Valetudo/backend/lib/miio/Codec.js`, `Dummycloud.js`, `MiioSocket.js`, `vendor/Valetudo/backend/lib/robots/roborock/RoborockV1ValetudoRobot.js`).
- **Minimal Embedded Web UI (Phase 1)**: Provides minimum functional operations (status, battery, start, pause, stop, home, spot, locate, fan speed) directly from the static Rust binary with no Node.js runtime and no MQTT.
- **Google Home Matter RVC (Phase 2)**: Google Home supports Robot Vacuum Cleaner (`0x0074`) with RVC Run Mode (`0x0054`), RVC Clean Mode (`0x0055`), and RVC Operational State (`0x0061`) (Source: https://developers.home.google.com/matter/supported-devices).
- **Rust Matter Stack**: `rs-matter` supports Matter 1.6 and compiles cleanly to `armv7-unknown-linux-musleabihf` (Source: https://github.com/project-chip/rs-matter).
- **IPv6 & Firewall Requirements on Dustfab Firmware**: Dustfab disables IPv6 on `wlan0` (`disable_ipv6=1`) and sets `ip6tables` `INPUT`/`OUTPUT` policies to `DROP`. When `vacuumator` starts `matter-service`, it automatically sets `net.ipv6.conf.wlan0.disable_ipv6=0` and adds idempotent link-local-only `ip6tables` rules on `wlan0` (`fe80::/10` and `ff02::/16`) so Matter mDNS and PASE/CASE sessions work on the LAN while global IPv6 internet traffic remains blocked.
- **Rollback Safety**: Because the rooted Dustfab firmware stays unchanged, restoring Valetudo only requires putting the backed-up `valetudo` binary back (Source: https://valetudo.cloud/pages/usage/upgrading/).
