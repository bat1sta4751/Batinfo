# Batinfo

[![Version](https://img.shields.io/badge/version-1.0.0-0078D4)](CHANGELOG.md)
[![Platform](https://img.shields.io/badge/platform-Windows%2010%2F11%20x64-0078D4)](#installation)
[![Dependencies](https://img.shields.io/badge/crates-0%20external-2ea44f)](#building-from-source)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

A lightweight, pure-Rust Windows system-tray utility that monitors battery levels across your wireless peripherals — mice, keyboards, headsets, earbuds, and controllers — without heavy vendor suites.

## Features

- **Minimal footprint**: Pure Rust with **zero external crates** and zero runtime dependencies (~530 KB executable, ~2–5 MB RAM, near-0% idle CPU).
- **Multi-pin small-taskbar icons**: Pin one or more devices directly to the Windows taskbar using a pixel-aligned 6×11 bold font readable even on a 16×16 small taskbar, complete with a golden charging bolt (`⚡`) and wired plug glyph.
- **Smart Auto-detect & adaptive refresh**:
  - **Smart `Auto` polling** (5s active when open or changing state, automatically relaxing to 30s in the background).
  - **Auto-detect connect / charge state** via Windows `WM_DEVICECHANGE` and `WM_POWERBROADCAST` (sleep/wake).
  - **Auto-hide disconnected devices** from Overview and taskbar until they wake or reconnect.
- **Per-device low-battery alerts**: Native Windows notifications with per-device thresholds (`5%`–`95%`) and anti-spam hysteresis.
- **Clean modern Win11-style popup**: Dark & light theme support, crisp vector icons, device management, confirmation dialogs on removal, and one-click HID diagnostics.

## Installation

Download from the latest **v1.0.0** GitHub Release:

1. **Windows Installer (`Batinfo-1.0.0-Setup.exe`)** — Recommended
   - Installs per-user to `%LocalAppData%\Programs\Batinfo` (no admin rights required).
   - Optional Start Menu shortcut, Desktop shortcut, and Start with Windows toggle.
   - Registers cleanly in **Windows Settings → Installed Apps** with a built-in uninstaller.
   - Silent CLI flags supported: `/S` (`--silent`) and `/U` (`--uninstall`).
2. **Standalone Portable (`Batinfo-1.0.0-Portable.zip`)**
   - Extract anywhere and run `Batinfo.exe`.
   - Includes `portable.txt`, storing `settings.json` in the same folder instead of `%LocalAppData%\Batinfo`.

## Supported Peripherals

| Brand / Protocol | Supported Devices |
| :--- | :--- |
| **Logitech (HID++ 2.0)** | Lightspeed, Logi Bolt, Unifying & USB (`0x1004`, `0x1000`, `0x1001`, `0x1F20` ADC) — wireless mice (PRO X Superlight 2, G502 X, G309, MX Master 3S, etc.), keyboards (G915/G915 X, G715, G613, PRO X TKL, MX Keys/Mechanical, Wave Keys), and headsets (G435, G522, G533, G535, G733, G735, G933, G935, PRO X Wireless, PRO X 2 Lightspeed, Zone Wireless, Astro A50 X) |
| **SteelSeries** | Arctis 1/7/7+/7P/7X/9/Pro, Arctis Nova 3/3P/3X/5/5P/5X/7/7 Gen 2/Nova Pro Wireless headsets, Arctis GameBuds, Apex Pro Mini/TKL/TKL Gen 3 wireless keyboards, and Aerox 3/5/9, Prime/Prime Mini, Rival 3/650 wireless mice |
| **Razer** | 2.4GHz dongles & wired USB (`0x07/0x80` battery, `0x07/0x84` charging, live off/disconnect detection, wired↔dongle deduplication) — Viper, DeathAdder, Basilisk, Naga, Cobra, Orochi, Pro Click, Atheris mice & BlackWidow V3/V4 Pro 75%, DeathStalker V2 Pro/TKL, Pro Type Ultra wireless keyboards |
| **Corsair** | Legacy wireless headsets (Void Pro/Elite, HS70/Pro) & Bragi/Slipstream headsets (Virtuoso RGB/SE/XT/Max, HS55/HS65/HS80/Max), keyboards (K57, K63, K65 Plus, K70 Pro Mini, K100 Air), mice (Dark Core, Harpoon, Ironclaw, Sabre, Katar, M75/Air, Scimitar, Nightsabre, Darkstar), and multi-device Slipstream receivers |
| **HyperX** | Cloud II / II Core Wireless, Cloud III Wireless, Cloud Alpha Wireless, Cloud Flight / Flight S, Cloud Stinger Core / Stinger 2 Wireless (+ auto-detect fallback) |
| **Attack Shark / Beken / CompX** | Attack Shark X11/X6 (`0x1D57` persistent `UP=0x000A` heartbeat listener) & CompX/Nordic wireless mice (`0x3554`, `0x373B`, `0x248A`, `0x25A7` — Attack Shark X3/R1/R2/R3, VXE, VGN, Darmoshark, Zaopin) |
| **Yunzii / Royuan (`0x3151`)** | 2.4GHz receivers (`0xF7`/`0xFB` awake, sleeping, off/disconnected) & Wired USB mode (Yunzii B75 Pro, YZ75, YZ87, Akko, MonsGeek, Epomaker) |
| **PlayStation & Xbox** | DualSense (PS5), DualSense Edge, DualShock 4 (USB & Bluetooth), and Xbox controllers via native XInput 1.4 |
| **Bluetooth & Standard HID** | Windows `CfgMgr32` (`DEVPKEY_Bluetooth_Battery` + live `DEVPKEY_Device_IsConnected`) & cached USB HID Battery Strength (`0x06/0x20`, `0x85/0x66`) |

## Controls

- **Left-click** any Batinfo tray icon to open the battery popup.
- Click **`Pin %`** on one or more devices to show crisp battery icons directly on the taskbar.
- Click **`☰`** (**Manage Devices**) to show/hide peripherals, configure per-device low-battery alerts, or remove disconnected devices.
- Click **`⚙`** (**Settings**) to configure Startup, Auto-detect state, Auto-hide disconnected devices, refresh interval (`Auto`, `5s`, `15s`, `30s`, `1m`), or copy HID diagnostics.

## Building from Source

Requires Rust (`stable-x86_64-pc-windows-gnu` or `msvc`, Edition 2024):

```powershell
# Run unit tests
cargo test

# Build official release (Installer + Portable + ZIP + SHA256SUMS)
pwsh -File scripts\build-release.ps1 -Version 1.0.0
```

## Project Layout

```text
Batinfo/
├── Cargo.toml                  # Main Batinfo application manifest (v1.0.0)
├── src/                        # Pure-Rust source (native Win32/HID, providers, services, UI)
├── installer/                  # Native pure-Rust Windows installer & uninstaller
├── assets/                     # Application icon (batinfo.ico)
├── scripts/                    # Release build & packaging script (build-release.ps1)
├── .github/workflows/          # GitHub Actions CI & automated release workflow
├── CHANGELOG.md
├── LICENSE
└── README.md
```

## License

Released under the [MIT License](LICENSE).
