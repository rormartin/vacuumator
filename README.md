# Vacuumator

Vacuumator is a local, cloud-free Rust control stack for the rooted Xiaomi Mi Robot Vacuum Gen1 (`rockrobo.vacuum.v1`). It replaces Node.js Valetudo with two static ARMv7 musl binaries (`vacuumator` and `matter-service`) that use under 2 MB RSS combined.

## Features

- **Zero cloud access**: Local MiIO Dummycloud (`UDP :8053`, `TCP :8053`) and FDS map receiver (`TCP :8079`) replace the Xiaomi cloud.
- **Embedded Web UI**: Mobile-responsive UI on port `80` with live `RRMap` canvas, auto-refresh, Go-To, Zoned Clean, Manual D-pad, Scheduled Runs, Consumables, Settings, and 2.4 GHz Wi-Fi configuration.
- **Native Matter 1.6 RVC (`0x0074`)**: Direct local Google Home control with live status sync, QR pairing in the Web UI, and autostart on boot.
- **Low memory footprint**: ~1.8 MB combined RSS (~430 KB for `vacuumator` + ~1.4 MB for `matter-service`), compared to ~58 MB RSS for Valetudo.

## Repository Layout

- [miio-v1/](miio-v1/): MiIO AES-128-CBC codec, Dummycloud, local UDP RPC client, and `RRMap` parser.
- [vacuumator/](vacuumator/): Main static daemon, HTTP API, embedded Web UI, and `matter-service` supervisor.
- [matter-service/](matter-service/): Standalone Matter 1.6 Robot Vacuum Cleaner (`0x0074`) daemon using `rs-matter`.
- [scripts/](scripts/): Automated Valetudo replacement ([replace-valetudo.sh](scripts/replace-valetudo.sh)), audit ([verify-clean-robot.sh](scripts/verify-clean-robot.sh)), and Upstart unit ([vacuumator.conf](scripts/vacuumator.conf)).
- [docs/](docs/): Architecture, migration, Matter setup, development, recovery, and upstream references.
- `vendor/`, `backups/`: Local-only upstream reference repos and robot backups (ignored by Git).

## Quickstart

1. **Test on your PC in mock mode**: See [Development Guide](docs/DEVELOPMENT.md).
2. **Replace Valetudo on your robot**: Run [replace-valetudo.sh](scripts/replace-valetudo.sh) as documented in [Replacing Valetudo with Vacuumator](docs/MIGRATION.md).
3. **Pair with Google Home**: Follow [Matter 1.6 & Google Home Guide](docs/MATTER.md).

## Documentation Index

| Document | Purpose |
| :--- | :--- |
| [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) | Two-binary architecture, MiIO V1 protocol, Web UI, Upstart, and RAM budget. |
| [docs/MIGRATION.md](docs/MIGRATION.md) | Automated and manual replacement of Valetudo, verification, and rollback. |
| [docs/MATTER.md](docs/MATTER.md) | Matter 1.6 RVC (`0x0074`) setup, Google Home pairing, IPv6 firewall, and mDNS beacon. |
| [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md) | Local builds, unit tests, `--mock` mode, CLI flags, and ARMv7 cross-compilation. |
| [docs/RECOVERY.md](docs/RECOVERY.md) | Offline backups and Xiaomi hardware factory reset procedure. |
| [docs/RESOURCES.md](docs/RESOURCES.md) | Pinned upstream reference repositories and source links. |
| [docs/OPEN_QUESTIONS.md](docs/OPEN_QUESTIONS.md) | Remaining future enhancements and open items. |
| [matter-service/README.md](matter-service/README.md) | Quickstart for the standalone `matter-service` crate. |
