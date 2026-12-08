use std::collections::HashSet;
use std::time::Instant;

use crate::models::{ChargeState, ConnectionKind, DeviceBatteryInfo, PeripheralKind};
use crate::native::OwnedHandle;
use crate::native::hid::{self, HidDeviceDescriptor};
use crate::providers::BatteryProvider;

const VENDOR_ID_STEELSERIES: u16 = 0x1038;

#[derive(Clone, Copy, PartialEq, Eq)]
enum SteelSeriesProtocol {
    ArctisLegacy,      // [0x06, 0x18] -> byte[2] = %
    ArctisNovaBars,    // [0x00, 0xB0] -> byte[1]=online, byte[2]=0..4/8 bars, byte[3]=charging
    ArctisNovaPercent, // [0x00, 0xB0] -> byte[1]=online(1/3), byte[2]=charging, byte[3]=0..100%
    WirelessHid,       // [0x00, 0xD2] or [0x00, 0x92] -> mice & wireless keyboards (Apex Pro Wireless / Aerox / Prime / Rival)
}

struct SteelSeriesModel {
    canonical_id: &'static str,
    name: &'static str,
    kind: PeripheralKind,
    proto: SteelSeriesProtocol,
    is_wired: bool,
}

fn lookup_known_steelseries(pid: u16) -> Option<SteelSeriesModel> {
    let m = match pid {
        // Legacy Arctis wireless headsets
        0x1260 => SteelSeriesModel { canonical_id: "steelseries:arctis_7", name: "SteelSeries Arctis 7", kind: PeripheralKind::Headset, proto: SteelSeriesProtocol::ArctisLegacy, is_wired: false },
        0x12AD => SteelSeriesModel { canonical_id: "steelseries:arctis_7_2019", name: "SteelSeries Arctis 7 (2019)", kind: PeripheralKind::Headset, proto: SteelSeriesProtocol::ArctisLegacy, is_wired: false },
        0x12D5 => SteelSeriesModel { canonical_id: "steelseries:arctis_7p", name: "SteelSeries Arctis 7P", kind: PeripheralKind::Headset, proto: SteelSeriesProtocol::ArctisLegacy, is_wired: false },
        0x12D7 => SteelSeriesModel { canonical_id: "steelseries:arctis_7x", name: "SteelSeries Arctis 7X", kind: PeripheralKind::Headset, proto: SteelSeriesProtocol::ArctisLegacy, is_wired: false },
        0x12C2 => SteelSeriesModel { canonical_id: "steelseries:arctis_9", name: "SteelSeries Arctis 9", kind: PeripheralKind::Headset, proto: SteelSeriesProtocol::ArctisLegacy, is_wired: false },
        0x1290 => SteelSeriesModel { canonical_id: "steelseries:arctis_pro_wireless", name: "SteelSeries Arctis Pro Wireless", kind: PeripheralKind::Headset, proto: SteelSeriesProtocol::ArctisLegacy, is_wired: false },
        0x12B3 => SteelSeriesModel { canonical_id: "steelseries:arctis_1_wireless", name: "SteelSeries Arctis 1 Wireless", kind: PeripheralKind::Headset, proto: SteelSeriesProtocol::ArctisLegacy, is_wired: false },
        0x12B6 => SteelSeriesModel { canonical_id: "steelseries:arctis_1_xbox", name: "SteelSeries Arctis 1 Wireless Xbox", kind: PeripheralKind::Headset, proto: SteelSeriesProtocol::ArctisLegacy, is_wired: false },

        // Arctis 7+ & Nova 7 / Nova Pro Wireless (0xB0 bar/level layout)
        0x220E => SteelSeriesModel { canonical_id: "steelseries:arctis_7_plus", name: "SteelSeries Arctis 7+", kind: PeripheralKind::Headset, proto: SteelSeriesProtocol::ArctisNovaBars, is_wired: false },
        0x2212 => SteelSeriesModel { canonical_id: "steelseries:arctis_7p_plus", name: "SteelSeries Arctis 7P+", kind: PeripheralKind::Headset, proto: SteelSeriesProtocol::ArctisNovaBars, is_wired: false },
        0x2216 => SteelSeriesModel { canonical_id: "steelseries:arctis_7x_plus", name: "SteelSeries Arctis 7X+", kind: PeripheralKind::Headset, proto: SteelSeriesProtocol::ArctisNovaBars, is_wired: false },
        0x2236 => SteelSeriesModel { canonical_id: "steelseries:arctis_7_destiny", name: "SteelSeries Arctis 7+ Destiny", kind: PeripheralKind::Headset, proto: SteelSeriesProtocol::ArctisNovaBars, is_wired: false },
        0x2202 => SteelSeriesModel { canonical_id: "steelseries:arctis_nova_7", name: "SteelSeries Arctis Nova 7", kind: PeripheralKind::Headset, proto: SteelSeriesProtocol::ArctisNovaBars, is_wired: false },
        0x2206 => SteelSeriesModel { canonical_id: "steelseries:arctis_nova_7x", name: "SteelSeries Arctis Nova 7X", kind: PeripheralKind::Headset, proto: SteelSeriesProtocol::ArctisNovaBars, is_wired: false },
        0x220A => SteelSeriesModel { canonical_id: "steelseries:arctis_nova_7p", name: "SteelSeries Arctis Nova 7P", kind: PeripheralKind::Headset, proto: SteelSeriesProtocol::ArctisNovaBars, is_wired: false },
        0x223A => SteelSeriesModel { canonical_id: "steelseries:arctis_nova_7_d4", name: "SteelSeries Arctis Nova 7 Diablo IV", kind: PeripheralKind::Headset, proto: SteelSeriesProtocol::ArctisNovaBars, is_wired: false },
        0x2258 => SteelSeriesModel { canonical_id: "steelseries:arctis_nova_7x", name: "SteelSeries Arctis Nova 7X", kind: PeripheralKind::Headset, proto: SteelSeriesProtocol::ArctisNovaBars, is_wired: false },
        0x225A => SteelSeriesModel { canonical_id: "steelseries:arctis_nova_7p", name: "SteelSeries Arctis Nova 7P", kind: PeripheralKind::Headset, proto: SteelSeriesProtocol::ArctisNovaBars, is_wired: false },
        0x225C => SteelSeriesModel { canonical_id: "steelseries:arctis_nova_7_dragon", name: "SteelSeries Arctis Nova 7 Dragon", kind: PeripheralKind::Headset, proto: SteelSeriesProtocol::ArctisNovaBars, is_wired: false },
        0x225E => SteelSeriesModel { canonical_id: "steelseries:arctis_nova_7_wow", name: "SteelSeries Arctis Nova 7 WoW", kind: PeripheralKind::Headset, proto: SteelSeriesProtocol::ArctisNovaBars, is_wired: false },
        0x12E0 | 0x225D => SteelSeriesModel { canonical_id: "steelseries:arctis_nova_pro", name: "SteelSeries Arctis Nova Pro Wireless", kind: PeripheralKind::Headset, proto: SteelSeriesProtocol::ArctisNovaBars, is_wired: false },
        0x12E5 => SteelSeriesModel { canonical_id: "steelseries:arctis_nova_pro_x", name: "SteelSeries Arctis Nova Pro Wireless X", kind: PeripheralKind::Headset, proto: SteelSeriesProtocol::ArctisNovaBars, is_wired: false },

        // Arctis Nova 5 / Nova 3 / Nova 7 Gen 2 / GameBuds (0xB0 exact percentage layout)
        0x2232 => SteelSeriesModel { canonical_id: "steelseries:arctis_nova_5", name: "SteelSeries Arctis Nova 5", kind: PeripheralKind::Headset, proto: SteelSeriesProtocol::ArctisNovaPercent, is_wired: false },
        0x2251 => SteelSeriesModel { canonical_id: "steelseries:arctis_nova_5p", name: "SteelSeries Arctis Nova 5P", kind: PeripheralKind::Headset, proto: SteelSeriesProtocol::ArctisNovaPercent, is_wired: false },
        0x2253 => SteelSeriesModel { canonical_id: "steelseries:arctis_nova_5x", name: "SteelSeries Arctis Nova 5X", kind: PeripheralKind::Headset, proto: SteelSeriesProtocol::ArctisNovaPercent, is_wired: false },
        0x2265 | 0x2267 => SteelSeriesModel { canonical_id: "steelseries:arctis_nova_3", name: "SteelSeries Arctis Nova 3 Wireless", kind: PeripheralKind::Headset, proto: SteelSeriesProtocol::ArctisNovaPercent, is_wired: false },
        0x2269 | 0x226D => SteelSeriesModel { canonical_id: "steelseries:arctis_nova_3p", name: "SteelSeries Arctis Nova 3P Wireless", kind: PeripheralKind::Headset, proto: SteelSeriesProtocol::ArctisNovaPercent, is_wired: false },
        0x226B | 0x226F => SteelSeriesModel { canonical_id: "steelseries:arctis_nova_3x", name: "SteelSeries Arctis Nova 3X Wireless", kind: PeripheralKind::Headset, proto: SteelSeriesProtocol::ArctisNovaPercent, is_wired: false },
        0x227A => SteelSeriesModel { canonical_id: "steelseries:arctis_nova_7_g2", name: "SteelSeries Arctis Nova 7 Gen 2", kind: PeripheralKind::Headset, proto: SteelSeriesProtocol::ArctisNovaPercent, is_wired: false },
        0x227E => SteelSeriesModel { canonical_id: "steelseries:arctis_nova_7p_g2", name: "SteelSeries Arctis Nova 7P Gen 2", kind: PeripheralKind::Headset, proto: SteelSeriesProtocol::ArctisNovaPercent, is_wired: false },
        0x2282 => SteelSeriesModel { canonical_id: "steelseries:arctis_nova_7x_g2", name: "SteelSeries Arctis Nova 7X Gen 2", kind: PeripheralKind::Headset, proto: SteelSeriesProtocol::ArctisNovaPercent, is_wired: false },
        0x2270 | 0x2272 | 0x2274 | 0x2276 => SteelSeriesModel { canonical_id: "steelseries:arctis_gamebuds", name: "SteelSeries Arctis GameBuds", kind: PeripheralKind::Earbuds, proto: SteelSeriesProtocol::ArctisNovaPercent, is_wired: false },

        // Wireless Keyboards (wired + 2.4GHz dongle share canonical_id)
        0x162A => SteelSeriesModel { canonical_id: "steelseries:apex_pro_mini_wireless", name: "SteelSeries Apex Pro Mini Wireless", kind: PeripheralKind::Keyboard, proto: SteelSeriesProtocol::WirelessHid, is_wired: true },
        0x162C => SteelSeriesModel { canonical_id: "steelseries:apex_pro_mini_wireless", name: "SteelSeries Apex Pro Mini Wireless", kind: PeripheralKind::Keyboard, proto: SteelSeriesProtocol::WirelessHid, is_wired: false },
        0x1628 => SteelSeriesModel { canonical_id: "steelseries:apex_pro_tkl_wireless", name: "SteelSeries Apex Pro TKL Wireless", kind: PeripheralKind::Keyboard, proto: SteelSeriesProtocol::WirelessHid, is_wired: true },
        0x1630 | 0x1632 => SteelSeriesModel { canonical_id: "steelseries:apex_pro_tkl_wireless", name: "SteelSeries Apex Pro TKL Wireless", kind: PeripheralKind::Keyboard, proto: SteelSeriesProtocol::WirelessHid, is_wired: false },
        0x1644 => SteelSeriesModel { canonical_id: "steelseries:apex_pro_tkl_g3_wireless", name: "SteelSeries Apex Pro TKL Gen 3 Wireless", kind: PeripheralKind::Keyboard, proto: SteelSeriesProtocol::WirelessHid, is_wired: true },
        0x1646 => SteelSeriesModel { canonical_id: "steelseries:apex_pro_tkl_g3_wireless", name: "SteelSeries Apex Pro TKL Gen 3 Wireless", kind: PeripheralKind::Keyboard, proto: SteelSeriesProtocol::WirelessHid, is_wired: false },

        // Wireless Mice (wired + 2.4GHz dongle share canonical_id so charging never duplicates)
        0x1838 => SteelSeriesModel { canonical_id: "steelseries:aerox_3_wireless", name: "SteelSeries Aerox 3 Wireless", kind: PeripheralKind::Mouse, proto: SteelSeriesProtocol::WirelessHid, is_wired: true },
        0x183A => SteelSeriesModel { canonical_id: "steelseries:aerox_3_wireless", name: "SteelSeries Aerox 3 Wireless", kind: PeripheralKind::Mouse, proto: SteelSeriesProtocol::WirelessHid, is_wired: false },
        0x183C => SteelSeriesModel { canonical_id: "steelseries:aerox_3_2022_wireless", name: "SteelSeries Aerox 3 Wireless (2022)", kind: PeripheralKind::Mouse, proto: SteelSeriesProtocol::WirelessHid, is_wired: true },
        0x183E => SteelSeriesModel { canonical_id: "steelseries:aerox_3_2022_wireless", name: "SteelSeries Aerox 3 Wireless (2022)", kind: PeripheralKind::Mouse, proto: SteelSeriesProtocol::WirelessHid, is_wired: false },
        0x1852 => SteelSeriesModel { canonical_id: "steelseries:aerox_5_wireless", name: "SteelSeries Aerox 5 Wireless", kind: PeripheralKind::Mouse, proto: SteelSeriesProtocol::WirelessHid, is_wired: true },
        0x1854 => SteelSeriesModel { canonical_id: "steelseries:aerox_5_wireless", name: "SteelSeries Aerox 5 Wireless", kind: PeripheralKind::Mouse, proto: SteelSeriesProtocol::WirelessHid, is_wired: false },
        0x1858 => SteelSeriesModel { canonical_id: "steelseries:aerox_9_wireless", name: "SteelSeries Aerox 9 Wireless", kind: PeripheralKind::Mouse, proto: SteelSeriesProtocol::WirelessHid, is_wired: true },
        0x185A => SteelSeriesModel { canonical_id: "steelseries:aerox_9_wireless", name: "SteelSeries Aerox 9 Wireless", kind: PeripheralKind::Mouse, proto: SteelSeriesProtocol::WirelessHid, is_wired: false },
        0x1840 => SteelSeriesModel { canonical_id: "steelseries:prime_wireless", name: "SteelSeries Prime Wireless", kind: PeripheralKind::Mouse, proto: SteelSeriesProtocol::WirelessHid, is_wired: true },
        0x1842 => SteelSeriesModel { canonical_id: "steelseries:prime_wireless", name: "SteelSeries Prime Wireless", kind: PeripheralKind::Mouse, proto: SteelSeriesProtocol::WirelessHid, is_wired: false },
        0x184A => SteelSeriesModel { canonical_id: "steelseries:prime_mini_wireless", name: "SteelSeries Prime Mini Wireless", kind: PeripheralKind::Mouse, proto: SteelSeriesProtocol::WirelessHid, is_wired: true },
        0x184C => SteelSeriesModel { canonical_id: "steelseries:prime_mini_wireless", name: "SteelSeries Prime Mini Wireless", kind: PeripheralKind::Mouse, proto: SteelSeriesProtocol::WirelessHid, is_wired: false },
        0x1830 | 0x1866 => SteelSeriesModel { canonical_id: "steelseries:rival_3_wireless", name: "SteelSeries Rival 3 Wireless", kind: PeripheralKind::Mouse, proto: SteelSeriesProtocol::WirelessHid, is_wired: false },
        0x1726 => SteelSeriesModel { canonical_id: "steelseries:rival_650_wireless", name: "SteelSeries Rival 650 Wireless", kind: PeripheralKind::Mouse, proto: SteelSeriesProtocol::WirelessHid, is_wired: true },
        0x172B => SteelSeriesModel { canonical_id: "steelseries:rival_650_wireless", name: "SteelSeries Rival 650 Wireless", kind: PeripheralKind::Mouse, proto: SteelSeriesProtocol::WirelessHid, is_wired: false },
        _ => return None,
    };
    Some(m)
}

