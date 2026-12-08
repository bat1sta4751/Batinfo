use std::collections::HashSet;
use std::thread;
use std::time::{Duration, Instant};

use crate::models::{ChargeState, ConnectionKind, DeviceBatteryInfo, PeripheralKind};
use crate::native::OwnedHandle;
use crate::native::hid::{self, HidDeviceDescriptor};
use crate::providers::{BatteryProvider, classify_device};

const VENDOR_ID_RAZER: u16 = 0x1532;

struct RazerModel {
    canonical_id: &'static str,
    name: &'static str,
    tx_id: u8,
    kind: PeripheralKind,
    is_dongle: bool,
}

/// Maps both the wired PID and the 2.4GHz dongle PID of each Razer peripheral to the SAME
/// canonical_id so plugging in a USB charging cable updates the existing device in-place
/// instead of creating a duplicate entry.
fn lookup_known_razer(pid: u16) -> Option<RazerModel> {
    let m = match pid {
        0x00A5 => RazerModel { canonical_id: "razer:viper_v2_pro", name: "Razer Viper V2 Pro", tx_id: 0x1F, kind: PeripheralKind::Mouse, is_dongle: false },
        0x00A6 => RazerModel { canonical_id: "razer:viper_v2_pro", name: "Razer Viper V2 Pro", tx_id: 0x1F, kind: PeripheralKind::Mouse, is_dongle: true },

        0x00B6 => RazerModel { canonical_id: "razer:deathadder_v3_pro", name: "Razer DeathAdder V3 Pro", tx_id: 0x1F, kind: PeripheralKind::Mouse, is_dongle: false },
        0x00B7 => RazerModel { canonical_id: "razer:deathadder_v3_pro", name: "Razer DeathAdder V3 Pro", tx_id: 0x1F, kind: PeripheralKind::Mouse, is_dongle: true },
        0x00B2 => RazerModel { canonical_id: "razer:deathadder_v3_pro", name: "Razer DeathAdder V3 Pro", tx_id: 0x1F, kind: PeripheralKind::Mouse, is_dongle: true },

        0x00C0 => RazerModel { canonical_id: "razer:viper_v3_pro", name: "Razer Viper V3 Pro", tx_id: 0x1F, kind: PeripheralKind::Mouse, is_dongle: false },
        0x00C1 => RazerModel { canonical_id: "razer:viper_v3_pro", name: "Razer Viper V3 Pro", tx_id: 0x1F, kind: PeripheralKind::Mouse, is_dongle: true },
        0x00B8 => RazerModel { canonical_id: "razer:viper_v3_hyperspeed", name: "Razer Viper V3 HyperSpeed", tx_id: 0x1F, kind: PeripheralKind::Mouse, is_dongle: true },
        0x00C2 => RazerModel { canonical_id: "razer:deathadder_v3_hyperspeed", name: "Razer DeathAdder V3 HyperSpeed", tx_id: 0x1F, kind: PeripheralKind::Mouse, is_dongle: false },
        0x00C3 => RazerModel { canonical_id: "razer:deathadder_v3_hyperspeed", name: "Razer DeathAdder V3 HyperSpeed", tx_id: 0x1F, kind: PeripheralKind::Mouse, is_dongle: true },
        0x00BF => RazerModel { canonical_id: "razer:deathadder_v4_pro", name: "Razer DeathAdder V4 Pro", tx_id: 0x1F, kind: PeripheralKind::Mouse, is_dongle: true },
        0x00F0 => RazerModel { canonical_id: "razer:deathadder_v4_pro", name: "Razer DeathAdder V4 Pro", tx_id: 0x1F, kind: PeripheralKind::Mouse, is_dongle: false },

        0x00AA => RazerModel { canonical_id: "razer:basilisk_v3_pro", name: "Razer Basilisk V3 Pro", tx_id: 0x1F, kind: PeripheralKind::Mouse, is_dongle: false },
        0x00AB => RazerModel { canonical_id: "razer:basilisk_v3_pro", name: "Razer Basilisk V3 Pro", tx_id: 0x1F, kind: PeripheralKind::Mouse, is_dongle: true },
        0x00CC => RazerModel { canonical_id: "razer:basilisk_v3_pro_35k", name: "Razer Basilisk V3 Pro 35K", tx_id: 0x1F, kind: PeripheralKind::Mouse, is_dongle: false },
        0x00CD => RazerModel { canonical_id: "razer:basilisk_v3_pro_35k", name: "Razer Basilisk V3 Pro 35K", tx_id: 0x1F, kind: PeripheralKind::Mouse, is_dongle: true },
        0x00BA => RazerModel { canonical_id: "razer:basilisk_v3_x_hyperspeed", name: "Razer Basilisk V3 X HyperSpeed", tx_id: 0x1F, kind: PeripheralKind::Mouse, is_dongle: true },
        0x0083 => RazerModel { canonical_id: "razer:basilisk_x_hyperspeed", name: "Razer Basilisk X HyperSpeed", tx_id: 0x1F, kind: PeripheralKind::Mouse, is_dongle: true },

        0x00A7 => RazerModel { canonical_id: "razer:naga_v2_pro", name: "Razer Naga V2 Pro", tx_id: 0x1F, kind: PeripheralKind::Mouse, is_dongle: false },
        0x00A8 => RazerModel { canonical_id: "razer:naga_v2_pro", name: "Razer Naga V2 Pro", tx_id: 0x1F, kind: PeripheralKind::Mouse, is_dongle: true },
        0x00B4 => RazerModel { canonical_id: "razer:naga_v2_hyperspeed", name: "Razer Naga V2 HyperSpeed", tx_id: 0x1F, kind: PeripheralKind::Mouse, is_dongle: true },

        0x00AF => RazerModel { canonical_id: "razer:cobra_pro", name: "Razer Cobra Pro", tx_id: 0x1F, kind: PeripheralKind::Mouse, is_dongle: false },
        0x00B0 => RazerModel { canonical_id: "razer:cobra_pro", name: "Razer Cobra Pro", tx_id: 0x1F, kind: PeripheralKind::Mouse, is_dongle: true },
        0x00B1 => RazerModel { canonical_id: "razer:viper_mini_se", name: "Razer Viper Mini Signature Edition", tx_id: 0x1F, kind: PeripheralKind::Mouse, is_dongle: false },
        0x00B3 => RazerModel { canonical_id: "razer:hyperpolling_dongle", name: "Razer HyperPolling Wireless", tx_id: 0x1F, kind: PeripheralKind::Mouse, is_dongle: true },
        0x0077 => RazerModel { canonical_id: "razer:pro_click", name: "Razer Pro Click", tx_id: 0x1F, kind: PeripheralKind::Mouse, is_dongle: false },
        0x0080 => RazerModel { canonical_id: "razer:pro_click", name: "Razer Pro Click", tx_id: 0x1F, kind: PeripheralKind::Mouse, is_dongle: true },
        0x009A => RazerModel { canonical_id: "razer:pro_click_mini", name: "Razer Pro Click Mini", tx_id: 0x1F, kind: PeripheralKind::Mouse, is_dongle: true },
        0x0062 => RazerModel { canonical_id: "razer:atheris", name: "Razer Atheris", tx_id: 0x1F, kind: PeripheralKind::Mouse, is_dongle: true },

        0x007A => RazerModel { canonical_id: "razer:viper_ultimate", name: "Razer Viper Ultimate", tx_id: 0x3F, kind: PeripheralKind::Mouse, is_dongle: false },
        0x007B => RazerModel { canonical_id: "razer:viper_ultimate", name: "Razer Viper Ultimate", tx_id: 0x3F, kind: PeripheralKind::Mouse, is_dongle: true },

        0x0086 => RazerModel { canonical_id: "razer:basilisk_ultimate", name: "Razer Basilisk Ultimate", tx_id: 0x3F, kind: PeripheralKind::Mouse, is_dongle: false },
        0x0088 => RazerModel { canonical_id: "razer:basilisk_ultimate", name: "Razer Basilisk Ultimate", tx_id: 0x3F, kind: PeripheralKind::Mouse, is_dongle: true },

        0x007C => RazerModel { canonical_id: "razer:deathadder_v2_pro", name: "Razer DeathAdder V2 Pro", tx_id: 0x3F, kind: PeripheralKind::Mouse, is_dongle: false },
        0x007D => RazerModel { canonical_id: "razer:deathadder_v2_pro", name: "Razer DeathAdder V2 Pro", tx_id: 0x3F, kind: PeripheralKind::Mouse, is_dongle: true },
        0x009E => RazerModel { canonical_id: "razer:deathadder_v2_x_hyperspeed", name: "Razer DeathAdder V2 X HyperSpeed", tx_id: 0x1F, kind: PeripheralKind::Mouse, is_dongle: true },

        0x0094 => RazerModel { canonical_id: "razer:orochi_v2", name: "Razer Orochi V2", tx_id: 0x1F, kind: PeripheralKind::Mouse, is_dongle: true },

        0x0090 => RazerModel { canonical_id: "razer:naga_pro", name: "Razer Naga Pro", tx_id: 0x3F, kind: PeripheralKind::Mouse, is_dongle: false },
        0x008F => RazerModel { canonical_id: "razer:naga_pro", name: "Razer Naga Pro", tx_id: 0x3F, kind: PeripheralKind::Mouse, is_dongle: true },

        0x0073 => RazerModel { canonical_id: "razer:mamba_wireless", name: "Razer Mamba Wireless", tx_id: 0x3F, kind: PeripheralKind::Mouse, is_dongle: false },
        0x0072 => RazerModel { canonical_id: "razer:mamba_wireless", name: "Razer Mamba Wireless", tx_id: 0x3F, kind: PeripheralKind::Mouse, is_dongle: true },
        0x0059 => RazerModel { canonical_id: "razer:lancehead_wireless", name: "Razer Lancehead Wireless", tx_id: 0x3F, kind: PeripheralKind::Mouse, is_dongle: false },
        0x005A => RazerModel { canonical_id: "razer:lancehead_wireless", name: "Razer Lancehead Wireless", tx_id: 0x3F, kind: PeripheralKind::Mouse, is_dongle: true },

        // Wireless Headsets (Razer 90-byte HID feature report protocol)
        0x051A => RazerModel { canonical_id: "razer:nari_ultimate", name: "Razer Nari Ultimate", tx_id: 0x1F, kind: PeripheralKind::Headset, is_dongle: true },
        0x051C => RazerModel { canonical_id: "razer:nari", name: "Razer Nari", tx_id: 0x1F, kind: PeripheralKind::Headset, is_dongle: true },
        0x051E => RazerModel { canonical_id: "razer:nari_essential", name: "Razer Nari Essential", tx_id: 0x1F, kind: PeripheralKind::Headset, is_dongle: true },
        0x0528 => RazerModel { canonical_id: "razer:blackshark_v2_pro_2020", name: "Razer BlackShark V2 Pro (2020)", tx_id: 0x1F, kind: PeripheralKind::Headset, is_dongle: true },
        0x0555 => RazerModel { canonical_id: "razer:blackshark_v2_pro_2023", name: "Razer BlackShark V2 Pro (2023)", tx_id: 0x1F, kind: PeripheralKind::Headset, is_dongle: true },
        0x053A => RazerModel { canonical_id: "razer:barracuda_pro", name: "Razer Barracuda Pro", tx_id: 0x1F, kind: PeripheralKind::Headset, is_dongle: true },
        0x0574 => RazerModel { canonical_id: "razer:barracuda_x_chroma", name: "Razer Barracuda X Chroma", tx_id: 0x1F, kind: PeripheralKind::Headset, is_dongle: true },
        0x053E => RazerModel { canonical_id: "razer:kraken_v3_pro", name: "Razer Kraken V3 Pro", tx_id: 0x1F, kind: PeripheralKind::Headset, is_dongle: true },

        // Wireless Keyboards
        0x0258 => RazerModel { canonical_id: "razer:blackwidow_v3_pro", name: "Razer BlackWidow V3 Pro", tx_id: 0x1F, kind: PeripheralKind::Keyboard, is_dongle: false },
        0x025A => RazerModel { canonical_id: "razer:blackwidow_v3_pro", name: "Razer BlackWidow V3 Pro", tx_id: 0x1F, kind: PeripheralKind::Keyboard, is_dongle: true },
        0x025B => RazerModel { canonical_id: "razer:blackwidow_v3_mini", name: "Razer BlackWidow V3 Mini HyperSpeed", tx_id: 0x1F, kind: PeripheralKind::Keyboard, is_dongle: false },
        0x0271 => RazerModel { canonical_id: "razer:blackwidow_v3_mini", name: "Razer BlackWidow V3 Mini HyperSpeed", tx_id: 0x1F, kind: PeripheralKind::Keyboard, is_dongle: true },
        0x02B4 => RazerModel { canonical_id: "razer:blackwidow_v4_pro_75", name: "Razer BlackWidow V4 Pro 75%", tx_id: 0x1F, kind: PeripheralKind::Keyboard, is_dongle: false },
        0x02B3 => RazerModel { canonical_id: "razer:blackwidow_v4_pro_75", name: "Razer BlackWidow V4 Pro 75%", tx_id: 0x1F, kind: PeripheralKind::Keyboard, is_dongle: true },
        0x0265 => RazerModel { canonical_id: "razer:pro_type_ultra", name: "Razer Pro Type Ultra", tx_id: 0x1F, kind: PeripheralKind::Keyboard, is_dongle: false },
        0x0266 => RazerModel { canonical_id: "razer:pro_type_ultra", name: "Razer Pro Type Ultra", tx_id: 0x1F, kind: PeripheralKind::Keyboard, is_dongle: true },

        0x0295 => RazerModel { canonical_id: "razer:deathstalker_v2_pro", name: "Razer DeathStalker V2 Pro", tx_id: 0x1F, kind: PeripheralKind::Keyboard, is_dongle: false },
        0x0296 => RazerModel { canonical_id: "razer:deathstalker_v2_pro", name: "Razer DeathStalker V2 Pro", tx_id: 0x1F, kind: PeripheralKind::Keyboard, is_dongle: true },
        0x0298 => RazerModel { canonical_id: "razer:deathstalker_v2_pro_tkl", name: "Razer DeathStalker V2 Pro TKL", tx_id: 0x1F, kind: PeripheralKind::Keyboard, is_dongle: false },
        0x0299 => RazerModel { canonical_id: "razer:deathstalker_v2_pro_tkl", name: "Razer DeathStalker V2 Pro TKL", tx_id: 0x1F, kind: PeripheralKind::Keyboard, is_dongle: true },
        _ => return None,
    };
    Some(m)
}

