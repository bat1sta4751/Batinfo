use std::collections::HashMap;
use std::time::Instant;

use crate::models::{ChargeState, ConnectionKind, DeviceBatteryInfo};
use crate::native::cfgmgr;
use crate::native::hid::HidDeviceDescriptor;
use crate::providers::{BatteryProvider, classify_device};

pub struct BluetoothPnpProvider;

impl BatteryProvider for BluetoothPnpProvider {
    fn query(&self, _hid_devices: &[HidDeviceDescriptor]) -> Vec<DeviceBatteryInfo> {
        let raw = cfgmgr::enumerate_pnp_battery_devices();
        let mut grouped: HashMap<String, Vec<cfgmgr::PnpBatteryDevice>> = HashMap::new();

        for dev in raw {
            let key = if !dev.container_id.is_zero() {
                dev.container_id.to_hex()
            } else {
                dev.name.to_ascii_lowercase()
            };
            grouped.entry(key).or_default().push(dev);
        }

        let mut results = Vec::new();
        for (_key, mut group) in grouped {
            let any_connected = group.iter().any(|d| d.is_connected);

            group.sort_by_key(|d| {
                (
                    if d.is_connected { 0 } else { 1 },
                    if d.battery_percent == 0 { 1 } else { 0 },
                    if d.name.to_ascii_lowercase().contains("hands-free") { 1 } else { 0 },
                    d.name.len(),
                )
            });
            let best = &group[0];
            let clean_name = clean_bluetooth_name(&best.name);
            let stable_id = if !best.container_id.is_zero() {
                format!("bt:{}", best.container_id.to_hex())
            } else {
                format!("bt:{}", clean_name.to_ascii_lowercase().replace(' ', "_"))
            };

            // When Windows reports the paired Bluetooth device is NOT connected (DEVPKEY_Device_IsConnected == false),
            // clear the live percentage and report it as Disconnected / Off, while preserving Windows' cached
            // DEVPKEY_Bluetooth_Battery value in `offline_cached_percent` for the optional "Remember last battery" mode.
            let (battery_percent, charge_state, is_online, offline_cached_percent) = if any_connected {
                (Some(best.battery_percent), ChargeState::Discharging, true, None)
            } else {
                (None, ChargeState::Unknown, false, Some(best.battery_percent))
            };

            results.push(DeviceBatteryInfo {
                id: stable_id,
                kind: classify_device(Some(&clean_name), 0, 0),
                name: clean_name,
                provider_name: "Bluetooth".to_string(),
                connection: ConnectionKind::Bluetooth,
                battery_percent,
                is_approximate: false,
                charge_state,
                is_online,
                is_last_known: false,
                offline_cached_percent,
                vendor_id: 0,
                product_id: 0,
                last_updated: Instant::now(),
                precision_rank: 75,
            });
        }

        results
    }
}

pub fn clean_bluetooth_name(raw_name: &str) -> String {
    let mut name = raw_name.trim().to_string();
    const SUFFIXES: &[&str] = &[
        " Hands-Free AG Audio",
        " Hands-Free AG",
        " Hands-Free HF",
        " Hands-Free",
        " Stereo",
        " Avrcp Transport",
        " Battery Service",
    ];
    for suffix in SUFFIXES {
        if name.len() >= suffix.len() && name[name.len() - suffix.len()..].eq_ignore_ascii_case(suffix) {
            name.truncate(name.len() - suffix.len());
            name = name.trim().to_string();
        }
    }
    name
}