pub struct SteelSeriesProvider;

impl BatteryProvider for SteelSeriesProvider {
    fn query(&self, hid_devices: &[HidDeviceDescriptor]) -> Vec<DeviceBatteryInfo> {
        let mut results = Vec::new();
        let mut seen_ids = HashSet::new();

        let mut candidates: Vec<&HidDeviceDescriptor> = hid_devices
            .iter()
            .filter(|d| d.vendor_id == VENDOR_ID_STEELSERIES && d.usage_page >= 0xFF00)
            .collect();

        if candidates.is_empty() {
            return results;
        }

        // Prefer wired PIDs first so plugging a wireless mouse/keyboard into USB to charge wins immediately
        candidates.sort_by_key(|d| {
            let is_wired = lookup_known_steelseries(d.product_id)
                .map(|m| m.is_wired)
                .unwrap_or(false);
            if is_wired { 0 } else { 1 }
        });

        for dev in candidates {
            let resolved = lookup_known_steelseries(dev.product_id)
                .map(|m| (m.canonical_id.to_string(), m.name.to_string(), m.kind, m.proto, m.is_wired))
                .or_else(|| auto_detect_steelseries(dev));

            let Some((cid, name, kind, proto, is_wired)) = resolved else {
                continue;
            };
            if seen_ids.contains(&cid) {
                continue;
            }

            let handle = hid::open_device(&dev.device_path, true, true, true);
            if !handle.is_valid() {
                continue;
            }

            let info = match proto {
                SteelSeriesProtocol::ArctisLegacy => query_arctis_legacy(&handle, dev, &cid, &name, kind),
                SteelSeriesProtocol::ArctisNovaBars => query_arctis_nova(&handle, dev, &cid, &name, kind, false),
                SteelSeriesProtocol::ArctisNovaPercent => query_arctis_nova(&handle, dev, &cid, &name, kind, true),
                SteelSeriesProtocol::WirelessHid => query_wireless_hid(&handle, dev, &cid, &name, kind, is_wired),
            };

            if let Some(found) = info {
                seen_ids.insert(cid);
                results.push(found);
            }
        }

        results
    }
}

