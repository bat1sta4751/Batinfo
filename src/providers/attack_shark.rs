use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use crate::models::{ChargeState, ConnectionKind, DeviceBatteryInfo, PeripheralKind};
use crate::native::OwnedHandle;
use crate::native::hid::{self, HidDeviceDescriptor, ReadResult};
use crate::providers::BatteryProvider;
use crate::providers::logitech::millivolts_to_percent;

/// Beken / Attack Shark X11 / X6 OEM Vendor ID (2.4GHz dongle 0xFA60, wired 0xFA55).
/// Exposes battery heartbeats on Usage Page 0x000A (In=5, Report ID 0x03).
pub const VENDOR_ID_BEKEN_ATTACK_SHARK: u16 = 0x1D57;
const BEKEN_TELEMETRY_USAGE_PAGE: u16 = 0x000A;

/// CompX / Nordic OEM Vendor IDs used by Attack Shark X3 / X11 (CompX rev) / R1 / R2 / R3,
/// VXE R1 / MAD R, VGN Dragonfly, ATK F1 / A9, MCHOSE, Darmoshark, Zaopin, Pulsar (X2V2/X2H/X3/Xlite V3),
/// and WLMouse (Beast X / Mini / MAX) wireless gaming mice.
pub const COMPX_VENDOR_IDS: &[u16] = &[0x3554, 0x373B, 0x248A, 0x25A7, 0x3710, 0x36A7];

const BEKEN_CACHE_TTL: Duration = Duration::from_secs(10 * 60);

#[derive(Debug, Clone, Copy)]
struct CachedReading {
    percent: u8,
    charge_state: ChargeState,
    seen_at: Instant,
}

/// Reads battery telemetry from Attack Shark (X11, X3, X6, R1, R2, R3) and sibling
/// Beken-OEM (`0x1D57`) and CompX/Nordic (`0x3554`, `0x373B`, `0x248A`, `0x25A7`) wireless mice.
pub struct AttackSharkProvider {
    beken_cache: Arc<Mutex<HashMap<String, CachedReading>>>,
    active_listeners: Arc<Mutex<HashSet<String>>>,
}

impl AttackSharkProvider {
    pub fn new() -> Self {
        Self {
            beken_cache: Arc::new(Mutex::new(HashMap::new())),
            active_listeners: Arc::new(Mutex::new(HashSet::new())),
        }
    }

    fn ensure_beken_listener(&self, canonical_id: &str, device_path: &str, input_len: usize) {
        let mut listeners = self.active_listeners.lock().unwrap();
        if !listeners.insert(device_path.to_string()) {
            return;
        }
        drop(listeners);

        // Seed synchronously once before spawning so the first poll sees the battery immediately
        if !self.beken_cache.lock().unwrap().contains_key(canonical_id) {
            let handle = hid::open_device(device_path, true, false, true);
            if handle.is_valid() {
                let mut seed = vec![0u8; input_len.max(5)];
                seed[0] = 0x03;
                if hid::get_input_report(&handle, &mut seed) {
                    if let Some((pct, st)) = parse_beken_report03(&seed) {
                        self.beken_cache.lock().unwrap().insert(
                            canonical_id.to_string(),
                            CachedReading {
                                percent: pct,
                                charge_state: st,
                                seen_at: Instant::now(),
                            },
                        );
                    }
                }
            }
        }

        let path = device_path.to_string();
        let id = canonical_id.to_string();
        let cache = Arc::clone(&self.beken_cache);
        let active = Arc::clone(&self.active_listeners);
        let buf_len = input_len.max(5);

        let _ = thread::Builder::new()
            .name("batinfo-beken-hid".to_string())
            .spawn(move || {
                let handle = hid::open_device(&path, true, false, true);
                if handle.is_valid() {
                    // Seed immediately if firmware supports GetInputReport(0x03)
                    let mut seed = vec![0u8; buf_len];
                    seed[0] = 0x03;
                    if hid::get_input_report(&handle, &mut seed) {
                        if let Some((pct, st)) = parse_beken_report03(&seed) {
                            cache.lock().unwrap().insert(
                                id.clone(),
                                CachedReading {
                                    percent: pct,
                                    charge_state: st,
                                    seen_at: Instant::now(),
                                },
                            );
                        }
                    }

                    // Persistent zero-CPU overlapped wait for asynchronous 5-byte Report 0x03 heartbeats
                    let mut buf = vec![0u8; buf_len];
                    loop {
                        match hid::read_overlapped_status(&handle, &mut buf, 2000) {
                            ReadResult::Data(n) => {
                                if let Some((pct, st)) = parse_beken_report03(&buf[..n]) {
                                    cache.lock().unwrap().insert(
                                        id.clone(),
                                        CachedReading {
                                            percent: pct,
                                            charge_state: st,
                                            seen_at: Instant::now(),
                                        },
                                    );
                                }
                            }
                            ReadResult::Timeout => continue,
                            ReadResult::Error => break,
                        }
                    }
                }
                active.lock().unwrap().remove(&path);
            });
    }

