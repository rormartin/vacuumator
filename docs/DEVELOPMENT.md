# Development Guide

This guide explains how to build, test, and run Vacuumator and `matter-service` on your workstation and cross-compile them for the Xiaomi Mi Robot Vacuum Gen1.

## Prerequisites

- Rust `>= 1.92` via `rustup` (`$HOME/.cargo/bin` in `PATH`).
- ARMv7 musl target installed:
  ```bash
  rustup target add armv7-unknown-linux-musleabihf
  ```
- Bundled `rust-lld` links static ARMv7 musl binaries via `.cargo/config.toml` and `matter-service/.cargo/config.toml` with no extra cross-compiler packages.

## Workspace Layout

- Root workspace ([Cargo.toml](../Cargo.toml)): Contains `miio-v1` and `vacuumator`.
- Standalone crate ([matter-service/Cargo.toml](../matter-service/Cargo.toml)): Excluded from the root workspace so it maintains its own release profile and pinned `rs-matter` Git dependency.

## Running Unit Tests

Run all `miio-v1` unit tests and check `matter-service`:

```bash
cargo test
(cd matter-service && cargo check)
```

## Local PC Testing (`--mock` Mode)

You can test the full Web UI and Matter service on your PC without a physical robot:

```bash
# Terminal 1: build matter-service once so vacuumator auto-detects it in --mock mode
(cd matter-service && cargo build)

# Run vacuumator in mock mode on http://127.0.0.1:8080
cargo run -p vacuumator -- --mock --listen 127.0.0.1:8080
```

You can also run `matter-service` directly in mock mode:

```bash
(cd matter-service && cargo run -- --mock --store /tmp/vacuumator-matter-mock)
```

## CLI Flags

### `vacuumator`
- `--mock`: Run against an in-memory mock robot.
- `--listen <ADDR:PORT>`: HTTP listen address (default `0.0.0.0:80`).
- `--fds <ADDR:PORT>`: Local FDS map upload listener (default `127.0.0.1:8079`).
- `--gslb <ADDR:PORT>`: Local TCP `/gslb` listener (default `127.0.0.1:8053`).
- `--dummycloud <ADDR:PORT>`: Local UDP Dummycloud listener (default `127.0.0.1:8053`).
- `--matter-bin <PATH>`: Path to `matter-service` binary (default `/usr/local/bin/matter-service`).
- `--matter-store <DIR>`: Matter persistence directory (default `/mnt/data/vacuumator-matter`).
- `--device-conf <PATH>`, `--device-token <PATH>`: Override MiIO device files.

### `matter-service`
- `--mock`: Run against an in-memory mock robot.
- `--store <DIR>`: Matter persistence directory (`comm.json`, `status.json`, fabrics).
- `--device-conf <PATH>`, `--device-token <PATH>`: Override MiIO device files.

## Building ARMv7 Release Binaries

```bash
cargo build --release --target armv7-unknown-linux-musleabihf -p vacuumator
(cd matter-service && cargo build --release --target armv7-unknown-linux-musleabihf)
```

Outputs:
- `target/armv7-unknown-linux-musleabihf/release/vacuumator`
- `matter-service/target/armv7-unknown-linux-musleabihf/release/matter-service`

## Related Documentation

- [Architecture](ARCHITECTURE.md)
- [Replacing Valetudo with Vacuumator](MIGRATION.md)
- [Matter 1.6 & Google Home Guide](MATTER.md)
- [matter-service Crate README](../matter-service/README.md)
