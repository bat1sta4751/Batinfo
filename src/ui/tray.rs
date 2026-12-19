use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use crate::models::{ChargeState, DeviceBatteryInfo};
use crate::native::{Handle, Hicon, Hmenu, Hwnd, hid, to_wide, win32};
use crate::services::monitor::BatteryMonitorService;
use crate::services::settings::SettingsService;
use crate::services::tray_icon::render_tray_icon;
use crate::ui::popup::PopupWindow;
use crate::ui::theme::ThemePalette;

const TRAY_CLASS_NAME: &str = "BatinfoTrayHostClass";
const SUMMARY_ICON_ID: u32 = 1;

const WM_TRAY_CALLBACK: u32 = win32::WM_APP + 1;
const WM_DEVICES_UPDATED: u32 = win32::WM_APP + 2;
const WM_TRAY_REFRESH: u32 = win32::WM_APP + 3;
const WM_TRAY_EXIT: u32 = win32::WM_APP + 4;
const WM_ALERT_SETTINGS_CHANGED: u32 = win32::WM_APP + 5;

const TIMER_INITIAL_TRIM: usize = 1;

const MENU_SHOW: usize = 1001;
const MENU_REFRESH: usize = 1002;
const MENU_STARTUP: usize = 1003;
const MENU_EXIT: usize = 1004;
const MENU_PIN_CLEAR_ALL: usize = 2000;
const MENU_PIN_DEVICE_BASE: usize = 2001;

#[derive(Clone, PartialEq, Eq)]
struct TrayVisualKey {
    percent: Option<u8>,
    charge_state: ChargeState,
    is_online: bool,
    summary_lowest: Option<u8>,
    light_taskbar: bool,
    tooltip: String,
}

struct ActiveTraySlot {
    hicon: Hicon,
    visual_key: TrayVisualKey,
}

struct TrayHostState {
    hwnd: Hwnd,
    settings: Arc<SettingsService>,
    monitor: Arc<BatteryMonitorService>,
    popup: PopupWindow,
    active_icons: HashMap<u32, ActiveTraySlot>,
    alerted_devices: HashSet<String>,
    dev_notify: Handle,
    taskbar_created_msg: u32,
}

pub fn run_tray_app() {
    let hinstance = unsafe { win32::GetModuleHandleW(std::ptr::null()) };
    let class_wide = to_wide(TRAY_CLASS_NAME);
    let wc = win32::WndClassExW {
        cbSize: std::mem::size_of::<win32::WndClassExW>() as u32,
        style: 0,
        lpfnWndProc: Some(tray_wnd_proc),
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: hinstance,
        hIcon: std::ptr::null_mut(),
        hCursor: std::ptr::null_mut(),
        hbrBackground: std::ptr::null_mut(),
        lpszMenuName: std::ptr::null(),
        lpszClassName: class_wide.as_ptr(),
        hIconSm: std::ptr::null_mut(),
    };
    unsafe {
        win32::RegisterClassExW(&wc);
    }

    let title_wide = to_wide("BatinfoTrayHost");
    let hwnd = unsafe {
        win32::CreateWindowExW(
            0,
            class_wide.as_ptr(),
            title_wide.as_ptr(),
            0,
            0,
            0,
            0,
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            hinstance,
            std::ptr::null_mut(),
        )
    };
    if hwnd.is_null() {
        return;
    }

    let settings = Arc::new(SettingsService::new(None));
    let monitor = Arc::new(BatteryMonitorService::new(Arc::clone(&settings)));
    let Some(popup) = PopupWindow::create(
        hinstance,
        hwnd,
        WM_TRAY_REFRESH,
        WM_ALERT_SETTINGS_CHANGED,
        WM_TRAY_EXIT,
        Arc::clone(&monitor),
        Arc::clone(&settings),
    ) else {
        unsafe {
            win32::DestroyWindow(hwnd);
        }
        return;
    };

    let dev_notify = hid::get_hid_guid()
        .map(|g| win32::register_hid_notifications(hwnd, g))
        .unwrap_or(std::ptr::null_mut());

    let taskbar_created_wide = to_wide("TaskbarCreated");
    let taskbar_created_msg = unsafe { win32::RegisterWindowMessageW(taskbar_created_wide.as_ptr()) };

    let mut state = Box::new(TrayHostState {
        hwnd,
        settings,
        monitor: Arc::clone(&monitor),
        popup,
        active_icons: HashMap::new(),
        alerted_devices: HashSet::new(),
        dev_notify,
        taskbar_created_msg,
    });

    sync_tray_icons(&mut state);

    let state_ptr = &mut *state as *mut TrayHostState as isize;
    unsafe {
        win32::SetWindowLongPtrW(hwnd, win32::GWLP_USERDATA, state_ptr);
        win32::SetTimer(hwnd, TIMER_INITIAL_TRIM, 3500, std::ptr::null_mut());
    }

    let notify_hwnd_val = hwnd as usize;
    monitor.start(move || unsafe {
        win32::PostMessageW(notify_hwnd_val as Hwnd, WM_DEVICES_UPDATED, 0, 0);
    });

    let mut msg = win32::Msg::default();
    while unsafe { win32::GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) } > 0 {
        unsafe {
            win32::TranslateMessage(&msg);
            win32::DispatchMessageW(&msg);
        }
    }

    state.monitor.stop();
    remove_all_tray_icons(&mut state);
    if !state.dev_notify.is_null() {
        unsafe {
            win32::UnregisterDeviceNotification(state.dev_notify);
        }
    }
    unsafe {
        win32::SetWindowLongPtrW(hwnd, win32::GWLP_USERDATA, 0);
        win32::DestroyWindow(hwnd);
    }
}