    fn query_beken_devices(&self, hid_devices: &[HidDeviceDescriptor]) -> Vec<DeviceBatteryInfo> {
        let mut results = Vec::new();

        // Target the dedicated Beken telemetry interface: Usage Page 0x000A (In=5) or vendor >= 0xFF00.
        let mut candidates: Vec<&HidDeviceDescriptor> = hid_devices
            .iter()
            .filter(|d| {
                d.vendor_id == VENDOR_ID_BEKEN_ATTACK_SHARK
                    && d.input_report_len >= 5
                    && (d.usage_page == BEKEN_TELEMETRY_USAGE_PAGE || d.usage_page >= 0xFF00)
            })
            .collect();

        if candidates.is_empty() {
            return results;
        }

        // Prefer wired PID (0xFA55) before dongle PID (0xFA60), and UsagePage 0x000A first.
        candidates.sort_by_key(|d| {
            let is_dongle = d.product_id == 0xFA60
                || d.product_name
                    .as_deref()
                    .map(|n| n.to_ascii_lowercase().contains("2.4g") || n.to_ascii_lowercase().contains("dongle"))
                    .unwrap_or(false);
            (
                if is_dongle { 1 } else { 0 },
                if d.usage_page == BEKEN_TELEMETRY_USAGE_PAGE { 0 } else { 1 },
            )
        });

        let mut handled_ids = HashSet::new();
        for dev in candidates {
            let is_wired = dev.product_id == 0xFA55;
            let canonical_id = if matches!(dev.product_id, 0xFA60 | 0xFA55) {
                "attackshark:1d57:x11".to_string()
            } else {
                format!("attackshark:1d57:{:04X}", dev.product_id)
            };
            if handled_ids.contains(&canonical_id) {
                continue;
            }

            // Start persistent zero-CPU background listener on UP=0x000A so we never miss a Report 0x03 heartbeat
            self.ensure_beken_listener(&canonical_id, &dev.device_path, dev.input_report_len as usize);

            // Give a newly-spawned listener a brief window on first discovery to pick up an immediate packet
            let cached = self.beken_cache.lock().unwrap().get(&canonical_id).copied();
            let now = Instant::now();

            let (pct, charge_state, is_online, offline_cached_percent) = if let Some(c) = cached {
                if now.duration_since(c.seen_at) <= BEKEN_CACHE_TTL {
                    let st = if is_wired {
                        if c.percent >= 100 { ChargeState::Full } else { ChargeState::Charging }
                    } else {
                        c.charge_state
                    };
                    (Some(c.percent), st, true, None)
                } else if is_wired {
                    (Some(c.percent), ChargeState::Charging, true, None)
                } else {
                    (None, ChargeState::Unknown, false, Some(c.percent))
                }
            } else if is_wired {
                (None, ChargeState::Charging, true, None)
            } else {
                // Dongle 1D57:FA60 detected, waiting for mouse wake / first Report 0x03 heartbeat
                (None, ChargeState::Unknown, false, None)
            };

            let name = clean_mouse_name(dev.product_name.as_deref(), "Attack Shark X11");
            handled_ids.insert(canonical_id.clone());
            results.push(DeviceBatteryInfo {
                id: canonical_id,
                name,
                provider_name: "Attack Shark".to_string(),
                kind: PeripheralKind::Mouse,
                connection: if is_wired { ConnectionKind::Wired } else { ConnectionKind::UsbDongle },
                battery_percent: pct,
                is_approximate: false,
                charge_state,
                is_online,
                is_last_known: false,
                offline_cached_percent,
                vendor_id: dev.vendor_id,
                product_id: dev.product_id,
                last_updated: now,
                precision_rank: 92,
            });
        }

        results
    }

