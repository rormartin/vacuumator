# Resources and Pinned Repositories

This document records all upstream repositories, pinned commit hashes, verified documentation links, and firmware sources.

## Pinned Upstream Repositories (`vendor/`)

All repositories use shallow clones (`git clone --depth 1 --no-recurse-submodules`).

| Directory | Repository URL | Pinned Commit | Purpose |
| :--- | :--- | :--- | :--- |
| `vendor/Valetudo` | https://github.com/Hypfer/Valetudo | `08162e53081682d56c9e1b053a2df6e579851f9e` | Reference only (protocol and V1 behavior reference) |
| `vendor/valetudo-helper-miioota` | https://github.com/Hypfer/valetudo-helper-miioota | `546e9b4ee4d9b7e76378e9b3e82eaeba97adec73` | Local OTA firmware flashing helper |
| `vendor/valetudo-helper-voicepacks` | https://github.com/Hypfer/valetudo-helper-voicepacks | `52e0bc7b0fb1d38ae34d86be66172d2993d4f04e` | Voice pack tool for Roborock robots |
| `vendor/dustcloud` | https://github.com/dgiese/dustcloud | `9f4b672353f73eea94591c70f76b4bedad233c8e` | Legacy imagebuilder and docs (marked outdated by author) |
| `vendor/vacuum` | https://github.com/zvldz/vacuum | `0f4580dd2959f7703e7f1b1326e941ec531c6e22` | Gen1 and Gen2 firmware builder with `--unpack-and-mount` |
| `vendor/rs-matter` | https://github.com/project-chip/rs-matter | `90e078a2bd1c4c9293e95248ae1bd6ad0afd3985` | Active pure-Rust Matter 1.6 dependency for `matter-service` |
| `vendor/connectedhomeip` | https://github.com/project-chip/connectedhomeip | `51d8071877c9faced75375fd6c56c0bd40ccc3ba` | Official C++ Matter SDK (reference only, no submodules) |
| `vendor/matterbridge-valetudo` | https://github.com/JGtHb/matterbridge-valetudo | `2900378510c234f249a4e849e2494391c5008455` | Reference mapping from Valetudo to Matter RVC |
| `vendor/matterbridge` | https://github.com/Luligu/matterbridge | `d8053bb31a25d8e87420ac203fcb04f947feaaf7` | Reference Matter bridge framework |
| `vendor/Valetudo-plus` | https://github.com/Algid/Valetudo-plus | `17a09001b8879cc972c259a520be7ec5f95d2ed7` | Example Valetudo fork with custom build targets |
| `vendor/local_roborock_server` | https://github.com/Python-roborock/local_roborock_server | `e8d18ce91a677751dec233e498dec79006d67fd7` | Reference only (targets newer Roborock models) |

## External Hosted Dependency