/// Auto-detect newer/regional SteelSeries wireless headsets, earbuds, mice, and keyboards by USB name.
fn auto_detect_steelseries(
    dev: &HidDeviceDescriptor,
) -> Option<(String, String, PeripheralKind, SteelSeriesProtocol, bool)> {
    let raw = dev.product_name.as_deref()?.trim();
    if raw.is_empty() {
        return None;
    }
    let lower = raw.to_ascii_lowercase();
    let slug: String = lower.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    let cid = format!("steelseries:{slug}");

    if lower.contains("gamebuds") {
        return Some((cid, raw.to_string(), PeripheralKind::Earbuds, SteelSeriesProtocol::ArctisNovaPercent, false));
    }
    if lower.contains("arctis") || lower.contains("nova") {
        return Some((cid, raw.to_string(), PeripheralKind::Headset, SteelSeriesProtocol::ArctisNovaPercent, false));
    }
    if lower.contains("wireless") && lower.contains("apex") {
        return Some((cid, raw.to_string(), PeripheralKind::Keyboard, SteelSeriesProtocol::WirelessHid, false));
    }
    if lower.contains("wireless") && (lower.contains("aerox") || lower.contains("rival") || lower.contains("prime")) {
        return Some((cid, raw.to_string(), PeripheralKind::Mouse, SteelSeriesProtocol::WirelessHid, false));
    }
    None
}

