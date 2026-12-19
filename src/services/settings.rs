use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use crate::models::{AppSettings, ConnectionKind, DeviceAlertConfig, LastKnownBattery, PeripheralKind};
use crate::native::win32;

const RUN_KEY_PATH: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_VALUE_NAME: &str = "Batinfo";

pub struct SettingsService {
    path: PathBuf,
    inner: Mutex<AppSettings>,
}

impl SettingsService {
    pub fn is_portable_mode() -> bool {
        std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|dir| dir.join("portable.txt").exists()))
            .unwrap_or(false)
    }

    pub fn new(custom_path: Option<PathBuf>) -> Self {
        let path = custom_path.unwrap_or_else(|| {
            if let Ok(exe) = std::env::current_exe() {
                if let Some(dir) = exe.parent() {
                    if dir.join("portable.txt").exists() {
                        return dir.join("settings.json");
                    }
                }
            }
            let base = std::env::var_os("LOCALAPPDATA")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("."));
            base.join("Batinfo").join("settings.json")
        });
        let loaded = load_settings(&path).unwrap_or_default();
        Self {
            path,
            inner: Mutex::new(loaded),
        }
    }

    pub fn is_device_selected(&self, device_id: &str) -> bool {
        let guard = self.inner.lock().unwrap();
        guard
            .selected_devices
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(device_id))
            .map(|(_, &v)| v)
            .unwrap_or(true)
    }

    pub fn set_device_selected(&self, device_id: &str, selected: bool) {
        let snapshot = {
            let mut guard = self.inner.lock().unwrap();
            upsert_ci(&mut guard.selected_devices, device_id, selected);
            if !selected {
                guard
                    .pinned_tray_device_ids
                    .retain(|id| !id.eq_ignore_ascii_case(device_id));
            }
            guard.clone()
        };
        save_settings(&self.path, &snapshot);
    }

    pub fn pinned_tray_device_ids(&self) -> Vec<String> {
        self.inner.lock().unwrap().pinned_tray_device_ids.clone()
    }

    pub fn is_device_pinned(&self, device_id: &str) -> bool {
        let guard = self.inner.lock().unwrap();
        guard
            .pinned_tray_device_ids
            .iter()
            .any(|id| id.eq_ignore_ascii_case(device_id))
    }

    pub fn toggle_pinned_tray_device(&self, device_id: &str) -> bool {
        let (now_pinned, snapshot) = {
            let mut guard = self.inner.lock().unwrap();
            if let Some(pos) = guard
                .pinned_tray_device_ids
                .iter()
                .position(|id| id.eq_ignore_ascii_case(device_id))
            {
                guard.pinned_tray_device_ids.remove(pos);
                (false, guard.clone())
            } else {
                guard.pinned_tray_device_ids.push(device_id.to_string());
                upsert_ci(&mut guard.selected_devices, device_id, true);
                (true, guard.clone())
            }
        };
        save_settings(&self.path, &snapshot);
        now_pinned
    }

    pub fn clear_pinned_tray_devices(&self) {
        let snapshot = {
            let mut guard = self.inner.lock().unwrap();
            guard.pinned_tray_device_ids.clear();
            guard.clone()
        };
        save_settings(&self.path, &snapshot);
    }

    pub fn get_device_alert(&self, device_id: &str) -> DeviceAlertConfig {
        let guard = self.inner.lock().unwrap();
        guard
            .device_alerts
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(device_id))
            .map(|(_, &v)| v)
            .unwrap_or_default()
    }

    pub fn set_device_alert_enabled(&self, device_id: &str, enabled: bool) {
        let snapshot = {
            let mut guard = self.inner.lock().unwrap();
            let mut cfg = guard
                .device_alerts
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(device_id))
                .map(|(_, &v)| v)
                .unwrap_or_default();
            cfg.enabled = enabled;
            upsert_ci(&mut guard.device_alerts, device_id, cfg);
            guard.clone()
        };
        save_settings(&self.path, &snapshot);
    }

    pub fn set_device_alert_threshold(&self, device_id: &str, threshold_percent: u8) {
        let snapshot = {
            let mut guard = self.inner.lock().unwrap();
            let mut cfg = guard
                .device_alerts
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(device_id))
                .map(|(_, &v)| v)
                .unwrap_or_default();
            cfg.threshold_percent = threshold_percent.clamp(5, 95);
            upsert_ci(&mut guard.device_alerts, device_id, cfg);
            guard.clone()
        };
        save_settings(&self.path, &snapshot);
    }

    pub fn poll_interval_seconds(&self) -> u32 {
        self.inner.lock().unwrap().poll_interval_seconds
    }

    pub fn set_poll_interval(&self, seconds: u32) {
        let snapshot = {
            let mut guard = self.inner.lock().unwrap();
            guard.poll_interval_seconds = if seconds == 0 { 0 } else { seconds.clamp(5, 600) };
            guard.clone()
        };
        save_settings(&self.path, &snapshot);
    }

    pub fn auto_detect_state(&self) -> bool {
        self.inner.lock().unwrap().auto_detect_state
    }

    pub fn set_auto_detect_state(&self, enabled: bool) {
        let snapshot = {
            let mut guard = self.inner.lock().unwrap();
            guard.auto_detect_state = enabled;
            guard.clone()
        };
        save_settings(&self.path, &snapshot);
    }

    pub fn hide_offline_devices(&self) -> bool {
        self.inner.lock().unwrap().hide_offline_devices
    }

    pub fn set_hide_offline_devices(&self, enabled: bool) {
        let snapshot = {
            let mut guard = self.inner.lock().unwrap();
            guard.hide_offline_devices = enabled;
            guard.clone()
        };
        save_settings(&self.path, &snapshot);
    }

    pub fn remember_last_battery(&self) -> bool {
        self.inner.lock().unwrap().remember_last_battery
    }

    pub fn set_remember_last_battery(&self, enabled: bool) {
        let snapshot = {
            let mut guard = self.inner.lock().unwrap();
            guard.remember_last_battery = enabled;
            guard.clone()
        };
        save_settings(&self.path, &snapshot);
    }

    pub fn get_last_known_battery(&self, device_id: &str) -> Option<LastKnownBattery> {
        let guard = self.inner.lock().unwrap();
        guard
            .last_known_battery
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(device_id))
            .map(|(_, &v)| v)
    }

    /// Persists a device's latest online battery reading so disconnected peripherals can display
    /// their last known percentage (even across app/PC restarts) when `RememberLastBattery` is enabled.
    /// Writes to disk only when the value actually changes.
    pub fn remember_device_battery(
        &self,
        device_id: &str,
        percent: u8,
        kind: PeripheralKind,
        connection: ConnectionKind,
    ) {
        let entry = LastKnownBattery {
            percent: percent.min(100),
            kind,
            connection,
        };
        let snapshot = {
            let mut guard = self.inner.lock().unwrap();
            let existing = guard
                .last_known_battery
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(device_id))
                .map(|(_, &v)| v);
            if existing == Some(entry) {
                return;
            }
            upsert_ci(&mut guard.last_known_battery, device_id, entry);
            guard.clone()
        };
        save_settings(&self.path, &snapshot);
    }

    /// Returns `(device_id, display_name, LastKnownBattery)` for all non-ignored persisted devices.
    pub fn all_last_known_batteries(&self) -> Vec<(String, String, LastKnownBattery)> {
        let guard = self.inner.lock().unwrap();
        let mut out = Vec::new();
        for (id, &bat) in &guard.last_known_battery {
            if guard.ignored_devices.iter().any(|x| x.eq_ignore_ascii_case(id)) {
                continue;
            }
            let display = guard
                .known_device_names
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(id))
                .map(|(_, v)| v.clone())
                .unwrap_or_else(|| id.clone());
            out.push((id.clone(), display, bat));
        }
        out
    }

    pub fn remember_device_name(&self, device_id: &str, name: &str) {
        let snapshot = {
            let mut guard = self.inner.lock().unwrap();
            let unchanged = guard
                .known_device_names
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(device_id))
                .map(|(_, v)| v == name)
                .unwrap_or(false);
            if unchanged {
                return;
            }
            upsert_ci(&mut guard.known_device_names, device_id, name.to_string());
            guard.clone()
        };
        save_settings(&self.path, &snapshot);
    }

    pub fn is_device_ignored(&self, device_id: &str) -> bool {
        let guard = self.inner.lock().unwrap();
        guard
            .ignored_devices
            .iter()
            .any(|id| id.eq_ignore_ascii_case(device_id))
    }

    pub fn ignored_device_count(&self) -> usize {
        self.inner.lock().unwrap().ignored_devices.len()
    }

    pub fn clear_ignored_devices(&self) {
        let snapshot = {
            let mut guard = self.inner.lock().unwrap();
            guard.ignored_devices.clear();
            guard.clone()
        };
        save_settings(&self.path, &snapshot);
    }

    /// Removes all saved state (selection, tray pin, alert rule, known name) for a device.
    /// If `mark_ignored` is true (e.g. device is currently plugged in), adds it to `ignored_devices`
    /// so background polls don't immediately re-add it.
    pub fn remove_device_data(&self, device_id: &str, mark_ignored: bool) {
        let snapshot = {
            let mut guard = self.inner.lock().unwrap();
            guard
                .selected_devices
                .retain(|k, _| !k.eq_ignore_ascii_case(device_id));
            guard
                .pinned_tray_device_ids
                .retain(|id| !id.eq_ignore_ascii_case(device_id));
            guard
                .device_alerts
                .retain(|k, _| !k.eq_ignore_ascii_case(device_id));
            guard
                .known_device_names
                .retain(|k, _| !k.eq_ignore_ascii_case(device_id));
            guard
                .last_known_battery
                .retain(|k, _| !k.eq_ignore_ascii_case(device_id));
            if mark_ignored
                && !guard
                    .ignored_devices
                    .iter()
                    .any(|id| id.eq_ignore_ascii_case(device_id))
            {
                guard.ignored_devices.push(device_id.to_string());
            }
            guard.clone()
        };
        save_settings(&self.path, &snapshot);
    }

    /// Returns `(device_id, display_name)` for any saved devices remembered in settings.
    pub fn remembered_devices(&self) -> Vec<(String, String)> {
        let guard = self.inner.lock().unwrap();
        let mut seen: Vec<(String, String)> = Vec::new();
        let mut add = |id: &str, name: Option<&str>| {
            if guard.ignored_devices.iter().any(|x| x.eq_ignore_ascii_case(id)) {
                return;
            }
            if !seen.iter().any(|(existing, _)| existing.eq_ignore_ascii_case(id)) {
                let display = name
                    .map(|s| s.to_string())
                    .or_else(|| {
                        guard
                            .known_device_names
                            .iter()
                            .find(|(k, _)| k.eq_ignore_ascii_case(id))
                            .map(|(_, v)| v.clone())
                    })
                    .unwrap_or_else(|| id.to_string());
                seen.push((id.to_string(), display));
            }
        };

        for (id, name) in &guard.known_device_names {
            add(id, Some(name));
        }
        for id in &guard.pinned_tray_device_ids {
            add(id, None);
        }
        for id in guard.selected_devices.keys() {
            add(id, None);
        }
        for id in guard.device_alerts.keys() {
            add(id, None);
        }
        for id in guard.last_known_battery.keys() {
            add(id, None);
        }
        seen
    }

    pub fn is_start_with_windows_enabled() -> bool {
        win32::read_hkcu_string(RUN_KEY_PATH, RUN_VALUE_NAME)
            .map(|s| !s.trim().is_empty())
            .unwrap_or(false)
    }

    pub fn set_start_with_windows(enabled: bool) -> bool {
        if enabled {
            let Ok(exe) = std::env::current_exe() else {
                return false;
            };
            let val = format!("\"{}\" --minimized", exe.display());
            win32::write_hkcu_string(RUN_KEY_PATH, RUN_VALUE_NAME, &val)
        } else {
            win32::delete_hkcu_value(RUN_KEY_PATH, RUN_VALUE_NAME)
        }
    }
}

