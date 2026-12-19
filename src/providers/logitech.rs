use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use std::time::Instant;

use crate::models::{ChargeState, ConnectionKind, DeviceBatteryInfo, PeripheralKind};
use crate::native::OwnedHandle;
use crate::native::hid::{self, HidDeviceDescriptor};
use crate::providers::{BatteryProvider, classify_device};

const VENDOR_ID_LOGITECH: u16 = 0x046D;
const HIDPP_USAGE_PAGE: u16 = 0xFF00;
const SHORT_REPORT_ID: u8 = 0x10;
const LONG_REPORT_ID: u8 = 0x11;
const SOFTWARE_ID: u8 = 0x0A;

const FEATURE_DEVICE_NAME: u16 = 0x0005;
const FEATURE_BATTERY_STATUS: u16 = 0x1000;
const FEATURE_BATTERY_VOLTAGE: u16 = 0x1001;
const FEATURE_UNIFIED_BATTERY: u16 = 0x1004;
const FEATURE_ADC_MEASUREMENT: u16 = 0x1F20;

/// Unifying, Nano, Logi Bolt, Lightspeed (including 2:1, 4K, 8K, PRO X Superlight 2 / G915 X / G502 X) receivers.
const RECEIVER_PIDS: &[u16] = &[
    0xC52B, 0xC52F, 0xC531, 0xC532, 0xC534, 0xC537, 0xC539, 0xC53A, 0xC53D, 0xC53F, 0xC541,
    0xC542, 0xC544, 0xC545, 0xC547, 0xC548, 0xC549, 0xC54A, 0xC54B, 0xC54D, 0xC54E, 0xC54F,
    0xC550, 0xC551, 0xC552, 0xC553, 0xC554, 0xC555, 0xC556,
];

/// Known Logitech Lightspeed / wireless headset USB dongles.
/// Reporting these explicitly lets Batinfo show "Disconnected / Off" when the dongle is plugged in
/// and the headset is powered off, and ensures the Headset icon is always used.
fn lookup_known_headset_pid(pid: u16) -> Option<&'static str> {
    Some(match pid {
        0x0A5B => "Logitech G933 Artemis Spectrum",
        0x0A66 => "Logitech G533 Wireless",
        0x0A87 => "Logitech G935 Wireless",
        0x0AB5 => "Logitech G733 Lightspeed",
        0x0ABA => "Logitech PRO X Wireless",
        0x0AC4 | 0x0AC7 => "Logitech G535 Lightspeed",
        0x0AC5 => "Logitech G735 Wireless",
        0x0ACB => "Logitech G435 Lightspeed",
        0x0AD8 => "Logitech Zone Wireless",
        0x0AE2 => "Logitech Zone Vibe 125",
        0x0AEF => "Logitech G522 Lightspeed",
        0x0AF7 => "Logitech PRO X 2 Lightspeed",
        0x0AFE => "Logitech Astro A50 X",
        0x0B1C => "Logitech Astro A50 Gen 5",
        _ => return None,
    })
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum BatteryFeatureKind {
    Unified, // 0x1004
    Status,  // 0x1000
    Voltage, // 0x1001
    Adc,     // 0x1F20 (G533, G933, G935, PRO X Wireless, G733)
}

#[derive(Clone)]
struct CachedHidppMeta {
    battery_feat_idx: u8,
    battery_kind: BatteryFeatureKind,
    name: String,
    kind: PeripheralKind,
}

pub struct LogitechHidppProvider {
    meta_cache: Mutex<HashMap<(String, u8), CachedHidppMeta>>,
}

impl LogitechHidppProvider {
    pub fn new() -> Self {
        Self {
            meta_cache: Mutex::new(HashMap::new()),
        }
    }

    pub fn clear_cache(&self) {
        self.meta_cache.lock().unwrap().clear();
    }
}

impl Default for LogitechHidppProvider {
    fn default() -> Self {
        Self::new()
    }
}