    fn query_compx_devices(&self, hid_devices: &[HidDeviceDescriptor]) -> Vec<DeviceBatteryInfo> {
        let mut results = Vec::new();
        let mut seen_ids = HashSet::new();

        let candidates: Vec<&HidDeviceDescriptor> = hid_devices
            .iter()
            .filter(|d| {
                COMPX_VENDOR_IDS.contains(&d.vendor_id)
                    && d.usage_page >= 0xFF00
                    && ((d.output_report_len >= 17 && d.input_report_len >= 17) || d.feature_report_len >= 17)
            })
            .collect();

        for dev in candidates {
            let name = clean_mouse_name(
                dev.product_name.as_deref(),
                &format!("Wireless Mouse ({:04X}:{:04X})", dev.vendor_id, dev.product_id),
            );
            let slug: String = name
                .to_ascii_lowercase()
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
                .collect();
            let canonical_id = format!("compx:{:04X}:{slug}", dev.vendor_id);
            if seen_ids.contains(&canonical_id) {
                continue;
            }

            let use_overlapped = dev.output_report_len >= 17 && dev.input_report_len >= 17;
            let handle = hid::open_device(&dev.device_path, true, true, use_overlapped);
            if !handle.is_valid() {
                continue;
            }

            let Some(resp) = query_compx_battery(&handle, dev) else {
                continue;
            };

            let Some((pct_opt, charging, online)) = parse_compx_battery_response(&resp) else {
                continue;
            };

            let charge_state = if !online {
                ChargeState::Unknown
            } else if charging {
                if pct_opt == Some(100) { ChargeState::Full } else { ChargeState::Charging }
            } else {
                ChargeState::Discharging
            };

            let conn = if charging {
                ConnectionKind::Wired
            } else {
                ConnectionKind::UsbDongle
            };

            seen_ids.insert(canonical_id.clone());
            results.push(DeviceBatteryInfo {
                id: canonical_id,
                name,
                provider_name: "CompX 2.4GHz".to_string(),
                kind: PeripheralKind::Mouse,
                connection: conn,
                battery_percent: if online { pct_opt } else { None },
                is_approximate: false,
                charge_state,
                is_online: online,
                is_last_known: false,
                offline_cached_percent: None,
                vendor_id: dev.vendor_id,
                product_id: dev.product_id,
                last_updated: Instant::now(),
                precision_rank: 92,
            });
        }

        results
    }
}

impl Default for AttackSharkProvider {
    fn default() -> Self {
        Self::new()
    }
}

impl BatteryProvider for AttackSharkProvider {
    fn query(&self, hid_devices: &[HidDeviceDescriptor]) -> Vec<DeviceBatteryInfo> {
        let mut results = self.query_beken_devices(hid_devices);
        results.extend(self.query_compx_devices(hid_devices));
        results
    }
}

/// Parses Attack Shark X11/X6 (Beken `1D57:FA60` / `FA55`, Usage Page `0x000A`, `In=5`)
/// Interrupt-IN Report `0x03`:
/// `[0x03, model_byte (e.g. 0xA9 / 0xE5), 0x40 | 0x41, state, battery_pct]`
/// - `state`: `0x01` = discharging, `0x03` (bit 1 set) = charging
/// - `battery_pct`: `1..=100`
pub fn parse_beken_report03(report: &[u8]) -> Option<(u8, ChargeState)> {
    if report.len() < 5 || report[0] != 0x03 {
        return None;
    }
    if report[1] == 0 || !matches!(report[2], 0x40 | 0x41) {
        return None;
    }
    let state_byte = report[3];
    let pct = report[4];
    if state_byte > 0x0F || pct == 0 || pct > 100 {
        return None;
    }
    let charging = state_byte == 0x03 || (state_byte & 0x02) != 0;
    let charge_state = if charging {
        if pct >= 100 { ChargeState::Full } else { ChargeState::Charging }
    } else {
        ChargeState::Discharging
    };
    Some((pct, charge_state))
}