fn upsert_ci<V>(map: &mut HashMap<String, V>, key: &str, value: V) {
    if let Some(existing_key) = map.keys().find(|k| k.eq_ignore_ascii_case(key)).cloned() {
        map.insert(existing_key, value);
    } else {
        map.insert(key.to_string(), value);
    }
}

fn save_settings(path: &Path, settings: &AppSettings) {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let json = serialize_settings(settings);
    let tmp = path.with_extension("json.tmp");
    if fs::write(&tmp, &json).is_ok() {
        if fs::rename(&tmp, path).is_ok() {
            return;
        }
        let _ = fs::remove_file(&tmp);
    }
    let _ = fs::write(path, json);
}

fn load_settings(path: &Path) -> Option<AppSettings> {
    let text = fs::read_to_string(path).ok()?;
    parse_settings(&text)
}

pub fn serialize_settings(s: &AppSettings) -> String {
    let mut out = String::from("{\n");
    out.push_str(&format!("  \"PollIntervalSeconds\": {},\n", s.poll_interval_seconds));
    out.push_str(&format!(
        "  \"AutoDetectState\": {},\n",
        if s.auto_detect_state { "true" } else { "false" }
    ));
    out.push_str(&format!(
        "  \"HideOfflineDevices\": {},\n",
        if s.hide_offline_devices { "true" } else { "false" }
    ));
    out.push_str(&format!(
        "  \"RememberLastBattery\": {},\n",
        if s.remember_last_battery { "true" } else { "false" }
    ));

    out.push_str("  \"PinnedTrayDeviceIds\": [");
    for (idx, id) in s.pinned_tray_device_ids.iter().enumerate() {
        if idx > 0 {
            out.push_str(", ");
        }
        out.push_str(&format!("\"{}\"", json_escape(id)));
    }
    out.push_str("],\n");

    out.push_str("  \"IgnoredDevices\": [");
    for (idx, id) in s.ignored_devices.iter().enumerate() {
        if idx > 0 {
            out.push_str(", ");
        }
        out.push_str(&format!("\"{}\"", json_escape(id)));
    }
    out.push_str("],\n");

    out.push_str("  \"DeviceAlerts\": {");
    let mut alert_keys: Vec<&String> = s.device_alerts.keys().collect();
    alert_keys.sort();
    for (idx, k) in alert_keys.iter().enumerate() {
        let cfg = s.device_alerts[*k];
        if idx > 0 {
            out.push(',');
        }
        out.push_str(&format!(
            "\n    \"{}\": {{ \"Enabled\": {}, \"ThresholdPercent\": {} }}",
            json_escape(k),
            if cfg.enabled { "true" } else { "false" },
            cfg.threshold_percent
        ));
    }
    if !alert_keys.is_empty() {
        out.push_str("\n  ");
    }
    out.push_str("},\n");

    out.push_str("  \"SelectedDevices\": {");
    let mut sel_keys: Vec<&String> = s.selected_devices.keys().collect();
    sel_keys.sort();
    for (idx, k) in sel_keys.iter().enumerate() {
        let v = s.selected_devices[*k];
        if idx > 0 {
            out.push(',');
        }
        out.push_str(&format!(
            "\n    \"{}\": {}",
            json_escape(k),
            if v { "true" } else { "false" }
        ));
    }
    if !sel_keys.is_empty() {
        out.push_str("\n  ");
    }
    out.push_str("},\n");

    out.push_str("  \"KnownDeviceNames\": {");
    let mut name_keys: Vec<&String> = s.known_device_names.keys().collect();
    name_keys.sort();
    for (idx, k) in name_keys.iter().enumerate() {
        let v = &s.known_device_names[*k];
        if idx > 0 {
            out.push(',');
        }
        out.push_str(&format!(
            "\n    \"{}\": \"{}\"",
            json_escape(k),
            json_escape(v)
        ));
    }
    if !name_keys.is_empty() {
        out.push_str("\n  ");
    }
    out.push_str("},\n");

    out.push_str("  \"LastKnownBattery\": {");
    let mut bat_keys: Vec<&String> = s.last_known_battery.keys().collect();
    bat_keys.sort();
    for (idx, k) in bat_keys.iter().enumerate() {
        let v = s.last_known_battery[*k];
        if idx > 0 {
            out.push(',');
        }
        out.push_str(&format!(
            "\n    \"{}\": {{ \"Percent\": {}, \"Kind\": \"{}\", \"Connection\": \"{}\" }}",
            json_escape(k),
            v.percent,
            v.kind.as_str(),
            v.connection.as_str()
        ));
    }
    if !bat_keys.is_empty() {
        out.push_str("\n  ");
    }
    out.push_str("}\n}\n");
    out
}

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