impl BatteryProvider for LogitechHidppProvider {
    fn query(&self, hid_devices: &[HidDeviceDescriptor]) -> Vec<DeviceBatteryInfo> {
        let mut results = Vec::new();
        let mut candidates: Vec<&HidDeviceDescriptor> = hid_devices
            .iter()
            .filter(|d| {
                d.vendor_id == VENDOR_ID_LOGITECH
                    && (d.usage_page == HIDPP_USAGE_PAGE
                        || (d.usage_page >= 0xFF00
                            && (d.output_report_len == 20 || d.output_report_len == 7 || d.output_report_len == 64)))
            })
            .collect();

        if candidates.is_empty() {
            return results;
        }

        // Prefer wired USB connections first (so plugging in a keyboard/mouse to charge wins over dongle),
        // and prefer 20-byte long HID++ reports over 7-byte short reports.
        candidates.sort_by_key(|d| {
            let is_receiver = is_receiver_descriptor(d);
            let is_headset = lookup_known_headset_pid(d.product_id).is_some();
            (
                if is_receiver { 1 } else { 0 },
                if is_headset { 1 } else { 0 },
                if d.output_report_len == 20 { 0 } else { 1 },
                if d.input_report_len == 20 { 0 } else { 1 },
            )
        });

        let mut probed_keys = HashSet::new();
        let mut seen_canonical_ids = HashSet::new();

        for dev in candidates {
            let physical_key = extract_physical_key(dev);
            if probed_keys.contains(&physical_key) {
                continue;
            }

            let use_long = dev.output_report_len >= 20 && dev.input_report_len >= 20;
            let use_short = !use_long && dev.output_report_len >= 7 && dev.input_report_len >= 7;
            if !use_long && !use_short {
                continue;
            }

            let handle = hid::open_device(&dev.device_path, true, true, true);
            if !handle.is_valid() {
                continue;
            }
            hid::flush_queue(&handle);

            let is_receiver = is_receiver_descriptor(dev);
            let known_headset = lookup_known_headset_pid(dev.product_id);

            let indices: &[u8] = if is_receiver {
                &[1, 2, 3, 4, 5, 6]
            } else {
                &[0xFF, 0x01]
            };
            let mut found_any = false;

            for &dev_idx in indices {
                if let Some(info) = self.query_device_index(
                    &handle,
                    dev,
                    dev_idx,
                    use_long,
                    is_receiver,
                    known_headset,
                ) {
                    if seen_canonical_ids.insert(info.id.clone()) {
                        results.push(info);
                    }
                    found_any = true;
                    if !is_receiver {
                        break;
                    }
                }
            }

            // If a known wireless headset dongle is attached but didn't answer (headset turned off),
            // emit it cleanly as Disconnected / Off rather than dropping it silently.
            if !found_any {
                if let Some(hs_name) = known_headset {
                    let cid = canonical_logitech_id(hs_name);
                    if seen_canonical_ids.insert(cid.clone()) {
                        results.push(DeviceBatteryInfo {
                            id: cid,
                            name: hs_name.to_string(),
                            provider_name: "Logitech HID++".to_string(),
                            kind: PeripheralKind::Headset,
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
                            precision_rank: 100,
                        });
                    }
                    found_any = true;
                }
            }

            if found_any {
                probed_keys.insert(physical_key);
            }
        }

        results
    }
}

