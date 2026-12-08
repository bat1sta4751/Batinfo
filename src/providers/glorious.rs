use std::collections::HashSet;
use std::thread;
use std::time::{Duration, Instant};

use crate::models::{ChargeState, ConnectionKind, DeviceBatteryInfo, PeripheralKind};
use crate::native::OwnedHandle;
use crate::native::hid::{self, HidDeviceDescriptor};
use crate::providers::BatteryProvider;

pub const VENDOR_ID_GLORIOUS: u16 = 0x258A;

struct GloriousModel {
    canonical_id: &'static str,
    name: &'static str,
    is_wired: bool,
}

fn lookup_known_glorious(pid: u16) -> Option<GloriousModel> {
    let m = match pid {
        // Glorious Model O / D / O- / D- Wireless (Sinowealth VID 0x258A)
        0x2011 => GloriousModel { canonical_id: "glorious:model_o_wireless", name: "Glorious Model O Wireless", is_wired: true },
        0x2022 => GloriousModel { canonical_id: "glorious:model_o_wireless", name: "Glorious Model O Wireless", is_wired: false },
        0x2012 => GloriousModel { canonical_id: "glorious:model_d_wireless", name: "Glorious Model D Wireless", is_wired: true },
        0x2023 => GloriousModel { canonical_id: "glorious:model_d_wireless", name: "Glorious Model D Wireless", is_wired: false },
        0x2013 => GloriousModel { canonical_id: "glorious:model_o_minus_wireless", name: "Glorious Model O- Wireless", is_wired: true },
        0x2024 => GloriousModel { canonical_id: "glorious:model_o_minus_wireless", name: "Glorious Model O- Wireless", is_wired: false },
        0x2014 => GloriousModel { canonical_id: "glorious:model_d_minus_wireless", name: "Glorious Model D- Wireless", is_wired: true },
        0x2025 => GloriousModel { canonical_id: "glorious:model_d_minus_wireless", name: "Glorious Model D- Wireless", is_wired: false },
        0x2015 => GloriousModel { canonical_id: "glorious:model_i_2_wireless", name: "Glorious Model I 2 Wireless", is_wired: true },
        0x2026 => GloriousModel { canonical_id: "glorious:model_i_2_wireless", name: "Glorious Model I 2 Wireless", is_wired: false },
        0x2017 => GloriousModel { canonical_id: "glorious:model_o_2_wireless", name: "Glorious Model O 2 Wireless", is_wired: true },
        0x2028 => GloriousModel { canonical_id: "glorious:model_o_2_wireless", name: "Glorious Model O 2 Wireless", is_wired: false },
        0x2018 => GloriousModel { canonical_id: "glorious:model_d_2_wireless", name: "Glorious Model D 2 Wireless", is_wired: true },
        0x2029 => GloriousModel { canonical_id: "glorious:model_d_2_wireless", name: "Glorious Model D 2 Wireless", is_wired: false },
        _ => return None,
    };
    Some(m)
}

/// Reads battery telemetry from Glorious wireless gaming mice (Model O/O-/D/D-/O 2/D 2/I 2 Wireless,
/// Sinowealth VID `0x258A`) via the `0x83` HID feature report query.
pub struct GloriousProvider;

