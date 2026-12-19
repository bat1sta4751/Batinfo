use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use crate::models::{ChargeState, DeviceBatteryInfo, PeripheralKind};
use crate::native::{hid, win32};
use crate::providers::BatteryProvider;
use crate::providers::asus_rog::{AsusRogProvider, VENDOR_ID_ASUS};
use crate::providers::attack_shark::{AttackSharkProvider, COMPX_VENDOR_IDS, VENDOR_ID_BEKEN_ATTACK_SHARK};
use crate::providers::bluetooth_pnp::BluetoothPnpProvider;
use crate::providers::corsair::CorsairProvider;
use crate::providers::glorious::{GloriousProvider, VENDOR_ID_GLORIOUS};
use crate::providers::hyperx::HyperXProvider;
use crate::providers::logitech::LogitechHidppProvider;
use crate::providers::nintendo::{NintendoControllerProvider, VENDOR_ID_NINTENDO};
use crate::providers::playstation::PlayStationProvider;
use crate::providers::razer::RazerProvider;
use crate::providers::royuan::RoyuanProvider;
use crate::providers::standard_hid::StandardHidBatteryProvider;
use crate::providers::steelseries::SteelSeriesProvider;
use crate::providers::xbox::XboxControllerProvider;
use crate::services::settings::SettingsService;

const AUTO_ACTIVE_SECS: u64 = 5;
const AUTO_IDLE_SECS: u64 = 30;
const AUTO_ACTIVE_WINDOW: Duration = Duration::from_secs(30);

struct ProviderEntry {
    vendor_filter: Option<&'static [u16]>,
    provider: Box<dyn BatteryProvider>,
}

struct WorkerControl {
    stop: bool,
    force_scan: bool,
    popup_open: bool,
    last_activity: Instant,
    last_scan: Option<Instant>,
    scheduled_scans: Vec<Instant>,
}

pub struct BatteryMonitorService {
    settings: Arc<SettingsService>,
    providers: Arc<Vec<ProviderEntry>>,
    logitech: Arc<LogitechHidppProvider>,
    standard_hid: Arc<StandardHidBatteryProvider>,
    cache: Arc<Mutex<HashMap<String, DeviceBatteryInfo>>>,
    control: Arc<(Mutex<WorkerControl>, Condvar)>,
}

/// Computes the effective polling interval for `Auto` (`0`) vs fixed intervals.
/// In `Auto` mode, polls every 5s while the popup is open or within 30s of any state/hardware change,
/// then relaxes to 30s when idle in the background to minimize CPU and radio traffic.
pub fn compute_effective_poll_interval(
    configured_secs: u32,
    popup_open: bool,
    since_activity: Duration,
) -> Duration {
    if configured_secs == 0 {
        if popup_open || since_activity < AUTO_ACTIVE_WINDOW {
            Duration::from_secs(AUTO_ACTIVE_SECS)
        } else {
            Duration::from_secs(AUTO_IDLE_SECS)
        }
    } else {
        Duration::from_secs(configured_secs.max(5) as u64)
    }
}