unsafe extern "system" fn tray_wnd_proc(hwnd: Hwnd, msg: u32, wparam: usize, lparam: isize) -> isize {
    let ptr = unsafe { win32::GetWindowLongPtrW(hwnd, win32::GWLP_USERDATA) } as *mut TrayHostState;
    if ptr.is_null() {
        return unsafe { win32::DefWindowProcW(hwnd, msg, wparam, lparam) };
    }
    let state = unsafe { &mut *ptr };

    match msg {
        WM_TRAY_CALLBACK => {
            let mouse_msg = (lparam & 0xFFFF) as u32;
            if mouse_msg == win32::WM_LBUTTONUP {
                if state.popup.is_visible() {
                    state.popup.hide();
                } else if !state.popup.recently_deactivated() {
                    let snapshot = state.monitor.get_snapshot();
                    state.popup.show_near_taskbar(snapshot);
                }
            } else if mouse_msg == win32::WM_RBUTTONUP {
                show_context_menu(state);
            }
            0
        }
        WM_DEVICES_UPDATED => {
            sync_tray_icons(state);
            let snapshot = state.monitor.get_snapshot();
            check_and_fire_alerts(state, &snapshot);
            state.popup.update_devices(snapshot);
            0
        }
        WM_TRAY_REFRESH => {
            sync_tray_icons(state);
            0
        }
        WM_ALERT_SETTINGS_CHANGED => {
            // Re-evaluate immediately after the user edits alert thresholds/toggles
            state.alerted_devices.clear();
            let snapshot = state.monitor.get_snapshot();
            check_and_fire_alerts(state, &snapshot);
            0
        }
        WM_TRAY_EXIT => {
            unsafe {
                win32::PostQuitMessage(0);
            }
            0
        }
        win32::WM_SETTINGCHANGE => {
            sync_tray_icons(state);
            0
        }
        win32::WM_POWERBROADCAST => {
            if matches!(wparam, win32::PBT_APMRESUMEAUTOMATIC | win32::PBT_APMRESUMESUSPEND) {
                state.monitor.notify_system_resumed();
            }
            0
        }
        win32::WM_DEVICECHANGE => {
            if matches!(
                wparam,
                win32::DBT_DEVICEARRIVAL | win32::DBT_DEVICEREMOVECOMPLETE | win32::DBT_DEVNODES_CHANGED
            ) {
                state.monitor.notify_hardware_changed();
            }
            0
        }
        win32::WM_TIMER => {
            if wparam == TIMER_INITIAL_TRIM {
                unsafe {
                    win32::KillTimer(hwnd, TIMER_INITIAL_TRIM);
                }
                win32::trim_working_set();
            }
            0
        }
        win32::WM_CLOSE => {
            unsafe {
                win32::PostQuitMessage(0);
            }
            0
        }
        _ if state.taskbar_created_msg != 0 && msg == state.taskbar_created_msg => {
            for (_, slot) in state.active_icons.drain() {
                if !slot.hicon.is_null() {
                    unsafe {
                        win32::DestroyIcon(slot.hicon);
                    }
                }
            }
            sync_tray_icons(state);
            0
        }
        _ => unsafe { win32::DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

/// Stable tray icon uID for a pinned device so Windows remembers taskbar icon visibility/order across restarts.
pub fn device_tray_uid(device_id: &str) -> u32 {
    let mut hash: u32 = 2166136261;
    for b in device_id.as_bytes() {
        hash ^= b.to_ascii_lowercase() as u32;
        hash = hash.wrapping_mul(16777619);
    }
    100 + (hash & 0x7FFF)
}

fn sync_tray_icons(state: &mut TrayHostState) {
    let selected = state.monitor.get_selected_snapshot();
    let pinned_ids = state.settings.pinned_tray_device_ids();
    let light_taskbar = ThemePalette::is_light_taskbar();

    let mut desired: Vec<(u32, Option<&DeviceBatteryInfo>, String)> = Vec::new();
    let mut used_uids = HashSet::new();

    for pin_id in &pinned_ids {
        if let Some(dev) = selected.iter().find(|d| d.id.eq_ignore_ascii_case(pin_id)) {
            let mut uid = device_tray_uid(&dev.id);
            while !used_uids.insert(uid) {
                uid += 1;
            }
            let tip = format!("{}: {}", dev.name, dev.status_label());
            desired.push((uid, Some(dev), clamp_tooltip(&tip)));
        }
    }

    // If no pinned device icons are currently active, always show the main Batinfo summary icon.
    if desired.is_empty() {
        used_uids.insert(SUMMARY_ICON_ID);
        desired.push((SUMMARY_ICON_ID, None, build_tray_tooltip(&selected)));
    }

    // Remove any tray icons that are no longer needed
    let stale_uids: Vec<u32> = state
        .active_icons
        .keys()
        .copied()
        .filter(|uid| !used_uids.contains(uid))
        .collect();
    for uid in stale_uids {
        delete_tray_slot(state, uid);
    }

    // Add or update desired tray icons (skipping GDI+ re-render when visual state is unchanged)
    let summary_lowest = selected
        .iter()
        .filter(|d| d.is_online)
        .filter_map(|d| d.battery_percent)
        .min()
        .or_else(|| selected.iter().filter_map(|d| d.battery_percent).min());
    for (uid, maybe_dev, tip) in desired {
        let visual_key = match maybe_dev {
            Some(d) => TrayVisualKey {
                percent: d.battery_percent,
                charge_state: d.charge_state,
                is_online: d.is_online,
                summary_lowest: None,
                light_taskbar,
                tooltip: tip.clone(),
            },
            None => TrayVisualKey {
                percent: None,
                charge_state: ChargeState::Unknown,
                is_online: false,
                summary_lowest,
                light_taskbar,
                tooltip: tip.clone(),
            },
        };

        if let Some(existing) = state.active_icons.get(&uid) {
            if existing.visual_key == visual_key {
                continue;
            }
        }

        let new_icon = render_tray_icon(maybe_dev, &selected, light_taskbar).unwrap_or(std::ptr::null_mut());
        let is_new = !state.active_icons.contains_key(&uid);

        let mut nid: win32::NotifyIconDataW = unsafe { std::mem::zeroed() };
        nid.cbSize = std::mem::size_of::<win32::NotifyIconDataW>() as u32;
        nid.hWnd = state.hwnd;
        nid.uID = uid;
        nid.uFlags = win32::NIF_MESSAGE | win32::NIF_ICON | win32::NIF_TIP;
        nid.uCallbackMessage = WM_TRAY_CALLBACK;
        nid.hIcon = new_icon;

        let wide_tip: Vec<u16> = tip.encode_utf16().take(127).collect();
        for (i, &c) in wide_tip.iter().enumerate() {
            nid.szTip[i] = c;
        }

        unsafe {
            win32::Shell_NotifyIconW(if is_new { win32::NIM_ADD } else { win32::NIM_MODIFY }, &nid);
        }

        if let Some(old) = state.active_icons.insert(uid, ActiveTraySlot { hicon: new_icon, visual_key }) {
            if !old.hicon.is_null() {
                unsafe {
                    win32::DestroyIcon(old.hicon);
                }
            }
        }
    }
}

fn delete_tray_slot(state: &mut TrayHostState, uid: u32) {
    let mut nid: win32::NotifyIconDataW = unsafe { std::mem::zeroed() };
    nid.cbSize = std::mem::size_of::<win32::NotifyIconDataW>() as u32;
    nid.hWnd = state.hwnd;
    nid.uID = uid;
    unsafe {
        win32::Shell_NotifyIconW(win32::NIM_DELETE, &nid);
    }
    if let Some(old) = state.active_icons.remove(&uid) {
        if !old.hicon.is_null() {
            unsafe {
                win32::DestroyIcon(old.hicon);
            }
        }
    }
}

fn remove_all_tray_icons(state: &mut TrayHostState) {
    let uids: Vec<u32> = state.active_icons.keys().copied().collect();
    for uid in uids {
        delete_tray_slot(state, uid);
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LowBatteryAlert {
    pub device_id: String,
    pub device_name: String,
    pub percent: u8,
    pub threshold: u8,
}

/// Evaluates per-device battery alert rules with +5% hysteresis so each low-battery cycle fires once.
pub fn evaluate_low_battery_alerts(
    devices: &[DeviceBatteryInfo],
    settings: &SettingsService,
    alerted: &mut HashSet<String>,
) -> Vec<LowBatteryAlert> {
    let mut triggered = Vec::new();

    for dev in devices {
        let key = dev.id.to_ascii_lowercase();
        let cfg = settings.get_device_alert(&dev.id);
        if !cfg.enabled {
            alerted.remove(&key);
            continue;
        }

        // Never fire low-battery notifications for offline or stale remembered percentages
        if !dev.is_online || dev.is_last_known {
            continue;
        }

        let Some(pct) = dev.battery_percent else {
            continue;
        };

        // Reset alert once plugged in / charging or charged back above threshold + 5%
        if matches!(
            dev.charge_state,
            ChargeState::Charging | ChargeState::Full | ChargeState::WiredNoBattery
        ) || pct > cfg.threshold_percent.saturating_add(5)
        {
            alerted.remove(&key);
            continue;
        }

        if pct <= cfg.threshold_percent && alerted.insert(key) {
            triggered.push(LowBatteryAlert {
                device_id: dev.id.clone(),
                device_name: dev.name.clone(),
                percent: pct,
                threshold: cfg.threshold_percent,
            });
        }
    }

    triggered
}

fn check_and_fire_alerts(state: &mut TrayHostState, devices: &[DeviceBatteryInfo]) {
    let alerts = evaluate_low_battery_alerts(devices, &state.settings, &mut state.alerted_devices);
    for alert in alerts {
        let target_uid = {
            let dev_uid = device_tray_uid(&alert.device_id);
            if state.active_icons.contains_key(&dev_uid) {
                dev_uid
            } else {
                state
                    .active_icons
                    .keys()
                    .copied()
                    .next()
                    .unwrap_or(SUMMARY_ICON_ID)
            }
        };

        show_balloon_notification(
            state.hwnd,
            target_uid,
            &format!("Low Battery: {}", alert.device_name),
            &format!(
                "{} reached {}% (alert threshold: {}%).",
                alert.device_name, alert.percent, alert.threshold
            ),
        );
    }
}

fn show_balloon_notification(hwnd: Hwnd, uid: u32, title: &str, body: &str) {
    let mut nid: win32::NotifyIconDataW = unsafe { std::mem::zeroed() };
    nid.cbSize = std::mem::size_of::<win32::NotifyIconDataW>() as u32;
    nid.hWnd = hwnd;
    nid.uID = uid;
    nid.uFlags = win32::NIF_INFO;
    nid.dwInfoFlags = win32::NIIF_WARNING;

    for (i, c) in title.encode_utf16().take(63).enumerate() {
        nid.szInfoTitle[i] = c;
    }
    for (i, c) in body.encode_utf16().take(255).enumerate() {
        nid.szInfo[i] = c;
    }

    unsafe {
        win32::Shell_NotifyIconW(win32::NIM_MODIFY, &nid);
    }
}

fn show_context_menu(state: &mut TrayHostState) {
    let menu = unsafe { win32::CreatePopupMenu() };
    if menu.is_null() {
        return;
    }

    let pin_menu = unsafe { win32::CreatePopupMenu() };
    let all_devices = state.monitor.get_snapshot();
    let pinned_ids = state.settings.pinned_tray_device_ids();

    let default_flags = win32::MF_STRING | if pinned_ids.is_empty() { win32::MF_CHECKED } else { 0 };
    append_menu_item(pin_menu, default_flags, MENU_PIN_CLEAR_ALL, "Default Icon (Unpin All)");

    if !all_devices.is_empty() {
        unsafe {
            win32::AppendMenuW(pin_menu, win32::MF_SEPARATOR, 0, std::ptr::null());
        }
        for (idx, dev) in all_devices.iter().enumerate() {
            let is_pinned = state.settings.is_device_pinned(&dev.id);
            let flags = win32::MF_STRING | if is_pinned { win32::MF_CHECKED } else { 0 };
            let label = format!("{} ({})", dev.name, dev.status_label());
            append_menu_item(pin_menu, flags, MENU_PIN_DEVICE_BASE + idx, &label);
        }
    }

    append_menu_item(menu, win32::MF_STRING, MENU_SHOW, "Show Batinfo");
    append_menu_item(menu, win32::MF_STRING, MENU_REFRESH, "Refresh Now");
    unsafe {
        win32::AppendMenuW(menu, win32::MF_SEPARATOR, 0, std::ptr::null());
    }
    append_menu_item(menu, win32::MF_POPUP, pin_menu as usize, "Pin % to Taskbar");

    let startup_on = SettingsService::is_start_with_windows_enabled();
    let startup_flags = win32::MF_STRING | if startup_on { win32::MF_CHECKED } else { 0 };
    append_menu_item(menu, startup_flags, MENU_STARTUP, "Start with Windows");

    unsafe {
        win32::AppendMenuW(menu, win32::MF_SEPARATOR, 0, std::ptr::null());
    }
    append_menu_item(menu, win32::MF_STRING, MENU_EXIT, "Exit");

    let mut pt = win32::Point::default();
    unsafe {
        win32::GetCursorPos(&mut pt);
        win32::SetForegroundWindow(state.hwnd);
    }

    let cmd = unsafe {
        win32::TrackPopupMenu(
            menu,
            win32::TPM_RIGHTBUTTON | win32::TPM_RETURNCMD | win32::TPM_NONOTIFY,
            pt.x,
            pt.y,
            0,
            state.hwnd,
            std::ptr::null(),
        ) as usize
    };

    unsafe {
        win32::DestroyMenu(menu);
    }

    match cmd {
        MENU_SHOW => state.popup.show_near_taskbar(all_devices),
        MENU_REFRESH => state.monitor.trigger_refresh(),
        MENU_STARTUP => {
            SettingsService::set_start_with_windows(!startup_on);
        }
        MENU_EXIT => unsafe {
            win32::PostQuitMessage(0);
        },
        MENU_PIN_CLEAR_ALL => {
            state.settings.clear_pinned_tray_devices();
            sync_tray_icons(state);
        }
        c if c >= MENU_PIN_DEVICE_BASE => {
            let idx = c - MENU_PIN_DEVICE_BASE;
            if let Some(dev) = all_devices.get(idx) {
                state.settings.toggle_pinned_tray_device(&dev.id);
                sync_tray_icons(state);
            }
        }
        _ => {}
    }
}

fn append_menu_item(menu: Hmenu, flags: u32, id: usize, text: &str) {
    let wide = to_wide(text);
    unsafe {
        win32::AppendMenuW(menu, flags, id, wide.as_ptr());
    }
}

fn clamp_tooltip(s: &str) -> String {
    if s.chars().count() > 127 {
        s.chars().take(127).collect()
    } else {
        s.to_string()
    }
}

pub fn build_tray_tooltip(selected: &[DeviceBatteryInfo]) -> String {
    if selected.is_empty() {
        return "Batinfo — No selected peripherals".to_string();
    }

    let mut out = String::new();
    for d in selected {
        let mut line = format!("{}: {}", d.name, d.status_label());
        if line.chars().count() > 120 {
            line = line.chars().take(117).collect::<String>();
            line.push_str("...");
        }
        if !out.is_empty() {
            if out.chars().count() + 1 + line.chars().count() > 120 {
                out.push_str("\n+ more...");
                break;
            }
            out.push('\n');
        }
        out.push_str(&line);
    }

    clamp_tooltip(&out)
}
