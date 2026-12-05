# Xiaomi V1 Local Control Workspace (`vacuumator`)

This workspace contains a lightweight native Rust replacement for Valetudo on the Xiaomi Mi Robot Vacuum Gen1 (`rockrobo.vacuum.v1`), plus documentation and a future Matter RVC service scaffold.

## Directory Layout

- `miio-v1/`: Pure-Rust MiIO packet codec, `Dummycloud` UDP server (`127.0.0.1:8053`), and local RPC client (`127.0.0.1:54321`).
- `vacuumator/`: Single static Rust daemon with a minimal embedded web UI, `/gslb` + FDS map upload companion routes, and `--mock` PC testing mode (MQTT out of scope).
- `matter-service/`: Phase 2 Rust scaffold for Matter RVC (`rs-matter`).
- `docs/`: Architecture, pinned upstream resources, recovery plan, and open questions.
- `vendor/`: Shallow-cloned upstream repositories (ignored by Git).
- `firmware/`: Ignored by Git. Store downloaded `.pkg` firmware images here.
- `backups/`: Ignored by Git. Store working Dustfab packages, SSH keys, and robot binaries here.

## Local Testing (No Robot Required)

Run unit tests:
```sh
cargo test
```

Run the embedded web UI locally in mock mode:
```sh
cargo run -p vacuumator -- --mock --listen 127.0.0.1:8080
```

Build the stripped static ARMv7 musl binary for Xiaomi V1:
```sh
cargo build --release -p vacuumator --target armv7-unknown-linux-musleabihf
```
