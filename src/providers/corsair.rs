use std::collections::HashSet;
use std::time::Instant;

use crate::models::{ChargeState, ConnectionKind, DeviceBatteryInfo, PeripheralKind};
use crate::native::OwnedHandle;
use crate::native::hid::{self, HidDeviceDescriptor};
use crate::providers::{BatteryProvider, classify_device};

const VENDOR_ID_CORSAIR: u16 = 0x1B1C;

#[derive(Clone, Copy)]
enum CorsairProtocol {
    LegacyHeadset,
    Slipstream { multi_slot: bool },
}

fn lookup_known_corsair(pid: u16) -> Option<(&'static str, PeripheralKind, CorsairProtocol, bool)> {
    Some(match pid {
        // Legacy Corsair wireless headsets
        0x0A14 => ("Corsair Void Pro Wireless", PeripheralKind::Headset, CorsairProtocol::LegacyHeadset, false),
        0x0A55 => ("Corsair Void Elite Wireless", PeripheralKind::Headset, CorsairProtocol::LegacyHeadset, false),
        0x0A38 => ("Corsair HS70 Wireless", PeripheralKind::Headset, CorsairProtocol::LegacyHeadset, false),
        0x0A4F => ("Corsair HS70 Pro Wireless", PeripheralKind::Headset, CorsairProtocol::LegacyHeadset, false),

        // Slipstream / Bragi Wireless Headsets (complete Virtuoso, HS80, HS65, HS55 family)
        0x0A3D | 0x0A5B => ("Corsair Virtuoso Wireless", PeripheralKind::Headset, CorsairProtocol::Slipstream { multi_slot: false }, true),
        0x0A3E | 0x0A5C => ("Corsair Virtuoso Wireless", PeripheralKind::Headset, CorsairProtocol::Slipstream { multi_slot: false }, false),
        0x0A3F | 0x0A43 => ("Corsair Virtuoso SE Wireless", PeripheralKind::Headset, CorsairProtocol::Slipstream { multi_slot: false }, true),
        0x0A40 | 0x0A44 => ("Corsair Virtuoso SE Wireless", PeripheralKind::Headset, CorsairProtocol::Slipstream { multi_slot: false }, false),
        0x0A41 | 0x0A5D => ("Corsair Virtuoso Wireless", PeripheralKind::Headset, CorsairProtocol::Slipstream { multi_slot: false }, true),
        0x0A42 | 0x0A5E => ("Corsair Virtuoso Wireless", PeripheralKind::Headset, CorsairProtocol::Slipstream { multi_slot: false }, false),
        0x0A63 => ("Corsair Virtuoso XT", PeripheralKind::Headset, CorsairProtocol::Slipstream { multi_slot: false }, true),
        0x0A64 => ("Corsair Virtuoso XT", PeripheralKind::Headset, CorsairProtocol::Slipstream { multi_slot: false }, false),
        0x0A6A => ("Corsair HS80 RGB Wireless", PeripheralKind::Headset, CorsairProtocol::Slipstream { multi_slot: false }, true),
        0x0A6B => ("Corsair HS80 RGB Wireless", PeripheralKind::Headset, CorsairProtocol::Slipstream { multi_slot: false }, false),
        0x0A72 => ("Corsair HS80 Max Wireless", PeripheralKind::Headset, CorsairProtocol::Slipstream { multi_slot: false }, true),
        0x0A73 => ("Corsair HS80 Max Wireless", PeripheralKind::Headset, CorsairProtocol::Slipstream { multi_slot: false }, false),
        0x0A7A => ("Corsair HS55 Wireless", PeripheralKind::Headset, CorsairProtocol::Slipstream { multi_slot: false }, false),
        0x0A7E => ("Corsair HS65 Wireless", PeripheralKind::Headset, CorsairProtocol::Slipstream { multi_slot: false }, false),
        0x0A96 | 0x0A97 => ("Corsair Virtuoso Max Wireless", PeripheralKind::Headset, CorsairProtocol::Slipstream { multi_slot: false }, false),

        // Slipstream Wireless Keyboards
        0x1B62 => ("Corsair K57 RGB Wireless", PeripheralKind::Keyboard, CorsairProtocol::Slipstream { multi_slot: false }, true),
        0x1B6E => ("Corsair K57 RGB Wireless", PeripheralKind::Keyboard, CorsairProtocol::Slipstream { multi_slot: false }, false),
        0x1B45 => ("Corsair K63 Wireless", PeripheralKind::Keyboard, CorsairProtocol::Slipstream { multi_slot: false }, true),
        0x1B4B => ("Corsair K63 Wireless", PeripheralKind::Keyboard, CorsairProtocol::Slipstream { multi_slot: false }, false),
        0x1BC3 => ("Corsair K65 Plus Wireless", PeripheralKind::Keyboard, CorsairProtocol::Slipstream { multi_slot: false }, true),
        0x1BC4 => ("Corsair K65 Plus Wireless", PeripheralKind::Keyboard, CorsairProtocol::Slipstream { multi_slot: false }, false),
        0x1BAF => ("Corsair K70 Pro Mini Wireless", PeripheralKind::Keyboard, CorsairProtocol::Slipstream { multi_slot: false }, true),
        0x1BB0 => ("Corsair K70 Pro Mini Wireless", PeripheralKind::Keyboard, CorsairProtocol::Slipstream { multi_slot: false }, false),
        0x1BAB => ("Corsair K100 Air Wireless", PeripheralKind::Keyboard, CorsairProtocol::Slipstream { multi_slot: false }, true),
        0x1BAC => ("Corsair K100 Air Wireless", PeripheralKind::Keyboard, CorsairProtocol::Slipstream { multi_slot: false }, false),
        0x2B01 => ("Corsair K70 Core TKL Wireless", PeripheralKind::Keyboard, CorsairProtocol::Slipstream { multi_slot: false }, false),

        // Slipstream Wireless Mice
        0x1B7D => ("Corsair Dark Core RGB Pro", PeripheralKind::Mouse, CorsairProtocol::Slipstream { multi_slot: false }, true),
        0x1B7E => ("Corsair Dark Core RGB Pro", PeripheralKind::Mouse, CorsairProtocol::Slipstream { multi_slot: false }, false),
        0x1B7F => ("Corsair Dark Core RGB Pro SE", PeripheralKind::Mouse, CorsairProtocol::Slipstream { multi_slot: false }, true),
        0x1B80 => ("Corsair Dark Core RGB Pro SE", PeripheralKind::Mouse, CorsairProtocol::Slipstream { multi_slot: false }, false),
        0x1B5E => ("Corsair Harpoon RGB Wireless", PeripheralKind::Mouse, CorsairProtocol::Slipstream { multi_slot: false }, true),
        0x1B65 => ("Corsair Harpoon RGB Wireless", PeripheralKind::Mouse, CorsairProtocol::Slipstream { multi_slot: false }, false),
        0x1B4C => ("Corsair Ironclaw RGB Wireless", PeripheralKind::Mouse, CorsairProtocol::Slipstream { multi_slot: false }, true),
        0x1B66 => ("Corsair Ironclaw RGB Wireless", PeripheralKind::Mouse, CorsairProtocol::Slipstream { multi_slot: false }, false),
        0x1B97 => ("Corsair Sabre RGB Pro Wireless", PeripheralKind::Mouse, CorsairProtocol::Slipstream { multi_slot: false }, true),
        0x1B98 => ("Corsair Sabre RGB Pro Wireless", PeripheralKind::Mouse, CorsairProtocol::Slipstream { multi_slot: false }, false),
        0x1B7C => ("Corsair Katar Pro Wireless", PeripheralKind::Mouse, CorsairProtocol::Slipstream { multi_slot: false }, false),
        0x1BB1 => ("Corsair Nightsabre Wireless", PeripheralKind::Mouse, CorsairProtocol::Slipstream { multi_slot: false }, true),
        0x1BB2 => ("Corsair Nightsabre Wireless", PeripheralKind::Mouse, CorsairProtocol::Slipstream { multi_slot: false }, false),
        0x1BB3 => ("Corsair Scimitar Elite Wireless", PeripheralKind::Mouse, CorsairProtocol::Slipstream { multi_slot: false }, true),
        0x1BB4 => ("Corsair Scimitar Elite Wireless", PeripheralKind::Mouse, CorsairProtocol::Slipstream { multi_slot: false }, false),
        0x1BB5 => ("Corsair Darkstar Wireless", PeripheralKind::Mouse, CorsairProtocol::Slipstream { multi_slot: false }, true),
        0x1BB6 => ("Corsair Darkstar Wireless", PeripheralKind::Mouse, CorsairProtocol::Slipstream { multi_slot: false }, false),
        0x1BC0 => ("Corsair M75 Air Wireless", PeripheralKind::Mouse, CorsairProtocol::Slipstream { multi_slot: false }, true),
        0x1BC1 => ("Corsair M75 Air Wireless", PeripheralKind::Mouse, CorsairProtocol::Slipstream { multi_slot: false }, false),
        0x1BC6 | 0x1BF1 => ("Corsair M75 Wireless", PeripheralKind::Mouse, CorsairProtocol::Slipstream { multi_slot: false }, true),
        0x1BC7 | 0x1BF0 => ("Corsair M75 Wireless", PeripheralKind::Mouse, CorsairProtocol::Slipstream { multi_slot: false }, false),

        // Multi-device Slipstream USB receivers (can pair mouse + keyboard + headset simultaneously)
        0x1B7A | 0x1BA6 | 0x1B81 => ("Corsair Slipstream Wireless", PeripheralKind::Other, CorsairProtocol::Slipstream { multi_slot: true }, false),
        _ => return None,
    })
}

