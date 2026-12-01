use std::collections::HashMap;
use std::time::Instant;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PeripheralKind {
    Unknown,
    Mouse,
    Keyboard,
    Headset,
    Controller,
    Earbuds,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum ConnectionKind {
    Unknown,
    UsbDongle,
    Bluetooth,
    Wired,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChargeState {
    Unknown,
    Discharging,
    Charging,
    Full,
    WiredNoBattery,
}

#[derive(Debug, Clone)]
pub struct DeviceBatteryInfo {
    pub id: String,
    pub name: String,
    pub provider_name: String,
    pub kind: PeripheralKind,
    pub connection: ConnectionKind,
    pub battery_percent: Option<u8>,
    pub is_approximate: bool,
    pub charge_state: ChargeState,
    pub is_online: bool,
    pub vendor_id: u16,
    pub product_id: u16,
    pub last_updated: Instant,
    pub precision_rank: u8,
}

impl DeviceBatteryInfo {
    pub fn status_label(&self) -> String {
        match self.charge_state {
            ChargeState::Charging => match self.battery_percent {
                Some(p) => format!("{p}% (Charging)"),
                None => "Charging".to_string(),
            },
            ChargeState::Full => "100% (Full)".to_string(),
            ChargeState::WiredNoBattery => "Wired".to_string(),
            _ if !self.is_online => match self.battery_percent {
                Some(p) => format!("{p}% (Sleeping)"),
                None => "Disconnected / Off".to_string(),
            },
            _ => match self.battery_percent {
                Some(p) if self.is_approximate => format!("~{p}%"),
                Some(p) => format!("{p}%"),
                None => "Unknown".to_string(),
            },
        }
    }

    pub fn short_percent_label(&self) -> String {
        if self.charge_state == ChargeState::WiredNoBattery {
            return "Wired".to_string();
        }
        match self.battery_percent {
            Some(p) if self.is_approximate => format!("~{p}%"),
            Some(p) => format!("{p}%"),
            None if !self.is_online => "Off".to_string(),
            None if self.connection == ConnectionKind::UsbDongle && self.is_online => "N/A".to_string(),
            None => "--".to_string(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeviceAlertConfig {
    pub enabled: bool,
    pub threshold_percent: u8,
}

impl Default for DeviceAlertConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            threshold_percent: 20,
        }
    }
}

#[derive(Debug, Clone)]
pub struct AppSettings {
    pub selected_devices: HashMap<String, bool>,
    pub pinned_tray_device_ids: Vec<String>,
    pub device_alerts: HashMap<String, DeviceAlertConfig>,
    pub ignored_devices: Vec<String>,
    /// Background polling interval in seconds (`0` = Smart Auto adaptive 5s active / 30s idle).
    pub poll_interval_seconds: u32,
    /// Instant auto-detection of connect/disconnect, charging swaps, and sleep/wake events.
    pub auto_detect_state: bool,
    /// Automatically hide offline/disconnected devices from Overview and tray icons until they wake.
    pub hide_offline_devices: bool,
    pub known_device_names: HashMap<String, String>,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            selected_devices: HashMap::new(),
            pinned_tray_device_ids: Vec::new(),
            device_alerts: HashMap::new(),
            ignored_devices: Vec::new(),
            poll_interval_seconds: 0,
            auto_detect_state: true,
            hide_offline_devices: false,
            known_device_names: HashMap::new(),
        }
    }
}