impl BatteryMonitorService {
    pub fn new(settings: Arc<SettingsService>) -> Self {
        const LOGITECH_VIDS: &[u16] = &[0x046D];
        const RAZER_VIDS: &[u16] = &[0x1532];
        const ROYUAN_VIDS: &[u16] = &[0x3151];
        const ATTACK_SHARK_VIDS: &[u16] = &[
            VENDOR_ID_BEKEN_ATTACK_SHARK,
            COMPX_VENDOR_IDS[0],
            COMPX_VENDOR_IDS[1],
            COMPX_VENDOR_IDS[2],
            COMPX_VENDOR_IDS[3],
            COMPX_VENDOR_IDS[4],
            COMPX_VENDOR_IDS[5],
        ];
        const STEELSERIES_VIDS: &[u16] = &[0x1038];
        const HYPERX_VIDS: &[u16] = &[0x03F0, 0x0951];
        const CORSAIR_VIDS: &[u16] = &[0x1B1C];
        const ASUS_VIDS: &[u16] = &[VENDOR_ID_ASUS];
        const GLORIOUS_VIDS: &[u16] = &[VENDOR_ID_GLORIOUS];
        const SONY_VIDS: &[u16] = &[0x054C];
        const NINTENDO_VIDS: &[u16] = &[VENDOR_ID_NINTENDO];

        let logitech = Arc::new(LogitechHidppProvider::new());
        let standard_hid = Arc::new(StandardHidBatteryProvider::new());

        let providers: Vec<ProviderEntry> = vec![
            ProviderEntry {
                vendor_filter: Some(LOGITECH_VIDS),
                provider: Box::new(ArcProvider(Arc::clone(&logitech))),
            },
            ProviderEntry {
                vendor_filter: Some(RAZER_VIDS),
                provider: Box::new(RazerProvider),
            },
            ProviderEntry {
                vendor_filter: Some(ROYUAN_VIDS),
                provider: Box::new(RoyuanProvider::new()),
            },
            ProviderEntry {
                vendor_filter: Some(ATTACK_SHARK_VIDS),
                provider: Box::new(AttackSharkProvider::new()),
            },
            ProviderEntry {
                vendor_filter: Some(STEELSERIES_VIDS),
                provider: Box::new(SteelSeriesProvider),
            },
            ProviderEntry {
                vendor_filter: Some(HYPERX_VIDS),
                provider: Box::new(HyperXProvider),
            },
            ProviderEntry {
                vendor_filter: Some(CORSAIR_VIDS),
                provider: Box::new(CorsairProvider),
            },
            ProviderEntry {
                vendor_filter: Some(ASUS_VIDS),
                provider: Box::new(AsusRogProvider),
            },
            ProviderEntry {
                vendor_filter: Some(GLORIOUS_VIDS),
                provider: Box::new(GloriousProvider),
            },
            ProviderEntry {
                vendor_filter: Some(SONY_VIDS),
                provider: Box::new(PlayStationProvider),
            },
            ProviderEntry {
                vendor_filter: Some(NINTENDO_VIDS),
                provider: Box::new(NintendoControllerProvider),
            },
            ProviderEntry {
                vendor_filter: None,
                provider: Box::new(XboxControllerProvider),
            },
            ProviderEntry {
                vendor_filter: None,
                provider: Box::new(BluetoothPnpProvider),
            },
            ProviderEntry {
                vendor_filter: None,
                provider: Box::new(ArcProvider(Arc::clone(&standard_hid))),
            },
        ];

        Self {
            settings,
            providers: Arc::new(providers),
            logitech,
            standard_hid,
            cache: Arc::new(Mutex::new(HashMap::new())),
            control: Arc::new((
                Mutex::new(WorkerControl {
                    stop: false,
                    force_scan: true,
                    popup_open: false,
                    last_activity: Instant::now(),
                    last_scan: None,
                    scheduled_scans: Vec::new(),
                }),
                Condvar::new(),
            )),
        }
    }

