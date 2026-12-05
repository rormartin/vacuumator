# Replacing Valetudo with Vacuumator

This document describes the full process to replace Valetudo with Vacuumator on a rooted Xiaomi Mi Robot Vacuum Gen1 (`rockrobo.vacuum.v1`). After this process, zero Valetudo files, processes, or configuration references remain on the device.

## What Changes on the Robot

| Item | Action | Reason |
| :--- | :--- | :--- |
| `/usr/local/bin/valetudo` | Remove | Replaced by `/usr/local/bin/vacuumator` (711 KB) and `/usr/local/bin/matter-service` (2.2 MB). |
| `/etc/init/valetudo.conf` | Remove | Replaced by `/etc/init/vacuumator.conf`. |
| `/mnt/data/valetudo*` | Remove | Old Valetudo configuration and temporary backups are not needed. |
| `/var/log/upstart/valetudo*`, `/tmp/valetudo*` | Remove | Remove legacy Valetudo logs. |
| `/etc/hosts` | Keep rules, rename header | Keep all Xiaomi/Roborock cloud-blocking entries; rename `### VALETUDO HOSTS` to `### VACUUMATOR CLOUD BLOCK HOSTS`. |
| `/etc/rc.local` | Keep rules, rename header | Keep all `iptables`/`ip6tables` DNAT rules for `127.0.0.1:8053`; rename `### VALETUDO RC.LOCAL` to `### VACUUMATOR RC.LOCAL`. |
| `/etc/motd` | Rename line | Replace the Dustfab Valetudo URL line with `Vacuumator (local cloud-free firmware)`. |

> [!CAUTION]
> Do not delete the host entries in `/etc/hosts` or the `iptables` rules in `/etc/rc.local`. Vacuumator uses those local DNAT rules on `127.0.0.1:8053` to block Xiaomi cloud access and keep `miio_client` stable.

## Prerequisites

1. A rooted Xiaomi Mi Robot Vacuum Gen1 with SSH root access.
2. Your SSH private key (for example, `backups/ssh/dustfab-vacuumator.key`).
3. Rust with the `armv7-unknown-linux-musleabihf` target installed on your workstation.

## Automated Migration (Recommended)

Use [replace-valetudo.sh](../scripts/replace-valetudo.sh) to build, back up, deploy, clean, and verify the robot in one command.

1. Run a dry run first to review the planned actions:
   ```bash
   scripts/replace-valetudo.sh --host <ROBOT_IP> --key backups/ssh/dustfab-vacuumator.key --dry-run
   ```
2. Run the full migration (add `--build` if you have not built the ARMv7 binaries yet, and `--enable-matter-autostart` to start Matter on boot):
   ```bash
   scripts/replace-valetudo.sh \
     --host <ROBOT_IP> \
     --key backups/ssh/dustfab-vacuumator.key \
     --build \
     --enable-matter-autostart
   ```

The script automatically saves a local backup of any existing Valetudo files under `backups/valetudo-backup-<timestamp>/` before it removes them from the robot.

## Manual Migration Procedure

Use these steps if you want to run the migration manually.

1. Build the ARMv7 static musl binaries on your workstation:
   ```bash
   cargo build --release --target armv7-unknown-linux-musleabihf -p vacuumator
   (cd matter-service && cargo build --release --target armv7-unknown-linux-musleabihf)
   ```
2. Back up Valetudo files from the robot to your workstation:
   ```bash
   mkdir -p backups/valetudo-manual
   SSH="ssh -i backups/ssh/dustfab-vacuumator.key -o HostKeyAlgorithms=+ssh-rsa -o PubkeyAcceptedAlgorithms=+ssh-rsa root@<ROBOT_IP>"
   $SSH "cat /usr/local/bin/valetudo" > backups/valetudo-manual/valetudo
   $SSH "cat /etc/init/valetudo.conf" > backups/valetudo-manual/valetudo.conf
   $SSH "cat /mnt/data/valetudo_config.json" > backups/valetudo-manual/valetudo_config.json
   ```
3. Stop Valetudo on the robot:
   ```bash
   $SSH "stop valetudo || true; killall valetudo || true"
   ```
4. Upload the new binaries and [vacuumator.conf](../scripts/vacuumator.conf):
   ```bash
   $SSH "cat > /usr/local/bin/vacuumator && chmod 0755 /usr/local/bin/vacuumator" < target/armv7-unknown-linux-musleabihf/release/vacuumator
   $SSH "cat > /usr/local/bin/matter-service && chmod 0755 /usr/local/bin/matter-service" < matter-service/target/armv7-unknown-linux-musleabihf/release/matter-service
   $SSH "cat > /etc/init/vacuumator.conf && chmod 0644 /etc/init/vacuumator.conf" < scripts/vacuumator.conf
   $SSH "mkdir -p /mnt/data/vacuumator-matter"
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
scripts/verify-clean-robot.sh --host <ROBOT_IP> --key backups/ssh/dustfab-vacuumator.key
```

The audit confirms six checks:
1. Zero files matching `*valetudo*` exist in `/etc`, `/usr/local`, `/mnt/data`, `/opt`, `/root`, `/var`, or `/tmp`.
2. Zero references to `valetudo` exist in `/etc/`.
3. Zero `valetudo` processes run.
4. Upstart reports `vacuumator start/running`.
5. `http://127.0.0.1/api/status` responds on the robot.
6. Local `iptables` NAT rules for `127.0.0.1:8053` remain active.

## Rollback to Valetudo

To restore Valetudo from a local backup directory (for example, `backups/valetudo-backup-<timestamp>`):

```bash
SSH="ssh -i backups/ssh/dustfab-vacuumator.key -o HostKeyAlgorithms=+ssh-rsa -o PubkeyAcceptedAlgorithms=+ssh-rsa root@<ROBOT_IP>"
$SSH "stop vacuumator || true; killall matter-service vacuumator || true; rm -f /etc/init/vacuumator.conf"
$SSH "cat > /usr/local/bin/valetudo && chmod 0755 /usr/local/bin/valetudo" < backups/valetudo-backup-<timestamp>/valetudo
$SSH "cat > /etc/init/valetudo.conf && chmod 0644 /etc/init/valetudo.conf" < backups/valetudo-backup-<timestamp>/valetudo.conf
$SSH "cat > /mnt/data/valetudo_config.json" < backups/valetudo-backup-<timestamp>/valetudo_config.json
$SSH "initctl reload-configuration && start valetudo"
```