impl LogitechHidppProvider {
    fn query_device_index(
        &self,
        handle: &OwnedHandle,
        dev: &HidDeviceDescriptor,
        dev_idx: u8,
        use_long: bool,
        is_receiver: bool,
        known_headset: Option<&'static str>,
    ) -> Option<DeviceBatteryInfo> {
        let cache_key = (dev.device_path.clone(), dev_idx);

        // Fast path: reuse cached HID++ battery feature index + name + kind (1 HID++ packet per poll!)
        let cached_meta = self.meta_cache.lock().unwrap().get(&cache_key).cloned();
        if let Some(meta) = cached_meta {
            if let Some((pct, charge_state, approx)) = query_battery_by_feature(
                handle,
                dev_idx,
                meta.battery_feat_idx,
                meta.battery_kind,
                use_long,
                dev.input_report_len,
                dev.output_report_len,
            ) {
                let conn = if is_receiver || known_headset.is_some() {
                    ConnectionKind::UsbDongle
                } else {
                    ConnectionKind::Wired
                };
                return Some(DeviceBatteryInfo {
                    id: canonical_logitech_id(&meta.name),
                    name: meta.name,
                    provider_name: "Logitech HID++".to_string(),
                    kind: meta.kind,
                    connection: conn,
                    battery_percent: Some(pct.min(100)),
                    is_approximate: approx,
                    charge_state,
                    is_online: true,
                    is_last_known: false,
                    offline_cached_percent: None,
                    vendor_id: dev.vendor_id,
                    product_id: dev.product_id,
                    last_updated: Instant::now(),
                    precision_rank: 100,
                });
            }
            // Fast path failed (device went offline or swapped slots) — evict cache and re-probe once
            self.meta_cache.lock().unwrap().remove(&cache_key);
        }

        // Full discovery handshake: HID++ 2.0+ ping
        let ping = send_hidpp_command(
            handle,
            dev_idx,
            0x00,
            0x01,
            &[0x00, 0x00, 0x5A],
            use_long,
            dev.input_report_len,
            dev.output_report_len,
        )?;

        if ping.len() < 7 || ping[2] == 0xFF || ping[2] == 0x8F || ping[4] < 2 {
            return None;
        }

        let mut battery: Option<(u8, ChargeState, bool, u8, BatteryFeatureKind)> = None;

        for (feat_id, feat_kind) in [
            (FEATURE_UNIFIED_BATTERY, BatteryFeatureKind::Unified),
            (FEATURE_BATTERY_STATUS, BatteryFeatureKind::Status),
            (FEATURE_BATTERY_VOLTAGE, BatteryFeatureKind::Voltage),
            (FEATURE_ADC_MEASUREMENT, BatteryFeatureKind::Adc),
        ] {
            let feat_idx = get_feature_index(
                handle,
                dev_idx,
                feat_id,
                use_long,
                dev.input_report_len,
                dev.output_report_len,
            );
            if feat_idx != 0 {
                if let Some((pct, state, approx)) = query_battery_by_feature(
                    handle,
                    dev_idx,
                    feat_idx,
                    feat_kind,
                    use_long,
                    dev.input_report_len,
                    dev.output_report_len,
                ) {
                    battery = Some((pct, state, approx, feat_idx, feat_kind));
                    break;
                }
            }
        }

        let (pct, charge_state, approx, battery_feat_idx, battery_kind) = battery?;

        let friendly_name = try_read_device_name(
            handle,
            dev_idx,
            use_long,
            dev.input_report_len,
            dev.output_report_len,
        )
        .or_else(|| known_headset.map(str::to_string))
        .unwrap_or_else(|| match &dev.product_name {
            Some(p) if is_receiver => format!("{p} #{dev_idx}"),
            Some(p) => clean_logitech_name(p),
            None => format!("Logitech Device ({:04X}#{dev_idx})", dev.product_id),
        });

        let mut kind = if known_headset.is_some() {
            PeripheralKind::Headset
        } else {
            classify_device(Some(&friendly_name), 0, 0)
        };
        if kind == PeripheralKind::Unknown {
            kind = try_read_device_kind(
                handle,
                dev_idx,
                use_long,
                dev.input_report_len,
                dev.output_report_len,
            );
        }

        self.meta_cache.lock().unwrap().insert(
            cache_key,
            CachedHidppMeta {
                battery_feat_idx,
                battery_kind,
                name: friendly_name.clone(),
                kind,
            },
        );

        let conn = if is_receiver || known_headset.is_some() {
            ConnectionKind::UsbDongle
        } else {
            ConnectionKind::Wired
        };

        Some(DeviceBatteryInfo {
            id: canonical_logitech_id(&friendly_name),
            name: friendly_name,
            provider_name: "Logitech HID++".to_string(),
            kind,
            connection: conn,
            battery_percent: Some(pct.min(100)),
            is_approximate: approx,
            charge_state,
            is_online: true,
            is_last_known: false,
            offline_cached_percent: None,
            vendor_id: dev.vendor_id,
            product_id: dev.product_id,
            last_updated: Instant::now(),
            precision_rank: 100,
        })
    }
}

