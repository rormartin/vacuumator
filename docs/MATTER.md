# Matter 1.6 & Google Home Guide

This guide covers the native Rust Matter 1.6 Robot Vacuum Cleaner (`0x0074`) service (`matter-service`) and Google Home pairing.

## Implemented Matter Clusters

Endpoint `1` exposes device type `0x0074` (`DEV_TYPE_ROBOTIC_VACUUM_CLEANER`) with:

- **Descriptor** (`0x001D`) and **Identify** (`0x0003`)
- **`RvcRunMode`** (`0x0054`): `Idle` (1) and `Cleaning` (2). Required by Matter RVC for Start and Stop controls in Google Home.
- **`RvcCleanMode`** (`0x0055`): Maps Xiaomi Gen1 fan speeds using distinct `ModeTag` sets:
  - **Whisper** (`1%`)
  - **Quiet** (`38%`)
  - **Balanced** (`60%`)
  - **Turbo** (`75%`)
  - **Max** (`100%`)
- **`RvcOperationalState`** (`0x0061`): `Pause`, `Resume`, and `GoHome` commands, plus a 2-second status sync loop that notifies Google Home of live state transitions (`Running`, `Paused`, `Stopped`, `SeekingCharger`, `Docked`, `Error`).

Endpoint `0` (`BasicInformation`) reports:
- **Vendor ID / Product ID**: Test IDs `0xFFF1` / `0x8001` (`TEST_DEV_DET`).
- **Hardware version**: `rockrobo.vacuum.v1 (R16)`
- **Software version**: `0.1.0 (http://<ROBOT_IP>)` so the Web UI URL is visible in Google Home Technical Information.

> [!NOTE]
> Google Home shows an empty **Ethernet network** field in Technical Information because `matter-service` uses Matter's preexisting Ethernet transport (`EthNetwork`) on your existing Wi-Fi LAN. Use the **Software version** field to read the Web UI URL.

## Pairing with Google Home

1. Open the Vacuumator Web UI (`http://<ROBOT_IP>`) and navigate to **Settings & Info**.
2. In the **Matter (Google Home)** card, click **Start Matter** (and enable **Autostart on boot** if you want Matter to start after every reboot).
3. Open **Google Home** on your phone and tap **+ → Device → Matter-enabled device**.
4. Scan the QR code shown in the Web UI, or tap **Set up without QR code** and paste the 11-digit manual pairing code.
5. When Google Home warns **Uncertified device**, tap **Continue** (or **Add anyway**) to accept the test Vendor ID (`0xFFF1`).
6. Wait for Google Home to finish commissioning and assign the vacuum to a room.

To generate a fresh pairing code and clear stored fabrics, click **Reset Pairing** in the Web UI.

## On-Device Networking Details

### IPv6 Firewall (`ip6tables`)
Dustfab disables IPv6 on `wlan0` and sets `ip6tables` `INPUT`/`OUTPUT` policies to `DROP`. When `vacuumator` starts `matter-service`, it automatically:
1. Writes `0` to `/proc/sys/net/ipv6/conf/wlan0/disable_ipv6`.
2. Inserts idempotent `ip6tables -I` `ACCEPT` rules on `wlan0` (`INPUT` and `OUTPUT`) for:
   - Link-local IPv6 (`fe80::/10`)
   - Local ULA IPv6 (`fc00::/7`)
   - Link-local multicast (`ff02::/16`)
3. Keeps global IPv6 traffic blocked (`DROP`).

### RTL8189ETV mDNS Beacon
The Gen1 Realtek RTL8189ETV Wi-Fi driver transmits multicast packets reliably but drops incoming multicast mDNS queries. To work around this hardware quirk, `matter-service` calls `notify_mdns_changed()` every **3 seconds** continuously so Google Home discovers both `_matterc._udp` (commissioning) and `_matter._tcp` (operational CASE sessions).

## Troubleshooting

- **Check service logs**: Inspect `/tmp/matter-service.log` on the robot over SSH.
- **Google Home shows stale fan mode names**: Close and reopen Google Home (or pull down to refresh the device screen) to reload cached `SupportedModes`.
- **Verify Matter process**: Run [verify-clean-robot.sh](../scripts/verify-clean-robot.sh) from your workstation.

## Related Documentation

- [Architecture](ARCHITECTURE.md)
- [Replacing Valetudo with Vacuumator](MIGRATION.md)
- [Development Guide](DEVELOPMENT.md)
- [matter-service Crate README](../matter-service/README.md)
