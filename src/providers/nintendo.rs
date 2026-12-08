use std::time::Instant;

use crate::models::{ChargeState, ConnectionKind, DeviceBatteryInfo, PeripheralKind};
use crate::native::hid::{self, HidDeviceDescriptor};
use crate::providers::BatteryProvider;

pub const VENDOR_ID_NINTENDO: u16 = 0x057E;

const PID_JOYCON_L: u16 = 0x2006;
const PID_JOYCON_R: u16 = 0x2007;
const PID_PRO_CONTROLLER: u16 = 0x2009;
const PID_JOYCON_GRIP: u16 = 0x200E;
const PID_SNES_CONTROLLER: u16 = 0x2017;
const PID_N64_CONTROLLER: u16 = 0x2019;

fn lookup_known_nintendo(pid: u16) -> Option<&'static str> {
    Some(match pid {
        PID_PRO_CONTROLLER => "Nintendo Switch Pro Controller",
        PID_JOYCON_L => "Nintendo Joy-Con (L)",
        PID_JOYCON_R => "Nintendo Joy-Con (R)",
        PID_JOYCON_GRIP => "Nintendo Joy-Con Charging Grip",
        PID_SNES_CONTROLLER => "Nintendo SNES Controller",
        PID_N64_CONTROLLER => "Nintendo N64 Controller",
        _ => return None,
    })
}

/// Reads battery level and charging status from Nintendo Switch Pro Controller, Joy-Con (L/R),
/// SNES, and N64 controllers (VID `0x057E`) over Bluetooth or USB via standard HID Input Reports
/// (`0x30`, `0x21`, `0x31`, `0x32`, `0x33`).
pub struct NintendoControllerProvider;

impl BatteryProvider for NintendoControllerProvider {
    fn query(&self, hid_devices: &[HidDeviceDescriptor]) -> Vec<DeviceBatteryInfo> {
        let mut results = Vec::new();
        let mut idx = 0u32;

        for dev in hid_devices {
            if dev.vendor_id != VENDOR_ID_NINTENDO || dev.usage_page != 0x01 || dev.usage != 0x05 {
                continue;
            }
            let Some(name) = lookup_known_nintendo(dev.product_id) else {
                continue;
            };

            let handle = hid::open_device(&dev.device_path, true, false, true);
            if !handle.is_valid() {
                continue;
            }

            let read_len = (dev.input_report_len as usize).max(49);
            let mut report = vec![0u8; read_len];

            let mut parsed = None;
            for _ in 0..3 {
                let n = hid::read_overlapped(&handle, &mut report, 180);
                if n <= 0 {
                    break;
                }
                if let Some(res) = parse_nintendo_input_report(&report[..n as usize]) {
                    parsed = Some(res);
                    break;
                }
            }

            let Some((pct, state, is_usb_power)) = parsed else {
                continue;
            };

            idx += 1;
            let serial = dev.serial_number.clone().unwrap_or_else(|| idx.to_string());
            let is_bt = dev.device_path.to_ascii_lowercase().contains("bth");
            let conn = if is_bt {
                ConnectionKind::Bluetooth
            } else if is_usb_power || dev.product_id == PID_JOYCON_GRIP {
                ConnectionKind::Wired
            } else {
                ConnectionKind::Wired
            };

            results.push(DeviceBatteryInfo {
                id: format!("nintendo:{:04X}:{serial}", dev.product_id),
                name: name.to_string(),
                provider_name: "Nintendo".to_string(),
                kind: PeripheralKind::Controller,
                connection: conn,
                battery_percent: Some(pct),
                is_approximate: true,
                charge_state: state,
                is_online: true,
                is_last_known: false,
                offline_cached_percent: None,
                vendor_id: dev.vendor_id,
                product_id: dev.product_id,
                last_updated: Instant::now(),
                precision_rank: 85,
            });
        }

        results
    }
}

/// Parses Nintendo Switch controller standard input reports (`0x21`, `0x30`, `0x31`, `0x32`, `0x33`).
/// Byte 2 structure:
/// - Bits 7..5 (level nibble & 0x0E): `8` = Full (~100%), `6` = Medium (~75%), `4` = Low (~50%),
///   `2` = Critical (~25%), `0` = Empty (~5%)
/// - Bit 4 (`0x10`): Charging flag
/// - Bit 0 (`0x01`): External/USB power connected
/// Returns `Some((percent, charge_state, usb_powered))`.
pub fn parse_nintendo_input_report(report: &[u8]) -> Option<(u8, ChargeState, bool)> {
    if report.len() < 3 {
        return None;
    }
    if !matches!(report[0], 0x21 | 0x30 | 0x31 | 0x32 | 0x33) {
        return None;
    }

    let b2 = report[2];
    let is_charging = (b2 & 0x10) != 0;
    let usb_powered = (b2 & 0x01) != 0;
    let level_tier = (b2 >> 4) & 0x0E;

    let pct = match level_tier {
        8 => 100,
        6 => 75,
        4 => 50,
        2 => 25,
        0 => 5,
        _ => return None,
    };

    let state = if is_charging {
        if pct >= 100 { ChargeState::Full } else { ChargeState::Charging }
    } else if usb_powered && pct >= 100 {
        ChargeState::Full
    } else {
        ChargeState::Discharging
    };

    Some((pct, state, usb_powered))
}