pub fn parse_settings(input: &str) -> Option<AppSettings> {
    let mut p = JsonParser::new(input);
    let mut settings = AppSettings::default();
    p.skip_ws();
    if !p.consume('{') {
        return None;
    }

    loop {
        p.skip_ws();
        if p.consume('}') {
            break;
        }
        let key = p.parse_string()?;
        p.skip_ws();
        if !p.consume(':') {
            return None;
        }
        p.skip_ws();

        match key.as_str() {
            "PollIntervalSeconds" => {
                if let Some(n) = p.parse_u32() {
                    settings.poll_interval_seconds = if n == 0 { 0 } else { n.clamp(5, 600) };
                } else {
                    p.skip_value()?;
                }
            }
            "AutoDetectState" => {
                if let Some(b) = p.parse_bool() {
                    settings.auto_detect_state = b;
                } else {
                    p.skip_value()?;
                }
            }
            "HideOfflineDevices" => {
                if let Some(b) = p.parse_bool() {
                    settings.hide_offline_devices = b;
                } else {
                    p.skip_value()?;
                }
            }
            "RememberLastBattery" => {
                if let Some(b) = p.parse_bool() {
                    settings.remember_last_battery = b;
                } else {
                    p.skip_value()?;
                }
            }
            // Backward compatibility with v1 single pinned device field
            "PinnedTrayDeviceId" => {
                if p.consume_literal("null") {
                    // no-op
                } else {
                    let single = p.parse_string()?;
                    if !single.is_empty()
                        && !settings
                            .pinned_tray_device_ids
                            .iter()
                            .any(|x| x.eq_ignore_ascii_case(&single))
                    {
                        settings.pinned_tray_device_ids.push(single);
                    }
                }
            }
            "PinnedTrayDeviceIds" => {
                let ids = p.parse_string_array()?;
                for id in ids {
                    if !id.is_empty()
                        && !settings
                            .pinned_tray_device_ids
                            .iter()
                            .any(|x| x.eq_ignore_ascii_case(&id))
                    {
                        settings.pinned_tray_device_ids.push(id);
                    }
                }
            }
            "IgnoredDevices" => {
                let ids = p.parse_string_array()?;
                for id in ids {
                    if !id.is_empty()
                        && !settings
                            .ignored_devices
                            .iter()
                            .any(|x| x.eq_ignore_ascii_case(&id))
                    {
                        settings.ignored_devices.push(id);
                    }
                }
            }
            "DeviceAlerts" => {
                settings.device_alerts = p.parse_alert_map()?;
            }
            "SelectedDevices" => {
                settings.selected_devices = p.parse_bool_map()?;
            }
            "KnownDeviceNames" => {
                settings.known_device_names = p.parse_string_map()?;
            }
            "LastKnownBattery" => {
                settings.last_known_battery = p.parse_last_known_map()?;
            }
            _ => {
                p.skip_value()?;
            }
        }

        p.skip_ws();
        if p.consume(',') {
            continue;
        }
        if p.consume('}') {
            break;
        }
        return None;
    }

    Some(settings)
}