    pub fn start<F>(&self, on_updated: F)
    where
        F: Fn() + Send + 'static,
    {
        let settings = Arc::clone(&self.settings);
        let providers = Arc::clone(&self.providers);
        let cache = Arc::clone(&self.cache);
        let control = Arc::clone(&self.control);

        let _ = thread::Builder::new()
            .name("batinfo-monitor".to_string())
            .spawn(move || {
                thread::sleep(Duration::from_millis(200));
                let mut first_scan = true;
                let mut trimmed_for_idle = false;

                loop {
                    let (should_scan, forced) = {
                        let (lock, cvar) = &*control;
                        let mut ctrl = lock.lock().unwrap();
                        if ctrl.stop {
                            break;
                        }

                        let now = Instant::now();
                        let interval = compute_effective_poll_interval(
                            settings.poll_interval_seconds(),
                            ctrl.popup_open,
                            now.duration_since(ctrl.last_activity),
                        );

                        if ctrl.force_scan {
                            ctrl.force_scan = false;
                            trimmed_for_idle = false;
                            (true, true)
                        } else if let Some(next_scheduled) = ctrl.scheduled_scans.iter().copied().min() {
                            if now >= next_scheduled {
                                ctrl.scheduled_scans.retain(|&t| t > now);
                                trimmed_for_idle = false;
                                (true, false)
                            } else {
                                let wait = (next_scheduled - now).min(interval);
                                let _ = cvar.wait_timeout(ctrl, wait).unwrap();
                                continue;
                            }
                        } else {
                            // Trim working set once when entering background idle for minimal RAM footprint
                            if !ctrl.popup_open && !trimmed_for_idle && interval >= Duration::from_secs(AUTO_IDLE_SECS) {
                                trimmed_for_idle = true;
                                drop(ctrl);
                                win32::trim_working_set();
                                continue;
                            }

                            let (mut ctrl_after, timeout) = cvar.wait_timeout(ctrl, interval).unwrap();
                            if ctrl_after.stop {
                                break;
                            }
                            if ctrl_after.force_scan {
                                ctrl_after.force_scan = false;
                                trimmed_for_idle = false;
                                (true, true)
                            } else if !ctrl_after.scheduled_scans.is_empty() {
                                continue;
                            } else {
                                (timeout.timed_out(), false)
                            }
                        }
                    };

                    if should_scan {
                        let fresh = scan_all_providers(&providers);
                        let changed = merge_into_cache(&cache, &settings, fresh);
                        {
                            let (lock, _) = &*control;
                            let mut ctrl = lock.lock().unwrap();
                            let now = Instant::now();
                            ctrl.last_scan = Some(now);
                            if changed {
                                ctrl.last_activity = now;
                                trimmed_for_idle = false;
                            }
                        }
                        if first_scan || forced || changed {
                            first_scan = false;
                            on_updated();
                        }
                    }
                }
            });
    }

    pub fn clear_probe_caches(&self) {
        self.logitech.clear_cache();
        self.standard_hid.clear_cache();
    }

    pub fn trigger_refresh(&self) {
        self.clear_probe_caches();
        let (lock, cvar) = &*self.control;
        let mut ctrl = lock.lock().unwrap();
        ctrl.force_scan = true;
        ctrl.last_activity = Instant::now();
        cvar.notify_one();
    }

    /// Notifies the monitor when the popup opens/closes so `Auto` mode stays snappy (5s) while viewing
    /// and relaxes to 30s when closed in the background.
    pub fn set_popup_open(&self, open: bool) {
        let (lock, cvar) = &*self.control;
        let mut ctrl = lock.lock().unwrap();
        ctrl.popup_open = open;
        if open {
            ctrl.last_activity = Instant::now();
            // If Auto mode had relaxed in the background, refresh immediately on open
            if ctrl
                .last_scan
                .map(|t| t.elapsed() >= Duration::from_secs(AUTO_ACTIVE_SECS))
                .unwrap_or(true)
            {
                ctrl.force_scan = true;
            }
            cvar.notify_one();
        }
    }

    /// Schedules a fast scan (500ms) + follow-up scan (2.5s) after Windows WM_DEVICECHANGE
    /// when `AutoDetectState` is enabled, so plugging in a charger / switching wired<->wireless updates immediately.
    pub fn notify_hardware_changed(&self) {
        self.clear_probe_caches();
        if !self.settings.auto_detect_state() {
            return;
        }
        let (lock, cvar) = &*self.control;
        let mut ctrl = lock.lock().unwrap();
        let now = Instant::now();
        ctrl.last_activity = now;
        ctrl.scheduled_scans.clear();
        ctrl.scheduled_scans.push(now + Duration::from_millis(500));
        ctrl.scheduled_scans.push(now + Duration::from_millis(2500));
        cvar.notify_one();
    }