impl BatteryProvider for GloriousProvider {
    fn query(&self, hid_devices: &[HidDeviceDescriptor]) -> Vec<DeviceBatteryInfo> {
        let mut results = Vec::new();
        let mut seen_ids = HashSet::new();

        let mut candidates: Vec<&HidDeviceDescriptor> = hid_devices
            .iter()
            .filter(|d| {
                d.vendor_id == VENDOR_ID_GLORIOUS
                    && d.feature_report_len >= 65
                    && (lookup_known_glorious(d.product_id).is_some()
                        || d.product_name
                            .as_deref()
                            .map(|n| {
                                let l = n.to_ascii_lowercase();
                                l.contains("glorious") && (l.contains("wireless") || l.contains("model "))
                            })
                            .unwrap_or(false))
            })
            .collect();

        if candidates.is_empty() {
            return results;
        }

        // Prefer wired charging interface before wireless dongle
        candidates.sort_by_key(|d| {
            let wired = lookup_known_glorious(d.product_id).map(|m| m.is_wired).unwrap_or(false);
            if wired { 0 } else { 1 }
        });

        for dev in candidates {
            let (cid, name, is_wired) = match lookup_known_glorious(dev.product_id) {
                Some(m) => (m.canonical_id.to_string(), m.name.to_string(), m.is_wired),
                None => {
                    let raw = dev
                        .product_name
                        .as_deref()
                        .unwrap_or("Glorious Wireless Mouse")
                        .trim();
                    let slug: String = raw
                        .to_ascii_lowercase()
                        .replace("wireless", "")
                        .replace("dongle", "")
                        .chars()
                        .filter(|c| c.is_ascii_alphanumeric())
                        .collect();
                    let wired = !raw.to_ascii_lowercase().contains("dongle")
                        && !raw.to_ascii_lowercase().contains("receiver");
                    (format!("glorious:{slug}"), raw.to_string(), wired)
                }
            };

            if seen_ids.contains(&cid) {
                continue;
            }

            let mut handle = hid::open_device(&dev.device_path, true, true, false);
            if !handle.is_valid() {
                handle = hid::open_device(&dev.device_path, false, false, false);
                if !handle.is_valid() {
                    continue;
                }
            }

            if let Some((pct_opt, state, online)) = query_glorious_battery(&handle, dev.feature_report_len as usize) {
                seen_ids.insert(cid.clone());
                let final_state = if is_wired && online {
                    if pct_opt == Some(100) { ChargeState::Full } else { ChargeState::Charging }
                } else {
                    state
                };
                results.push(DeviceBatteryInfo {
                    id: cid,
                    name,
                    provider_name: "Glorious".to_string(),
                    kind: PeripheralKind::Mouse,
                    connection: if is_wired { ConnectionKind::Wired } else { ConnectionKind::UsbDongle },
                    battery_percent: if online { pct_opt } else { None },
                    is_approximate: false,
                    charge_state: final_state,
                    is_online: online,
                    is_last_known: false,
                    offline_cached_percent: None,
                    vendor_id: dev.vendor_id,
                    product_id: dev.product_id,
                    last_updated: Instant::now(),
                    precision_rank: 92,
                });
            }
        }

        results
    }
}

pub fn build_glorious_battery_request(report_len: usize) -> Vec<u8> {
    let mut req = vec![0u8; report_len.max(65)];
    // Report ID 0x00, Sinowealth/Glorious battery query: [0x00, 0x00, 0x00, 0x02, 0x02, 0x01, 0x83]
    req[3] = 0x02;
    req[4] = 0x02;
    req[5] = 0x01;
    req[6] = 0x83;
    req
}

fn query_glorious_battery(handle: &OwnedHandle, report_len: usize) -> Option<(Option<u8>, ChargeState, bool)> {
    let req = build_glorious_battery_request(report_len);
    if !hid::set_feature(handle, &req) {
        return None;
    }
    thread::sleep(Duration::from_millis(45));
    let mut resp = vec![0u8; report_len.max(65)];
    resp[0] = 0x00;
    if !hid::get_feature(handle, &mut resp) {
        return None;
    }
    parse_glorious_battery_response(&resp)
}

/// Parses Glorious Sinowealth `0x83` battery feature report response.
/// Standard Model O/D Wireless response:
/// - `resp[1] == 0xA1` (echo) or `resp[6] == 0x83`
/// - `resp[8]` = battery percentage (1..=100; 0 when sleeping/off)
/// - `resp[7]` = status (`0x00` = awake/discharging, `0x01` = charging, `0x03` = sleeping/off)
/// Also handles compact `[0x83, status, pct, chg]` variants.
pub fn parse_glorious_battery_response(resp: &[u8]) -> Option<(Option<u8>, ChargeState, bool)> {
    if resp.len() < 9 {
        return None;
    }

    if resp[6] == 0x83 || (resp[1] == 0xA1 && resp[4] == 0x02) {
        let status = resp[7];
        let pct = resp[8];
        // Status 0x03 or pct == 0 on dongle indicates mouse is sleeping / turned off
        if status == 0x03 || pct == 0 {
            return Some((None, ChargeState::Unknown, false));
        }
        if pct > 100 {
            return None;
        }
        let charging = status == 0x01;
        let state = if charging {
            if pct >= 100 { ChargeState::Full } else { ChargeState::Charging }
        } else {
            ChargeState::Discharging
        };
        return Some((Some(pct), state, true));
    }

    if resp[0] == 0x83 || resp[1] == 0x83 {
        let offset = if resp[0] == 0x83 { 0 } else { 1 };
        let pct = resp.get(offset + 2).copied()?;
        let flags = resp.get(offset + 3).copied().unwrap_or(0);
        if pct == 0 {
            return Some((None, ChargeState::Unknown, false));
        }
        if pct > 100 {
            return None;
        }
        let charging = (flags & 0x01) != 0;
        let state = if charging {
            if pct >= 100 { ChargeState::Full } else { ChargeState::Charging }
        } else {
            ChargeState::Discharging
        };
        return Some((Some(pct), state, true));
    }

    None
}