fn query_arctis_legacy(
    handle: &OwnedHandle,
    dev: &HidDeviceDescriptor,
    cid: &str,
    name: &str,
    kind: PeripheralKind,
) -> Option<DeviceBatteryInfo> {
    let mut cmd = vec![0u8; (dev.output_report_len as usize).max(31)];
    cmd[0] = 0x06;
    cmd[1] = 0x18;
    if hid::write_overlapped(handle, &cmd, 150) <= 0 {
        return None;
    }
    let mut resp = vec![0u8; (dev.input_report_len as usize).max(31)];
    if hid::read_overlapped(handle, &mut resp, 150) < 4 {
        return None;
    }
    let (pct, state) = parse_arctis_legacy(&resp)?;
    Some(build_info(dev, cid, name, kind, ConnectionKind::UsbDongle, Some(pct), state, true))
}

fn query_arctis_nova(
    handle: &OwnedHandle,
    dev: &HidDeviceDescriptor,
    cid: &str,
    name: &str,
    kind: PeripheralKind,
    prefer_percent_layout: bool,
) -> Option<DeviceBatteryInfo> {
    let out_len = (dev.output_report_len as usize).max(64);
    let in_len = (dev.input_report_len as usize).max(64);
    let mut cmd = vec![0u8; out_len];
    cmd[0] = 0x00;
    cmd[1] = 0xB0;

    hid::flush_queue(handle);
    if hid::write_overlapped(handle, &cmd, 150) <= 0 {
        let mut raw_cmd = vec![0u8; out_len];
        raw_cmd[0] = 0xB0;
        if hid::write_overlapped(handle, &raw_cmd, 150) <= 0 {
            return None;
        }
    }

    let mut resp = vec![0u8; in_len];
    let read = hid::read_overlapped(handle, &mut resp, 180);
    if read < 5 {
        return None;
    }

    let (pct, state, online) = if prefer_percent_layout {
        parse_arctis_nova_percent(&resp).or_else(|| parse_arctis_nova(&resp))?
    } else {
        parse_arctis_nova(&resp)?
    };

    Some(build_info(
        dev,
        cid,
        name,
        kind,
        ConnectionKind::UsbDongle,
        if online { Some(pct) } else { None },
        if online { state } else { ChargeState::Unknown },
        online,
    ))
}

