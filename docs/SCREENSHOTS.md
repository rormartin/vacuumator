# Web UI Screenshots (Mobile View)

These screenshots show the embedded Vacuumator Web UI at a phone viewport (`390x844`), captured in `--mock` mode. The UI is served directly from the static `vacuumator` binary on port `80` with no external assets.

## Map & Control and Navigation

| Map & Control | Navigation Drawer |
| :---: | :---: |
| ![Map & Control](images/mobile-map.png) | ![Navigation Drawer](images/mobile-menu.png) |

- **Map & Control**: Live `RRMap` canvas with zoom, pan, 90° rotation, View / Go-To / Zone modes, initial loading indicator, automatic 5-second refresh while active, Start / Spot / Pause / Stop / Home / Locate buttons, and Xiaomi fan speed presets (**Quiet**, **Balanced**, **Turbo**, **Max**).
- **Navigation Drawer**: Mobile `☰` slide-out menu switching cleanly between all six sections.

## Manual Control and Scheduled Runs

| Manual Control | Scheduled Runs |
| :---: | :---: |
| ![Manual Control](images/mobile-manual.png) | ![Scheduled Runs](images/mobile-schedules.png) |

- **Manual Control**: Press-and-hold D-pad remote control with pointer capture and ±0.29 m/s velocity clamping for Xiaomi V1.
- **Scheduled Runs**: Create, toggle, and delete weekly cleaning schedules directly on the robot.

## Cleaning History and Consumables

| Cleaning History | Consumables |
| :---: | :---: |
| ![Cleaning History](images/mobile-history.png) | ![Consumables](images/mobile-consumables.png) |

- **Cleaning History**: Lifetime cleaning totals plus recent sessions showing type (**Full Clean**, **Zone Clean**, **Spot Clean**, **Room Clean**), trigger (**App**, **Button**, **Schedule**), date/time, area, duration, and completion status.
- **Consumables**: Remaining life bars for Main Brush, Side Brush, Filter, and Sensors with one-tap reset.

## Settings & Matter (Google Home)

| Settings & Matter (Google Home) |
| :---: |
| ![Settings & Matter](images/mobile-settings.png) |

- **Settings & Info**: Matter 1.6 (Google Home) status, autostart toggle, live SVG QR code and manual pairing code, Carpet Mode, Do Not Disturb, Speaker Volume, Voice Pack catalog & offline `.pkg` upload, Wi-Fi status & 2.4 GHz scan, Software Updates (online check + offline `.tar.gz` upload), Clean Stats, Robot Clock, Version, and Reboot.

## Related Documentation

- [Project README](../README.md)
- [Architecture](ARCHITECTURE.md)
- [Matter 1.6 & Google Home Guide](MATTER.md)
- [Development Guide](DEVELOPMENT.md)
