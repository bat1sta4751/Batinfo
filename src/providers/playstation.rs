use std::time::Instant;

use crate::models::{ChargeState, ConnectionKind, DeviceBatteryInfo, PeripheralKind};
use crate::native::hid::{self, HidDeviceDescriptor};
use crate::providers::BatteryProvider;

const VENDOR_ID_SONY: u16 = 0x054C;
const PID_DS4_V1: u16 = 0x05C4;
const PID_DS4_V2: u16 = 0x09CC;
const PID_DS4_DONGLE: u16 = 0x0BA0;
const PID_DUALSENSE: u16 = 0x0CE6;
const PID_DUALSENSE_EDGE: u16 = 0x0DF2;

pub struct PlayStationProvider;

impl BatteryProvider for PlayStationProvider {
    fn query(&self, hid_devices: &[HidDeviceDescriptor]) -> Vec<DeviceBatteryInfo> {
        let mut results = Vec::new();
        let mut idx = 0u32;

        for dev in hid_devices {
            if dev.vendor_id != VENDOR_ID_SONY || dev.usage_page != 0x01 || dev.usage != 0x05 {
                continue;
            }
            let is_dualsense = matches!(dev.product_id, PID_DUALSENSE | PID_DUALSENSE_EDGE);
            let is_ds4 = matches!(dev.product_id, PID_DS4_V1 | PID_DS4_V2 | PID_DS4_DONGLE);
            if !is_dualsense && !is_ds4 {
                continue;
            }

            let handle = hid::open_device(&dev.device_path, true, false, true);
            if !handle.is_valid() {
                continue;
            }

            let is_bt = dev.input_report_len >= 78;
            let read_len = (if is_bt { 78 } else { 64 }).max(dev.input_report_len as usize);
            let mut report = vec![0u8; read_len];

            let mut bytes_read = hid::read_overlapped(&handle, &mut report, 200);
            if bytes_read <= 0 {
                continue;
            }

            if is_dualsense && is_bt && report[0] == 0x01 {
                let mut cal = vec![0u8; (dev.feature_report_len as usize).max(41)];
                cal[0] = 0x05;
                if hid::get_feature(&handle, &mut cal) {
                    bytes_read = hid::read_overlapped(&handle, &mut report, 250);
                }
            }
            if bytes_read <= 0 {
                continue;
            }

            let parsed = if is_dualsense {
                parse_dualsense_report(&report[..bytes_read as usize])
            } else {
                parse_dualshock4_report(&report[..bytes_read as usize])
            };

            let Some((pct, state)) = parsed else {
                continue;
            };

            idx += 1;
            let name = match dev.product_id {
                PID_DUALSENSE_EDGE => "DualSense Edge",
                PID_DUALSENSE => "DualSense Wireless Controller",
                PID_DS4_DONGLE => "DualShock 4 (Wireless Adapter)",
                _ => "DualShock 4 Controller",
            };

            let serial = dev.serial_number.clone().unwrap_or_else(|| idx.to_string());
            let conn = if dev.product_id == PID_DS4_DONGLE {
                ConnectionKind::UsbDongle
            } else if is_bt {
                ConnectionKind::Bluetooth
            } else {
                ConnectionKind::Wired
            };

            results.push(DeviceBatteryInfo {
                id: format!("sony:{:04X}:{serial}", dev.product_id),
                name: name.to_string(),
                provider_name: "PlayStation".to_string(),
                kind: PeripheralKind::Controller,
                connection: conn,
                battery_percent: Some(pct),
                is_approximate: false,
                charge_state: state,
                is_online: true,
                is_last_known: false,
                offline_cached_percent: None,
                vendor_id: dev.vendor_id,
                product_id: dev.product_id,
                last_updated: Instant::now(),
                precision_rank: 95,
            });
        }

        results
    }
}

pub fn parse_dualsense_report(report: &[u8]) -> Option<(u8, ChargeState)> {
    if report.is_empty() {
        return None;
    }
    let offset = match report[0] {
        0x01 if report.len() >= 54 => 53,
        0x31 if report.len() >= 55 => 54,
        _ => return None,
    };
    let raw = report[offset];
    let level = raw & 0x0F;
    let status = (raw >> 4) & 0x0F;

    match status {
        0x0 => Some(((level * 10 + 5).min(100), ChargeState::Discharging)),
        0x1 => Some(((level * 10 + 5).min(100), ChargeState::Charging)),
        0x2 => Some((100, ChargeState::Full)),
        _ => None,
    }
}

pub fn parse_dualshock4_report(report: &[u8]) -> Option<(u8, ChargeState)> {
    if report.is_empty() {
        return None;
    }
    let offset = match report[0] {
        0x01 if report.len() >= 31 => 30,
        0x11 if report.len() >= 33 => 32,
        _ => return None,
    };
    let raw = report[offset];
    let cable = (raw & 0x10) != 0;
    let level = raw & 0x0F;

    if cable {
        if level >= 11 {
            Some((100, ChargeState::Full))
        } else {
            Some(((level * 10).min(100), ChargeState::Charging))
        }
    } else {
        Some(((level * 10 + 5).min(100), ChargeState::Discharging))
    }
}
