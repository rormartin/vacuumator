# Recovery Plan

This document records the recovery plan for the Xiaomi Mi Robot Vacuum Gen1 (`rockrobo.vacuum.v1`). Keep all recovery assets offline in `backups/` (ignored by Git).

## Required Backups (`backups/`)

Store these items before making changes on the robot:

1. **Working Dustfab firmware package**: Keep the known-good Dustfab rooted firmware package (`.pkg` or installer `.tar.gz`) that works on this robot (Source: https://valetudo.cloud/pages/usage/upgrading/).
2. **SSH private key**: Keep the SSH private key that grants root access to the robot. Never commit keys to Git.
3. **Service binaries and system configs**: Keep the local backup created automatically by [replace-valetudo.sh](../scripts/replace-valetudo.sh) (`valetudo`, `valetudo.conf`, `valetudo_config.json`, `hosts`, `rc.local`, `motd`) and working `vacuumator` / `matter-service` binaries. See [Replacing Valetudo with Vacuumator](MIGRATION.md) for the rollback commands.
4. **Device identity files (optional offline copy)**: `/mnt/default/device.conf` and `/mnt/data/miio/device.token` contain the robot's local MiIO credentials. Never commit them to Git.

## Official Factory Reset Procedure

If SSH access is lost or the robot cannot recover via SSH, use the official Xiaomi/Roborock factory reset to restore the recovery partition:

1. Open the top cover of the robot.
2. Press and hold the **Home** button.
3. While holding the Home button, press the system **reset pinhole** with a pin or paperclip.
4. Keep holding the **Home** button until the robot announces that it is restoring factory settings.

Source: https://github.com/dgiese/dustcloud/wiki/Xiaomi-Vacuum-Robots-Factory-Reset

## Related Documentation

- [Replacing Valetudo with Vacuumator](MIGRATION.md)
- [Architecture](ARCHITECTURE.md)
- [Upstream Resources](RESOURCES.md)
