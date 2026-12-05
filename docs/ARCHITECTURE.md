# Target Architecture

This document shows the planned fully local control design for the Xiaomi Mi Robot Vacuum Gen1 (`rockrobo.vacuum.v1`). No vendor cloud, no Home Assistant server, and no always-on companion host are required.

## System Diagram

```text
+----------------------------------+
|         Google Home Hub          |
|   (Local Matter Controller)      |
+----------------+-----------------+
                 |
                 |  Matter over Wi-Fi (IPv6 / UDP / mDNS)
                 |  Device Type: Robot Vacuum Cleaner (0x0074)
                 |  Clusters: RVC Run Mode (0x0054)
                 |            RVC Clean Mode (0x0055)
                 |            RVC Operational State (0x0061)
                 v
+-------------------------------------------------------------------+
|  Xiaomi Mi Robot Vacuum Gen1 (rockrobo.vacuum.v1)                 |
|  Allwinner R16 (ARMv7) | 512 MB RAM | 4 GB eMMC                   |
|  Ubuntu 14.04 userland | Linux kernel 3.4.x | RTL8189ETV Wi-Fi    |
|                                                                   |
|  +-----------------------------+                                  |
|  |   matter-service (Rust)     |                                  |
|  |   Static musl binary        |                                  |
|  |   Built with rs-matter      |                                  |
|  +--------------+--------------+                                  |
|                 |                                                 |
|                 |  HTTP REST API (http://127.0.0.1/api/v2/...)    |
|                 v                                                 |
|  +-----------------------------+                                  |
|  |   Valetudo (valetudo-armv7) |                                  |
|  |   Local web UI + REST API   |                                  |
|  |   Vendor cloud disabled     |                                  |
|  +--------------+--------------+                                  |
|                 |                                                 |
|                 |  Local miio / vendor daemon IPC                 |
|                 v                                                 |
|  +-----------------------------+                                  |
|  |   Vendor Robot Daemons +    |                                  |
|  |   STM32F103VCT6 MCU         |                                  |
|  +-----------------------------+                                  |
+-------------------------------------------------------------------+
```

## Component Notes and Sources

- **Robot Hardware and OS**: Allwinner R16 (quad-core ARMv7), 512 MB RAM, 4 GB eMMC, STM32F103VCT6 MCU, Realtek RTL8189ETV Wi-Fi, Ubuntu 14.04 userland, Linux kernel 3.4.x (Source: https://robotinfo.dev/detail_rockrobo.vacuum.v1_0.html).
- **Valetudo**: Runs as the `armv7` binary (`valetudo-armv7`) on Xiaomi V1 and exposes a local REST API (v2) with Swagger UI (Sources: https://valetudo.cloud/pages/general/supported-robots/, https://github.com/Hypfer/Valetudo).
- **Google Home Matter RVC**: Google Home supports the Robot Vacuum Cleaner device type (`0x0074`) with RVC Run Mode (`0x0054`), RVC Clean Mode (`0x0055`), and RVC Operational State (`0x0061`) (Source: https://developers.home.google.com/matter/supported-devices).
- **Rust Matter Service (`matter-service`)**: Uses `rs-matter` (pure-Rust Matter stack supporting Matter 1.6) to expose the RVC device over Wi-Fi and translate commands to Valetudo's localhost REST API (Source: https://github.com/project-chip/rs-matter).
- **Reference Mapping**: `matterbridge-valetudo` and `matterbridge` show how Valetudo capabilities map to Matter RVC clusters (Sources: https://github.com/JGtHb/matterbridge-valetudo, https://github.com/Luligu/matterbridge).
