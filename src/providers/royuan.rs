use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};

use crate::models::{ChargeState, ConnectionKind, DeviceBatteryInfo, PeripheralKind};
use crate::native::OwnedHandle;
use crate::native::hid::{self, HidDeviceDescriptor};
use crate::providers::BatteryProvider;

pub const VENDOR_ID_ROYUAN: u16 = 0x3151;
const ROYUAN_USAGE_PAGE: u16 = 0xFFFF;
const ROYUAN_CONTROL_USAGE: u16 = 0x0002;
const OPCODE_RECEIVER_STATUS: u8 = 0xF7;
const OPCODE_LINK_STATE: u8 = 0xFB;

/// After staying RF-silent (resp[4] == 1) for this long, treat the keyboard as Off/Disconnected
/// rather than Sleeping (since ROYUAN 3151:4011 uses the same RF-silent flag for sleep & power-off).
const SLEEP_TO_OFF_TIMEOUT: Duration = Duration::from_secs(10 * 60);

#[derive(Debug, Clone, Copy, Default)]
pub struct RoyuanLinkState {
    pub last_known_pct: Option<u8>,
    pub silent_since: Option<Instant>,
}

impl RoyuanLinkState {
    /// Resolves `(battery_percent, is_online)` from a dongle status frame:
    /// - Awake (`rf_online == true`): returns `(pct, true)` and clears `silent_since`.
    /// - Explicitly Off (`link_explicitly_off == true` or `pct.is_none()`): returns `(None, false)` -> Disconnected / Off.
    /// - RF-silent with cached `%`: returns `(Some(pct), false)` (Sleeping) for up to 10 minutes,
    ///   then transitions to `(None, false)` (Disconnected / Off).
    pub fn resolve(
        &mut self,
        rf_online: bool,
        link_explicitly_off: bool,
        reported_pct: Option<u8>,
        now: Instant,
    ) -> (Option<u8>, bool) {
        if let Some(p) = reported_pct {
            self.last_known_pct = Some(p);
        }

        if rf_online && !link_explicitly_off {
            self.silent_since = None;
            return (reported_pct.or(self.last_known_pct), true);
        }

        if link_explicitly_off || reported_pct.is_none() {
            self.silent_since.get_or_insert(now);
            return (None, false);
        }

        let start = *self.silent_since.get_or_insert(now);
        if now.duration_since(start) >= SLEEP_TO_OFF_TIMEOUT {
            (None, false)
        } else {
            (reported_pct, false)
        }
    }
}

/// Reads battery & connection state from ROYUAN (VID 0x3151) 2.4GHz wireless keyboards and receivers
/// (Yunzii B75 Pro / YZ75 / YZ87, Attack Shark, Epomaker, Akko, MonsGeek, Ajazz).
///
/// Detects:
/// - Wired USB mode (when a non-dongle VID 0x3151 interface is plugged in)
/// - 2.4GHz Awake / Online (`0xF7` payload[3] == 0)
/// - 2.4GHz Sleeping (`0xF7` payload[3] == 1 with cached battery %)
/// - Disconnected / Off (`0xFB` link-off, `0xF7` zero battery, or RF-silent > 10 min)
pub struct RoyuanProvider {
    states: Mutex<HashMap<String, RoyuanLinkState>>,
}

impl RoyuanProvider {
    pub fn new() -> Self {
        Self {
            states: Mutex::new(HashMap::new()),
        }
    }

    fn resolve_state(
        &self,
        id: &str,
        rf_online: bool,
        link_explicitly_off: bool,
        reported_pct: Option<u8>,
    ) -> (Option<u8>, bool) {
        let now = Instant::now();
        let mut guard = self.states.lock().unwrap();
        let entry = guard.entry(id.to_string()).or_default();
        entry.resolve(rf_online, link_explicitly_off, reported_pct, now)
    }

    fn last_known_pct(&self, id: &str) -> Option<u8> {
        self.states.lock().unwrap().get(id).and_then(|s| s.last_known_pct)
    }
}

impl Default for RoyuanProvider {
    fn default() -> Self {
        Self::new()
    }
}

