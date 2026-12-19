use std::collections::HashSet;
use std::time::Instant;

use crate::models::{ChargeState, ConnectionKind, DeviceBatteryInfo, PeripheralKind};
use crate::native::OwnedHandle;
use crate::native::hid::{self, HidDeviceDescriptor};
use crate::providers::{BatteryProvider, classify_device};

pub const VENDOR_ID_ASUS: u16 = 0x0B05;

struct AsusRogModel {
    canonical_id: &'static str,
    name: &'static str,
    kind: PeripheralKind,
    is_wired: bool,
    is_omni_receiver: bool,
}

fn lookup_known_asus_rog(pid: u16) -> Option<AsusRogModel> {
    let m = match pid {
        // ASUS ROG Wireless Mice (wired + 2.4GHz dongle share canonical_id so charging never duplicates)
        0x197D => AsusRogModel { canonical_id: "asus:rog_gladius_iii_wireless", name: "ASUS ROG Gladius III Wireless", kind: PeripheralKind::Mouse, is_wired: true, is_omni_receiver: false },
        0x197F => AsusRogModel { canonical_id: "asus:rog_gladius_iii_wireless", name: "ASUS ROG Gladius III Wireless", kind: PeripheralKind::Mouse, is_wired: false, is_omni_receiver: false },
        0x1A70 => AsusRogModel { canonical_id: "asus:rog_gladius_iii_aimpoint", name: "ASUS ROG Gladius III Wireless AimPoint", kind: PeripheralKind::Mouse, is_wired: true, is_omni_receiver: false },
        0x1A72 => AsusRogModel { canonical_id: "asus:rog_gladius_iii_aimpoint", name: "ASUS ROG Gladius III Wireless AimPoint", kind: PeripheralKind::Mouse, is_wired: false, is_omni_receiver: false },
        0x195C => AsusRogModel { canonical_id: "asus:rog_keris_wireless", name: "ASUS ROG Keris Wireless", kind: PeripheralKind::Mouse, is_wired: true, is_omni_receiver: false },
        0x1960 => AsusRogModel { canonical_id: "asus:rog_keris_wireless", name: "ASUS ROG Keris Wireless", kind: PeripheralKind::Mouse, is_wired: false, is_omni_receiver: false },
        0x1A66 => AsusRogModel { canonical_id: "asus:rog_keris_aimpoint", name: "ASUS ROG Keris Wireless AimPoint", kind: PeripheralKind::Mouse, is_wired: true, is_omni_receiver: false },
        0x1A68 => AsusRogModel { canonical_id: "asus:rog_keris_aimpoint", name: "ASUS ROG Keris Wireless AimPoint", kind: PeripheralKind::Mouse, is_wired: false, is_omni_receiver: false },
        0x1B14 => AsusRogModel { canonical_id: "asus:rog_keris_ii_ace", name: "ASUS ROG Keris II Ace", kind: PeripheralKind::Mouse, is_wired: true, is_omni_receiver: false },
        0x1B16 => AsusRogModel { canonical_id: "asus:rog_keris_ii_ace", name: "ASUS ROG Keris II Ace", kind: PeripheralKind::Mouse, is_wired: false, is_omni_receiver: false },
        0x1A96 => AsusRogModel { canonical_id: "asus:rog_harpe_ace", name: "ASUS ROG Harpe Ace Aim Lab", kind: PeripheralKind::Mouse, is_wired: true, is_omni_receiver: false },
        0x1A98 => AsusRogModel { canonical_id: "asus:rog_harpe_ace", name: "ASUS ROG Harpe Ace Aim Lab", kind: PeripheralKind::Mouse, is_wired: false, is_omni_receiver: false },
        0x1977 => AsusRogModel { canonical_id: "asus:rog_spatha_x", name: "ASUS ROG Spatha X", kind: PeripheralKind::Mouse, is_wired: true, is_omni_receiver: false },
        0x1979 => AsusRogModel { canonical_id: "asus:rog_spatha_x", name: "ASUS ROG Spatha X", kind: PeripheralKind::Mouse, is_wired: false, is_omni_receiver: false },
        0x1906 => AsusRogModel { canonical_id: "asus:rog_pugio_ii", name: "ASUS ROG Pugio II", kind: PeripheralKind::Mouse, is_wired: true, is_omni_receiver: false },
        0x1908 => AsusRogModel { canonical_id: "asus:rog_pugio_ii", name: "ASUS ROG Pugio II", kind: PeripheralKind::Mouse, is_wired: false, is_omni_receiver: false },
        0x18E3 => AsusRogModel { canonical_id: "asus:rog_chakram", name: "ASUS ROG Chakram", kind: PeripheralKind::Mouse, is_wired: true, is_omni_receiver: false },
        0x18E5 => AsusRogModel { canonical_id: "asus:rog_chakram", name: "ASUS ROG Chakram", kind: PeripheralKind::Mouse, is_wired: false, is_omni_receiver: false },
        0x1A18 => AsusRogModel { canonical_id: "asus:rog_chakram_x", name: "ASUS ROG Chakram X", kind: PeripheralKind::Mouse, is_wired: true, is_omni_receiver: false },
        0x1A1A => AsusRogModel { canonical_id: "asus:rog_chakram_x", name: "ASUS ROG Chakram X", kind: PeripheralKind::Mouse, is_wired: false, is_omni_receiver: false },
        0x1B25 => AsusRogModel { canonical_id: "asus:rog_strix_impact_iii_wireless", name: "ASUS ROG Strix Impact III Wireless", kind: PeripheralKind::Mouse, is_wired: false, is_omni_receiver: false },

        // ASUS ROG Wireless Keyboards
        0x1A83 => AsusRogModel { canonical_id: "asus:rog_azoth", name: "ASUS ROG Azoth", kind: PeripheralKind::Keyboard, is_wired: true, is_omni_receiver: false },
        0x1A85 => AsusRogModel { canonical_id: "asus:rog_azoth", name: "ASUS ROG Azoth", kind: PeripheralKind::Keyboard, is_wired: false, is_omni_receiver: false },
        0x193C => AsusRogModel { canonical_id: "asus:rog_falchion", name: "ASUS ROG Falchion", kind: PeripheralKind::Keyboard, is_wired: true, is_omni_receiver: false },
        0x193E => AsusRogModel { canonical_id: "asus:rog_falchion", name: "ASUS ROG Falchion", kind: PeripheralKind::Keyboard, is_wired: false, is_omni_receiver: false },
        0x1B04 => AsusRogModel { canonical_id: "asus:rog_falchion_rx", name: "ASUS ROG Falchion RX Low Profile", kind: PeripheralKind::Keyboard, is_wired: false, is_omni_receiver: false },
        0x1AAE => AsusRogModel { canonical_id: "asus:rog_scope_ii_96_wireless", name: "ASUS ROG Strix Scope II 96 Wireless", kind: PeripheralKind::Keyboard, is_wired: true, is_omni_receiver: false },
        0x1AB0 => AsusRogModel { canonical_id: "asus:rog_scope_ii_96_wireless", name: "ASUS ROG Strix Scope II 96 Wireless", kind: PeripheralKind::Keyboard, is_wired: false, is_omni_receiver: false },
        0x196B => AsusRogModel { canonical_id: "asus:rog_claymore_ii", name: "ASUS ROG Claymore II", kind: PeripheralKind::Keyboard, is_wired: true, is_omni_receiver: false },
        0x196D => AsusRogModel { canonical_id: "asus:rog_claymore_ii", name: "ASUS ROG Claymore II", kind: PeripheralKind::Keyboard, is_wired: false, is_omni_receiver: false },

        // ASUS ROG Omni Multi-Device Receiver
        0x1ACE => AsusRogModel { canonical_id: "asus:rog_omni_receiver", name: "ASUS ROG Omni Receiver", kind: PeripheralKind::Other, is_wired: false, is_omni_receiver: true },
        _ => return None,
    };
    Some(m)
}

