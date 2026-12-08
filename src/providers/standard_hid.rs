use std::collections::HashSet;
use std::sync::Mutex;
use std::time::Instant;

use crate::models::{ChargeState, ConnectionKind, DeviceBatteryInfo};
use crate::native::hid::{self, HIDP_FEATURE, HIDP_INPUT, HidDeviceDescriptor};
use crate::providers::{BatteryProvider, classify_device};

const USAGE_PAGE_GENERIC_DEVICE: u16 = 0x0006;
const USAGE_BATTERY_STRENGTH: u16 = 0x0020;
const USAGE_PAGE_BATTERY_SYSTEM: u16 = 0x0085;
const USAGE_REMAINING_CAPACITY: u16 = 0x0066;

/// Reads battery levels from any HID / BLE peripheral exposing standard USB HID
/// Battery Strength (`UP=0x0006, U=0x0020`) or Battery System (`UP=0x0085, U=0x0066`).
/// Caches non-battery HID paths between hardware-change events to avoid opening
/// dozens of non-battery interfaces on every background poll.
pub struct StandardHidBatteryProvider {
    non_battery_paths: Mutex<HashSet<String>>,
}

impl StandardHidBatteryProvider {
    pub fn new() -> Self {
        Self {
            non_battery_paths: Mutex::new(HashSet::new()),
        }
    }

    pub fn clear_cache(&self) {
        self.non_battery_paths.lock().unwrap().clear();
    }
}

impl Default for StandardHidBatteryProvider {
    fn default() -> Self {
        Self::new()
    }
}

impl BatteryProvider for StandardHidBatteryProvider {
    fn query(&self, hid_devices: &[HidDeviceDescriptor]) -> Vec<DeviceBatteryInfo> {
        let mut results = Vec::new();
        let mut seen = HashSet::new();

        for dev in hid_devices {
            if dev.vendor_id == 0 {
                continue;
            }
            if self.non_battery_paths.lock().unwrap().contains(&dev.device_path) {
                continue;
            }

            let handle = hid::open_device(&dev.device_path, true, false, false);
            if !handle.is_valid() {
                // Skip retrying locked/exclusive system HID endpoints (e.g. keyboards/touchpads)
                self.non_battery_paths.lock().unwrap().insert(dev.device_path.clone());
                continue;
            }

            let reading = hid::try_read_standard_usage_value(
                &handle,
                HIDP_FEATURE,
                USAGE_PAGE_GENERIC_DEVICE,
                USAGE_BATTERY_STRENGTH,
            )
            .or_else(|| {
                hid::try_read_standard_usage_value(
                    &handle,
                    HIDP_INPUT,
                    USAGE_PAGE_GENERIC_DEVICE,
                    USAGE_BATTERY_STRENGTH,
                )
            })
            .or_else(|| {
                hid::try_read_standard_usage_value(
                    &handle,
                    HIDP_FEATURE,
                    USAGE_PAGE_BATTERY_SYSTEM,
                    USAGE_REMAINING_CAPACITY,
                )
            });

            let Some((raw, min, max)) = reading else {
                self.non_battery_paths.lock().unwrap().insert(dev.device_path.clone());
                continue;
            };

            let pct = normalize_range(raw, min, max);
            let serial = dev.serial_number.as_deref().unwrap_or("0");
            let id = format!("hid:{:04X}:{:04X}:{serial}", dev.vendor_id, dev.product_id);
            if !seen.insert(id.clone()) {
                continue;
            }

            let name = dev
                .product_name
                .clone()
                .unwrap_or_else(|| format!("Wireless Device ({:04X}:{:04X})", dev.vendor_id, dev.product_id));

            let conn = if dev.device_path.to_ascii_lowercase().contains("bth") {
                ConnectionKind::Bluetooth
            } else {
                ConnectionKind::UsbDongle
            };

            results.push(DeviceBatteryInfo {
                id,
                kind: classify_device(Some(&name), dev.usage_page, dev.usage),
                name,
                provider_name: "Standard HID".to_string(),
                connection: conn,
                battery_percent: Some(pct),
                is_approximate: false,
                charge_state: ChargeState::Discharging,
                is_online: true,
                is_last_known: false,
                offline_cached_percent: None,
                vendor_id: dev.vendor_id,
                product_id: dev.product_id,
                last_updated: Instant::now(),
                precision_rank: 70,
            });
        }

        results
    }
}

pub fn normalize_range(raw_value: u32, logical_min: i32, logical_max: i32) -> u8 {
    if logical_max <= logical_min {
        return raw_value.min(100) as u8;
    }
    let ratio = (raw_value as i64 - logical_min as i64) as f64 / (logical_max as i64 - logical_min as i64) as f64;
    (ratio * 100.0).round().clamp(0.0, 100.0) as u8
}
