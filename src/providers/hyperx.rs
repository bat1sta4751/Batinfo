use std::collections::HashSet;
use std::time::Instant;

use crate::models::{ChargeState, ConnectionKind, DeviceBatteryInfo, PeripheralKind};
use crate::native::OwnedHandle;
use crate::native::hid::{self, HidDeviceDescriptor};
use crate::providers::BatteryProvider;

const VENDOR_ID_HP_HYPERX: u16 = 0x03F0;
const VENDOR_ID_KINGSTON_HYPERX: u16 = 0x0951;

#[derive(Clone, Copy)]
enum HyperXProtocol {
    CloudIIWireless,   // [0x06, 0xFF, 0xBB, 0x02] -> byte[7] = %
    CloudAlpha,        // [0x21, 0xBB, 0x0B] -> byte[3] = %
    CloudIIIWireless,  // [0x66, 0x89] -> byte[4] = %
    CloudFlight,       // [0x21, 0xFF, 0x05] -> byte[3]/byte[4]
}

fn lookup_known_hyperx(vid: u16, pid: u16) -> Option<(&'static str, HyperXProtocol)> {
    Some(match (vid, pid) {
        (VENDOR_ID_KINGSTON_HYPERX, 0x1718) | (VENDOR_ID_HP_HYPERX, 0x018B) => {
            ("HyperX Cloud II Wireless", HyperXProtocol::CloudIIWireless)
        }
        (VENDOR_ID_HP_HYPERX, 0x0B92) => ("HyperX Cloud II Core Wireless", HyperXProtocol::CloudIIWireless),
        (VENDOR_ID_HP_HYPERX, 0x098D) => ("HyperX Cloud Alpha Wireless", HyperXProtocol::CloudAlpha),
        (VENDOR_ID_HP_HYPERX, 0x05B7) | (VENDOR_ID_HP_HYPERX, 0x0C8C) => {
            ("HyperX Cloud III Wireless", HyperXProtocol::CloudIIIWireless)
        }
        (VENDOR_ID_KINGSTON_HYPERX, 0x16C4) | (VENDOR_ID_KINGSTON_HYPERX, 0x1723) => {
            ("HyperX Cloud Flight", HyperXProtocol::CloudFlight)
        }
        (VENDOR_ID_KINGSTON_HYPERX, 0x16EA) => ("HyperX Cloud Flight S", HyperXProtocol::CloudFlight),
        (VENDOR_ID_KINGSTON_HYPERX, 0x170C) | (VENDOR_ID_HP_HYPERX, 0x0696) => {
            ("HyperX Cloud Stinger Core Wireless", HyperXProtocol::CloudIIWireless)
        }
        (VENDOR_ID_HP_HYPERX, 0x09B4) => ("HyperX Cloud Stinger 2 Wireless", HyperXProtocol::CloudIIIWireless),
        _ => return None,
    })
}

/// Reads battery status from HyperX 2.4GHz wireless headsets (Cloud II Wireless, Cloud III Wireless,
/// Cloud Alpha Wireless, Cloud Flight / Flight S, Cloud Stinger Core Wireless).
pub struct HyperXProvider;

impl BatteryProvider for HyperXProvider {
    fn query(&self, hid_devices: &[HidDeviceDescriptor]) -> Vec<DeviceBatteryInfo> {
        let mut results = Vec::new();
        let mut seen = HashSet::new();

        for dev in hid_devices {
            if dev.usage_page < 0xFF00 {
                continue;
            }
            let resolved = lookup_known_hyperx(dev.vendor_id, dev.product_id)
                .map(|(n, p)| (n.to_string(), p))
                .or_else(|| {
                    if dev.vendor_id != VENDOR_ID_HP_HYPERX && dev.vendor_id != VENDOR_ID_KINGSTON_HYPERX {
                        return None;
                    }
                    let pname = dev.product_name.as_deref()?.trim();
                    let lower = pname.to_ascii_lowercase();
                    if lower.contains("cloud") && lower.contains("wireless") {
                        Some((pname.to_string(), HyperXProtocol::CloudIIIWireless))
                    } else {
                        None
                    }
                });
            let Some((name, proto)) = resolved else {
                continue;
            };
            if seen.contains(&(dev.vendor_id, dev.product_id)) {
                continue;
            }

            let handle = hid::open_device(&dev.device_path, true, true, true);
            if !handle.is_valid() {
                continue;
            }

            let reading = match proto {
                HyperXProtocol::CloudIIWireless => query_cloud_ii(&handle, dev),
                HyperXProtocol::CloudAlpha => query_cloud_alpha(&handle, dev),
                HyperXProtocol::CloudIIIWireless => query_cloud_iii(&handle, dev),
                HyperXProtocol::CloudFlight => query_cloud_flight(&handle, dev),
            };

            if let Some((pct_opt, state, online)) = reading {
                seen.insert((dev.vendor_id, dev.product_id));
                results.push(DeviceBatteryInfo {
                    id: format!("hyperx:{:04X}:{:04X}", dev.vendor_id, dev.product_id),
                    name: name.to_string(),
                    provider_name: "HyperX Wireless".to_string(),
                    kind: PeripheralKind::Headset,
                    connection: ConnectionKind::UsbDongle,
                    battery_percent: if online { pct_opt } else { None },
                    is_approximate: false,
                    charge_state: if online { state } else { ChargeState::Unknown },
                    is_online: online,
                    is_last_known: false,
                    offline_cached_percent: None,
                    vendor_id: dev.vendor_id,
                    product_id: dev.product_id,
                    last_updated: Instant::now(),
                    precision_rank: 90,
                });
            }
        }

        results
    }
}