- **Dustfab** (https://fab.valetudo.cloud/): Hosted firmware builder service with no downloadable source code. Do not clone or scrape it. Treat it as an external dependency.

## Firmware Image Sources (Manual Download Only)

Do not download `.pkg` files automatically. Fetch them manually and place them in `firmware/` (ignored by Git).

- **Dustfab (rooted OTA and installer packages)**: https://fab.valetudo.cloud/ (cited in `vendor/Valetudo/docs/pages/installation/roborock.md` and `vendor/Valetudo/docs/pages/usage/upgrading.md`).
- **Prebuilt Gen1 images and firmware history** (`zvldz/vacuum` README): https://vacuumz.net/download/gen1/ and https://raw.githubusercontent.com/zvldz/vacuum/master/history.html (cited in `vendor/vacuum/README.md`).

## Verified Documentation Summaries

### 1. Valetudo Roborock Installation
- **Source**: https://valetudo.cloud/pages/installation/roborock/ (HTTP 200; local source: `vendor/Valetudo/docs/pages/installation/roborock.md`)
- **Summary**:
  - Xiaomi V1 robots made before 2020-03 support local OTA rooting via `valetudo-helper-miioota` with an unsigned `.pkg` image from Dustfab.
  - Newer `miio_client` versions (> 3.3.9) block local OTA, so a full factory reset is required first.
  - After initial rooting, firmware updates use the Installer tarball (`install_a.sh` / `install_b.sh`) over SSH in `/mnt/data`.

### 2. Valetudo Upgrading
- **Source**: https://valetudo.cloud/pages/usage/upgrading/ (HTTP 200; note: `/pages/general/upgrading.html` returns HTTP 404; local source: `vendor/Valetudo/docs/pages/usage/upgrading.md`)
- **Summary**:
  - Valetudo 2021.11.0 and later include an integrated updater.
  - For V1, S5, and S6, manual firmware upgrades alternate between system partitions A and B with `install_b.sh` and `install_a.sh`.
  - Upstream docs mention `/etc/init/S11valetudo stop` on SysV systems; note that Xiaomi V1 Dustfab uses Upstart (`valetudo` / `vacuumator` in `/etc/init/`).

### 3. Valetudo Supported Robots and Binary Target
- **Source**: https://valetudo.cloud/pages/general/supported-robots/ (local source: `vendor/Valetudo/docs/pages/general/supported-robots.md`)
- **Summary**:
  - Xiaomi V1 (`Xiaomi Mi Robot Vacuum`, made by Roborock) uses the **`armv7`** Valetudo binary (`valetudo-armv7` or `valetudo-armv7.upx`).
  - `vendor/Valetudo/backend/lib/utils/Tools.js` enables lowmem mode only when total RAM is below 300 MiB (`os.totalmem() < 300 * 1024 * 1024`). Because V1 has 512 MB RAM, it uses `armv7`, not `armv7-lowmem` or `aarch64`.
  - OpenSSH on modern hosts may require `-o HostKeyAlgorithms=+ssh-rsa` to connect to the robot.

### 4. Valetudo MQTT and REST API
- **MQTT Source**: https://valetudo.cloud/pages/integrations/mqtt/ (HTTP 200; note: `/pages/integrations/mqtt.html` returns HTTP 404; local source: `vendor/Valetudo/docs/pages/integrations/mqtt.md`)
- **REST API Source**: `vendor/Valetudo/README.md` and `vendor/Valetudo/package.json` (`npm run build_openapi_schema` generates `build/valetudo.openapi.schema.json`; releases also publish `valetudo.openapi.schema.json`).
- **Summary**:
  - Valetudo provides a local REST API (v2) with built-in Swagger UI documentation served by the running instance.
  - Valetudo also supports MQTT with Home Assistant and Homie autodiscovery, configured via the web interface.

### 5. Valetudo Development and Build Documentation
- **Expected URL Checked**: https://valetudo.cloud/pages/development/building-and-modifying-valetudo.html returns **HTTP 404**.
- **Verified Status**: Valetudo migrated its docs to Eleventy (`vendor/Valetudo/docs/eleventy.config.js`) and removed the `pages/development/` directory.
- **Authoritative Build Sources**:
  - `vendor/Valetudo/package.json` (root workspace scripts: `build`, `build_openapi_schema`, `upx`)
  - `vendor/Valetudo/backend/package.json` (`start`, `start:dev`, `test`, `ts-check`, `build_armv7`, `build_armv7_lowmem`, `build_aarch64`)
  - `vendor/Valetudo/.github/workflows/release.yml` (CI build sequence using Node 22.x and `@yao-pkg/pkg`)

### 6. RobotInfo: `rockrobo.vacuum.v1`
- **Source**: https://robotinfo.dev/detail_rockrobo.vacuum.v1_0.html (HTTP 200)
- **Summary**:
  - Model: Xiaomi Mi Robot Vacuum Cleaner (OEM: Roborock, codename: `ruby`, Q3/2016, EOL).
  - Hardware: Allwinner R16 (quad-core ARMv7), 512 MB RAM, 4 GB eMMC, STM32F103VCT6 MCU, Realtek RTL8189ETV Wi-Fi.
  - Software: Ubuntu 14.04 userland, Linux kernel 3.4.x.
  - Firmware and sound packages: `ccrypt`-encrypted and unsigned.

### 7. Dustcloud Factory Reset
- **Source**: https://github.com/dgiese/dustcloud/wiki/Xiaomi-Vacuum-Robots-Factory-Reset (HTTP 200)
- **Summary**:
  - Open the top cover, press and hold the Home button, press the system reset pinhole, and hold Home until the voice prompt announces factory restore.

### 8. Google Home Supported Matter Device Types (RVC)
- **Source**: https://developers.home.google.com/matter/supported-devices (HTTP 200)
- **Summary**:
  - Google Home supports the **Robot Vacuum Cleaner** Matter device type (`0x0074`).
  - Listed clusters on Google's page: **RVC Run Mode** (`0x0054`), **RVC Clean Mode** (`0x0055`), and **RVC Operational State** (`0x0061`).

## Related Documentation

- [Project README](../README.md)
- [Architecture](ARCHITECTURE.md)
- [Matter 1.6 & Google Home Guide](MATTER.md)
- [Recovery Plan](RECOVERY.md)