pub struct CorsairProvider;

impl BatteryProvider for CorsairProvider {
    fn query(&self, hid_devices: &[HidDeviceDescriptor]) -> Vec<DeviceBatteryInfo> {
        let mut results = Vec::new();
        let mut seen_ids = HashSet::new();

        let mut candidates: Vec<&HidDeviceDescriptor> = hid_devices
            .iter()
            .filter(|d| {
                d.vendor_id == VENDOR_ID_CORSAIR
                    && d.usage_page >= 0xFF00
                    && d.output_report_len >= 32
                    && d.input_report_len >= 32
            })
            .collect();

        if candidates.is_empty() {
            return results;
        }

        // Prefer wired charging PIDs first, then Bragi command interface (UP=0xFF42, U=0x0001, 64/65-byte reports)
        candidates.sort_by_key(|d| {
            let wired = lookup_known_corsair(d.product_id).map(|m| m.3).unwrap_or(false);
            (
                if wired { 0 } else { 1 },
                if d.usage_page == 0xFF42 { 0 } else { 1 },
                if d.usage == 0x0001 { 0 } else { 1 },
                if d.output_report_len >= 64 { 0 } else { 1 },
            )
        });

        let mut offline_candidates: Vec<DeviceBatteryInfo> = Vec::new();

        for dev in candidates {
            let resolved = lookup_known_corsair(dev.product_id)
                .map(|(n, k, p, w)| (n.to_string(), k, p, w))
                .or_else(|| auto_detect_corsair(dev));

            let Some((name, kind, proto, is_wired)) = resolved else {
                continue;
            };

            let base_id = canonical_corsair_id(&name, None);
            if seen_ids.contains(&base_id) {
                continue;
            }

            let handle = hid::open_device(&dev.device_path, true, true, true);
            if !handle.is_valid() {
                continue;
            }

            match proto {
                CorsairProtocol::LegacyHeadset => {
                    if let Some(found) = query_legacy_headset(&handle, dev, &name) {
                        if seen_ids.insert(found.id.clone()) {
                            results.push(found);
                        }
                    }
                }
                CorsairProtocol::Slipstream { multi_slot } => {
                    let (online_list, saw_bragi_offline) =
                        query_slipstream(&handle, dev, &name, kind, is_wired, multi_slot);
                    for found in online_list {
                        if seen_ids.insert(found.id.clone()) {
                            results.push(found);
                        }
                    }
                    if saw_bragi_offline && !multi_slot && !is_wired {
                        offline_candidates.push(DeviceBatteryInfo {
                            id: base_id,
                            name,
                            provider_name: "Corsair".to_string(),
                            kind,
                            connection: ConnectionKind::UsbDongle,
                            battery_percent: None,
                            is_approximate: false,
                            charge_state: ChargeState::Unknown,
                            is_online: false,
                            is_last_known: false,
                            offline_cached_percent: None,
                            vendor_id: dev.vendor_id,
                            product_id: dev.product_id,
                            last_updated: Instant::now(),
                            precision_rank: 90,
                        });
                    }
                }
            }
        }

        // Only emit offline dongle entries if no other interface for the same headset/device succeeded
        for off in offline_candidates {
            if seen_ids.insert(off.id.clone()) {
                results.push(off);
            }
        }

        results
    }
}