/// Builds the 17-byte CompX/Nordic battery query packet (`Report ID 0x08, Cmd 0x04, Checksum 0x49`).
pub fn build_compx_battery_request(report_len: usize) -> Vec<u8> {
    let mut pkt = vec![0u8; report_len.max(17)];
    pkt[0] = 0x08;
    pkt[1] = 0x04;
    let sum: u8 = pkt[..16].iter().fold(0u8, |acc, &b| acc.wrapping_add(b));
    pkt[16] = 0x55u8.wrapping_sub(sum);
    pkt
}

fn query_compx_battery(handle: &OwnedHandle, dev: &HidDeviceDescriptor) -> Option<Vec<u8>> {
    if dev.output_report_len >= 17 && dev.input_report_len >= 17 {
        let req = build_compx_battery_request(dev.output_report_len as usize);
        hid::flush_queue(handle);
        if hid::write_overlapped(handle, &req, 150) > 0 {
            let mut resp = vec![0u8; dev.input_report_len as usize];
            for _ in 0..4 {
                let n = hid::read_overlapped(handle, &mut resp, 150);
                if n >= 10 && resp[0] == 0x08 && resp[1] == 0x04 {
                    return Some(resp);
                }
                if n <= 0 {
                    break;
                }
            }
        }
    }

    if dev.feature_report_len >= 17 {
        let req = build_compx_battery_request(dev.feature_report_len as usize);
        if hid::set_feature(handle, &req) {
            thread::sleep(Duration::from_millis(35));
            let mut resp = vec![0u8; dev.feature_report_len as usize];
            resp[0] = 0x08;
            if hid::get_feature(handle, &mut resp) && resp[0] == 0x08 && resp[1] == 0x04 {
                return Some(resp);
            }
        }
    }

    None
}

/// Parses 17-byte CompX/Nordic battery response:
/// `[0x08, 0x04, ..., resp[6]=pct, resp[7]=charging_flag, resp[8..=9]=mV_be, ...]`
/// Returns `Some((percent, is_charging, is_online))`.
pub fn parse_compx_battery_response(resp: &[u8]) -> Option<(Option<u8>, bool, bool)> {
    if resp.len() < 10 || resp[0] != 0x08 || resp[1] != 0x04 {
        return None;
    }
    let raw_pct = resp[6];
    let charging = resp[7] != 0;
    let mv = ((resp[8] as u16) << 8) | (resp[9] as u16);

    if raw_pct == 0 && mv == 0 {
        return Some((None, false, false));
    }

    let pct = if (1..=100).contains(&raw_pct) {
        Some(raw_pct)
    } else if (3000..=4400).contains(&mv) {
        Some(millivolts_to_percent(mv))
    } else {
        None
    };

    Some((pct, charging, pct.is_some()))
}

pub fn clean_mouse_name(raw: Option<&str>, fallback: &str) -> String {
    let Some(s) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return fallback.to_string();
    };
    let lower = s.to_ascii_lowercase();
    if matches!(
        lower.as_str(),
        "2.4g wireless device" | "2.4g wireless receiver" | "usb receiver" | "wireless receiver"
    ) {
        return fallback.to_string();
    }
    let mut cleaned = s.to_string();
    for suffix in [" 2.4G Receiver", " Receiver", " Dongle", " (Dongle)"] {
        if cleaned.len() > suffix.len() && cleaned[cleaned.len() - suffix.len()..].eq_ignore_ascii_case(suffix) {
            cleaned.truncate(cleaned.len() - suffix.len());
            cleaned = cleaned.trim().to_string();
        }
    }
    cleaned
}
