# Vacuumator

Vacuumator is a local, cloud-free Rust control stack for the rooted Xiaomi Mi Robot Vacuum Gen1 (`rockrobo.vacuum.v1`). It replaces Node.js Valetudo with two static ARMv7 musl binaries (`vacuumator` and `matter-service`) that use under 2 MB RSS combined.

## Features

- **Zero cloud access**: Local MiIO Dummycloud (`UDP :8053`, `TCP :8053`) and FDS map receiver (`TCP :8079`) replace the Xiaomi cloud.
- **Embedded Web UI**: Mobile-responsive UI on port `80` with live `RRMap` canvas (zoom, pan, 90° rotate, loading indicator, auto-refresh), Spot & Zoned Clean, Go-To, Manual D-pad, Scheduled Runs, Cleaning History, Consumables, Voice Pack manager, Wi-Fi status & 2.4 GHz scan, in-app Software Updates, Settings, and Reboot.
- **Native Matter 1.6 RVC (`0x0074`)**: Direct local Google Home control with live status sync, Xiaomi fan speed names (`Quiet`, `Balanced`, `Turbo`, `Max`), QR pairing in the Web UI, and autostart on boot.
- **Low memory footprint**: ~1.8 MB combined RSS (~430 KB for `vacuumator` + ~1.4 MB for `matter-service`), compared to ~58 MB RSS for Valetudo.

## From Stock Robot to Vacuumator + Google Home

Follow the complete end-to-end guide in [From Stock Robot to Vacuumator](docs/STOCK_TO_VACUUMATOR.md):