pub struct RazerProvider;

impl BatteryProvider for RazerProvider {
    fn query(&self, hid_devices: &[HidDeviceDescriptor]) -> Vec<DeviceBatteryInfo> {
        let mut results = Vec::new();
        let mut seen_canonical_ids = HashSet::new();

        // Filter to 90/91-byte Razer feature interfaces and prefer direct wired PIDs before dongle PIDs
        // so that when a mouse is plugged into USB to charge while its dongle stays connected, the wired
        // charging interface wins immediately without creating a duplicate.
        let mut candidates: Vec<&HidDeviceDescriptor> = hid_devices
            .iter()
            .filter(|d| d.vendor_id == VENDOR_ID_RAZER && (d.feature_report_len == 91 || d.feature_report_len == 90))
            .collect();

        candidates.sort_by_key(|d| {
            let is_dongle = lookup_known_razer(d.product_id)
                .map(|m| m.is_dongle)
                .unwrap_or_else(|| {
                    d.product_name
                        .as_deref()
                        .map(|n| n.to_ascii_lowercase().contains("dongle"))
                        .unwrap_or(false)
                });
            if is_dongle { 1 } else { 0 }
        });

        for dev in candidates {
            let canonical_id = canonical_id_for(dev);
            if seen_canonical_ids.contains(&canonical_id) {
                continue;
            }

            let mut handle = hid::open_device(&dev.device_path, true, true, false);
            if !handle.is_valid() {
                handle = hid::open_device(&dev.device_path, false, false, false);
                if !handle.is_valid() {
                    continue;
                }
            }

            if let Some(info) = try_query_razer(&handle, dev, &canonical_id) {
                seen_canonical_ids.insert(canonical_id);
                results.push(info);
            }
        }

        results
    }
}

