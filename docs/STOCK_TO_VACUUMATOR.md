# From Stock Xiaomi Mi Robot Vacuum Gen1 to Vacuumator

This guide walks through the full path from a stock Xiaomi Mi Robot Vacuum Gen1 (`rockrobo.vacuum.v1`) to a cloud-free Vacuumator installation with local Google Home Matter 1.6 control.

## Overview of Stages

1. **Prepare the robot and factory reset** (if needed for local OTA).
2. **Generate a rooted firmware package** with your SSH key.
3. **Flash the rooted firmware locally** with `valetudo-helper-miioota`.
4. **Replace Valetudo with Vacuumator** and verify zero Valetudo leftovers.
5. **Pair with Google Home** over local Matter 1.6.

---

## Stage 1: Verify Hardware and Reset (If Needed)

- Confirm your robot is a **Xiaomi Mi Robot Vacuum Gen1** (`rockrobo.vacuum.v1`, Allwinner R16 ARMv7, 512 MB RAM). See [RobotInfo](https://robotinfo.dev/detail_rockrobo.vacuum.v1_0.html) for hardware specifications.
- Newer stock `miio_client` firmware (`> 3.3.9`) blocks local unsigned OTA updates. If your robot has updated stock firmware, perform the official hardware factory reset first so it boots the older recovery firmware (see [Recovery Plan](RECOVERY.md#official-factory-reset-procedure) and [Dustcloud Factory Reset](https://github.com/dgiese/dustcloud/wiki/Xiaomi-Vacuum-Robots-Factory-Reset)).

## Stage 2: Generate a Rooted Firmware Image

1. Generate an SSH key pair on your workstation (or use Dustfab's key generator) and store the private key safely offline in `backups/` (ignored by Git).
2. Open **Dustfab** (https://fab.valetudo.cloud/) and build a rooted Gen1 (`rockrobo.vacuum.v1`) unsigned OTA `.pkg` image with your SSH public key.
   - Follow the official [Valetudo Roborock Installation Guide](https://valetudo.cloud/pages/installation/roborock/) for Gen1 details.
   - Offline alternative: You can also build Gen1 images locally with [zvldz/vacuum](https://github.com/zvldz/vacuum) (see [Upstream Resources](RESOURCES.md)).
3. Save the downloaded `.pkg` file and its `.md5` checksum offline in `backups/` (or `firmware/`).

## Stage 3: Flash Rooted Firmware Locally

1. Put the robot into Wi-Fi provisioning mode (press and hold **Power** and **Home** until the voice prompt confirms Wi-Fi reset).
2. Connect your workstation to the robot's temporary `rockrobo-vacuum-v1_miapXXXX` Wi-Fi access point.
3. Flash the `.pkg` locally using [valetudo-helper-miioota](https://github.com/Hypfer/valetudo-helper-miioota) following the [Valetudo Roborock Installation Guide](https://valetudo.cloud/pages/installation/roborock/).
4. Wait for the robot to finish updating and reboot (about 5–10 minutes).
5. Connect the robot to your 2.4 GHz home Wi-Fi and confirm root SSH access:
   ```bash
   ssh -i backups/ssh/robot.key -o HostKeyAlgorithms=+ssh-rsa -o PubkeyAcceptedAlgorithms=+ssh-rsa root@<ROBOT_IP>
   ```

> [!IMPORTANT]
> Dustfab installs the `/etc/hosts` cloud-block list and `/etc/rc.local` `iptables` DNAT rules that keep the robot offline from Xiaomi's cloud. Keep those rules intact during the next stage.

## Stage 4: Replace Valetudo with Vacuumator

You can deploy prebuilt binaries from [GitHub Releases](https://github.com/rormartin/vacuumator/releases/latest) (no Rust needed) or build from source:

- **Option A — Prebuilt GitHub Release (fastest)**:
  ```bash
  mkdir -p release-dist
  gh release download --repo rormartin/vacuumator --dir release-dist
  (cd release-dist && sha256sum -c SHA256SUMS.txt)
  scripts/replace-valetudo.sh \
    --host <ROBOT_IP> \
    --key backups/ssh/robot.key \
    --release-dir ./release-dist \
    --enable-matter-autostart
  ```
- **Option B — Build from source**: Install Rust with `armv7-unknown-linux-musleabihf` (see [Development Guide](DEVELOPMENT.md)) and run:
  ```bash
  scripts/replace-valetudo.sh \
    --host <ROBOT_IP> \
    --key backups/ssh/robot.key \
    --build \
    --enable-matter-autostart
  ```

See [Replacing Valetudo with Vacuumator](MIGRATION.md) for manual steps, audit details, and rollback commands.

## Stage 5: Open the Web UI and Pair with Google Home

1. Open `http://<ROBOT_IP>` in your browser to control the robot, view the live map, and configure schedules or settings.
2. Follow the [Matter 1.6 & Google Home Guide](MATTER.md) to scan the Matter QR code in **Settings & Info**, accept Google Home's uncertified test device prompt, and control the robot locally from Google Home.

## Related Documentation

- [Project README](../README.md)
- [Replacing Valetudo with Vacuumator](MIGRATION.md)
- [Matter 1.6 & Google Home Guide](MATTER.md)
- [Development Guide](DEVELOPMENT.md)
- [Recovery Plan](RECOVERY.md)
- [Upstream Resources](RESOURCES.md)
