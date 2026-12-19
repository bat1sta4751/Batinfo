# Changelog

All notable changes to **Batinfo** will be documented in this file.

## v1.1.1 (2026-12-19)

### Tray & Notifications
- **Recover tray icons after `explorer.exe` restarts**: Handle Windows `TaskbarCreated` message so pinned and main tray icons automatically re-register.
- **UTF-8 safe tray tooltips**: Switch `build_tray_tooltip` from byte-based `.len()` / `.truncate(117)` to character-based truncation to prevent panics on multi-byte device names (e.g., `™`, `·`, accented, or CJK characters).
- **Offline low-battery alert suppression**: Suppress low-battery notifications for all offline (`!is_online`) peripherals, not only `is_last_known` entries.

### Setup & Uninstaller Wizard
- **Deferred `Uninstall.exe` self-deletion**: Move self-deletion into `schedule_self_delete` (with a bounded retry loop) and trigger it only after the uninstaller wizard exits or silent uninstall succeeds, fixing orphaned `Uninstall.exe` files.
- **Propagate `Uninstall.exe` copy errors**: Return an error if copying the uninstaller into the install directory fails instead of silently ignoring it.
- **DPI-aware window sizing**: Use `AdjustWindowRectExForDpi` (with `AdjustWindowRectEx` fallback) when sizing the setup wizard window.
- **Stricter install-path validation**: Reject stray `:` characters after index 1 in `validate_install_dir`.

### Settings, Monitor & Popup UI
- **Atomic settings writes & device-name persistence**: Write `settings.json` atomically via a `.json.tmp` file + rename, and persist `remember_device_name` updates immediately when names are added or changed.
- **Clear stale readings for vanished devices**: Move `battery_percent` to `offline_cached_percent` when a device disappears from polling so offline peripherals no longer show stale percentages as `Sleeping` while `RememberLastBattery` is disabled.
- **Popup clipping, border order, and clamping**: Clip scrolled body hit regions below `HEADER_HEIGHT`, draw the window border after header/body fills, and clamp popup `y` positioning to `work.top + margin`.

### Peripheral Provider Fixes
- **ASUS ROG**: Removed wired-only PID `0x197B` from the wireless mouse table and fixed `parse_asus_battery_response` compact-layout parsing (avoiding misreading a `1` charging flag as `1%` battery and removing a redundant charging check).
- **Logitech**: Fixed swapped headset PIDs between G435 (`0x0ACB`) and G535 (`0x0AC4` / `0x0AC7`).
- **Nintendo & Standard HID**: Added Classic Bluetooth (`00001124-`) and BLE (`00001812-`) HID path detection via `hid::is_bluetooth_hid_path` (and removed a redundant `Wired` branch in `nintendo.rs`).
- **Attack Shark / Beken**: Synchronously seed the Beken X11 battery cache once before spawning the background listener so the first poll sees battery immediately.
- **Xbox**: Fixed XInput HID fallback matching on non-contiguous controller slots.
- **Corsair**: Made auto-detection suffix stripping case-insensitive and added `USB Receiver`.
- **Bluetooth PnP**: Deprioritized `0%` duplicate nodes when choosing the best Bluetooth battery node.

### Licensing
- **Relicensed under GPL-3.0**: Updated project license and Setup Wizard license agreement from MIT to GNU General Public License v3.0.

## v1.1.0 (2026-12-08)

### New Features
- **Remember last battery when disconnected**: Optional toggle in **Settings** (`RememberLastBattery`) that persists each peripheral's last known battery percentage across disconnects and PC reboots, showing the muted last-known `%` (labeled `Last known`) in the popup and pinned taskbar icons instead of `--` / `Off`.
  - Also surfaces Windows' cached Bluetooth battery (`DEVPKEY_Bluetooth_Battery`) and dongle-cached readings immediately when enabled.
  - Low-battery notifications are suppressed for stale `Last known` offline readings to prevent phantom alerts.

