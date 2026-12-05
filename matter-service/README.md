# matter-service

Standalone Rust Matter 1.6 Robot Vacuum Cleaner (`0x0074`) daemon for the Xiaomi Mi Robot Vacuum Gen1 (`rockrobo.vacuum.v1`), powered by `rs-matter` and `miio-v1`.

## Quick Commands

```bash
# Check crate on host
cargo check

# Run locally in mock mode
cargo run -- --mock --store /tmp/vacuumator-matter-mock

# Build stripped ARMv7 static musl binary for the robot
cargo build --release --target armv7-unknown-linux-musleabihf
```

## Documentation

- [Matter 1.6 & Google Home Guide](../docs/MATTER.md) — Clusters, fan speed modes, pairing, IPv6 firewall, and 3-second mDNS beacon.
- [Development Guide](../docs/DEVELOPMENT.md) — Toolchain setup, CLI flags, and mock testing.
- [Architecture](../docs/ARCHITECTURE.md) — Full two-binary system design.
- [Replacing Valetudo with Vacuumator](../docs/MIGRATION.md) — Deployment to the robot.