1. **Reset (if needed)**: Perform a hardware factory reset if stock firmware blocks local OTA ([Recovery Plan](docs/RECOVERY.md)).
2. **Build rooted image**: Generate a rooted Gen1 `.pkg` with your SSH key via [Dustfab](https://fab.valetudo.cloud/) ([Valetudo Roborock Guide](https://valetudo.cloud/pages/installation/roborock/)).
3. **Flash locally**: Flash the `.pkg` over the robot's AP Wi-Fi using [valetudo-helper-miioota](https://github.com/Hypfer/valetudo-helper-miioota).
4. **Replace Valetudo**: Download the prebuilt ARMv7 binaries from [GitHub Releases](https://github.com/rormartin/vacuumator/releases/latest) (or build from source) and run [replace-valetudo.sh](scripts/replace-valetudo.sh) to install `vacuumator` + `matter-service`, remove all Valetudo files, and audit the robot ([Migration Guide](docs/MIGRATION.md)).
5. **Pair Google Home**: Open `http://<ROBOT_IP>` -> **Settings & Info** -> **Matter (Google Home)** and scan the QR code ([Matter Guide](docs/MATTER.md)).

## Repository Layout

- [miio-v1/](miio-v1/): MiIO AES-128-CBC codec, Dummycloud, local UDP RPC client, and `RRMap` parser.
- [vacuumator/](vacuumator/): Main static daemon, HTTP API, embedded Web UI, and `matter-service` supervisor.
- [matter-service/](matter-service/): Standalone Matter 1.6 Robot Vacuum Cleaner (`0x0074`) daemon using `rs-matter`.
- [scripts/](scripts/): Automated Valetudo replacement ([replace-valetudo.sh](scripts/replace-valetudo.sh)), audit ([verify-clean-robot.sh](scripts/verify-clean-robot.sh)), and Upstart unit ([vacuumator.conf](scripts/vacuumator.conf)).
- [docs/](docs/): Full project documentation.
- `backups/`: Local-only robot backups and SSH keys (ignored by Git).

## Documentation Index

| Document | Purpose |
| :--- | :--- |
| [docs/STOCK_TO_VACUUMATOR.md](docs/STOCK_TO_VACUUMATOR.md) | End-to-end guide from a stock Xiaomi Mi Robot Vacuum Gen1 to Vacuumator + Google Home. |
| [docs/SCREENSHOTS.md](docs/SCREENSHOTS.md) | Mobile Web UI screenshots gallery (Map, Menu, Manual Control, Schedules, Consumables, Settings & Matter). |
| [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) | Two-binary architecture, MiIO V1 protocol, Web UI, Upstart, and RAM budget. |
| [docs/MIGRATION.md](docs/MIGRATION.md) | Automated and manual replacement of Valetudo, verification, and rollback. |
| [docs/MATTER.md](docs/MATTER.md) | Matter 1.6 RVC (`0x0074`) setup, Google Home pairing, IPv6 firewall, and mDNS beacon. |
| [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md) | Local builds, unit tests, `--mock` mode, CLI flags, and ARMv7 cross-compilation. |
| [docs/RECOVERY.md](docs/RECOVERY.md) | Offline backups and Xiaomi hardware factory reset procedure. |
| [docs/RESOURCES.md](docs/RESOURCES.md) | Pinned upstream reference repositories and source links. |
| [docs/OPEN_QUESTIONS.md](docs/OPEN_QUESTIONS.md) | Remaining future enhancements and open items. |
| [matter-service/README.md](matter-service/README.md) | Quickstart for the standalone `matter-service` crate. |

## Acknowledgments & Reference Projects

Vacuumator stands on the shoulders of many open-source projects and hardware researchers. Thank you to all authors and contributors of the following projects for making this repository possible:

- **[Valetudo](https://github.com/Hypfer/Valetudo)** (by Hypfer) and **[Dustfab](https://fab.valetudo.cloud/)**: Essential reference for Xiaomi/Roborock V1 MiIO protocol, `RRMap` parsing, Dummycloud behavior, and rooted firmware generation.
- **[valetudo-helper-miioota](https://github.com/Hypfer/valetudo-helper-miioota)** and **[valetudo-helper-voicepacks](https://github.com/Hypfer/valetudo-helper-voicepacks)**: Local OTA flashing and voice pack tooling for Roborock robots.
- **[rs-matter](https://github.com/project-chip/rs-matter)** (Project CHIP): Pure-Rust Matter 1.6 implementation that powers `matter-service` in under 1.5 MB RAM.
- **[connectedhomeip](https://github.com/project-chip/connectedhomeip)** (Project CHIP): Official Matter specification and C++ SDK reference.
- **[dustcloud](https://github.com/dgiese/dustcloud)** (by dgiese): Pioneering Xiaomi vacuum rooting research, factory reset documentation, and protocol notes.
- **[zvldz/vacuum](https://github.com/zvldz/vacuum)**: Gen1/Gen2 firmware builder and image history resources.
- **[matterbridge-valetudo](https://github.com/JGtHb/matterbridge-valetudo)** and **[matterbridge](https://github.com/Luligu/matterbridge)**: Reference mappings for Matter Robot Vacuum Cleaner (`0x0074`) clusters.
- **[Valetudo-plus](https://github.com/Algid/Valetudo-plus)** and **[local_roborock_server](https://github.com/Python-roborock/local_roborock_server)**: Additional reference implementations for custom builds and local Roborock communication.
- **[RobotInfo](https://robotinfo.dev/detail_rockrobo.vacuum.v1_0.html)**: Detailed hardware and software documentation for `rockrobo.vacuum.v1`.

See [docs/RESOURCES.md](docs/RESOURCES.md) for pinned commit hashes and verified documentation links.

## Contributing & Releases

Direct pushes to `master` are blocked by branch protection. Submit all changes through Pull Requests:

1. **Create a branch** from `master` (for example, `feat/<name>`, `fix/<name>`, or `docs/<name>`).
2. **Test locally** before opening a PR (see [Development Guide](docs/DEVELOPMENT.md)):
   ```bash
   cargo test
   (cd matter-service && cargo check)
   ```
3. **Open a Pull Request** targeting `master`. The [CI workflow](.github/workflows/ci.yml) runs `test-and-lint` (unit tests, `matter-service` check, script syntax, and Markdown links) and `build-armv7` (static ARMv7 musl builds). Both checks must pass and your branch must be up to date with `master` before merging.
4. **Automated Releases**: Every merge into `master` triggers the [Release workflow](.github/workflows/release.yml). It runs tests, cross-compiles `vacuumator-armv7-musl` and `matter-service-armv7-musl`, generates `SHA256SUMS.txt` and an all-in-one `vacuumator-vX.Y.Z-armv7.tar.gz` bundle for in-app updates, and publishes a GitHub Release:
   - Bump `version` in [vacuumator/Cargo.toml](vacuumator/Cargo.toml) before merging to publish a specific minor or major version (for example, `v0.2.0`).
   - Otherwise, the workflow auto-increments the patch version from the latest `vX.Y.Z` tag (for example, `v0.1.0` -> `v0.1.1`).

## License

This project is licensed under the [MIT License](LICENSE).