    /// Triggered on Windows sleep/wake (`WM_POWERBROADCAST`) when `AutoDetectState` is enabled.
    pub fn notify_system_resumed(&self) {
        self.clear_probe_caches();
        if !self.settings.auto_detect_state() {
            return;
        }
        let (lock, cvar) = &*self.control;
        let mut ctrl = lock.lock().unwrap();
        let now = Instant::now();
        ctrl.last_activity = now;
        ctrl.scheduled_scans.clear();
        ctrl.scheduled_scans.push(now + Duration::from_millis(1500));
        ctrl.scheduled_scans.push(now + Duration::from_millis(4500));
        cvar.notify_one();
    }

    pub fn update_poll_interval(&self, seconds: u32) {
        self.settings.set_poll_interval(seconds);
        let (_, cvar) = &*self.control;
        cvar.notify_one();
    }

    pub fn stop(&self) {
        let (lock, cvar) = &*self.control;
        let mut ctrl = lock.lock().unwrap();
        ctrl.stop = true;
        cvar.notify_all();
    }

    pub fn get_snapshot(&self) -> Vec<DeviceBatteryInfo> {
        let guard = self.cache.lock().unwrap();
        let list: Vec<DeviceBatteryInfo> = guard.values().cloned().collect();
        drop(guard);
        build_effective_snapshot(list, &self.settings)
    }

    pub fn get_selected_snapshot(&self) -> Vec<DeviceBatteryInfo> {
        let hide_offline = self.settings.hide_offline_devices();
        self.get_snapshot()
            .into_iter()
            .filter(|d| self.settings.is_device_selected(&d.id) && (!hide_offline || d.is_online))
            .collect()
    }

    /// Returns all cached devices plus any saved/remembered devices that are currently disconnected,
    /// so the user can view and remove disconnected devices in Manage Devices.
    pub fn get_manage_snapshot(&self) -> Vec<DeviceBatteryInfo> {
        let mut list = self.get_snapshot();
        for (id, name) in self.settings.remembered_devices() {
            if list.iter().any(|d| d.id.eq_ignore_ascii_case(&id)) {
                continue;
            }
            list.push(DeviceBatteryInfo {
                id,
                name,
                provider_name: "Not connected".to_string(),
                kind: PeripheralKind::Unknown,
                connection: crate::models::ConnectionKind::Unknown,
                battery_percent: None,
                is_approximate: false,
                charge_state: ChargeState::Unknown,
                is_online: false,
                is_last_known: false,
                offline_cached_percent: None,
                vendor_id: 0,
                product_id: 0,
                last_updated: Instant::now(),
                precision_rank: 0,
            });
        }
        list.sort_by(|a, b| {
            b.is_online
                .cmp(&a.is_online)
                .then_with(|| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()))
        });
        list
    }

    pub fn remove_device(&self, device_id: &str, mark_ignored: bool) {
        {
            let mut guard = self.cache.lock().unwrap();
            guard.retain(|k, d| !k.eq_ignore_ascii_case(device_id) && !d.id.eq_ignore_ascii_case(device_id));
        }
        self.settings.remove_device_data(device_id, mark_ignored);
    }

    pub fn build_diagnostic_report(&self) -> String {
        let mut out = String::new();
        out.push_str(&format!("=== Batinfo v{} Device Diagnostics ===\n\n", env!("CARGO_PKG_VERSION")));

        let detected = self.get_snapshot();
        out.push_str(&format!("Detected Battery Devices ({}):\n", detected.len()));
        for d in &detected {
            out.push_str(&format!(
                "  - {} | {} | Provider={} | VID={:04X} PID={:04X} | Online={}\n",
                d.name,
                d.status_label(),
                d.provider_name,
                d.vendor_id,
                d.product_id,
                d.is_online
            ));
        }

        out.push_str("\nConnected Vendor HID Interfaces (unique VID:PID + UsagePage):\n");
        let hids = hid::enumerate_devices();
        let mut unique: BTreeMap<(u16, u16, u16, u16), &hid::HidDeviceDescriptor> = BTreeMap::new();
        for h in &hids {
            unique.entry((h.vendor_id, h.product_id, h.usage_page, h.usage)).or_insert(h);
        }
        for (_, h) in unique {
            out.push_str(&format!(
                "  - VID={:04X} PID={:04X} UP={:04X} U={:04X} In={} Out={} Feat={} Name=\"{}\"\n",
                h.vendor_id,
                h.product_id,
                h.usage_page,
                h.usage,
                h.input_report_len,
                h.output_report_len,
                h.feature_report_len,
                h.product_name.as_deref().unwrap_or("")
            ));
        }
        out
    }
}