fn query_wireless_hid(
    handle: &OwnedHandle,
    dev: &HidDeviceDescriptor,
    cid: &str,
    name: &str,
    kind: PeripheralKind,
    is_wired: bool,
) -> Option<DeviceBatteryInfo> {
    let out_len = (dev.output_report_len as usize).max(64);
    let in_len = (dev.input_report_len as usize).max(64);
    let conn = if is_wired { ConnectionKind::Wired } else { ConnectionKind::UsbDongle };

    for op in [0xD2u8, 0x92u8] {
        let mut cmd = vec![0u8; out_len];
        cmd[0] = 0x00;
        cmd[1] = op;
        hid::flush_queue(handle);
        if hid::write_overlapped(handle, &cmd, 150) <= 0 {
            continue;
        }
        let mut resp = vec![0u8; in_len];
        if hid::read_overlapped(handle, &mut resp, 150) < 3 {
            continue;
        }
        if let Some((pct_opt, state, online)) = parse_wireless_mouse(&resp, op) {
            return Some(build_info(
                dev,
                cid,
                name,
                kind,
                conn,
                pct_opt,
                if online { state } else { ChargeState::Unknown },
                online,
            ));
        }
    }
    None
}

pub fn parse_arctis_legacy(resp: &[u8]) -> Option<(u8, ChargeState)> {
    if resp.len() < 4 || resp[0] != 0x06 || resp[1] != 0x18 || resp[2] > 100 {
        return None;
    }
    let state = if resp[3] == 0x01 { ChargeState::Charging } else { ChargeState::Discharging };
    Some((resp[2], state))
}