### Setup & Uninstaller Wizard
- **Modern multi-step Windows Setup Wizard (`Batinfo-1.1.0-Setup.exe`)**: Replaced the single-screen dialog with a full DPI-aware, dark/light-themed Win11-style setup wizard featuring a live step-tracker sidebar (`Welcome` → `License` → `Location` → `Options` → `Installing` → `Finish`) and embedded Batinfo window icon.
  - **Custom install location**: Choose any destination folder via direct input or the native Windows folder picker (`IFileOpenDialog`), with live disk-space verification, path validation, and automatic existing-installation / upgrade detection.
  - **Scrollable MIT License step** with acceptance check before continuing.
  - **Live background installation progress** with animated progress bar, per-step checklist, error recovery (`Retry` / `Back`), and a Finish screen with `Open folder` and `Launch Batinfo now` options.
  - **Native Uninstaller Wizard**: Running `Uninstall.exe` (or `--uninstall` / `/U`) now opens a matching 3-step uninstall wizard (`Confirm` → `Removing` → `Done`) with optional saved-settings removal and safe custom-folder cleanup (never deletes unrelated files).
  - **Expanded silent CLI support**: Supports `/S` (`--silent`), `/U` (`--uninstall`), `/D=<path>` (`--dir=<path>`), `--desktop`, `--no-startup`, `--no-launch`, and `--remove-data`.

### Expanded Peripheral Support
- **ASUS ROG (new provider, VID `0x0B05`)**: Native `0x12/0x07` & `0x12/0x01` HID battery support for ROG Gladius III Wireless / AimPoint, Keris Wireless / AimPoint / II Ace, Harpe Ace Aim Lab, Spatha X, Pugio II, Chakram / X, Strix Impact III Wireless, ROG Azoth, Falchion / RX Low Profile, Strix Scope II 96 Wireless, Claymore II, and ROG Omni Receivers.
- **Nintendo Switch Controllers (new provider, VID `0x057E`)**: Native battery and charging status for Nintendo Switch Pro Controller, Joy-Con (L/R), Joy-Con Charging Grip, SNES, and N64 controllers over Bluetooth and USB.
- **Glorious Wireless Mice (new provider, VID `0x258A`)**: Native `0x83` HID battery support for Glorious Model O / O- / D / D- Wireless, Model O 2 / D 2 / I 2 Wireless with wired↔dongle deduplication.
- **Razer**: Added wireless headsets (BlackShark V2 Pro 2020 & 2023, Barracuda Pro, Barracuda X Chroma, Kraken V3 Pro, Nari / Ultimate / Essential) plus DeathAdder V4 Pro, Basilisk X HyperSpeed, and Lancehead Wireless mice.
- **CompX / Nordic OEM**: Added Pulsar (`0x3710`: X2V2, X2H, X3, Xlite V3) and WLMouse (`0x36A7`: Beast X / Mini / MAX) alongside Attack Shark, VXE, VGN, ATK, MCHOSE, Darmoshark, and Zaopin.
- **Logitech, Corsair & Royuan**: Added Logitech Astro A50 Gen 5, Zone Vibe 125, newer Lightspeed/Bolt receiver PIDs, Corsair K70 Core TKL Wireless, M75 Wireless revisions, Void Wireless auto-detect, and additional Royuan (`0x3151`) wireless keyboard receiver PIDs.

## v1.0.0 (2026-12-01)

Official initial release of **Batinfo** — a lightweight, pure-Rust Windows background peripheral battery monitor with zero external crates and zero runtime dependencies.

### Highlights
- **Ultra-lightweight native Win32/GDI+ footprint**: Single ~530 KB executable, ~2–5 MB RAM, near-0% idle CPU, zero background telemetry or vendor bloatware required.
- **Multi-pin taskbar battery icons**: Pin one or more devices directly to the Windows taskbar with a custom pixel-aligned 6×11 bold font (sharp even on 16×16 small taskbars), live golden charging bolt (`⚡`), and wired plug indicator.
- **Custom vector device badges**: DPI-aware GDI+ icons for headsets/headphones, earbuds, mice, keyboards, controllers, and generic battery devices.
- **Per-device low-battery notifications**: Enable native Windows notifications per peripheral with custom thresholds (`5%`–`95%`) and anti-spam hysteresis.
- **Smart Auto-detect & adaptive refresh**:
  - **Smart `Auto` polling** (default): 5-second live updates while viewing the popup or after any state/hardware change, automatically relaxing to 30 seconds in the background.
  - **Auto-detect connect / charge state**: Instant `WM_DEVICECHANGE` (USB/dongle/charger swaps) and `WM_POWERBROADCAST` (Windows sleep/wake) refresh triggers.
  - **Auto-hide disconnected devices**: Optionally hide offline peripherals from Overview and pause their pinned tray icons until they wake or reconnect.
