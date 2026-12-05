# Resources and Upstream References

This document records all upstream repositories, verified documentation links, and firmware sources referenced during the development of Vacuumator.

## Upstream Reference Projects

| Project | Repository URL | Reference Commit | Role |
| :--- | :--- | :--- | :--- |
| `Valetudo` | https://github.com/Hypfer/Valetudo | `08162e53081682d56c9e1b053a2df6e579851f9e` | Reference for MiIO V1 protocol, `RRMap`, and Dummycloud behavior |
| `valetudo-helper-miioota` | https://github.com/Hypfer/valetudo-helper-miioota | `546e9b4ee4d9b7e76378e9b3e82eaeba97adec73` | Local OTA firmware flashing helper |
| `valetudo-helper-voicepacks` | https://github.com/Hypfer/valetudo-helper-voicepacks | `52e0bc7b0fb1d38ae34d86be66172d2993d4f04e` | Voice pack tool for Roborock robots |
| `dustcloud` | https://github.com/dgiese/dustcloud | `9f4b672353f73eea94591c70f76b4bedad233c8e` | Legacy imagebuilder and factory reset docs |
| `vacuum` | https://github.com/zvldz/vacuum | `0f4580dd2959f7703e7f1b1326e941ec531c6e22` | Gen1 and Gen2 firmware builder |
| `rs-matter` | https://github.com/project-chip/rs-matter | `90e078a2bd1c4c9293e95248ae1bd6ad0afd3985` | Active pure-Rust Matter 1.6 Cargo dependency for `matter-service` |
| `connectedhomeip` | https://github.com/project-chip/connectedhomeip | `51d8071877c9faced75375fd6c56c0bd40ccc3ba` | Official C++ Matter SDK specification reference |
| `matterbridge-valetudo` | https://github.com/JGtHb/matterbridge-valetudo | `2900378510c234f249a4e849e2494391c5008455` | Reference mapping for Matter RVC clusters |
| `matterbridge` | https://github.com/Luligu/matterbridge | `d8053bb31a25d8e87420ac203fcb04f947feaaf7` | Reference Matter bridge framework |
| `Valetudo-plus` | https://github.com/Algid/Valetudo-plus | `17a09001b8879cc972c259a520be7ec5f95d2ed7` | Example Valetudo fork with custom build targets |
| `local_roborock_server` | https://github.com/Python-roborock/local_roborock_server | `e8d18ce91a677751dec233e498dec79006d67fd7` | Reference only (targets newer Roborock models) |

## External Hosted Service

- **Dustfab** (https://fab.valetudo.cloud/): Hosted firmware builder service used to build the initial rooted Gen1 OTA `.pkg` image with your SSH key.

## Firmware Image Sources (Manual Download Only)

Do not commit `.pkg` firmware files to Git. Store them locally in `firmware/` or `backups/` (ignored by Git).

- **Dustfab (rooted OTA and installer packages)**: https://fab.valetudo.cloud/
- **Prebuilt Gen1 images and firmware history** (`zvldz/vacuum`): https://vacuumz.net/download/gen1/ and https://raw.githubusercontent.com/zvldz/vacuum/master/history.html

## Verified Documentation Summaries

### 1. Valetudo Roborock Installation
- **Source**: https://valetudo.cloud/pages/installation/roborock/
- **Summary**:
  - Xiaomi V1 robots made before 2020-03 support local OTA rooting via `valetudo-helper-miioota` with an unsigned `.pkg` image from Dustfab.
  - Newer `miio_client` versions (`> 3.3.9`) block local OTA, so a full hardware factory reset is required first.
  - After initial rooting, firmware updates use the Installer tarball (`install_a.sh` / `install_b.sh`) over SSH in `/mnt/data`.

### 2. Valetudo Upgrading
- **Source**: https://valetudo.cloud/pages/usage/upgrading/
- **Summary**:
  - For V1, S5, and S6, manual firmware upgrades alternate between system partitions A and B with `install_b.sh` and `install_a.sh`.
  - Upstream docs mention `/etc/init/S11valetudo stop` on SysV systems; Xiaomi V1 Dustfab uses Upstart (`valetudo` / `vacuumator` in `/etc/init/`).

### 3. RobotInfo: `rockrobo.vacuum.v1`
- **Source**: https://robotinfo.dev/detail_rockrobo.vacuum.v1_0.html
- **Summary**:
  - Model: Xiaomi Mi Robot Vacuum Cleaner (OEM: Roborock, codename: `ruby`, Q3/2016, EOL).
  - Hardware: Allwinner R16 (quad-core ARMv7), 512 MB RAM, 4 GB eMMC, STM32F103VCT6 MCU, Realtek RTL8189ETV Wi-Fi.
  - Software: Ubuntu 14.04 userland, Linux kernel 3.4.39.
  - OpenSSH on modern hosts requires `-o HostKeyAlgorithms=+ssh-rsa -o PubkeyAcceptedAlgorithms=+ssh-rsa`.

### 4. Dustcloud Factory Reset
- **Source**: https://github.com/dgiese/dustcloud/wiki/Xiaomi-Vacuum-Robots-Factory-Reset
- **Summary**:
  - Open the top cover, press and hold the **Home** button, press the system reset pinhole, and hold **Home** until the voice prompt announces factory restore.

### 5. Google Home Supported Matter Device Types (RVC)
- **Source**: https://developers.home.google.com/matter/supported-devices
- **Summary**:
  - Google Home supports the **Robot Vacuum Cleaner** Matter device type (`0x0074`).
  - Listed clusters: **RVC Run Mode** (`0x0054`), **RVC Clean Mode** (`0x0055`), and **RVC Operational State** (`0x0061`).

## Related Documentation

- [Project README](../README.md)
- [From Stock Robot to Vacuumator](STOCK_TO_VACUUMATOR.md)
- [Architecture](ARCHITECTURE.md)
- [Matter 1.6 & Google Home Guide](MATTER.md)
- [Recovery Plan](RECOVERY.md)