fn canonical_id_for(dev: &HidDeviceDescriptor) -> String {
    if let Some(known) = lookup_known_razer(dev.product_id) {
        return known.canonical_id.to_string();
    }
    if let Some(ref raw) = dev.product_name {
        let cleaned = clean_razer_name(raw).to_ascii_lowercase();
        let slug: String = cleaned
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect();
        if !slug.is_empty() {
            return format!("razer:{slug}");
        }
    }
    format!("razer:{:04X}", dev.product_id)
}

fn clean_razer_name(raw: &str) -> String {
    let mut s = raw.trim().to_string();
    for suffix in [" (Dongle)", " Dongle", " Receiver"] {
        if s.len() >= suffix.len() && s[s.len() - suffix.len()..].eq_ignore_ascii_case(suffix) {
            s.truncate(s.len() - suffix.len());
            s = s.trim().to_string();
        }
    }
    s
}

fn try_query_razer(handle: &OwnedHandle, dev: &HidDeviceDescriptor, canonical_id: &str) -> Option<DeviceBatteryInfo> {
    let known = lookup_known_razer(dev.product_id);
    let tx_ids: &[u8] = match &known {
        Some(m) if m.kind == PeripheralKind::Headset => &[m.tx_id, 0xFF, 0x3F],
        Some(m) => &[m.tx_id],
        None => &[0x1F, 0x3F, 0xFF],
    };

    let (name, kind, is_dongle) = match &known {
        Some(m) => (m.name.to_string(), m.kind, m.is_dongle),
        None => {
            let raw = dev
                .product_name
                .clone()
                .unwrap_or_else(|| format!("Razer Wireless ({:04X})", dev.product_id));
            let lower = raw.to_ascii_lowercase();
            let dongle = lower.contains("dongle")
                || lower.contains("hyperspeed")
                || lower.contains("hyperpolling");
            let cleaned = clean_razer_name(&raw);
            let k = classify_device(Some(&cleaned), 0, 0);
            (
                cleaned,
                if k == PeripheralKind::Unknown { PeripheralKind::Mouse } else { k },
                dongle,
            )
        }
    };

    let mut saw_disconnected_dongle = false;

    for &tx_id in tx_ids {
        let Some(bat_resp) = send_razer_feature(handle, dev.feature_report_len as usize, tx_id, 0x07, 0x80) else {
            continue;
        };

        let Some(pct) = parse_battery_response(&bat_resp) else {
            // Dongle answered with timeout (0x04) or zero battery (0x00) -> mouse is turned off or disconnected.
            if is_dongle && is_dongle_disconnected_response(&bat_resp) {
                saw_disconnected_dongle = true;
            }
            continue;
        };

        // On wireless dongles, also verify live RF connectivity via Charging (0x07/0x84) and Serial (0x00/0x82)
        // because some Razer dongles keep returning the last cached battery byte after the mouse is switched off.
        let mut charge_state = ChargeState::Discharging;
        if let Some(chg_resp) = send_razer_feature(handle, dev.feature_report_len as usize, tx_id, 0x07, 0x84) {
            if is_dongle && chg_resp.len() >= 91 && chg_resp[1] == 0x04 {
                saw_disconnected_dongle = true;
                continue;
            }
            if let Some(charging) = parse_charging_response(&chg_resp) {
                charge_state = if charging {
                    if pct >= 100 { ChargeState::Full } else { ChargeState::Charging }
                } else {
                    ChargeState::Discharging
                };
            }
        }

        if is_dongle {
            if let Some(ser_resp) = send_razer_feature(handle, dev.feature_report_len as usize, tx_id, 0x00, 0x82) {
                if !is_serial_response_alive(&ser_resp) {
                    saw_disconnected_dongle = true;
                    continue;
                }
            }
        }

        return Some(DeviceBatteryInfo {
            id: canonical_id.to_string(),
            name,
            provider_name: "Razer Wireless".to_string(),
            kind,
            connection: if is_dongle { ConnectionKind::UsbDongle } else { ConnectionKind::Wired },
            battery_percent: Some(pct),
            is_approximate: false,
            charge_state,
            is_online: true,
            is_last_known: false,
            offline_cached_percent: None,
            vendor_id: dev.vendor_id,
            product_id: dev.product_id,
            last_updated: Instant::now(),
            precision_rank: 95,
        });
    }

    if is_dongle && (saw_disconnected_dongle || known.is_some()) {
        return Some(DeviceBatteryInfo {
            id: canonical_id.to_string(),
            name,
            provider_name: "Razer Wireless".to_string(),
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
            precision_rank: 95,
        });
    }

    None
}

