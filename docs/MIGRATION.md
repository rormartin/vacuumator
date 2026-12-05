# Replacing Valetudo with Vacuumator

This document describes the full process to replace Valetudo with Vacuumator on a rooted Xiaomi Mi Robot Vacuum Gen1 (`rockrobo.vacuum.v1`). After this process, zero Valetudo files, processes, or configuration references remain on the device.

## What Changes on the Robot

| Item | Action | Reason |
| :--- | :--- | :--- |
| `/usr/local/bin/valetudo` | Remove | Replaced by `/usr/local/bin/vacuumator` (~1.7 MB) and `/usr/local/bin/matter-service` (~2.2 MB). |
| `/etc/init/valetudo.conf` | Remove | Replaced by `/etc/init/vacuumator.conf`. |
| `/mnt/data/valetudo*` | Remove | Old Valetudo configuration and temporary backups are not needed. |
| `/var/log/upstart/valetudo*`, `/tmp/valetudo*` | Remove | Remove legacy Valetudo logs. |
| `/etc/hosts` | Keep rules, rename header | Keep all Xiaomi/Roborock cloud-blocking entries; rename `### VALETUDO HOSTS` to `### VACUUMATOR CLOUD BLOCK HOSTS`. |
| `/etc/rc.local` | Keep rules, rename header | Keep all `iptables`/`ip6tables` DNAT and REJECT rules for `127.0.0.1:8053`; rename `### VALETUDO RC.LOCAL` to `### VACUUMATOR RC.LOCAL`. |
| `/etc/motd` | Rename line | Replace the Dustfab Valetudo URL line with `Vacuumator (local cloud-free firmware)`. |

> [!CAUTION]
> Do not delete the host entries in `/etc/hosts` or the `iptables`/`ip6tables` rules in `/etc/rc.local`. Vacuumator uses those local DNAT rules on `127.0.0.1:8053` to block Xiaomi cloud access and keep `miio_client` stable.

## Prerequisites