fn is_receiver_descriptor(dev: &HidDeviceDescriptor) -> bool {
    RECEIVER_PIDS.contains(&dev.product_id)
        || dev
            .product_name
            .as_deref()
            .map(|n| {
                let l = n.to_ascii_lowercase();
                l.contains("receiver") || l.contains("unifying") || l.contains("bolt")
            })
            .unwrap_or(false)
}

fn clean_logitech_name(raw: &str) -> String {
    let mut s = raw.trim().to_string();
    for suffix in [" Gaming Headset", " Receiver", " Wireless Receiver", " Dongle"] {
        if s.len() > suffix.len() && s[s.len() - suffix.len()..].eq_ignore_ascii_case(suffix) {
            s.truncate(s.len() - suffix.len());
            s = s.trim().to_string();
        }
    }
    s
}

/// Canonical ID normalized by product name so plugging a Logitech mouse/keyboard in via USB cable
/// updates the existing wireless device in-place instead of duplicating it.
pub fn canonical_logitech_id(name: &str) -> String {
    let lower = name.to_ascii_lowercase();
    let trimmed = lower
        .replace("wireless", "")
        .replace("lightspeed", "")
        .replace("receiver", "")
        .replace("dongle", "");
    let slug: String = trimmed
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect();
    if slug.is_empty() {
        format!("logitech:{}", lower.replace(' ', "_"))
    } else {
        format!("logitech:{slug}")
    }
}

fn query_battery_by_feature(
    handle: &OwnedHandle,
    dev_idx: u8,
    feat_idx: u8,
    kind: BatteryFeatureKind,
    use_long: bool,
    in_len: u16,
    out_len: u16,
) -> Option<(u8, ChargeState, bool)> {
    match kind {
        BatteryFeatureKind::Unified => {
            let resp = send_hidpp_command(handle, dev_idx, feat_idx, 0x01, &[], use_long, in_len, out_len)?;
            let (pct, st) = parse_unified_battery(&resp)?;
            Some((pct, st, false))
        }
        BatteryFeatureKind::Status => {
            let resp = send_hidpp_command(handle, dev_idx, feat_idx, 0x00, &[], use_long, in_len, out_len)?;
            let (pct, st) = parse_battery_status(&resp)?;
            Some((pct, st, false))
        }
        BatteryFeatureKind::Voltage => {
            let resp = send_hidpp_command(handle, dev_idx, feat_idx, 0x00, &[], use_long, in_len, out_len)?;
            let (pct, st) = parse_battery_voltage(&resp)?;
            Some((pct, st, true))
        }
        BatteryFeatureKind::Adc => {
            let resp = send_hidpp_command(handle, dev_idx, feat_idx, 0x00, &[], use_long, in_len, out_len)?;
            let (pct, st) = parse_adc_measurement(&resp)?;
            Some((pct, st, true))
        }
    }
}

fn get_feature_index(
    handle: &OwnedHandle,
    dev_idx: u8,
    feature_id: u16,
    use_long: bool,
    in_len: u16,
    out_len: u16,
) -> u8 {
    let payload = [(feature_id >> 8) as u8, (feature_id & 0xFF) as u8, 0x00];
    let Some(resp) = send_hidpp_command(handle, dev_idx, 0x00, 0x00, &payload, use_long, in_len, out_len) else {
        return 0;
    };
    if resp.len() < 5 || resp[2] == 0xFF || resp[2] == 0x8F {
        return 0;
    }
    resp[4]
}