struct ArcProvider<T: BatteryProvider>(Arc<T>);

impl<T: BatteryProvider> BatteryProvider for ArcProvider<T> {
    fn query(&self, hid_devices: &[hid::HidDeviceDescriptor]) -> Vec<DeviceBatteryInfo> {
        self.0.query(hid_devices)
    }
}

fn scan_all_providers(providers: &[ProviderEntry]) -> Vec<DeviceBatteryInfo> {
    let hid_devices = hid::enumerate_devices();
    let present_vids: HashSet<u16> = hid_devices.iter().map(|d| d.vendor_id).collect();

    let mut collected = Vec::new();
    for entry in providers {
        if let Some(vids) = entry.vendor_filter {
            if !vids.iter().any(|v| present_vids.contains(v)) {
                continue;
            }
        }
        collected.extend(entry.provider.query(&hid_devices));
    }
    deduplicate_devices(collected)
}

pub fn deduplicate_devices(mut raw: Vec<DeviceBatteryInfo>) -> Vec<DeviceBatteryInfo> {
    raw.sort_by(|a, b| {
        b.precision_rank
            .cmp(&a.precision_rank)
            .then_with(|| a.name.cmp(&b.name))
    });

    let mut result: Vec<DeviceBatteryInfo> = Vec::new();
    for candidate in raw {
        if !result.iter().any(|existing| is_same_physical_device(existing, &candidate)) {
            result.push(candidate);
        }
    }
    result
}

pub fn is_same_physical_device(a: &DeviceBatteryInfo, b: &DeviceBatteryInfo) -> bool {
    if a.id.eq_ignore_ascii_case(&b.id) {
        return true;
    }

    let diff_provider = !a.provider_name.eq_ignore_ascii_case(&b.provider_name);

    if a.vendor_id != 0
        && a.vendor_id == b.vendor_id
        && a.product_id != 0
        && a.product_id == b.product_id
        && diff_provider
    {
        return true;
    }

    if a.kind == PeripheralKind::Controller && b.kind == PeripheralKind::Controller && diff_provider {
        let al = a.name.to_ascii_lowercase();
        let bl = b.name.to_ascii_lowercase();
        if al.contains("xbox") && bl.contains("xbox") {
            return true;
        }
        let a_sony = al.contains("dualsense") || al.contains("dualshock") || al.contains("wireless controller");
        let b_sony = bl.contains("dualsense") || bl.contains("dualshock") || bl.contains("wireless controller");
        if a_sony && b_sony {
            return true;
        }
    }

    let norm_a = normalize_name(&a.name);
    let norm_b = normalize_name(&b.name);
    if !norm_a.is_empty() && norm_a.eq_ignore_ascii_case(&norm_b) && (diff_provider || a.kind == b.kind) {
        return true;
    }

    false
}

fn normalize_name(name: &str) -> String {
    name.chars().filter(|c| c.is_ascii_alphanumeric()).collect()
}