fn auto_detect_corsair(dev: &HidDeviceDescriptor) -> Option<(String, PeripheralKind, CorsairProtocol, bool)> {
    let raw = dev.product_name.as_deref()?.trim();
    if raw.is_empty() {
        return None;
    }
    let lower = raw.to_ascii_lowercase();
    if lower.contains("virtuoso")
        || lower.contains("hs80")
        || lower.contains("hs65")
        || lower.contains("hs55")
        || lower.contains("void")
        || lower.contains("wireless")
        || lower.contains("slipstream")
    {
        let k = classify_device(Some(raw), 0, 0);
        let mut clean = raw.to_string();
        for suffix in [" Wireless Receiver", " USB Receiver", " Dongle", " Receiver"] {
            if clean.len() > suffix.len() && clean[clean.len() - suffix.len()..].eq_ignore_ascii_case(suffix) {
                clean.truncate(clean.len() - suffix.len());
                clean = clean.trim().to_string();
            }
        }
        let is_wired = !lower.contains("dongle") && !lower.contains("receiver") && !lower.contains("slipstream");
        Some((
            clean,
            if k == PeripheralKind::Unknown { PeripheralKind::Other } else { k },
            CorsairProtocol::Slipstream {
                multi_slot: lower.contains("slipstream") && !lower.contains("virtuoso") && !lower.contains("hs"),
            },
            is_wired,
        ))
    } else {
        None
    }
}