fn try_read_device_name(
    handle: &OwnedHandle,
    dev_idx: u8,
    use_long: bool,
    in_len: u16,
    out_len: u16,
) -> Option<String> {
    let feat_idx = get_feature_index(handle, dev_idx, FEATURE_DEVICE_NAME, use_long, in_len, out_len);
    if feat_idx == 0 {
        return None;
    }
    let count_resp = send_hidpp_command(handle, dev_idx, feat_idx, 0x00, &[], use_long, in_len, out_len)?;
    if count_resp.len() < 5 || count_resp[2] == 0xFF {
        return None;
    }
    let total_len = count_resp[4] as usize;
    if total_len == 0 || total_len > 64 {
        return None;
    }

    let mut name = String::with_capacity(total_len);
    let chunk_size = if use_long { 16 } else { 3 };
    let mut offset = 0usize;
    while offset < total_len {
        let Some(chunk) = send_hidpp_command(handle, dev_idx, feat_idx, 0x01, &[offset as u8], use_long, in_len, out_len) else {
            break;
        };
        if chunk.len() < 5 || chunk[2] == 0xFF {
            break;
        }
        let available = (total_len - offset).min(chunk_size).min(chunk.len() - 4);
        for &c in &chunk[4..4 + available] {
            if c == 0 {
                break;
            }
            if (0x20..=0x7E).contains(&c) {
                name.push(c as char);
            }
        }
        offset += chunk_size;
    }
    let trimmed = name.trim().to_string();
    if trimmed.is_empty() { None } else { Some(trimmed) }
}

fn try_read_device_kind(
    handle: &OwnedHandle,
    dev_idx: u8,
    use_long: bool,
    in_len: u16,
    out_len: u16,
) -> PeripheralKind {
    let feat_idx = get_feature_index(handle, dev_idx, FEATURE_DEVICE_NAME, use_long, in_len, out_len);
    if feat_idx == 0 {
        return PeripheralKind::Unknown;
    }
    let Some(resp) = send_hidpp_command(handle, dev_idx, feat_idx, 0x02, &[], use_long, in_len, out_len) else {
        return PeripheralKind::Unknown;
    };
    if resp.len() < 5 || resp[2] == 0xFF {
        return PeripheralKind::Unknown;
    }
    // Official Logitech HID++ 2.0 DeviceType enumeration (feature 0x0005 fn 0x02)
    match resp[4] {
        0 | 2 => PeripheralKind::Keyboard,          // Keyboard, Numpad
        3 | 4 | 5 => PeripheralKind::Mouse,         // Mouse, Trackpad, Trackball
        8 => PeripheralKind::Headset,               // Headset
        10 | 11 | 12 => PeripheralKind::Controller, // Steering Wheel, Joystick, Gamepad
        _ => PeripheralKind::Other,
    }
}

fn send_hidpp_command(
    handle: &OwnedHandle,
    dev_idx: u8,
    feature_idx: u8,
    function_id: u8,
    payload: &[u8],
    use_long: bool,
    in_len: u16,
    out_len: u16,
) -> Option<Vec<u8>> {
    let write_size = (if use_long { 20 } else { 7 }).max(out_len as usize);
    let mut out_buf = vec![0u8; write_size];
    out_buf[0] = if use_long { LONG_REPORT_ID } else { SHORT_REPORT_ID };
    out_buf[1] = dev_idx;
    out_buf[2] = feature_idx;
    out_buf[3] = ((function_id & 0x0F) << 4) | (SOFTWARE_ID & 0x0F);

    let copy_len = payload.len().min(out_buf.len() - 4);
    out_buf[4..4 + copy_len].copy_from_slice(&payload[..copy_len]);

    if hid::write_overlapped(handle, &out_buf, 120) <= 0 {
        return None;
    }

    let read_size = (if use_long { 20 } else { 7 }).max(in_len as usize);
    let mut in_buf = vec![0u8; read_size];

    for _ in 0..6 {
        let read = hid::read_overlapped(handle, &mut in_buf, 120);
        if read < 7 {
            return None;
        }
        if in_buf[1] != dev_idx {
            continue;
        }
        if in_buf[2] == 0xFF && in_buf[3] == feature_idx && (in_buf[4] & 0x0F) == SOFTWARE_ID {
            return Some(in_buf);
        }
        if in_buf[2] == 0x8F {
            return Some(in_buf);
        }
        if in_buf[2] == feature_idx
            && ((in_buf[3] >> 4) & 0x0F) == (function_id & 0x0F)
            && (in_buf[3] & 0x0F) == SOFTWARE_ID
        {
            return Some(in_buf);
        }
    }
    None
}