struct JsonParser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> JsonParser<'a> {
    fn new(s: &'a str) -> Self {
        Self { bytes: s.as_bytes(), pos: 0 }
    }

    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_whitespace() {
            self.pos += 1;
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn consume(&mut self, ch: char) -> bool {
        if self.peek() == Some(ch as u8) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn consume_literal(&mut self, lit: &str) -> bool {
        if self.bytes[self.pos..].starts_with(lit.as_bytes()) {
            self.pos += lit.len();
            true
        } else {
            false
        }
    }

    fn parse_string(&mut self) -> Option<String> {
        if !self.consume('"') {
            return None;
        }
        let mut out = String::new();
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            self.pos += 1;
            if b == b'"' {
                return Some(out);
            }
            if b == b'\\' {
                let esc = *self.bytes.get(self.pos)?;
                self.pos += 1;
                match esc {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    b'u' => {
                        let hex = std::str::from_utf8(self.bytes.get(self.pos..self.pos + 4)?).ok()?;
                        self.pos += 4;
                        if let Ok(code) = u32::from_str_radix(hex, 16) {
                            if let Some(c) = char::from_u32(code) {
                                out.push(c);
                            }
                        }
                    }
                    _ => return None,
                }
            } else {
                let start = self.pos - 1;
                let rest = std::str::from_utf8(&self.bytes[start..]).ok()?;
                let ch = rest.chars().next()?;
                out.push(ch);
                self.pos = start + ch.len_utf8();
            }
        }
        None
    }

    fn parse_u32(&mut self) -> Option<u32> {
        let start = self.pos;
        while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_digit() {
            self.pos += 1;
        }
        if self.pos == start {
            return None;
        }
        std::str::from_utf8(&self.bytes[start..self.pos]).ok()?.parse().ok()
    }

    fn parse_bool(&mut self) -> Option<bool> {
        if self.consume_literal("true") {
            Some(true)
        } else if self.consume_literal("false") {
            Some(false)
        } else {
            None
        }
    }

    fn parse_string_array(&mut self) -> Option<Vec<String>> {
        if !self.consume('[') {
            return None;
        }
        let mut list = Vec::new();
        loop {
            self.skip_ws();
            if self.consume(']') {
                break;
            }
            list.push(self.parse_string()?);
            self.skip_ws();
            if self.consume(',') {
                continue;
            }
            if self.consume(']') {
                break;
            }
            return None;
        }
        Some(list)
    }

    fn parse_alert_map(&mut self) -> Option<HashMap<String, DeviceAlertConfig>> {
        if !self.consume('{') {
            return None;
        }
        let mut map = HashMap::new();
        loop {
            self.skip_ws();
            if self.consume('}') {
                break;
            }
            let k = self.parse_string()?;
            self.skip_ws();
            if !self.consume(':') {
                return None;
            }
            self.skip_ws();
            let cfg = self.parse_alert_config()?;
            map.insert(k, cfg);
            self.skip_ws();
            if self.consume(',') {
                continue;
            }
            if self.consume('}') {
                break;
            }
            return None;
        }
        Some(map)
    }

    fn parse_alert_config(&mut self) -> Option<DeviceAlertConfig> {
        if !self.consume('{') {
            return None;
        }
        let mut cfg = DeviceAlertConfig::default();
        loop {
            self.skip_ws();
            if self.consume('}') {
                break;
            }
            let k = self.parse_string()?;
            self.skip_ws();
            if !self.consume(':') {
                return None;
            }
            self.skip_ws();
            match k.as_str() {
                "Enabled" => cfg.enabled = self.parse_bool()?,
                "ThresholdPercent" => {
                    cfg.threshold_percent = self.parse_u32()?.clamp(5, 95) as u8;
                }
                _ => self.skip_value()?,
            }
            self.skip_ws();
            if self.consume(',') {
                continue;
            }
            if self.consume('}') {
                break;
            }
            return None;
        }
        Some(cfg)
    }

    fn parse_bool_map(&mut self) -> Option<HashMap<String, bool>> {
        if !self.consume('{') {
            return None;
        }
        let mut map = HashMap::new();
        loop {
            self.skip_ws();
            if self.consume('}') {
                break;
            }
            let k = self.parse_string()?;
            self.skip_ws();
            if !self.consume(':') {
                return None;
            }
            self.skip_ws();
            let v = self.parse_bool()?;
            map.insert(k, v);
            self.skip_ws();
            if self.consume(',') {
                continue;
            }
            if self.consume('}') {
                break;
            }
            return None;
        }
        Some(map)
    }

    fn parse_string_map(&mut self) -> Option<HashMap<String, String>> {
        if !self.consume('{') {
            return None;
        }
        let mut map = HashMap::new();
        loop {
            self.skip_ws();
            if self.consume('}') {
                break;
            }
            let k = self.parse_string()?;
            self.skip_ws();
            if !self.consume(':') {
                return None;
            }
            self.skip_ws();
            let v = self.parse_string()?;
            map.insert(k, v);
            self.skip_ws();
            if self.consume(',') {
                continue;
            }
            if self.consume('}') {
                break;
            }
            return None;
        }
        Some(map)
    }

    fn parse_last_known_map(&mut self) -> Option<HashMap<String, LastKnownBattery>> {
        if !self.consume('{') {
            return None;
        }
        let mut map = HashMap::new();
        loop {
            self.skip_ws();
            if self.consume('}') {
                break;
            }
            let k = self.parse_string()?;
            self.skip_ws();
            if !self.consume(':') {
                return None;
            }
            self.skip_ws();
            let entry = if self.peek() == Some(b'{') {
                self.parse_last_known_entry()?
            } else {
                let pct = self.parse_u32()?.min(100) as u8;
                LastKnownBattery {
                    percent: pct,
                    kind: PeripheralKind::Unknown,
                    connection: ConnectionKind::Unknown,
                }
            };
            map.insert(k, entry);
            self.skip_ws();
            if self.consume(',') {
                continue;
            }
            if self.consume('}') {
                break;
            }
            return None;
        }
        Some(map)
    }

    fn parse_last_known_entry(&mut self) -> Option<LastKnownBattery> {
        if !self.consume('{') {
            return None;
        }
        let mut entry = LastKnownBattery {
            percent: 0,
            kind: PeripheralKind::Unknown,
            connection: ConnectionKind::Unknown,
        };
        let mut saw_pct = false;
        loop {
            self.skip_ws();
            if self.consume('}') {
                break;
            }
            let k = self.parse_string()?;
            self.skip_ws();
            if !self.consume(':') {
                return None;
            }
            self.skip_ws();
            match k.as_str() {
                "Percent" => {
                    entry.percent = self.parse_u32()?.min(100) as u8;
                    saw_pct = true;
                }
                "Kind" => {
                    entry.kind = PeripheralKind::from_str(&self.parse_string()?);
                }
                "Connection" => {
                    entry.connection = ConnectionKind::from_str(&self.parse_string()?);
                }
                _ => self.skip_value()?,
            }
            self.skip_ws();
            if self.consume(',') {
                continue;
            }
            if self.consume('}') {
                break;
            }
            return None;
        }
        if saw_pct { Some(entry) } else { None }
    }

    fn skip_value(&mut self) -> Option<()> {
        self.skip_ws();
        match self.peek()? {
            b'"' => {
                let _ = self.parse_string()?;
                Some(())
            }
            b'{' => {
                self.pos += 1;
                loop {
                    self.skip_ws();
                    if self.consume('}') {
                        break;
                    }
                    let _ = self.parse_string()?;
                    self.skip_ws();
                    if !self.consume(':') {
                        return None;
                    }
                    self.skip_value()?;
                    self.skip_ws();
                    if !self.consume(',') && self.peek() != Some(b'}') {
                        return None;
                    }
                }
                Some(())
            }
            b'[' => {
                self.pos += 1;
                loop {
                    self.skip_ws();
                    if self.consume(']') {
                        break;
                    }
                    self.skip_value()?;
                    self.skip_ws();
                    if !self.consume(',') && self.peek() != Some(b']') {
                        return None;
                    }
                }
                Some(())
            }
            _ => {
                while self.pos < self.bytes.len()
                    && !matches!(
                        self.bytes[self.pos],
                        b',' | b'}' | b']' | b' ' | b'\n' | b'\r' | b'\t'
                    )
                {
                    self.pos += 1;
                }
                Some(())
            }
        }
    }
}