/// Reads battery status from ASUS ROG wireless mice, keyboards, and Omni Receivers (VID `0x0B05`)
/// using the ASUS HID vendor battery query (`0x12, 0x07` for mice / `0x12, 0x01` for keyboards).
pub struct AsusRogProvider;

impl BatteryProvider for AsusRogProvider {
    fn query(&self, hid_devices: &[HidDeviceDescriptor]) -> Vec<DeviceBatteryInfo> {
        let mut results = Vec::new();
        let mut seen_ids = HashSet::new();

        let mut candidates: Vec<&HidDeviceDescriptor> = hid_devices
            .iter()
            .filter(|d| {
                d.vendor_id == VENDOR_ID_ASUS
                    && d.usage_page >= 0xFF00
                    && d.output_report_len >= 16
                    && d.input_report_len >= 16
            })
            .collect();

        if candidates.is_empty() {
            return results;
        }

        // Prefer wired charging interfaces before 2.4GHz dongles so plugging in updates in-place
        candidates.sort_by_key(|d| {
            let wired = lookup_known_asus_rog(d.product_id).map(|m| m.is_wired).unwrap_or(false);
            (
                if wired { 0 } else { 1 },
                if d.output_report_len >= 64 { 0 } else { 1 },
            )
        });

        for dev in candidates {
            let resolved = lookup_known_asus_rog(dev.product_id)
                .map(|m| {
                    (
                        m.canonical_id.to_string(),
                        m.name.to_string(),
                        m.kind,
                        m.is_wired,
                        m.is_omni_receiver,
                    )
                })
                .or_else(|| auto_detect_asus_rog(dev));

            let Some((cid, name, kind, is_wired, is_omni)) = resolved else {
                continue;
            };
            if seen_ids.contains(&cid) {
                continue;
            }

            let handle = hid::open_device(&dev.device_path, true, true, true);
            if !handle.is_valid() {
                continue;
            }

            if is_omni {
                // Omni receiver can carry both a mouse (0x12/0x07) and a keyboard (0x12/0x01)
                let mut found_omni = false;
                if let Some((pct, state, online)) = query_asus_battery(&handle, dev, 0x07) {
                    let id = format!("{cid}:mouse");
                    if seen_ids.insert(id.clone()) {
                        results.push(build_asus_info(
                            dev,
                            id,
                            "ASUS ROG Mouse (Omni)".to_string(),
                            PeripheralKind::Mouse,
                            ConnectionKind::UsbDongle,
                            if online { Some(pct) } else { None },
                            state,
                            online,
                        ));
                        found_omni = true;
                    }
                }
                if let Some((pct, state, online)) = query_asus_battery(&handle, dev, 0x01) {
                    let id = format!("{cid}:kb");
                    if seen_ids.insert(id.clone()) {
                        results.push(build_asus_info(
                            dev,
                            id,
                            "ASUS ROG Keyboard (Omni)".to_string(),
                            PeripheralKind::Keyboard,
                            ConnectionKind::UsbDongle,
                            if online { Some(pct) } else { None },
                            state,
                            online,
                        ));
                        found_omni = true;
                    }
                }
                if found_omni {
                    seen_ids.insert(cid);
                }
                continue;
            }

            let subcmds: &[u8] = if kind == PeripheralKind::Keyboard {
                &[0x01, 0x07]
            } else {
                &[0x07, 0x01]
            };

            let mut reading = None;
            for &sub in subcmds {
                if let Some(r) = query_asus_battery(&handle, dev, sub) {
                    reading = Some(r);
                    break;
                }
            }

            if let Some((pct, state, online)) = reading {
                seen_ids.insert(cid.clone());
                results.push(build_asus_info(
                    dev,
                    cid,
                    name,
                    kind,
                    if is_wired { ConnectionKind::Wired } else { ConnectionKind::UsbDongle },
                    if online { Some(pct) } else { None },
                    state,
                    online,
                ));
            }
        }

        results
    }
}

