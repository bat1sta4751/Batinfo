use std::time::Instant;

use crate::models::{ChargeState, ConnectionKind, DeviceBatteryInfo, PeripheralKind};
use crate::native::hid::HidDeviceDescriptor;
use crate::native::xinput;
use crate::providers::BatteryProvider;

pub struct XboxControllerProvider;

impl BatteryProvider for XboxControllerProvider {
    fn query(&self, hid_devices: &[HidDeviceDescriptor]) -> Vec<DeviceBatteryInfo> {
        let mut results = Vec::new();

        // Collect XInput HID interfaces (path contains "&ig_") so we can display real controller
        // names (e.g. "8BitDo Ultimate Wireless Controller") instead of generic "Xbox Controller".
        let xinput_hids: Vec<&HidDeviceDescriptor> = hid_devices
            .iter()
            .filter(|d| {
                d.usage_page == 0x01
                    && d.usage == 0x05
                    && d.device_path.to_ascii_lowercase().contains("&ig_")
            })
            .collect();

        let mut matched_idx = 0usize;
        for i in 0..4u32 {
            let Some(bat) = xinput::get_gamepad_battery(i) else {
                continue;
            };
            if bat.battery_type == xinput::BATTERY_TYPE_DISCONNECTED {
                continue;
            }

            let matched_hid = xinput_hids
                .get(i as usize)
                .or_else(|| xinput_hids.get(matched_idx))
                .copied();
            matched_idx += 1;
            let vid = matched_hid.map(|h| h.vendor_id).unwrap_or(0x045E);
            let pid = matched_hid.map(|h| h.product_id).unwrap_or(0);
            let is_known_24g_dongle = vid == 0x2DC8 && matches!(pid, 0x3106 | 0x3109 | 0x310A | 0x3016);

            let (pct, charge_state, conn, is_approx) = if bat.battery_type == xinput::BATTERY_TYPE_WIRED && is_known_24g_dongle {
                // 8BitDo 2.4GHz dongle in XInput mode emulates a wired Xbox 360 gamepad and
                // exposes no battery register; report it accurately as 2.4GHz Dongle (no battery API)
                // instead of falsely showing "Wired USB".
                (None, ChargeState::Unknown, ConnectionKind::UsbDongle, false)
            } else {
                map_xinput_battery(bat.battery_type, bat.battery_level)
            };

            let label = match matched_hid {
                Some(h) => {
                    let raw = h.product_name.as_deref().unwrap_or("Xbox Controller");
                    clean_controller_name(raw, h.vendor_id)
                }
                None => {
                    if i == 0 {
                        "Xbox Controller".to_string()
                    } else {
                        format!("Xbox Controller #{}", i + 1)
                    }
                }
            };

            results.push(DeviceBatteryInfo {
                id: format!("xinput:gamepad:{i}"),
                name: label,
                provider_name: "XInput".to_string(),
                kind: PeripheralKind::Controller,
                connection: conn,
                battery_percent: pct,
                is_approximate: is_approx,
                charge_state,
                is_online: true,
                is_last_known: false,
                offline_cached_percent: None,
                vendor_id: vid,
                product_id: pid,
                last_updated: Instant::now(),
                precision_rank: 60,
            });
        }

        results
    }
}

fn clean_controller_name(raw: &str, vid: u16) -> String {
    let trimmed = raw.trim();
    // Strip Windows' "Controller (...)" wrapper if present
    let inner = if trimmed.starts_with("Controller (") && trimmed.ends_with(')') && trimmed.len() > 13 {
        &trimmed[12..trimmed.len() - 1]
    } else {
        trimmed
    };
    if vid == 0x2DC8 && !inner.to_ascii_lowercase().contains("8bitdo") {
        format!("8BitDo {inner}")
    } else {
        inner.to_string()
    }
}

pub fn map_xinput_battery(battery_type: u8, battery_level: u8) -> (Option<u8>, ChargeState, ConnectionKind, bool) {
    if battery_type == xinput::BATTERY_TYPE_WIRED {
        // Wired XInput (or 3rd-party 2.4GHz dongles emulating wired XInput like 8BitDo 2DC8:3106)
        // does not expose a battery percentage over XInput.
        return (None, ChargeState::WiredNoBattery, ConnectionKind::Wired, false);
    }

    let pct = match battery_level {
        xinput::BATTERY_LEVEL_EMPTY => Some(5),
        xinput::BATTERY_LEVEL_LOW => Some(25),
        xinput::BATTERY_LEVEL_MEDIUM => Some(65),
        xinput::BATTERY_LEVEL_FULL => Some(100),
        _ => None,
    };

    (pct, ChargeState::Discharging, ConnectionKind::UsbDongle, true)
}