pub fn parse_unified_battery(resp: &[u8]) -> Option<(u8, ChargeState)> {
    if resp.len() < 7 || resp[2] == 0xFF {
        return None;
    }
    let soc = resp[4];
    let level_flags = resp[5];
    let charging = resp[6];

    let pct = if (1..=100).contains(&soc) {
        soc
    } else if level_flags != 0 {
        if (level_flags & 0x08) != 0 {
            95
        } else if (level_flags & 0x04) != 0 {
            60
        } else if (level_flags & 0x02) != 0 {
            20
        } else {
            5
        }
    } else {
        return None;
    };

    let state = match charging {
        0 => ChargeState::Discharging,
        1 | 2 | 4 => ChargeState::Charging,
        3 => ChargeState::Full,
        _ => ChargeState::Unknown,
    };
    Some((pct, state))
}

pub fn parse_battery_status(resp: &[u8]) -> Option<(u8, ChargeState)> {
    if resp.len() < 7 || resp[2] == 0xFF {
        return None;
    }
    let level = resp[4];
    if level > 100 {
        return None;
    }
    let state = match resp[6] {
        0 => ChargeState::Discharging,
        1 | 2 | 4 => ChargeState::Charging,
        3 => ChargeState::Full,
        _ => ChargeState::Unknown,
    };
    Some((level, state))
}

pub fn parse_battery_voltage(resp: &[u8]) -> Option<(u8, ChargeState)> {
    if resp.len() < 7 || resp[2] == 0xFF {
        return None;
    }
    let mv = ((resp[4] as u16) << 8) | (resp[5] as u16);
    if !(2500..=4500).contains(&mv) {
        return None;
    }
    let flags = resp[6];
    let is_charging = (flags & 0x80) != 0;
    let is_full = (flags & 0x07) == 0x02;
    let state = if is_full {
        ChargeState::Full
    } else if is_charging {
        ChargeState::Charging
    } else {
        ChargeState::Discharging
    };
    Some((millivolts_to_percent(mv), state))
}

/// Parses Logitech HID++ 2.0 `0x1F20` (`ADC_MEASUREMENT`) used by Logitech wireless headsets
/// (G533, G933, G935, PRO X Wireless, G733):
/// - `resp[4..6]`: big-endian battery voltage in mV
/// - `resp[6]`: status (`0x01` = discharging, `0x03` = charging, `0x07` = full; `0x00` = headset off)
pub fn parse_adc_measurement(resp: &[u8]) -> Option<(u8, ChargeState)> {
    if resp.len() < 7 || resp[2] == 0xFF || resp[2] == 0x8F {
        return None;
    }
    let mv = ((resp[4] as u16) << 8) | (resp[5] as u16);
    let status = resp[6];
    if status == 0 || !(2800..=4500).contains(&mv) {
        return None;
    }
    let state = match status {
        0x03 => ChargeState::Charging,
        0x07 => ChargeState::Full,
        _ => ChargeState::Discharging,
    };
    let pct = if state == ChargeState::Full {
        100
    } else {
        millivolts_to_percent(mv)
    };
    Some((pct, state))
}

pub fn millivolts_to_percent(mv: u16) -> u8 {
    if mv >= 4186 {
        return 100;
    }
    if mv <= 3500 {
        return 1;
    }
    const CURVE: &[(u16, u8)] = &[
        (4186, 100),
        (4067, 90),
        (3989, 80),
        (3922, 70),
        (3859, 60),
        (3811, 50),
        (3778, 40),
        (3751, 30),
        (3717, 20),
        (3671, 10),
        (3646, 5),
        (3500, 1),
    ];
    for w in CURVE.windows(2) {
        let (hi_mv, hi_pct) = w[0];
        let (lo_mv, lo_pct) = w[1];
        if mv <= hi_mv && mv >= lo_mv {
            let t = (mv - lo_mv) as f64 / (hi_mv - lo_mv) as f64;
            return (lo_pct as f64 + t * (hi_pct - lo_pct) as f64).round() as u8;
        }
    }
    1
}

fn extract_physical_key(dev: &HidDeviceDescriptor) -> String {
    let lower = dev.device_path.to_ascii_lowercase();
    if let Some(pos) = lower.find("&col") {
        lower[..pos].to_string()
    } else {
        format!("{:04X}:{:04X}:{}", dev.vendor_id, dev.product_id, lower)
    }
}