fn auto_detect_asus_rog(dev: &HidDeviceDescriptor) -> Option<(String, String, PeripheralKind, bool, bool)> {
    let raw = dev.product_name.as_deref()?.trim();
    if raw.is_empty() {
        return None;
    }
    let lower = raw.to_ascii_lowercase();
    let is_rog_peripheral = lower.contains("rog ")
        || lower.contains("harpe")
        || lower.contains("keris")
        || lower.contains("gladius")
        || lower.contains("spatha")
        || lower.contains("chakram")
        || lower.contains("pugio")
        || lower.contains("azoth")
        || lower.contains("falchion")
        || lower.contains("claymore")
        || lower.contains("scope ii");
    if !is_rog_peripheral || (!lower.contains("wireless") && !lower.contains("dongle") && !lower.contains("omni") && !lower.contains("azoth") && !lower.contains("falchion") && !lower.contains("spatha") && !lower.contains("harpe") && !lower.contains("keris")) {
        return None;
    }
    let is_omni = lower.contains("omni");
    let clean = raw
        .replace(" Wireless Dongle", "")
        .replace(" Dongle", "")
        .replace(" Receiver", "")
        .trim()
        .to_string();
    let slug: String = clean
        .to_ascii_lowercase()
        .replace("wireless", "")
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect();
    let kind = classify_device(Some(&clean), 0, 0);
    let is_wired = !lower.contains("dongle") && !lower.contains("receiver") && !lower.contains("2.4");
    Some((
        format!("asus:{slug}"),
        clean,
        if kind == PeripheralKind::Unknown { PeripheralKind::Mouse } else { kind },
        is_wired,
        is_omni,
    ))
}