fn query_cloud_ii(handle: &OwnedHandle, dev: &HidDeviceDescriptor) -> Option<(Option<u8>, ChargeState, bool)> {
    let mut cmd = vec![0u8; (dev.output_report_len as usize).max(52)];
    cmd[0] = 0x06;
    cmd[1] = 0xFF;
    cmd[2] = 0xBB;
    cmd[3] = 0x02;
    hid::flush_queue(handle);
    if hid::write_overlapped(handle, &cmd, 150) <= 0 {
        return None;
    }
    let mut resp = vec![0u8; (dev.input_report_len as usize).max(52)];
    if hid::read_overlapped(handle, &mut resp, 180) < 8 {
        return None;
    }
    parse_cloud_ii_response(&resp)
}

fn query_cloud_alpha(handle: &OwnedHandle, dev: &HidDeviceDescriptor) -> Option<(Option<u8>, ChargeState, bool)> {
    let mut cmd = vec![0u8; (dev.output_report_len as usize).max(31)];
    cmd[0] = 0x21;
    cmd[1] = 0xBB;
    cmd[2] = 0x0B;
    hid::flush_queue(handle);
    if hid::write_overlapped(handle, &cmd, 150) <= 0 {
        return None;
    }
    let mut resp = vec![0u8; (dev.input_report_len as usize).max(31)];
    if hid::read_overlapped(handle, &mut resp, 180) < 5 {
        return None;
    }
    parse_cloud_alpha_response(&resp)
}

fn query_cloud_iii(handle: &OwnedHandle, dev: &HidDeviceDescriptor) -> Option<(Option<u8>, ChargeState, bool)> {
    let mut cmd = vec![0u8; (dev.output_report_len as usize).max(52)];
    cmd[0] = 0x66;
    cmd[1] = 0x89;
    hid::flush_queue(handle);
    if hid::write_overlapped(handle, &cmd, 150) <= 0 {
        return None;
    }
    let mut resp = vec![0u8; (dev.input_report_len as usize).max(52)];
    if hid::read_overlapped(handle, &mut resp, 180) < 6 {
        return None;
    }
    parse_cloud_iii_response(&resp)
}

fn query_cloud_flight(handle: &OwnedHandle, dev: &HidDeviceDescriptor) -> Option<(Option<u8>, ChargeState, bool)> {
    let mut cmd = vec![0u8; (dev.output_report_len as usize).max(20)];
    cmd[0] = 0x21;
    cmd[1] = 0xFF;
    cmd[2] = 0x05;
    hid::flush_queue(handle);
    if hid::write_overlapped(handle, &cmd, 150) <= 0 {
        return None;
    }
    let mut resp = vec![0u8; (dev.input_report_len as usize).max(20)];
    if hid::read_overlapped(handle, &mut resp, 180) < 5 {
        return None;
    }
    let pct = resp[4];
    if pct == 0 {
        Some((None, ChargeState::Unknown, false))
    } else if pct <= 100 {
        let charging = resp[3] == 0x10;
        Some((
            Some(pct),
            if charging { ChargeState::Charging } else { ChargeState::Discharging },
            true,
        ))
    } else {
        None
    }
}

pub fn parse_cloud_ii_response(resp: &[u8]) -> Option<(Option<u8>, ChargeState, bool)> {
    if resp.len() < 8 || resp[0] != 0x06 || resp[2] != 0xBB || resp[3] != 0x02 {
        return None;
    }
    let pct = resp[7];
    if pct == 0 {
        return Some((None, ChargeState::Unknown, false));
    }
    if pct > 100 {
        return None;
    }
    Some((Some(pct), ChargeState::Discharging, true))
}

pub fn parse_cloud_alpha_response(resp: &[u8]) -> Option<(Option<u8>, ChargeState, bool)> {
    if resp.len() < 5 || resp[0] != 0x21 || resp[1] != 0xBB || resp[2] != 0x0B {
        return None;
    }
    let pct = resp[3];
    if pct == 0 {
        return Some((None, ChargeState::Unknown, false));
    }
    if pct > 100 {
        return None;
    }
    Some((Some(pct), ChargeState::Discharging, true))
}

pub fn parse_cloud_iii_response(resp: &[u8]) -> Option<(Option<u8>, ChargeState, bool)> {
    if resp.len() < 6 || resp[0] != 0x66 || resp[1] != 0x89 {
        return None;
    }
    let pct = resp[4];
    if pct == 0 {
        return Some((None, ChargeState::Unknown, false));
    }
    if pct > 100 {
        return None;
    }
    let charging = resp[5] == 0x01;
    let state = if charging {
        if pct >= 100 { ChargeState::Full } else { ChargeState::Charging }
    } else {
        ChargeState::Discharging
    };
    Some((Some(pct), state, true))
}