- **Device management**: Show/hide devices, remove disconnected or unwanted devices (with confirmation dialog), restore removed devices, and copy one-click HID diagnostics.
- **Installer & Portable distribution**: Native per-user Windows installer (`Batinfo-1.0.0-Setup.exe`) with Installed Apps registration and uninstaller, plus standalone portable mode (`portable.txt`).

### Supported Wireless Peripherals
- **Logitech (HID++ 2.0)**: Lightspeed, Logi Bolt, Unifying, and USB (`0x1004`, `0x1000`, `0x1001`, `0x1F20` ADC) — wireless mice, keyboards (G915/G915 X, G715, G613, PRO X TKL, MX Keys, MX Mechanical, Wave Keys), and headsets (G435, G522, G533, G535, G733, G735, G933, G935, PRO X Wireless, PRO X 2 Lightspeed, Zone Wireless, Astro A50 X), with per-device feature caching and wired↔dongle deduplication.
- **SteelSeries**: Arctis 1/7/7+/7P/7X/9/Pro, Arctis Nova 3/3P/3X/5/5P/5X/7/7 Gen 2/Nova Pro Wireless headsets, Arctis GameBuds, Apex Pro Mini/TKL/TKL Gen 3 wireless keyboards, and Aerox 3/5/9, Prime/Prime Mini, Rival 3/650 wireless mice.
- **Razer**: 2.4GHz dongles & wired USB (`0x07/0x80` battery, `0x07/0x84` charging, live off/disconnected detection, wired↔dongle deduplication) — Viper, DeathAdder, Basilisk, Naga, Cobra, Orochi, Pro Click, Atheris mice & BlackWidow V3/V4 Pro 75%, DeathStalker V2 Pro/TKL, Pro Type Ultra keyboards.
- **Corsair**: Legacy wireless headsets (Void Pro/Elite, HS70/Pro) and Bragi/Slipstream wireless headsets (Virtuoso RGB/SE/XT/Max, HS55/HS65/HS80/Max), keyboards (K57, K63, K65 Plus, K70 Pro Mini, K100 Air), mice (Dark Core, Harpoon, Ironclaw, Sabre, Katar, M75/Air, Scimitar, Nightsabre, Darkstar), and multi-device Slipstream receivers.
- **HyperX**: Cloud II / II Core Wireless, Cloud III Wireless, Cloud Alpha Wireless, Cloud Flight / Flight S, Cloud Stinger Core / Stinger 2 Wireless.
- **Attack Shark / Beken / CompX**: Attack Shark X11/X6 (`0x1D57` persistent `UP=0x000A` heartbeat listener) and CompX/Nordic wireless mice (`0x3554`, `0x373B`, `0x248A`, `0x25A7` — Attack Shark X3/R1/R2/R3, VXE, VGN, Darmoshark, Zaopin).
- **Yunzii / Royuan (`0x3151`)**: 2.4GHz wireless receivers (`0xF7`/`0xFB` awake, sleeping, off/disconnected) and Wired USB mode (Yunzii B75 Pro, YZ75, YZ87, Akko, MonsGeek, Epomaker).
- **PlayStation & Xbox**: DualSense, DualSense Edge, DualShock 4 (USB & Bluetooth), and Xbox controllers via native XInput 1.4.
- **Bluetooth & Standard HID**: Windows `CfgMgr32` (`DEVPKEY_Bluetooth_Battery` + live `DEVPKEY_Device_IsConnected`) and cached USB HID Battery Strength (`0x06/0x20`, `0x85/0x66`).