/// Merges fresh provider readings into the live cache, removing superseded sleeping entries
/// for the same physical device and returning `true` if any visible state changed.
pub fn merge_into_cache(
    cache: &Mutex<HashMap<String, DeviceBatteryInfo>>,
    settings: &SettingsService,
    fresh: Vec<DeviceBatteryInfo>,
) -> bool {
    let now = Instant::now();
    let mut fresh_ids = HashSet::new();
    let mut guard = cache.lock().unwrap();
    let mut changed = false;

    for mut dev in fresh {
        if settings.is_device_ignored(&dev.id) {
            continue;
        }
        dev.last_updated = now;
        let key = dev.id.to_ascii_lowercase();
        fresh_ids.insert(key.clone());
        settings.remember_device_name(&dev.id, &dev.name);
        if dev.is_online {
            if let Some(pct) = dev.battery_percent {
                settings.remember_device_battery(&dev.id, pct, dev.kind, dev.connection);
            }
        }

        let superseded: Vec<String> = guard
            .iter()
            .filter(|(k, existing)| **k != key && is_same_physical_device(existing, &dev))
            .map(|(k, _)| k.clone())
            .collect();
        for old_k in superseded {
            guard.remove(&old_k);
            changed = true;
        }

        if let Some(prev) = guard.get(&key) {
            if prev.battery_percent != dev.battery_percent
                || prev.charge_state != dev.charge_state
                || prev.connection != dev.connection
                || prev.is_online != dev.is_online
                || prev.name != dev.name
            {
                changed = true;
            }
        } else {
            changed = true;
        }

        guard.insert(key, dev);
    }

    let mut to_remove = Vec::new();
    for (k, dev) in guard.iter_mut() {
        if fresh_ids.contains(k) {
            continue;
        }
        if dev.charge_state == ChargeState::WiredNoBattery
            || now.duration_since(dev.last_updated) > Duration::from_secs(30 * 60)
        {
            to_remove.push(k.clone());
            changed = true;
        } else if dev.is_online {
            dev.is_online = false;
            dev.charge_state = ChargeState::Unknown;
            if let Some(prev_pct) = dev.battery_percent.take() {
                dev.offline_cached_percent = Some(prev_pct);
            }
            changed = true;
        }
    }
    for k in to_remove {
        guard.remove(&k);
    }

    changed
}

/// Applies the `RememberLastBattery` setting to a live cache snapshot:
/// - When enabled, offline devices without a live percentage show their persisted last known
///   percentage (or OS/dongle cached offline percentage), and previously-seen peripherals that
///   are not currently reported by any provider (e.g. turned-off mice/controllers or after reboot)
///   are restored as offline `Last known` entries.
/// - When disabled, returns the live cache snapshot unmodified.
pub fn build_effective_snapshot(
    mut list: Vec<DeviceBatteryInfo>,
    settings: &SettingsService,
) -> Vec<DeviceBatteryInfo> {
    if settings.remember_last_battery() {
        for dev in &mut list {
            if !dev.is_online
                && dev.battery_percent.is_none()
                && dev.charge_state != ChargeState::WiredNoBattery
            {
                let remembered = settings
                    .get_last_known_battery(&dev.id)
                    .map(|b| b.percent)
                    .or(dev.offline_cached_percent);
                if let Some(pct) = remembered {
                    dev.battery_percent = Some(pct);
                    dev.is_last_known = true;
                }
            }
        }

        let now = Instant::now();
        for (id, name, last) in settings.all_last_known_batteries() {
            let candidate = DeviceBatteryInfo {
                id,
                name,
                provider_name: "Last known".to_string(),
                kind: last.kind,
                connection: last.connection,
                battery_percent: Some(last.percent),
                is_approximate: false,
                charge_state: ChargeState::Unknown,
                is_online: false,
                is_last_known: true,
                offline_cached_percent: Some(last.percent),
                vendor_id: 0,
                product_id: 0,
                last_updated: now,
                precision_rank: 0,
            };
            if !list.iter().any(|existing| is_same_physical_device(existing, &candidate)) {
                list.push(candidate);
            }
        }
    }

    list.sort_by(|a, b| {
        b.is_online
            .cmp(&a.is_online)
            .then_with(|| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()))
    });
    list
}