/// Parses Arctis 7+ / Nova 7 / Nova Pro 0xB0 status response (`[0xB0, online, bars_0_4, charging]`).
pub fn parse_arctis_nova(resp: &[u8]) -> Option<(u8, ChargeState, bool)> {
    if resp.len() < 5 {
        return None;
    }
    let offset = if resp[0] == 0xB0 {
        0
    } else if resp[1] == 0xB0 {
        1
    } else {
        return None;
    };
    if resp.len() < offset + 4 {
        return None;
    }
    let online = matches!(resp[offset + 1], 0x01 | 0x03);
    if !online {
        return Some((0, ChargeState::Unknown, false));
    }
    let level = resp[offset + 2];
    let status = resp[offset + 3];

    // Guard against Nova 5 / Nova 3P responses where byte[3] holds exact 0..100%
    if level <= 3 && status > 3 && status <= 100 {
        return parse_arctis_nova_percent(resp);
    }

    let pct = if level <= 4 {
        level * 25
    } else if level <= 8 {
        ((level as f64) * 100.0 / 8.0).round() as u8
    } else {
        level.min(100)
    };
    let state = match status {
        1 => ChargeState::Charging,
        3 => ChargeState::Full,
        _ => ChargeState::Discharging,
    };
    Some((pct, state, true))
}