impl BatteryProvider for RoyuanProvider {
    fn query(&self, hid_devices: &[HidDeviceDescriptor]) -> Vec<DeviceBatteryInfo> {
        let mut results = Vec::new();
        let mut seen_paths = HashSet::new();

        // Detect if a wired ROYUAN keyboard (VID 0x3151, non-2.4G receiver PID) is plugged into USB.
        let wired_kb = hid_devices
            .iter()
            .find(|d| d.vendor_id == VENDOR_ID_ROYUAN && !is_wireless_receiver(d));

        let mut reported_kb_id: Option<String> = None;

        for dev in hid_devices {
            if dev.vendor_id != VENDOR_ID_ROYUAN
                || dev.usage_page != ROYUAN_USAGE_PAGE
                || dev.usage != ROYUAN_CONTROL_USAGE
                || dev.feature_report_len < 65
                || !is_wireless_receiver(dev)
            {
                continue;
            }
            if !seen_paths.insert(dev.device_path.clone()) {
                continue;
            }

            let mut handle = hid::open_device(&dev.device_path, true, true, false);
            if !handle.is_valid() {
                handle = hid::open_device(&dev.device_path, false, false, false);
                if !handle.is_valid() {
                    continue;
                }
            }

            let len = dev.feature_report_len as usize;
            let Some(resp) = send_royuan_opcode(&handle, len, OPCODE_RECEIVER_STATUS) else {
                continue;
            };
            let Some(status) = parse_receiver_status(&resp) else {
                continue;
            };

            // If 0xF7 says RF is silent, also probe 0xFB (supported by some ROYUAN firmwares to
            // explicitly distinguish Powered-Off vs Sleeping).
            let explicit_kb_off = if !status.keyboard_online {
                send_royuan_opcode(&handle, len, OPCODE_LINK_STATE)
                    .and_then(|r| parse_link_state_fb(&r))
                    .map(|linked| !linked)
                    .unwrap_or(false)
            } else {
                false
            };

            let base_name = dev
                .product_name
                .clone()
                .filter(|n| !n.trim().is_empty())
                .unwrap_or_else(|| format!("Royuan 2.4GHz ({:04X})", dev.product_id));

            let kb_id = format!("royuan:{:04X}:kb", dev.product_id);
            reported_kb_id = Some(kb_id.clone());

            if wired_kb.is_some() {
                // Keyboard is plugged in via Wired USB mode alongside the 2.4GHz dongle.
                let pct = status.keyboard_percent.or_else(|| self.last_known_pct(&kb_id));
                let charge_state = match pct {
                    Some(100) => ChargeState::Full,
                    Some(_) => ChargeState::Charging,
                    None => ChargeState::WiredNoBattery,
                };
                results.push(DeviceBatteryInfo {
                    id: kb_id,
                    name: base_name.clone(),
                    provider_name: "Royuan USB".to_string(),
                    kind: PeripheralKind::Keyboard,
                    connection: ConnectionKind::Wired,
                    battery_percent: pct,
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
            } else {
                let (pct, is_online) = self.resolve_state(
                    &kb_id,
                    status.keyboard_present && status.keyboard_online,
                    explicit_kb_off || !status.keyboard_present,
                    status.keyboard_percent,
                );
                let charge_state = if is_online && pct.is_some() {
                    status.keyboard_charge_state
                } else {
                    ChargeState::Unknown
                };

                let offline_cached = if !is_online && pct.is_none() {
                    status.keyboard_percent.or_else(|| self.last_known_pct(&kb_id))
                } else {
                    None
                };

                results.push(DeviceBatteryInfo {
                    id: kb_id,
                    name: base_name.clone(),
                    provider_name: "Royuan 2.4GHz".to_string(),
                    kind: PeripheralKind::Keyboard,
                    connection: ConnectionKind::UsbDongle,
                    battery_percent: pct,
                    is_approximate: false,
                    charge_state,
                    is_online,
                    is_last_known: false,
                    offline_cached_percent: offline_cached,
                    vendor_id: dev.vendor_id,
                    product_id: dev.product_id,
                    last_updated: Instant::now(),
                    precision_rank: 95,
                });
            }

            if status.mouse_present {
                let m_id = format!("royuan:{:04X}:mouse", dev.product_id);
                let (m_pct, m_online) = self.resolve_state(&m_id, status.mouse_online, false, status.mouse_percent);
                if m_pct.is_some() || m_online {
                    results.push(DeviceBatteryInfo {
                        id: m_id,
                        name: format!("{base_name} Mouse"),
                        provider_name: "Royuan 2.4GHz".to_string(),
                        kind: PeripheralKind::Mouse,
                        connection: ConnectionKind::UsbDongle,
                        battery_percent: m_pct,
                        is_approximate: false,
                        charge_state: if m_online { status.mouse_charge_state } else { ChargeState::Unknown },
                        is_online: m_online,
                        is_last_known: false,
                        offline_cached_percent: if !m_online && m_pct.is_none() { status.mouse_percent } else { None },
                        vendor_id: dev.vendor_id,
                        product_id: dev.product_id,
                        last_updated: Instant::now(),
                        precision_rank: 95,
                    });
                }
            }
        }

        // Wired ROYUAN keyboard connected directly via USB (with 2.4GHz dongle unplugged).
        if reported_kb_id.is_none() {
            if let Some(wdev) = wired_kb {
                let id = "royuan:4011:kb".to_string();
                let pct = self.last_known_pct(&id);
                let name = wdev
                    .product_name
                    .clone()
                    .filter(|n| !n.trim().is_empty())
                    .unwrap_or_else(|| format!("Royuan Keyboard ({:04X})", wdev.product_id));
                let charge_state = match pct {
                    Some(100) => ChargeState::Full,
                    Some(_) => ChargeState::Charging,
                    None => ChargeState::WiredNoBattery,
                };
                results.push(DeviceBatteryInfo {
                    id,
                    name,
                    provider_name: "Royuan USB".to_string(),
                    kind: PeripheralKind::Keyboard,
                    connection: ConnectionKind::Wired,
                    battery_percent: pct,
                    is_approximate: false,
                    charge_state,
                    is_online: true,
                    is_last_known: false,
                    offline_cached_percent: None,
                    vendor_id: wdev.vendor_id,
                    product_id: wdev.product_id,
                    last_updated: Instant::now(),
                    precision_rank: 95,
                });
            }
        }

        results
    }
}

fn send_royuan_opcode(handle: &OwnedHandle, report_len: usize, opcode: u8) -> Option<Vec<u8>> {
    let req = build_opcode_request(report_len, opcode);
    if !hid::set_feature(handle, &req) {
        return None;
    }
    thread::sleep(Duration::from_millis(45));
    let mut resp = vec![0u8; report_len];
    resp[0] = 0x00;
    if !hid::get_feature(handle, &mut resp) {
        return None;
    }
    Some(resp)
}

fn is_wireless_receiver(dev: &HidDeviceDescriptor) -> bool {
    if matches!(dev.product_id, 0x4011 | 0x4015 | 0x5015 | 0x502A | 0x5030) {
        return true;
    }
    dev.product_name
        .as_deref()
        .map(|n| {
            let l = n.to_ascii_lowercase();
            l.contains("2.4g") || l.contains("receiver") || l.contains("dongle")
        })
        .unwrap_or(false)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RoyuanReceiverStatus {
    pub keyboard_present: bool,
    pub keyboard_online: bool,
    pub keyboard_percent: Option<u8>,
    pub keyboard_charge_state: ChargeState,
    pub mouse_present: bool,
    pub mouse_online: bool,
    pub mouse_percent: Option<u8>,
    pub mouse_charge_state: ChargeState,
}

#[allow(dead_code)]
pub fn build_status_request(report_len: usize) -> Vec<u8> {
    build_opcode_request(report_len, OPCODE_RECEIVER_STATUS)
}

pub fn build_opcode_request(report_len: usize, opcode: u8) -> Vec<u8> {
    let mut req = vec![0u8; report_len.max(65)];
    req[0] = 0x00;
    req[1] = opcode;
    let sum: u8 = req[1..=7].iter().fold(0u8, |acc, &b| acc.wrapping_add(b));
    req[8] = 0xFFu8.wrapping_sub(sum);
    req
}

/// Parses the optional `0xFB` receiver link-state reply (`[00, 00, 64, 00/01, 01, 00, ...]`).
/// Returns `Some(true)` if linked/on, `Some(false)` if powered off, or `None` if this firmware
/// doesn't implement `0xFB` (e.g. echoes `0xF7` instead).
pub fn parse_link_state_fb(resp: &[u8]) -> Option<bool> {
    if resp.len() < 6 {
        return None;
    }
    if resp[1] == 0x00 && resp[2] == 0x64 && resp[4] == 0x01 && resp[5] == 0x00 {
        return match resp[3] {
            0x00 => Some(false),
            0x01 => Some(true),
            _ => None,
        };
    }
    None
}

pub fn parse_receiver_status(resp: &[u8]) -> Option<RoyuanReceiverStatus> {
    if resp.len() < 10 {
        return None;
    }

    if resp[8] == 1 && resp[9] == 1 {
        return None;
    }

    let link_mask = resp[7];
    let kb_online = resp[4] == 0;
    let mouse_online = resp[5] == 0;

    let (kb_pct, kb_state) = decode_battery_byte(resp[2]);
    let (mouse_pct, mouse_state) = decode_battery_byte(resp[3]);

    let keyboard_present = (link_mask & 0x01) != 0 || (link_mask == 0 && kb_online && kb_pct.is_some());
    let mouse_present = (link_mask & 0x02) != 0 || (link_mask == 0 && mouse_online && mouse_pct.is_some());

    Some(RoyuanReceiverStatus {
        keyboard_present,
        keyboard_online: kb_online,
        keyboard_percent: kb_pct,
        keyboard_charge_state: kb_state,
        mouse_present,
        mouse_online,
        mouse_percent: mouse_pct,
        mouse_charge_state: mouse_state,
    })
}

fn decode_battery_byte(raw: u8) -> (Option<u8>, ChargeState) {
    if raw == 0 || raw == 0xFF {
        return (None, ChargeState::Unknown);
    }
    if raw <= 100 {
        return (Some(raw), ChargeState::Discharging);
    }
    let val = raw & 0x7F;
    if (raw & 0x80) != 0 && val <= 100 {
        let state = if val >= 100 {
            ChargeState::Full
        } else {
            ChargeState::Charging
        };
        return (Some(val), state);
    }
    (None, ChargeState::Unknown)
}