1. A rooted Xiaomi Mi Robot Vacuum Gen1 with SSH root access.
2. Your SSH private key (for example, `backups/ssh/robot.key`).
3. Either:
   - Prebuilt ARMv7 binaries from [GitHub Releases](https://github.com/rormartin/vacuumator/releases/latest) (no Rust toolchain required), or
   - Rust with the `armv7-unknown-linux-musleabihf` target installed on your workstation to build from source (see [Development Guide](DEVELOPMENT.md)).

## Deploying Prebuilt Release Artifacts (No Rust Required)

Every release on [GitHub Releases](https://github.com/rormartin/vacuumator/releases) publishes:
- `vacuumator-vX.Y.Z-armv7.tar.gz` (all-in-one bundle for in-app updates)
- `vacuumator-armv7-musl`
- `matter-service-armv7-musl`
- `vacuumator.conf`
- `SHA256SUMS.txt`

> [!TIP]
> Once Vacuumator is installed, you can update future releases directly from the Web UI (**Settings & Info → Software Updates**) using either one-click **Update Now** or offline `.tar.gz` upload. Both methods verify `SHA256SUMS.txt` and ARMv7 ELF headers before replacing binaries.

1. Download the latest release assets into a local folder and verify their SHA-256 checksums:
   ```bash
   mkdir -p release-dist && cd release-dist
   gh release download --repo rormartin/vacuumator
   sha256sum -c SHA256SUMS.txt
   cd ..
   ```
   (Or download the four files manually from https://github.com/rormartin/vacuumator/releases/latest into `release-dist/`.)
2. Run [replace-valetudo.sh](../scripts/replace-valetudo.sh) with `--release-dir`:
   ```bash
   scripts/replace-valetudo.sh \
     --host <ROBOT_IP> \
     --key backups/ssh/robot.key \
     --release-dir ./release-dist \
     --enable-matter-autostart
   ```

## Automated Migration from Source

Use [replace-valetudo.sh](../scripts/replace-valetudo.sh) to build, back up, deploy, clean, and verify the robot in one command.

1. Run a dry run first to review the planned actions:
   ```bash
   scripts/replace-valetudo.sh --host <ROBOT_IP> --key backups/ssh/robot.key --dry-run
   ```
2. Run the full migration (add `--build` if you have not built the ARMv7 binaries yet, and `--enable-matter-autostart` to start Matter on boot):
   ```bash
   scripts/replace-valetudo.sh \
     --host <ROBOT_IP> \
     --key backups/ssh/robot.key \
     --build \
     --enable-matter-autostart
   ```

The script saves a local backup of any existing Valetudo and system files under `backups/valetudo-backup-<timestamp>/` before it removes them from the robot.

## Manual Migration Procedure

Use these steps if you want to run the migration manually.

1. Build the ARMv7 static musl binaries on your workstation:
   ```bash
   cargo build --release --target armv7-unknown-linux-musleabihf -p vacuumator
   (cd matter-service && cargo build --release --target armv7-unknown-linux-musleabihf)
   ```
2. Back up Valetudo and system files from the robot to your workstation:
   ```bash
   mkdir -p backups/valetudo-manual
   SSH="ssh -i backups/ssh/robot.key -o HostKeyAlgorithms=+ssh-rsa -o PubkeyAcceptedAlgorithms=+ssh-rsa root@<ROBOT_IP>"
   for f in /usr/local/bin/valetudo /etc/init/valetudo.conf /mnt/data/valetudo_config.json /etc/hosts /etc/rc.local /etc/motd; do
     $SSH "test -f '$f' && cat '$f'" > "backups/valetudo-manual/$(basename "$f")" || true
   done
   ```
3. Stop existing services on the robot:
   ```bash
   $SSH "stop valetudo || true; stop vacuumator || true; killall valetudo matter-service vacuumator || true"
   ```
4. Upload the new binaries and [vacuumator.conf](../scripts/vacuumator.conf):
   ```bash
   $SSH "cat > /usr/local/bin/vacuumator && chmod 0755 /usr/local/bin/vacuumator" < target/armv7-unknown-linux-musleabihf/release/vacuumator
   $SSH "cat > /usr/local/bin/matter-service && chmod 0755 /usr/local/bin/matter-service" < matter-service/target/armv7-unknown-linux-musleabihf/release/matter-service
   $SSH "cat > /etc/init/vacuumator.conf && chmod 0644 /etc/init/vacuumator.conf" < scripts/vacuumator.conf
   $SSH "mkdir -p /mnt/data/vacuumator-matter && touch /mnt/data/vacuumator-matter/autostart"
   ```
5. Remove all Valetudo files and rename legacy comment headers on the robot:
   ```bash
   $SSH "rm -f /etc/init/valetudo.conf /usr/local/bin/valetudo /var/log/upstart/valetudo* && rm -rf /mnt/data/valetudo* /tmp/valetudo*"
   $SSH "sed -i 's/### VALETUDO HOSTS/### VACUUMATOR CLOUD BLOCK HOSTS/g' /etc/hosts"
   $SSH "sed -i 's/### VALETUDO RC.LOCAL/### VACUUMATOR RC.LOCAL/g' /etc/rc.local"
   $SSH "sed -i 's|Built by Dustfab (https://fab.valetudo.cloud/)|Vacuumator (local cloud-free firmware)|g' /etc/motd"
   ```
6. Reload Upstart and start Vacuumator:
   ```bash
   $SSH "initctl reload-configuration && start vacuumator && status vacuumator"
   ```

## Verification

Run [verify-clean-robot.sh](../scripts/verify-clean-robot.sh) at any time to confirm that zero Valetudo traces exist and Vacuumator is healthy:

```bash
scripts/verify-clean-robot.sh --host <ROBOT_IP> --key backups/ssh/robot.key
```

The audit confirms:
1. Zero files matching `*valetudo*` exist in `/etc`, `/usr/local`, `/mnt/data`, `/opt`, `/root`, `/var`, or `/tmp`.
2. Zero references to `valetudo` exist in `/etc/`.
3. Zero `valetudo` processes run.
4. Upstart reports `vacuumator start/running`.
5. `http://127.0.0.1/api/status` responds on the robot.
6. Local `iptables` NAT rules for `127.0.0.1:8053` remain active.
7. When `/mnt/data/vacuumator-matter/autostart` exists, `matter-service` runs cleanly (not zombie `Z`) and prints a memory summary.

After verification, open `http://<ROBOT_IP>` and follow the [Matter 1.6 & Google Home Guide](MATTER.md) to pair with Google Home.

## Rollback to Valetudo

To restore Valetudo from a local backup directory (for example, `backups/valetudo-backup-<timestamp>`):

```bash
BACKUP="backups/valetudo-backup-<timestamp>"
SSH="ssh -i backups/ssh/robot.key -o HostKeyAlgorithms=+ssh-rsa -o PubkeyAcceptedAlgorithms=+ssh-rsa root@<ROBOT_IP>"
$SSH "stop vacuumator || true; killall matter-service vacuumator || true; rm -f /etc/init/vacuumator.conf /usr/local/bin/vacuumator /usr/local/bin/matter-service"
$SSH "cat > /usr/local/bin/valetudo && chmod 0755 /usr/local/bin/valetudo" < "$BACKUP/valetudo"
$SSH "cat > /etc/init/valetudo.conf && chmod 0644 /etc/init/valetudo.conf" < "$BACKUP/valetudo.conf"
$SSH "cat > /mnt/data/valetudo_config.json" < "$BACKUP/valetudo_config.json"
$SSH "cat > /etc/hosts" < "$BACKUP/hosts"
$SSH "cat > /etc/rc.local && chmod 0755 /etc/rc.local" < "$BACKUP/rc.local"
$SSH "cat > /etc/motd" < "$BACKUP/motd"
$SSH "initctl reload-configuration && start valetudo"
```

## Related Documentation

- [From Stock Robot to Vacuumator](STOCK_TO_VACUUMATOR.md)
- [Architecture](ARCHITECTURE.md)
- [Matter 1.6 & Google Home Guide](MATTER.md)
- [Development Guide](DEVELOPMENT.md)
- [Recovery Plan](RECOVERY.md)