/// Parses Arctis Nova 3P / 3X / 5 / 5P / 5X / 7 Gen 2 / GameBuds 0xB0 status response:
/// `[0xB0, online (0x01/0x03 = connected), charge_state (1=charging, 2=full, 0/3=discharging), percent (0..100)]`
pub fn parse_arctis_nova_percent(resp: &[u8]) -> Option<(u8, ChargeState, bool)> {
    if resp.len() < 5 {
        return None;
    }
    let offset = if resp[0] == 0xB0 {
        0
    } else if resp[1] == 0xB0 {
        1
    } else {
        return None;
    };
    if resp.len() < offset + 4 {
        return None;
    }

    let conn = resp[offset + 1];
    let online = matches!(conn, 0x01 | 0x03);
    if !online {
        return Some((0, ChargeState::Unknown, false));
    }

    let status_byte = resp[offset + 2];
    let pct_byte = resp[offset + 3];
    if pct_byte > 100 {
        return None;
    }

    let state = match status_byte {
        1 => ChargeState::Charging,
        2 => ChargeState::Full,
        _ => ChargeState::Discharging,
    };
    Some((pct_byte, state, true))
}

/// Parses SteelSeries modern wireless mouse & keyboard (`0xD2` / `0x92`) battery reply:
/// - `raw == 0x00`: peripheral is disconnected / sleeping on dongle
/// - bit 7 (`0x80`): charging flag
/// - low 7 bits (`val = raw & 0x7F`):
///   - `1..=21` on Aerox / Prime / Rival / Apex Pro Wireless = 5% step encoding `((val - 1) * 5).clamp(1, 100)`
///   - `22..=100` on direct-% firmware = exact percentage
pub fn parse_wireless_mouse(resp: &[u8], expected_op: u8) -> Option<(Option<u8>, ChargeState, bool)> {
    if resp.len() < 3 {
        return None;
    }
    let offset = if resp[0] == expected_op {
        0
    } else if resp[1] == expected_op {
        1
    } else {
        return None;
    };
    if resp.len() <= offset + 1 {
        return None;
    }
    let raw = resp[offset + 1];
    if raw == 0xFF {
        return None;
    }
    if raw == 0 {
        return Some((None, ChargeState::Unknown, false));
    }
    let charging = (raw & 0x80) != 0;
    let val = raw & 0x7F;
    if val == 0 || val > 100 {
        return None;
    }
    let pct = if val <= 21 {
        ((val - 1) * 5).clamp(1, 100)
    } else {
        val
    };
    let state = if charging {
        if pct >= 100 { ChargeState::Full } else { ChargeState::Charging }
    } else {
        ChargeState::Discharging
    };
    Some((Some(pct), state, true))
}

fn build_info(
    dev: &HidDeviceDescriptor,
    cid: &str,
    name: &str,
    kind: PeripheralKind,
    connection: ConnectionKind,
    pct: Option<u8>,
    state: ChargeState,
    online: bool,
) -> DeviceBatteryInfo {
    DeviceBatteryInfo {
        id: cid.to_string(),
        name: name.to_string(),
        provider_name: "SteelSeries".to_string(),
        kind,
        connection,
        battery_percent: pct,
        is_approximate: false,
        charge_state: state,
        is_online: online,
        is_last_known: false,
        offline_cached_percent: None,
        vendor_id: dev.vendor_id,
        product_id: dev.product_id,
        last_updated: Instant::now(),
        precision_rank: 90,
    }
}
