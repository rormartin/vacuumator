# Xiaomi V1 Local Control Workspace

This workspace holds local setup, upstream sources, documentation, and a Rust Matter service scaffold for the Xiaomi Mi Robot Vacuum Gen1 (`rockrobo.vacuum.v1`).

## Directory Layout

- `docs/`: Architecture, resource links, recovery plan, and open questions.
- `vendor/`: Cloned upstream repositories pinned to verified commits.
- `firmware/`: Ignored by Git. Store downloaded `.pkg` firmware images here.
- `backups/`: Ignored by Git. Store working Dustfab packages, SSH keys, and robot binaries here.
- `matter-service/`: Rust scaffold for a local Matter service.
- `scripts/`: Helper scripts for local development.

## Safety Rules

- Do not flash, SSH into, or send network traffic to the robot from this setup workspace.
- Do not commit secrets, SSH private keys, tokens, or firmware `.pkg` files.
- Keep your working Dustfab package and SSH private key in `backups/`.