pub fn is_dongle_disconnected_response(report: &[u8]) -> bool {
    if report.len() < 91 {
        return false;
    }
    // Status 0x04 = wireless timeout / no answer; or status 0x02 with raw battery == 0
    report[1] == 0x04 || (report[1] == 0x02 && report[7] == 0x07 && report[8] == 0x80 && report[10] == 0)
}

pub fn is_serial_response_alive(report: &[u8]) -> bool {
    if report.len() < 25 {
        return true; // If unsupported/short, don't falsely mark offline
    }
    if report[1] == 0x04 {
        return false;
    }
    if report[1] == 0x02 && report[7] == 0x00 && report[8] == 0x82 {
        // Connected Razer mouse returns ASCII serial bytes in args[0..15]
        return report[9..24].iter().any(|&b| b != 0 && b != 0xFF);
    }
    true
}

fn send_razer_feature(
    handle: &OwnedHandle,
    report_len: usize,
    tx_id: u8,
    cmd_class: u8,
    cmd_id: u8,
) -> Option<Vec<u8>> {
    let len = report_len.max(91);
    let packet = build_feature_report(tx_id, cmd_class, cmd_id, len);
    if !hid::set_feature(handle, &packet) {
        return None;
    }
    thread::sleep(Duration::from_millis(35));
    let mut response = vec![0u8; len];
    response[0] = 0x00;
    if !hid::get_feature(handle, &mut response) {
        return None;
    }
    Some(response)
}

pub fn build_feature_report(tx_id: u8, cmd_class: u8, cmd_id: u8, report_len: usize) -> Vec<u8> {
    let mut buf = vec![0u8; report_len.max(91)];
    buf[1] = 0x00;
    buf[2] = tx_id;
    buf[6] = 0x02;
    buf[7] = cmd_class;
    buf[8] = cmd_id;

    let mut crc = 0u8;
    for &b in &buf[3..=88] {
        crc ^= b;
    }
    buf[89] = crc;
    buf
}

pub fn parse_battery_response(report: &[u8]) -> Option<u8> {
    if report.len() < 91 {
        return None;
    }
    if report[1] != 0x02 || report[7] != 0x07 || report[8] != 0x80 {
        return None;
    }
    let raw = report[10];
    if raw == 0 {
        return None;
    }
    let pct = ((raw as f64) * 100.0 / 255.0).round() as u8;
    Some(pct.min(100))
}

pub fn parse_charging_response(report: &[u8]) -> Option<bool> {
    if report.len() < 91 {
        return None;
    }
    if report[1] != 0x02 || report[7] != 0x07 || report[8] != 0x84 {
        return None;
    }
    Some(report[10] != 0)
}