fn canonical_corsair_id(name: &str, slot: Option<u8>) -> String {
    let slug: String = name
        .to_ascii_lowercase()
        .replace("rgb", "")
        .replace("wireless", "")
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect();
    match slot {
        Some(s) => format!("corsair:{slug}:{s:02X}"),
        None => format!("corsair:{slug}"),
    }
}

fn query_legacy_headset(handle: &OwnedHandle, dev: &HidDeviceDescriptor, name: &str) -> Option<DeviceBatteryInfo> {
    let mut cmd = vec![0u8; (dev.output_report_len as usize).max(64)];
    cmd[0] = 0xC9;
    cmd[1] = 0x64;
    if hid::write_overlapped(handle, &cmd, 150) <= 0 {
        return None;
    }
    let mut resp = vec![0u8; (dev.input_report_len as usize).max(64)];
    if hid::read_overlapped(handle, &mut resp, 150) < 5 {
        return None;
    }
    let (pct, state) = parse_legacy_headset(&resp)?;
    Some(DeviceBatteryInfo {
        id: canonical_corsair_id(name, None),
        name: name.to_string(),
        provider_name: "Corsair".to_string(),
        kind: PeripheralKind::Headset,
        connection: ConnectionKind::UsbDongle,
        battery_percent: Some(pct),
        is_approximate: false,
        charge_state: state,
        is_online: true,
        is_last_known: false,
        offline_cached_percent: None,
        vendor_id: dev.vendor_id,
        product_id: dev.product_id,
        last_updated: Instant::now(),
        precision_rank: 90,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BragiPropertyReply {
    Value(u16),
    DeviceOffline,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BragiFraming {
    ReportId(u8),   // [rid, dest, 0x02, prop, ...]
    ZeroPrefixed02, // [0x00, 0x02, dest, 0x02, prop, ...]
}

/// Sends a single Corsair Bragi `GET_PROPERTY` (`cmd = 0x02`) request using the exact HID report
/// length and probing known Virtuoso / Slipstream Report IDs & framings:
/// - `[0x02, dest, 0x02, prop]` (Virtuoso SE/XT/RGB numbered Output Report ID `0x02`)
/// - `[0x00, dest, 0x02, prop]` (Slipstream bare Report ID `0x00`)
/// - `[0x00, 0x02, dest, 0x02, prop]` (Report ID `0x00` with `0x02` Bragi header byte)
/// - `[0x01, dest, 0x02, prop]` / `[0x03, dest, 0x02, prop]`
fn send_bragi_get_property(
    handle: &OwnedHandle,
    out_len: usize,
    in_len: usize,
    preferred: Option<BragiFraming>,
    dest: u8,
    prop_id: u8,
) -> Option<(BragiFraming, BragiPropertyReply)> {
    let framings: Vec<BragiFraming> = match preferred {
        Some(f) => vec![f],
        None => vec![
            BragiFraming::ReportId(0x02),
            BragiFraming::ReportId(0x00),
            BragiFraming::ZeroPrefixed02,
            BragiFraming::ReportId(0x01),
            BragiFraming::ReportId(0x03),
        ],
    };

    for framing in framings {
        let mut cmd = vec![0u8; out_len];
        match framing {
            BragiFraming::ReportId(rid) => {
                cmd[0] = rid;
                cmd[1] = dest;
                cmd[2] = 0x02; // GET_PROPERTY
                cmd[3] = prop_id;
            }
            BragiFraming::ZeroPrefixed02 => {
                cmd[0] = 0x00;
                cmd[1] = 0x02;
                cmd[2] = dest;
                cmd[3] = 0x02; // GET_PROPERTY
                cmd[4] = prop_id;
            }
        }

        hid::flush_queue(handle);
        if hid::write_overlapped(handle, &cmd, 120) <= 0 {
            continue;
        }

        let mut resp = vec![0u8; in_len];
        for _ in 0..4 {
            let n = hid::read_overlapped(handle, &mut resp, 140);
            if n < 6 {
                break;
            }
            if let Some(reply) = parse_bragi_property_reply(&resp[..n as usize], dest) {
                return Some((framing, reply));
            }
        }
    }
    None
}

fn query_slipstream(
    handle: &OwnedHandle,
    dev: &HidDeviceDescriptor,
    name: &str,
    kind: PeripheralKind,
    is_wired: bool,
    multi_slot: bool,
) -> (Vec<DeviceBatteryInfo>, bool) {
    let mut out = Vec::new();
    let mut saw_offline = false;
    let out_len = dev.output_report_len as usize;
    let in_len = dev.input_report_len as usize;
    if out_len < 6 || in_len < 6 {
        return (out, false);
    }

    let dests: &[u8] = if multi_slot {
        &[0x09, 0x0A, 0x0B, 0x08]
    } else if is_wired {
        &[0x08, 0x09]
    } else {
        &[0x09, 0x0A, 0x08]
    };

    let mut working_framing: Option<BragiFraming> = None;

    for &dest in dests {
        let Some((framing, reply)) = send_bragi_get_property(handle, out_len, in_len, working_framing, dest, 0x0F) else {
            continue;
        };
        working_framing = Some(framing);

        let pct = match reply {
            BragiPropertyReply::Value(raw_val) => match decode_bragi_battery_value(raw_val) {
                Some(p) => p,
                None => {
                    if dest != 0x08 {
                        saw_offline = true;
                    }
                    continue;
                }
            },
            BragiPropertyReply::DeviceOffline => {
                if dest != 0x08 {
                    saw_offline = true;
                }
                continue;
            }
        };

        let mut charge_state = ChargeState::Discharging;
        if let Some((_, BragiPropertyReply::Value(chg_val))) =
            send_bragi_get_property(handle, out_len, in_len, working_framing, dest, 0x10)
        {
            charge_state = decode_bragi_charging_state((chg_val & 0xFF) as u8, pct);
        }

        let display_name = if multi_slot {
            format!("{} #{}", name, dest.saturating_sub(0x08) + 1)
        } else {
            name.to_string()
        };

        out.push(DeviceBatteryInfo {
            id: canonical_corsair_id(name, if multi_slot { Some(dest) } else { None }),
            name: display_name,
            provider_name: "Corsair".to_string(),
            kind,
            connection: if is_wired { ConnectionKind::Wired } else { ConnectionKind::UsbDongle },
            battery_percent: Some(pct),
            is_approximate: false,
            charge_state,
            is_online: true,
            is_last_known: false,
            offline_cached_percent: None,
            vendor_id: dev.vendor_id,
            product_id: dev.product_id,
            last_updated: Instant::now(),
            precision_rank: 90,
        });

        if !multi_slot {
            break;
        }
    }

    (out, saw_offline)
}

pub fn parse_legacy_headset(resp: &[u8]) -> Option<(u8, ChargeState)> {
    if resp.len() < 5 || resp[0] != 0xC9 || resp[1] != 0x64 {
        return None;
    }
    let raw = resp[2];
    let status = resp[4];
    if status == 0 {
        return None;
    }
    let charging = (raw & 0x80) != 0 || matches!(status, 4 | 5);
    let val = raw & 0x7F;
    if val > 100 {
        return None;
    }
    let state = if charging {
        if val >= 100 { ChargeState::Full } else { ChargeState::Charging }
    } else {
        ChargeState::Discharging
    };
    Some((val, state))
}

/// Parses a Corsair Bragi `GET_PROPERTY` (`cmd = 0x02`) response packet regardless of whether
/// Windows prefixed Input Report ID `0x00`/`0x01`/`0x02`/`0x03` or `[0x00, 0x02]`.
/// Layout after optional header: `[dest, cmd(0x02), err, val_lo, val_hi, ...]`
pub fn parse_bragi_property_reply(resp: &[u8], expected_dest: u8) -> Option<BragiPropertyReply> {
    if resp.len() < 6 {
        return None;
    }

    let dest_matches = |b: u8| b == expected_dest || b == 0x00 || (b & 0x0F) == (expected_dest & 0x0F);

    let offset = if resp.len() >= 6 && resp[0] <= 0x03 && resp[2] == 0x02 && dest_matches(resp[1]) {
        1
    } else if resp.len() >= 7 && resp[0] == 0x00 && resp[1] <= 0x03 && resp[3] == 0x02 && dest_matches(resp[2]) {
        2
    } else if resp[1] == 0x02 && dest_matches(resp[0]) {
        0
    } else {
        return None;
    };

    if resp.len() < offset + 5 {
        return None;
    }

    let err = resp[offset + 2];
    if err != 0 {
        return Some(BragiPropertyReply::DeviceOffline);
    }

    let val = (resp[offset + 3] as u16) | ((resp[offset + 4] as u16) << 8);
    Some(BragiPropertyReply::Value(val))
}

pub fn decode_bragi_battery_value(raw: u16) -> Option<u8> {
    if raw == 0 || raw > 1000 {
        return None;
    }
    let pct = ((raw as f64) / 10.0).round() as u8;
    Some(pct.clamp(1, 100))
}

pub fn decode_bragi_charging_state(code: u8, pct: u8) -> ChargeState {
    match code {
        1 => {
            if pct >= 100 {
                ChargeState::Full
            } else {
                ChargeState::Charging
            }
        }
        2 => ChargeState::Discharging,
        3 => ChargeState::Full,
        _ => ChargeState::Discharging,
    }
}

#[cfg(test)]
pub fn parse_slipstream_battery(resp: &[u8]) -> Option<u8> {
    match parse_bragi_property_reply(resp, 0x09).or_else(|| parse_bragi_property_reply(resp, 0x08))? {
        BragiPropertyReply::Value(v) => decode_bragi_battery_value(v),
        BragiPropertyReply::DeviceOffline => None,
    }
}
