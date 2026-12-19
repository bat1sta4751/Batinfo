# Batinfo

[![Version](https://img.shields.io/badge/version-1.1.1-0078D4)](CHANGELOG.md)
[![Platform](https://img.shields.io/badge/platform-Windows%2010%2F11%20x64-0078D4)](#installation)
[![Dependencies](https://img.shields.io/badge/crates-0%20external-2ea44f)](#building-from-source)
[![License: GPL-3.0](https://img.shields.io/badge/license-GPL--3.0-blue.svg)](LICENSE)

A lightweight, pure-Rust Windows system-tray utility that monitors battery levels across your wireless peripherals — mice, keyboards, headsets, earbuds, and controllers — without heavy vendor suites.

## Features

- **Minimal footprint**: Pure Rust with **zero external crates** and zero runtime dependencies (~530 KB executable, ~2–5 MB RAM, near-0% idle CPU).
- **Multi-pin small-taskbar icons**: Pin one or more devices directly to the Windows taskbar using a pixel-aligned 6×11 bold font readable even on a 16×16 small taskbar, complete with a golden charging bolt (`⚡`) and wired plug glyph.
- **Smart Auto-detect & adaptive refresh**:
  - **Smart `Auto` polling** (5s active when open or changing state, automatically relaxing to 30s in the background).
  - **Auto-detect connect / charge state** via Windows `WM_DEVICECHANGE` and `WM_POWERBROADCAST` (sleep/wake).
  - **Auto-hide disconnected devices** from Overview and taskbar until they wake or reconnect.
  - **Remember last battery when disconnected** (optional): Persist and display each peripheral's last known battery percentage (`Last known`) on the taskbar and popup instead of `--` / `Off`, even across reboots.
- **Per-device low-battery alerts**: Native Windows notifications with per-device thresholds (`5%`–`95%`) and anti-spam hysteresis.
- **Clean modern Win11-style popup**: Dark & light theme support, crisp vector icons, device management, confirmation dialogs on removal, and one-click HID diagnostics.

## Installation

Download from the latest **v1.1.1** GitHub Release:

1. **Windows Setup Wizard (`Batinfo-1.1.1-Setup.exe`)** — Recommended
   - Modern dark/light-themed multi-step installer (`Welcome` → `License` → `Location` → `Options` → `Installing` → `Finish`) with upgrade detection and a matching Uninstaller Wizard.
   - Defaults to a per-user install in `%LocalAppData%\Programs\Batinfo` (no admin rights required) with custom folder browsing and live disk-space check.
   - Optional Start Menu shortcut, Desktop shortcut, and Start with Windows toggle.
   - Registers cleanly in **Windows Settings → Installed Apps** with `QuietUninstallString` support.
   - Silent CLI flags supported: `/S` (`--silent`), `/U` (`--uninstall`), `/D=<path>` (`--dir=<path>`), `--desktop`, `--no-startup`, `--no-launch`, and `--remove-data`.
2. **Standalone Portable (`Batinfo-1.1.1-Portable.zip`)**
   - Extract anywhere and run `Batinfo.exe`.
   - Includes `portable.txt`, storing `settings.json` in the same folder instead of `%LocalAppData%\Batinfo`.

## Supported Peripherals

| Brand / Protocol | Supported Devices |
| :--- | :--- |
| **Logitech (HID++ 2.0)** | Lightspeed, Logi Bolt, Unifying & USB (`0x1004`, `0x1000`, `0x1001`, `0x1F20` ADC) — wireless mice (PRO X Superlight 2, G502 X, G309, MX Master 3S, etc.), keyboards (G915/G915 X, G715, G613, PRO X TKL, MX Keys/Mechanical, Wave Keys), and headsets (G435, G522, G533, G535, G733, G735, G933, G935, PRO X Wireless, PRO X 2 Lightspeed, Zone Wireless, Zone Vibe 125, Astro A50 X / Gen 5) |
| **SteelSeries** | Arctis 1/7/7+/7P/7X/9/Pro, Arctis Nova 3/3P/3X/5/5P/5X/7/7 Gen 2/Nova Pro Wireless headsets, Arctis GameBuds, Apex Pro Mini/TKL/TKL Gen 3 wireless keyboards, and Aerox 3/5/9, Prime/Prime Mini, Rival 3/650 wireless mice |
| **Razer** | 2.4GHz dongles & wired USB (`0x07/0x80` battery, `0x07/0x84` charging, live off/disconnect detection, wired↔dongle deduplication) — Viper, DeathAdder (incl. V4 Pro), Basilisk (incl. X HyperSpeed), Naga, Cobra, Orochi, Pro Click, Lancehead, Mamba, Atheris mice; BlackWidow V3/V4 Pro 75%, DeathStalker V2 Pro/TKL, Pro Type Ultra keyboards; and BlackShark V2 Pro (2020/2023), Barracuda Pro / X Chroma, Kraken V3 Pro, Nari / Ultimate / Essential headsets |
| **Corsair** | Legacy wireless headsets (Void Pro/Elite, HS70/Pro) & Bragi/Slipstream headsets (Virtuoso RGB/SE/XT/Max, HS55/HS65/HS80/Max, Void Wireless), keyboards (K57, K63, K65 Plus, K70 Pro Mini, K70 Core TKL Wireless, K100 Air), mice (Dark Core, Harpoon, Ironclaw, Sabre, Katar, M75/Air, Scimitar, Nightsabre, Darkstar), and multi-device Slipstream receivers |
| **ASUS ROG** | 2.4GHz dongles, wired USB & ROG Omni Receiver (`0x12/0x07` & `0x12/0x01`) — ROG Gladius III Wireless / AimPoint, Keris Wireless / AimPoint / II Ace, Harpe Ace Aim Lab, Spatha X, Pugio II, Chakram / X, Strix Impact III Wireless mice & ROG Azoth, Falchion / RX Low Profile, Strix Scope II 96 Wireless, Claymore II keyboards |
| **Glorious** | Sinowealth/Glorious `0x83` HID — Model O / O- / D / D- Wireless, Model O 2 / D 2 / I 2 Wireless mice (wired↔dongle deduplication) |
| **HyperX** | Cloud II / II Core Wireless, Cloud III Wireless, Cloud Alpha Wireless, Cloud Flight / Flight S, Cloud Stinger Core / Stinger 2 Wireless (+ auto-detect fallback) |
| **Attack Shark / CompX / Nordic** | Attack Shark X11/X6 (`0x1D57` persistent `UP=0x000A` heartbeat listener) & CompX/Nordic wireless mice (`0x3554`, `0x373B`, `0x248A`, `0x25A7`, `0x3710`, `0x36A7` — Attack Shark X3/R1/R2/R3, VXE R1/MAD R, VGN Dragonfly, ATK F1/A9, MCHOSE, Darmoshark, Zaopin, Pulsar X2V2/X2H/X3/Xlite V3, WLMouse Beast X) |
| **Yunzii / Royuan (`0x3151`)** | 2.4GHz receivers (`0xF7`/`0xFB` awake, sleeping, off/disconnected) & Wired USB mode (Yunzii B75 Pro, YZ75, YZ87, Akko, MonsGeek, Epomaker, Aula, Ajazz) |
| **PlayStation, Xbox & Nintendo** | DualSense (PS5), DualSense Edge, DualShock 4 (USB & Bluetooth), Xbox controllers via native XInput 1.4, and Nintendo Switch Pro Controller, Joy-Con (L/R), Charging Grip, SNES & N64 controllers (Bluetooth & USB) |
| **Bluetooth & Standard HID** | Windows `CfgMgr32` (`DEVPKEY_Bluetooth_Battery` + live `DEVPKEY_Device_IsConnected`) & cached USB HID Battery Strength (`0x06/0x20`, `0x85/0x66`) |

## Controls

- **Left-click** any Batinfo tray icon to open the battery popup.
- Click **`Pin %`** on one or more devices to show crisp battery icons directly on the taskbar.
- Click **`☰`** (**Manage Devices**) to show/hide peripherals, configure per-device low-battery alerts, or remove disconnected devices.
- Click **`⚙`** (**Settings**) to configure Startup, Auto-detect state, Auto-hide disconnected devices, Remember last battery when disconnected, refresh interval (`Auto`, `5s`, `15s`, `30s`, `1m`), or copy HID diagnostics.

## Building from Source

Requires Rust (`stable-x86_64-pc-windows-gnu` or `msvc`, Edition 2024):

```powershell
# Run unit tests
cargo test

# Build official release (Installer + Portable + ZIP + SHA256SUMS)
pwsh -File scripts\build-release.ps1 -Version 1.1.1
```

## Project Layout

```text
Batinfo/
├── Cargo.toml                  # Main Batinfo application manifest (v1.1.1)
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

Released under the [GNU General Public License v3.0 (GPL-3.0)](LICENSE).