fn query_asus_battery(
    handle: &OwnedHandle,
    dev: &HidDeviceDescriptor,
    subcmd: u8,
) -> Option<(u8, ChargeState, bool)> {
    let out_len = (dev.output_report_len as usize).max(64);
    let in_len = (dev.input_report_len as usize).max(64);

    for report_id in [0x00u8, 0x03u8] {
        let mut cmd = vec![0u8; out_len];
        cmd[0] = report_id;
        cmd[1] = 0x12;
        cmd[2] = subcmd;

        hid::flush_queue(handle);
        if hid::write_overlapped(handle, &cmd, 120) <= 0 {
            continue;
        }

        let mut resp = vec![0u8; in_len];
        for _ in 0..3 {
            let n = hid::read_overlapped(handle, &mut resp, 140);
            if n < 6 {
                break;
            }
            if let Some(parsed) = parse_asus_battery_response(&resp[..n as usize], subcmd) {
                return Some(parsed);
            }
        }
    }
    None
}

/// Parses ASUS ROG HID battery reply (`[rid, 0x12, subcmd, ...]`).
/// Supports both standard ASUS ROG mouse/keyboard response layouts:
/// - Layout A (G-Helper / Gladius / Keris / Harpe / Pugio): `[rid, 0x12, 0x07, ..., byte[5]=pct, ..., byte[10]=charging]`
/// - Layout B (compact / unshifted `[0x12, subcmd, ...]`)
/// Returns `Some((percent, charge_state, is_online))`.
pub fn parse_asus_battery_response(resp: &[u8], expected_subcmd: u8) -> Option<(u8, ChargeState, bool)> {
    if resp.len() < 6 {
        return None;
    }

    let offset = if resp[1] == 0x12 && resp[2] == expected_subcmd {
        1
    } else if resp[0] == 0x12 && resp[1] == expected_subcmd {
        0
    } else {
        return None;
    };

    // Standard ASUS ROG layout: offset+4 is battery percentage (0..=100), offset+9 (if present) is charging state
    if resp.len() <= offset + 4 {
        return None;
    }

    let pct_primary = resp[offset + 4];
    let pct_alt = resp[offset + 3];

    // Compact layout: pct in offset+3 (> 1) and charging flag (0 or 1) in offset+4
    let (pct, charging_flag) = if pct_primary <= 1 && pct_alt > 1 && pct_alt <= 100 {
        (pct_alt, pct_primary == 1)
    } else if pct_primary <= 100 {
        let chg = resp.get(offset + 9).copied().unwrap_or(0) != 0;
        (pct_primary, chg)
    } else if pct_alt <= 100 && pct_alt > 0 {
        let chg = resp.get(offset + 4).copied().unwrap_or(0) == 1;
        (pct_alt, chg)
    } else {
        return None;
    };

    if pct == 0 {
        return Some((0, ChargeState::Unknown, false));
    }

    let state = if charging_flag {
        if pct >= 100 { ChargeState::Full } else { ChargeState::Charging }
    } else {
        ChargeState::Discharging
    };

    Some((pct, state, true))
}

#[allow(clippy::too_many_arguments)]
fn build_asus_info(
    dev: &HidDeviceDescriptor,
    id: String,
    name: String,
    kind: PeripheralKind,
    connection: ConnectionKind,
    battery_percent: Option<u8>,
    charge_state: ChargeState,
    is_online: bool,
) -> DeviceBatteryInfo {
    DeviceBatteryInfo {
        id,
        name,
        provider_name: "ASUS ROG".to_string(),
        kind,
        connection,
        battery_percent,
        is_approximate: false,
        charge_state,
        is_online,
        is_last_known: false,
        offline_cached_percent: None,
        vendor_id: dev.vendor_id,
        product_id: dev.product_id,
        last_updated: Instant::now(),
        precision_rank: 92,
    }
}
