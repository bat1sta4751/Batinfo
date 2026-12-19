use std::ffi::c_void;
use std::sync::Arc;
use std::time::Instant;

use crate::models::{ChargeState, ConnectionKind, DeviceBatteryInfo, PeripheralKind};
use crate::native::gdiplus::{
    Argb, Canvas, RectF, STRING_ALIGNMENT_CENTER, STRING_ALIGNMENT_FAR, STRING_ALIGNMENT_NEAR,
};
use crate::native::{Hwnd, to_wide, win32};
use crate::services::monitor::BatteryMonitorService;
use crate::services::settings::SettingsService;
use crate::services::tray_icon::battery_color;
use crate::ui::theme::ThemePalette;

const POPUP_CLASS_NAME: &str = "BatinfoPopupWindowClass";
const LOGICAL_WIDTH: f32 = 368.0;
const HEADER_HEIGHT: f32 = 58.0;
const MAX_LOGICAL_HEIGHT: f32 = 510.0;

#[derive(Clone, Copy, PartialEq, Eq)]
enum PopupTab {
    Overview,
    ManageDevices,
    Settings,
}

#[derive(Clone, PartialEq, Eq)]
enum HitAction {
    Refresh,
    ToggleManage,
    ToggleSettings,
    TogglePinDevice(String),
    ToggleSelectDevice(String),
    ToggleAlertEnabled(String),
    AdjustAlertThreshold(String, i8),
    RemoveDevice { id: String, name: String, is_online: bool },
    RemoveAllDisconnected,
    RestoreIgnoredDevices,
    ToggleStartup,
    ToggleAutoDetectState,
    ToggleHideOffline,
    ToggleRememberLastBattery,
    SetPollInterval(u32),
    CopyDiagnostics,
    Quit,
}

pub struct PopupWindow {
    hwnd: Hwnd,
    state: Box<PopupState>,
}

struct PopupState {
    monitor: Arc<BatteryMonitorService>,
    settings: Arc<SettingsService>,
    tray_hwnd: Hwnd,
    wm_tray_refresh: u32,
    wm_alert_changed: u32,
    wm_tray_exit: u32,
    theme: ThemePalette,
    active_tab: PopupTab,
    devices: Vec<DeviceBatteryInfo>,
    is_scanning: bool,
    status_toast: Option<String>,
    scroll_y: f32,
    content_height: f32,
    hover_pos: Option<(f32, f32)>,
    tracking_mouse: bool,
    modal_open: bool,
    anchor_pt: Option<win32::Point>,
    last_bounds: Option<(i32, i32, i32, i32)>,
    hit_regions: Vec<(RectF, HitAction)>,
    last_deactivated: Option<Instant>,
}

impl PopupWindow {
    pub fn create(
        hinstance: Hwnd,
        tray_hwnd: Hwnd,
        wm_tray_refresh: u32,
        wm_alert_changed: u32,
        wm_tray_exit: u32,
        monitor: Arc<BatteryMonitorService>,
        settings: Arc<SettingsService>,
    ) -> Option<Self> {
        let class_wide = to_wide(POPUP_CLASS_NAME);
        let wc = win32::WndClassExW {
            cbSize: std::mem::size_of::<win32::WndClassExW>() as u32,
            style: win32::CS_HREDRAW | win32::CS_VREDRAW,
            lpfnWndProc: Some(popup_wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinstance,
            hIcon: std::ptr::null_mut(),
            hCursor: unsafe { win32::LoadCursorW(std::ptr::null_mut(), win32::IDC_ARROW) },
            hbrBackground: std::ptr::null_mut(),
            lpszMenuName: std::ptr::null(),
            lpszClassName: class_wide.as_ptr(),
            hIconSm: std::ptr::null_mut(),
        };
        unsafe {
            win32::RegisterClassExW(&wc);
        }

        let title_wide = to_wide("Batinfo");
        let hwnd = unsafe {
            win32::CreateWindowExW(
                win32::WS_EX_TOPMOST | win32::WS_EX_TOOLWINDOW,
                class_wide.as_ptr(),
                title_wide.as_ptr(),
                win32::WS_POPUP,
                0,
                0,
                368,
                240,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                hinstance,
                std::ptr::null_mut(),
            )
        };
        if hwnd.is_null() {
            return None;
        }

        let state = Box::new(PopupState {
            monitor,
            settings,
            tray_hwnd,
            wm_tray_refresh,
            wm_alert_changed,
            wm_tray_exit,
            theme: ThemePalette::current(),
            active_tab: PopupTab::Overview,
            devices: Vec::new(),
            is_scanning: false,
            status_toast: None,
            scroll_y: 0.0,
            content_height: 160.0,
            hover_pos: None,
            tracking_mouse: false,
            modal_open: false,
            anchor_pt: None,
            last_bounds: None,
            hit_regions: Vec::new(),
            last_deactivated: None,
        });

        let ptr = &*state as *const PopupState as isize;
        unsafe {
            win32::SetWindowLongPtrW(hwnd, win32::GWLP_USERDATA, ptr);
            win32::apply_modern_window_style(hwnd, state.theme.is_dark, Some(state.theme.window_border.to_bgr()));
        }

        Some(Self { hwnd, state })
    }

    pub fn is_visible(&self) -> bool {
        unsafe { win32::IsWindowVisible(self.hwnd) != 0 }
    }

    pub fn recently_deactivated(&self) -> bool {
        self.state
            .last_deactivated
            .map(|t| t.elapsed().as_millis() < 250)
            .unwrap_or(false)
    }

    pub fn hide(&mut self) {
        self.state.monitor.set_popup_open(false);
        unsafe {
            win32::ShowWindow(self.hwnd, win32::SW_HIDE);
        }
        win32::trim_working_set();
    }

    pub fn show_near_taskbar(&mut self, devices: Vec<DeviceBatteryInfo>) {
        self.state.monitor.set_popup_open(true);
        self.state.theme = ThemePalette::current();
        self.state.devices = devices;
        self.state.active_tab = PopupTab::Overview;
        self.state.status_toast = None;
        self.state.scroll_y = 0.0;
        self.state.is_scanning = false;

        // Capture cursor anchor ONCE when opening so background refreshes or tab switches
        // never shift the popup toward wherever the mouse moved later.
        let mut pt = win32::Point::default();
        unsafe {
            win32::GetCursorPos(&mut pt);
        }
        self.state.anchor_pt = Some(pt);
        self.state.last_bounds = None;

        win32::apply_modern_window_style(
            self.hwnd,
            self.state.theme.is_dark,
            Some(self.state.theme.window_border.to_bgr()),
        );
        resize_and_position(self.hwnd, &mut self.state);
        unsafe {
            win32::ShowWindow(self.hwnd, win32::SW_SHOW);
            win32::SetForegroundWindow(self.hwnd);
            win32::InvalidateRect(self.hwnd, std::ptr::null(), 0);
        }
    }

    pub fn update_devices(&mut self, devices: Vec<DeviceBatteryInfo>) {
        self.state.devices = devices;
        self.state.is_scanning = false;
        if self.is_visible() {
            resize_and_position(self.hwnd, &mut self.state);
            unsafe {
                win32::InvalidateRect(self.hwnd, std::ptr::null(), 0);
            }
        }
    }
}

impl Drop for PopupWindow {
    fn drop(&mut self) {
        if !self.hwnd.is_null() {
            unsafe {
                win32::SetWindowLongPtrW(self.hwnd, win32::GWLP_USERDATA, 0);
                win32::DestroyWindow(self.hwnd);
            }
        }
    }
}

fn dpi_scale(hwnd: Hwnd) -> f32 {
    win32::get_dpi_for_window(hwnd) as f32 / 96.0
}

fn desired_logical_height(state: &PopupState) -> f32 {
    let body = match state.active_tab {
        PopupTab::Overview => {
            let hide_offline = state.settings.hide_offline_devices();
            let count = state
                .devices
                .iter()
                .filter(|d| state.settings.is_device_selected(&d.id) && (!hide_offline || d.is_online))
                .count();
            if count == 0 {
                148.0
            } else {
                count as f32 * 80.0 + 14.0
            }
        }
        PopupTab::ManageDevices => {
            let manage = state.monitor.get_manage_snapshot();
            if manage.is_empty() {
                92.0
            } else {
                let offline_count = manage.iter().filter(|d| !d.is_online).count();
                let banner = if offline_count > 0 { 38.0 } else { 0.0 };
                banner + manage.len() as f32 * 92.0 + 14.0
            }
        }
        PopupTab::Settings => {
            let mut h = 378.0;
            if state.settings.ignored_device_count() > 0 {
                h += 38.0;
            }
            if state.status_toast.is_some() {
                h += 24.0;
            }
            h
        }
    };
    (HEADER_HEIGHT + body).clamp(172.0, MAX_LOGICAL_HEIGHT)
}

fn resize_and_position(hwnd: Hwnd, state: &mut PopupState) {
    let scale = dpi_scale(hwnd);
    let logical_h = desired_logical_height(state);
    let w = (LOGICAL_WIDTH * scale).round() as i32;
    let h = (logical_h * scale).round() as i32;

    let pt = match state.anchor_pt {
        Some(p) => p,
        None => {
            let mut p = win32::Point::default();
            unsafe {
                win32::GetCursorPos(&mut p);
            }
            state.anchor_pt = Some(p);
            p
        }
    };

    let monitor = unsafe { win32::MonitorFromPoint(pt, win32::MONITOR_DEFAULTTONEAREST) };
    let mut mi = win32::MonitorInfo {
        cbSize: std::mem::size_of::<win32::MonitorInfo>() as u32,
        rcMonitor: win32::Rect::default(),
        rcWork: win32::Rect::default(),
        dwFlags: 0,
    };
    let margin = (12.0 * scale).round() as i32;

    let (x, y) = if !monitor.is_null() && unsafe { win32::GetMonitorInfoW(monitor, &mut mi) } != 0 {
        let work = mi.rcWork;
        let x = (pt.x - w / 2).clamp(work.left + margin, (work.right - w - margin).max(work.left + margin));
        let y = if work.top > mi.rcMonitor.top + 10 {
            work.top + margin
        } else {
            (work.bottom - h - margin).max(work.top + margin)
        };
        (x, y)
    } else {
        (pt.x - w / 2, pt.y - h - margin)
    };

    let bounds = (x, y, w, h);
    if state.last_bounds != Some(bounds) {
        state.last_bounds = Some(bounds);
        unsafe {
            win32::SetWindowPos(hwnd, win32::HWND_TOPMOST, x, y, w, h, win32::SWP_NOACTIVATE);
        }
    }

    let max_scroll = (state.content_height - (logical_h - HEADER_HEIGHT)).max(0.0);
    state.scroll_y = state.scroll_y.clamp(0.0, max_scroll);
}

unsafe extern "system" fn popup_wnd_proc(hwnd: Hwnd, msg: u32, wparam: usize, lparam: isize) -> isize {
    let ptr = unsafe { win32::GetWindowLongPtrW(hwnd, win32::GWLP_USERDATA) } as *mut PopupState;
    if ptr.is_null() {
        return unsafe { win32::DefWindowProcW(hwnd, msg, wparam, lparam) };
    }
    let state = unsafe { &mut *ptr };

    match msg {
        win32::WM_ERASEBKGND => 1,
        win32::WM_PAINT => {
            paint_popup(hwnd, state);
            0
        }
        win32::WM_ACTIVATE => {
            if (wparam & 0xFFFF) == win32::WA_INACTIVE && !state.modal_open {
                state.last_deactivated = Some(Instant::now());
                state.monitor.set_popup_open(false);
                unsafe {
                    win32::ShowWindow(hwnd, win32::SW_HIDE);
                }
                win32::trim_working_set();
            }
            0
        }
        win32::WM_KEYDOWN => {
            if wparam == win32::VK_ESCAPE {
                if state.active_tab != PopupTab::Overview {
                    state.active_tab = PopupTab::Overview;
                    state.scroll_y = 0.0;
                    resize_and_position(hwnd, state);
                    unsafe {
                        win32::InvalidateRect(hwnd, std::ptr::null(), 0);
                    }
                } else {
                    state.monitor.set_popup_open(false);
                    unsafe {
                        win32::ShowWindow(hwnd, win32::SW_HIDE);
                    }
                    win32::trim_working_set();
                }
                return 0;
            }
            unsafe { win32::DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        win32::WM_MOUSEMOVE => {
            let scale = dpi_scale(hwnd);
            let x = (lparam & 0xFFFF) as i16 as f32 / scale;
            let y = ((lparam >> 16) & 0xFFFF) as i16 as f32 / scale;
            state.hover_pos = Some((x, y));

            if !state.tracking_mouse {
                let mut tme = win32::TrackMouseEventStruct {
                    cbSize: std::mem::size_of::<win32::TrackMouseEventStruct>() as u32,
                    dwFlags: win32::TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                unsafe {
                    win32::TrackMouseEvent(&mut tme);
                }
                state.tracking_mouse = true;
            }

            let over_btn = hit_test(&state.hit_regions, x, y).is_some();
            unsafe {
                let cursor = win32::LoadCursorW(
                    std::ptr::null_mut(),
                    if over_btn { win32::IDC_HAND } else { win32::IDC_ARROW },
                );
                win32::SetCursor(cursor);
                win32::InvalidateRect(hwnd, std::ptr::null(), 0);
            }
            0
        }
        win32::WM_MOUSELEAVE => {
            state.tracking_mouse = false;
            state.hover_pos = None;
            unsafe {
                win32::InvalidateRect(hwnd, std::ptr::null(), 0);
            }
            0
        }
        win32::WM_MOUSEWHEEL => {
            let delta = ((wparam >> 16) as i16) as f32;
            let scale = dpi_scale(hwnd);
            let mut rc = win32::Rect::default();
            unsafe {
                win32::GetClientRect(hwnd, &mut rc);
            }
            let view_h = rc.height() as f32 / scale - HEADER_HEIGHT;
            let max_scroll = (state.content_height - view_h).max(0.0);
            state.scroll_y = (state.scroll_y - delta * 0.25).clamp(0.0, max_scroll);
            unsafe {
                win32::InvalidateRect(hwnd, std::ptr::null(), 0);
            }
            0
        }
        win32::WM_LBUTTONUP => {
            let scale = dpi_scale(hwnd);
            let x = (lparam & 0xFFFF) as i16 as f32 / scale;
            let y = ((lparam >> 16) & 0xFFFF) as i16 as f32 / scale;
            if let Some(action) = hit_test(&state.hit_regions, x, y) {
                handle_action(hwnd, state, action);
            }
            0
        }
        _ => unsafe { win32::DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

fn hit_test(regions: &[(RectF, HitAction)], x: f32, y: f32) -> Option<HitAction> {
    for (r, act) in regions.iter().rev() {
        if x >= r.x && x <= r.x + r.width && y >= r.y && y <= r.y + r.height {
            return Some(act.clone());
        }
    }
    None
}

fn push_body_hit_region(regions: &mut Vec<(RectF, HitAction)>, rect: RectF, action: HitAction) {
    let bottom = rect.y + rect.height;
    if bottom <= HEADER_HEIGHT {
        return;
    }
    let top = rect.y.max(HEADER_HEIGHT);
    regions.push((RectF::new(rect.x, top, rect.width, bottom - top), action));
}

fn handle_action(hwnd: Hwnd, state: &mut PopupState, action: HitAction) {
    match action {
        HitAction::Refresh => {
            state.is_scanning = true;
            state.monitor.trigger_refresh();
        }
        HitAction::ToggleManage => {
            state.active_tab = if state.active_tab == PopupTab::ManageDevices {
                PopupTab::Overview
            } else {
                PopupTab::ManageDevices
            };
            state.scroll_y = 0.0;
            state.status_toast = None;
            resize_and_position(hwnd, state);
        }
        HitAction::ToggleSettings => {
            state.active_tab = if state.active_tab == PopupTab::Settings {
                PopupTab::Overview
            } else {
                PopupTab::Settings
            };
            state.scroll_y = 0.0;
            state.status_toast = None;
            resize_and_position(hwnd, state);
        }
        HitAction::TogglePinDevice(id) => {
            state.settings.toggle_pinned_tray_device(&id);
            unsafe {
                win32::PostMessageW(state.tray_hwnd, state.wm_tray_refresh, 0, 0);
            }
        }
        HitAction::ToggleSelectDevice(id) => {
            let currently = state.settings.is_device_selected(&id);
            state.settings.set_device_selected(&id, !currently);
            unsafe {
                win32::PostMessageW(state.tray_hwnd, state.wm_tray_refresh, 0, 0);
            }
        }
        HitAction::ToggleAlertEnabled(id) => {
            let cfg = state.settings.get_device_alert(&id);
            state.settings.set_device_alert_enabled(&id, !cfg.enabled);
            unsafe {
                win32::PostMessageW(state.tray_hwnd, state.wm_alert_changed, 0, 0);
            }
        }
        HitAction::AdjustAlertThreshold(id, delta) => {
            let cfg = state.settings.get_device_alert(&id);
            let next = (cfg.threshold_percent as i16 + delta as i16).clamp(5, 95) as u8;
            state.settings.set_device_alert_threshold(&id, next);
            unsafe {
                win32::PostMessageW(state.tray_hwnd, state.wm_alert_changed, 0, 0);
            }
        }
        HitAction::RemoveDevice { id, name, is_online } => {
            let msg = if is_online {
                format!(
                    "Remove \"{name}\" from Batinfo?\n\nIts tray pin and alert settings will be cleared, and it will be hidden until you restore removed devices in Settings."
                )
            } else {
                format!(
                    "Remove disconnected device \"{name}\" from Batinfo?\n\nIts tray pin and alert settings will also be cleared."
                )
            };
            state.modal_open = true;
            let confirmed = win32::confirm_dialog(hwnd, "Confirm Remove Device", &msg);
            state.modal_open = false;
            unsafe {
                win32::SetForegroundWindow(hwnd);
            }
            if confirmed {
                state.monitor.remove_device(&id, is_online);
                state.devices = state.monitor.get_snapshot();
                resize_and_position(hwnd, state);
                unsafe {
                    win32::PostMessageW(state.tray_hwnd, state.wm_tray_refresh, 0, 0);
                }
            }
        }
        HitAction::RemoveAllDisconnected => {
            let offline: Vec<DeviceBatteryInfo> = state
                .monitor
                .get_manage_snapshot()
                .into_iter()
                .filter(|d| !d.is_online)
                .collect();
            if offline.is_empty() {
                return;
            }
            let names: Vec<String> = offline.iter().map(|d| format!("• {}", d.name)).collect();
            let msg = format!(
                "Remove {} disconnected device(s) from Batinfo?\n\n{}\n\nTheir tray pins and alert settings will also be cleared.",
                offline.len(),
                names.join("\n")
            );
            state.modal_open = true;
            let confirmed = win32::confirm_dialog(hwnd, "Confirm Remove Disconnected", &msg);
            state.modal_open = false;
            unsafe {
                win32::SetForegroundWindow(hwnd);
            }
            if confirmed {
                for dev in &offline {
                    state.monitor.remove_device(&dev.id, false);
                }
                state.devices = state.monitor.get_snapshot();
                resize_and_position(hwnd, state);
                unsafe {
                    win32::PostMessageW(state.tray_hwnd, state.wm_tray_refresh, 0, 0);
                }
            }
        }
        HitAction::RestoreIgnoredDevices => {
            state.settings.clear_ignored_devices();
            state.status_toast = Some("Removed devices restored. Rescanning...".to_string());
            state.monitor.trigger_refresh();
            resize_and_position(hwnd, state);
        }
        HitAction::ToggleStartup => {
            let enabled = SettingsService::is_start_with_windows_enabled();
            SettingsService::set_start_with_windows(!enabled);
        }
        HitAction::ToggleAutoDetectState => {
            let enabled = state.settings.auto_detect_state();
            state.settings.set_auto_detect_state(!enabled);
        }
        HitAction::ToggleHideOffline => {
            let enabled = state.settings.hide_offline_devices();
            state.settings.set_hide_offline_devices(!enabled);
            unsafe {
                win32::PostMessageW(state.tray_hwnd, state.wm_tray_refresh, 0, 0);
            }
        }
        HitAction::ToggleRememberLastBattery => {
            let enabled = state.settings.remember_last_battery();
            state.settings.set_remember_last_battery(!enabled);
            state.devices = state.monitor.get_snapshot();
            resize_and_position(hwnd, state);
            unsafe {
                win32::PostMessageW(state.tray_hwnd, state.wm_tray_refresh, 0, 0);
            }
        }
        HitAction::SetPollInterval(secs) => {
            state.monitor.update_poll_interval(secs);
        }
        HitAction::CopyDiagnostics => {
            let report = state.monitor.build_diagnostic_report();
            state.status_toast = Some(if win32::set_clipboard_text(&report) {
                "Device diagnostics copied to clipboard.".to_string()
            } else {
                "Could not copy diagnostics to clipboard.".to_string()
            });
            resize_and_position(hwnd, state);
        }
        HitAction::Quit => {
            unsafe {
                win32::ShowWindow(hwnd, win32::SW_HIDE);
                win32::PostMessageW(state.tray_hwnd, state.wm_tray_exit, 0, 0);
            }
            return;
        }
    }

    unsafe {
        win32::InvalidateRect(hwnd, std::ptr::null(), 0);
    }
}

fn paint_popup(hwnd: Hwnd, state: &mut PopupState) {
    let mut ps: win32::PaintStruct = unsafe { std::mem::zeroed() };
    let hdc = unsafe { win32::BeginPaint(hwnd, &mut ps) };
    if hdc.is_null() {
        return;
    }

    let mut rc = win32::Rect::default();
    unsafe {
        win32::GetClientRect(hwnd, &mut rc);
    }
    let w = rc.width().max(1);
    let h = rc.height().max(1);

    let mem_dc = unsafe { win32::CreateCompatibleDC(hdc) };
    let mem_bmp = unsafe { win32::CreateCompatibleBitmap(hdc, w, h) };
    let old_bmp = unsafe { win32::SelectObject(mem_dc, mem_bmp as *mut c_void) };

    if let Some(canvas) = Canvas::from_hdc(mem_dc) {
        let scale = dpi_scale(hwnd);
        draw_ui(&canvas, state, w as f32 / scale, h as f32 / scale, scale);
    }

    unsafe {
        win32::BitBlt(hdc, 0, 0, w, h, mem_dc, 0, 0, win32::SRCCOPY);
        win32::SelectObject(mem_dc, old_bmp);
        win32::DeleteObject(mem_bmp as *mut c_void);
        win32::DeleteDC(mem_dc);
        win32::EndPaint(hwnd, &ps);
    }
}

fn srect(r: RectF, s: f32) -> RectF {
    RectF::new(r.x * s, r.y * s, r.width * s, r.height * s)
}

fn is_hovered(hover: Option<(f32, f32)>, r: RectF) -> bool {
    match hover {
        Some((x, y)) => x >= r.x && x <= r.x + r.width && y >= r.y && y <= r.y + r.height,
        None => false,
    }
}

fn draw_ui(canvas: &Canvas, state: &mut PopupState, w: f32, h: f32, s: f32) {
    let t = state.theme;
    state.hit_regions.clear();

    canvas.clear(t.window_bg);

    let mut y = HEADER_HEIGHT - state.scroll_y;
    let body_start = y;

    match state.active_tab {
        PopupTab::Overview => y = draw_overview(canvas, state, w, y, s),
        PopupTab::ManageDevices => y = draw_manage_devices(canvas, state, w, y, s),
        PopupTab::Settings => y = draw_settings(canvas, state, w, y, s),
    }
    state.content_height = (y - body_start) + 12.0;

    // Sticky Header
    canvas.fill_rounded_rect(srect(RectF::new(1.0, 1.0, w - 2.0, HEADER_HEIGHT - 2.0), s), 0.0, t.window_bg);
    canvas.draw_text(
        "Batinfo",
        "Segoe UI Semibold",
        15.0 * s,
        true,
        t.text_primary,
        srect(RectF::new(16.0, 10.0, 200.0, 22.0), s),
        STRING_ALIGNMENT_NEAR,
        STRING_ALIGNMENT_NEAR,
        true,
    );

    let subtitle = compute_subtitle(state);
    canvas.draw_text(
        &subtitle,
        "Segoe UI",
        11.0 * s,
        false,
        t.text_secondary,
        srect(RectF::new(16.0, 32.0, 224.0, 18.0), s),
        STRING_ALIGNMENT_NEAR,
        STRING_ALIGNMENT_NEAR,
        true,
    );

    draw_header_btn(canvas, state, RectF::new(w - 116.0, 14.0, 30.0, 30.0), "↻", false, HitAction::Refresh, s);
    draw_header_btn(
        canvas,
        state,
        RectF::new(w - 80.0, 14.0, 30.0, 30.0),
        "☰",
        state.active_tab == PopupTab::ManageDevices,
        HitAction::ToggleManage,
        s,
    );
    draw_header_btn(
        canvas,
        state,
        RectF::new(w - 44.0, 14.0, 30.0, 30.0),
        "⚙",
        state.active_tab == PopupTab::Settings,
        HitAction::ToggleSettings,
        s,
    );

    canvas.draw_rounded_rect(srect(RectF::new(0.5, 0.5, w - 1.0, h - 1.0), s), 8.0 * s, t.window_border, 1.0);
}

fn compute_subtitle(state: &PopupState) -> String {
    if state.is_scanning {
        return "Scanning peripherals...".to_string();
    }
    let selected_count = state
        .devices
        .iter()
        .filter(|d| state.settings.is_device_selected(&d.id))
        .count();

    match state.active_tab {
        PopupTab::ManageDevices => format!("Devices, pinning & alerts ({} found)", state.devices.len()),
        PopupTab::Settings => "Preferences & startup".to_string(),
        PopupTab::Overview => match selected_count {
            0 if !state.devices.is_empty() => format!("{} detected · none selected", state.devices.len()),
            0 => "No wireless peripherals detected".to_string(),
            1 => "1 selected peripheral".to_string(),
            n => format!("{n} selected peripherals"),
        },
    }
}

fn draw_header_btn(
    canvas: &Canvas,
    state: &mut PopupState,
    rect: RectF,
    glyph: &str,
    active: bool,
    action: HitAction,
    s: f32,
) {
    let t = state.theme;
    let hovered = is_hovered(state.hover_pos, rect);
    let bg = if active {
        t.accent
    } else if hovered {
        t.button_hover_bg
    } else {
        t.button_bg
    };
    let fg = if active { Argb::rgb(255, 255, 255) } else { t.text_primary };

    canvas.fill_rounded_rect(srect(rect, s), 6.0 * s, bg);
    canvas.draw_text(
        glyph,
        "Segoe UI Symbol",
        14.0 * s,
        false,
        fg,
        srect(rect, s),
        STRING_ALIGNMENT_CENTER,
        STRING_ALIGNMENT_CENTER,
        true,
    );
    state.hit_regions.push((rect, action));
}

fn draw_overview(canvas: &Canvas, state: &mut PopupState, w: f32, mut y: f32, s: f32) -> f32 {
    let t = state.theme;
    let hide_offline = state.settings.hide_offline_devices();
    let selected: Vec<DeviceBatteryInfo> = state
        .devices
        .iter()
        .filter(|d| state.settings.is_device_selected(&d.id) && (!hide_offline || d.is_online))
        .cloned()
        .collect();

    if selected.is_empty() {
        let card = RectF::new(12.0, y, w - 24.0, 128.0);
        canvas.fill_rounded_rect(srect(card, s), 8.0 * s, t.card_bg);
        canvas.draw_rounded_rect(srect(card, s), 8.0 * s, t.card_border, 1.0);

        let msg = if !state.devices.is_empty() && hide_offline {
            "All detected devices are currently offline.\nWake a wireless peripheral or view them in ☰ Manage."
        } else if !state.devices.is_empty() {
            "All detected devices are currently hidden.\nOpen the device list (☰) to select peripherals."
        } else {
            "No battery-reporting peripherals found yet.\nMake sure your wireless mouse, headset, or controller is awake."
        };
        canvas.draw_text(
            msg,
            "Segoe UI",
            12.0 * s,
            false,
            t.text_secondary,
            srect(RectF::new(card.x + 14.0, card.y + 16.0, card.width - 28.0, 56.0), s),
            STRING_ALIGNMENT_NEAR,
            STRING_ALIGNMENT_NEAR,
            false,
        );

        let btn_rect = RectF::new(card.x + 14.0, card.y + 82.0, 126.0, 30.0);
        let label = if !state.devices.is_empty() { "Select Devices" } else { "Scan Again" };
        let action = if !state.devices.is_empty() {
            HitAction::ToggleManage
        } else {
            HitAction::Refresh
        };
        draw_pill_btn(canvas, state, btn_rect, label, true, None, action, s);
        return y + 136.0;
    }

    for dev in &selected {
        let card = RectF::new(12.0, y, w - 24.0, 72.0);
        let is_pinned = state.settings.is_device_pinned(&dev.id);
        let alert_cfg = state.settings.get_device_alert(&dev.id);
        let card_hover = is_hovered(state.hover_pos, card);

        canvas.fill_rounded_rect(srect(card, s), 8.0 * s, if card_hover { t.card_hover_bg } else { t.card_bg });
        canvas.draw_rounded_rect(
            srect(card, s),
            8.0 * s,
            if is_pinned { t.accent } else { t.card_border },
            1.0,
        );

        let bat_col = battery_color(dev.battery_percent, dev.charge_state, dev.is_online, !t.is_dark);

        let circle = RectF::new(card.x + 12.0, card.y + 17.0, 38.0, 38.0);
        canvas.fill_ellipse(srect(circle, s), bat_col.with_alpha(36));
        draw_device_icon(canvas, circle, dev.kind, bat_col, s);

        canvas.draw_text(
            &dev.name,
            "Segoe UI Semibold",
            12.5 * s,
            true,
            t.text_primary,
            srect(RectF::new(card.x + 60.0, card.y + 10.0, card.width - 146.0, 19.0), s),
            STRING_ALIGNMENT_NEAR,
            STRING_ALIGNMENT_NEAR,
            true,
        );

        let conn_label = match dev.connection {
            ConnectionKind::UsbDongle => "2.4GHz Dongle",
            ConnectionKind::Bluetooth => "Bluetooth",
            ConnectionKind::Wired => "Wired USB",
            ConnectionKind::Unknown => &dev.provider_name,
        };
        let state_extra = match dev.charge_state {
            ChargeState::Charging => " · Charging ⚡",
            ChargeState::Full => " · Full",
            _ if !dev.is_online && dev.is_last_known => " · Last known",
            _ if !dev.is_online && dev.battery_percent.is_none() => " · Disconnected / Off",
            _ if !dev.is_online => " · Sleeping",
            _ if dev.battery_percent.is_none() && dev.connection == ConnectionKind::UsbDongle => " · No battery API",
            _ => "",
        };
        let alert_extra = if alert_cfg.enabled {
            format!(" · 🔔 {}%", alert_cfg.threshold_percent)
        } else {
            String::new()
        };
        canvas.draw_text(
            &format!("{conn_label}{state_extra}{alert_extra}"),
            "Segoe UI",
            10.5 * s,
            false,
            t.text_secondary,
            srect(RectF::new(card.x + 60.0, card.y + 29.0, card.width - 146.0, 16.0), s),
            STRING_ALIGNMENT_NEAR,
            STRING_ALIGNMENT_NEAR,
            true,
        );

        canvas.draw_text(
            &dev.short_percent_label(),
            "Segoe UI Semibold",
            16.0 * s,
            true,
            bat_col,
            srect(RectF::new(card.x + card.width - 88.0, card.y + 9.0, 76.0, 23.0), s),
            STRING_ALIGNMENT_FAR,
            STRING_ALIGNMENT_NEAR,
            true,
        );

        let pin_rect = RectF::new(card.x + card.width - 76.0, card.y + 38.0, 64.0, 22.0);
        let pin_hover = is_hovered(state.hover_pos, pin_rect);
        let pin_bg = if is_pinned {
            t.accent
        } else if pin_hover {
            t.button_hover_bg
        } else {
            t.button_bg
        };
        let pin_fg = if is_pinned { Argb::rgb(255, 255, 255) } else { t.text_secondary };
        canvas.fill_rounded_rect(srect(pin_rect, s), 5.0 * s, pin_bg);
        canvas.draw_text(
            if is_pinned { "★ Tray" } else { "Pin %" },
            "Segoe UI",
            10.0 * s,
            true,
            pin_fg,
            srect(pin_rect, s),
            STRING_ALIGNMENT_CENTER,
            STRING_ALIGNMENT_CENTER,
            true,
        );
        push_body_hit_region(&mut state.hit_regions, pin_rect, HitAction::TogglePinDevice(dev.id.clone()));

        let track = RectF::new(card.x + 60.0, card.y + 52.0, card.width - 146.0, 6.0);
        canvas.fill_rounded_rect(srect(track, s), 3.0 * s, t.track_bg);
        if let Some(pct) = dev.battery_percent {
            let fill_w = (track.width * (pct.min(100) as f32 / 100.0)).max(6.0);
            let fill_col = if dev.is_online { bat_col } else { bat_col.with_alpha(120) };
            canvas.fill_rounded_rect(srect(RectF::new(track.x, track.y, fill_w, track.height), s), 3.0 * s, fill_col);
        }

        y += 80.0;
    }

    y
}

fn draw_manage_devices(canvas: &Canvas, state: &mut PopupState, w: f32, mut y: f32, s: f32) -> f32 {
    let t = state.theme;
    let devices = state.monitor.get_manage_snapshot();
    if devices.is_empty() {
        canvas.draw_text(
            "No peripherals detected yet. Wake your wireless device and click ↻ to scan.",
            "Segoe UI",
            12.0 * s,
            false,
            t.text_secondary,
            srect(RectF::new(16.0, y + 8.0, w - 32.0, 48.0), s),
            STRING_ALIGNMENT_NEAR,
            STRING_ALIGNMENT_NEAR,
            false,
        );
        return y + 72.0;
    }

    let offline_count = devices.iter().filter(|d| !d.is_online).count();
    if offline_count > 0 {
        let clear_rect = RectF::new(12.0, y, w - 24.0, 30.0);
        draw_pill_btn(
            canvas,
            state,
            clear_rect,
            &format!("Remove Disconnected ({offline_count})"),
            false,
            Some(t.danger_text),
            HitAction::RemoveAllDisconnected,
            s,
        );
        y += 38.0;
    }

    for dev in &devices {
        let row = RectF::new(12.0, y, w - 24.0, 84.0);
        canvas.fill_rounded_rect(srect(row, s), 8.0 * s, t.card_bg);
        canvas.draw_rounded_rect(srect(row, s), 8.0 * s, t.card_border, 1.0);

        // --- Row 1: Track checkbox + Name/Meta + Pin button + Remove (✕) button ---
        let checked = state.settings.is_device_selected(&dev.id);
        let cb_rect = RectF::new(row.x + 12.0, row.y + 15.0, 18.0, 18.0);
        let toggle_zone = RectF::new(row.x, row.y, row.width - 114.0, 46.0);

        draw_checkbox(canvas, cb_rect, checked, t, s);
        push_body_hit_region(
            &mut state.hit_regions,
            toggle_zone,
            HitAction::ToggleSelectDevice(dev.id.clone()),
        );

        canvas.draw_text(
            &dev.name,
            "Segoe UI Semibold",
            12.5 * s,
            true,
            t.text_primary,
            srect(RectF::new(row.x + 38.0, row.y + 7.0, row.width - 154.0, 19.0), s),
            STRING_ALIGNMENT_NEAR,
            STRING_ALIGNMENT_NEAR,
            true,
        );
        let meta = if dev.provider_name == "Not connected" {
            "Not connected".to_string()
        } else if dev.provider_name == "Last known" {
            dev.status_label()
        } else {
            format!("{} · {}", dev.provider_name, dev.status_label())
        };
        canvas.draw_text(
            &meta,
            "Segoe UI",
            10.5 * s,
            false,
            t.text_secondary,
            srect(RectF::new(row.x + 38.0, row.y + 26.0, row.width - 154.0, 16.0), s),
            STRING_ALIGNMENT_NEAR,
            STRING_ALIGNMENT_NEAR,
            true,
        );

        let is_pinned = state.settings.is_device_pinned(&dev.id);
        let pin_rect = RectF::new(row.x + row.width - 106.0, row.y + 11.0, 62.0, 26.0);
        draw_pill_btn(
            canvas,
            state,
            pin_rect,
            if is_pinned { "★ Tray" } else { "Pin %" },
            is_pinned,
            None,
            HitAction::TogglePinDevice(dev.id.clone()),
            s,
        );

        let del_rect = RectF::new(row.x + row.width - 38.0, row.y + 11.0, 26.0, 26.0);
        draw_pill_btn(
            canvas,
            state,
            del_rect,
            "✕",
            false,
            Some(t.danger_text),
            HitAction::RemoveDevice {
                id: dev.id.clone(),
                name: dev.name.clone(),
                is_online: dev.is_online,
            },
            s,
        );

        // Subtle divider between top row and alert settings row
        canvas.draw_line(
            (row.x + 12.0) * s,
            (row.y + 47.0) * s,
            (row.x + row.width - 12.0) * s,
            (row.y + 47.0) * s,
            t.card_border,
            1.0,
        );

        // --- Row 2: Per-device low-battery notification toggle + threshold % stepper ---
        let alert_cfg = state.settings.get_device_alert(&dev.id);
        let alert_cb = RectF::new(row.x + 12.0, row.y + 56.0, 18.0, 18.0);
        let alert_toggle_zone = RectF::new(row.x, row.y + 48.0, row.width - 118.0, 36.0);

        draw_checkbox(canvas, alert_cb, alert_cfg.enabled, t, s);
        canvas.draw_text(
            if alert_cfg.enabled { "🔔 Notify below" } else { "🔔 Low-battery alert" },
            "Segoe UI",
            11.0 * s,
            false,
            if alert_cfg.enabled { t.text_primary } else { t.text_secondary },
            srect(RectF::new(row.x + 38.0, row.y + 56.0, 165.0, 18.0), s),
            STRING_ALIGNMENT_NEAR,
            STRING_ALIGNMENT_CENTER,
            true,
        );
        push_body_hit_region(
            &mut state.hit_regions,
            alert_toggle_zone,
            HitAction::ToggleAlertEnabled(dev.id.clone()),
        );

        if alert_cfg.enabled {
            let minus_rect = RectF::new(row.x + row.width - 108.0, row.y + 53.0, 26.0, 24.0);
            let val_rect = RectF::new(row.x + row.width - 80.0, row.y + 53.0, 40.0, 24.0);
            let plus_rect = RectF::new(row.x + row.width - 38.0, row.y + 53.0, 26.0, 24.0);

            draw_pill_btn(
                canvas,
                state,
                minus_rect,
                "−",
                false,
                None,
                HitAction::AdjustAlertThreshold(dev.id.clone(), -5),
                s,
            );
            canvas.draw_text(
                &format!("{}%", alert_cfg.threshold_percent),
                "Segoe UI Semibold",
                11.5 * s,
                true,
                t.accent,
                srect(val_rect, s),
                STRING_ALIGNMENT_CENTER,
                STRING_ALIGNMENT_CENTER,
                true,
            );
            draw_pill_btn(
                canvas,
                state,
                plus_rect,
                "+",
                false,
                None,
                HitAction::AdjustAlertThreshold(dev.id.clone(), 5),
                s,
            );
        } else {
            canvas.draw_text(
                "Off",
                "Segoe UI",
                10.5 * s,
                false,
                t.text_secondary,
                srect(RectF::new(row.x + row.width - 60.0, row.y + 55.0, 48.0, 20.0), s),
                STRING_ALIGNMENT_FAR,
                STRING_ALIGNMENT_CENTER,
                true,
            );
        }

        y += 92.0;
    }

    y
}

fn draw_checkbox(canvas: &Canvas, rect: RectF, checked: bool, t: ThemePalette, s: f32) {
    canvas.fill_rounded_rect(srect(rect, s), 4.0 * s, if checked { t.accent } else { t.button_bg });
    canvas.draw_rounded_rect(
        srect(rect, s),
        4.0 * s,
        if checked { t.accent } else { t.card_border },
        1.0,
    );
    if checked {
        canvas.draw_text(
            "✓",
            "Segoe UI",
            12.0 * s,
            true,
            Argb::rgb(255, 255, 255),
            srect(rect, s),
            STRING_ALIGNMENT_CENTER,
            STRING_ALIGNMENT_CENTER,
            true,
        );
    }
}

fn draw_settings(canvas: &Canvas, state: &mut PopupState, w: f32, mut y: f32, s: f32) -> f32 {
    let t = state.theme;

    let toggles: [(&str, bool, HitAction); 4] = [
        (
            "Start automatically with Windows",
            SettingsService::is_start_with_windows_enabled(),
            HitAction::ToggleStartup,
        ),
        (
            "Auto-detect connect / charge state",
            state.settings.auto_detect_state(),
            HitAction::ToggleAutoDetectState,
        ),
        (
            "Auto-hide disconnected devices",
            state.settings.hide_offline_devices(),
            HitAction::ToggleHideOffline,
        ),
        (
            "Remember last battery when disconnected",
            state.settings.remember_last_battery(),
            HitAction::ToggleRememberLastBattery,
        ),
    ];

    for (label, checked, action) in toggles {
        let card = RectF::new(12.0, y, w - 24.0, 46.0);
        let hovered = is_hovered(state.hover_pos, card);
        canvas.fill_rounded_rect(srect(card, s), 8.0 * s, if hovered { t.card_hover_bg } else { t.card_bg });
        canvas.draw_rounded_rect(srect(card, s), 8.0 * s, t.card_border, 1.0);

        draw_checkbox(canvas, RectF::new(card.x + 12.0, card.y + 14.0, 18.0, 18.0), checked, t, s);
        canvas.draw_text(
            label,
            "Segoe UI",
            12.0 * s,
            false,
            t.text_primary,
            srect(RectF::new(card.x + 40.0, card.y + 13.0, card.width - 52.0, 20.0), s),
            STRING_ALIGNMENT_NEAR,
            STRING_ALIGNMENT_NEAR,
            true,
        );
        push_body_hit_region(&mut state.hit_regions, card, action);
        y += 54.0;
    }

    let current_interval = state.settings.poll_interval_seconds();
    let poll_card = RectF::new(12.0, y, w - 24.0, 74.0);
    canvas.fill_rounded_rect(srect(poll_card, s), 8.0 * s, t.card_bg);
    canvas.draw_rounded_rect(srect(poll_card, s), 8.0 * s, t.card_border, 1.0);
    let poll_subtitle = if current_interval == 0 {
        "Refresh: Smart Auto (5s active · 30s idle)"
    } else {
        "Background refresh interval (lower CPU when higher)"
    };
    canvas.draw_text(
        poll_subtitle,
        "Segoe UI",
        10.5 * s,
        false,
        t.text_secondary,
        srect(RectF::new(poll_card.x + 12.0, poll_card.y + 10.0, poll_card.width - 24.0, 18.0), s),
        STRING_ALIGNMENT_NEAR,
        STRING_ALIGNMENT_NEAR,
        true,
    );

    let intervals: [(&str, u32); 5] = [("Auto", 0), ("5s", 5), ("15s", 15), ("30s", 30), ("1m", 60)];
    let btn_w = (poll_card.width - 24.0 - 24.0) / 5.0;
    let mut bx = poll_card.x + 12.0;
    for (label, secs) in intervals {
        let r = RectF::new(bx, poll_card.y + 34.0, btn_w, 28.0);
        draw_pill_btn(
            canvas,
            state,
            r,
            label,
            current_interval == secs,
            None,
            HitAction::SetPollInterval(secs),
            s,
        );
        bx += btn_w + 6.0;
    }
    y += 82.0;

    let ignored_count = state.settings.ignored_device_count();
    if ignored_count > 0 {
        let restore_rect = RectF::new(12.0, y, w - 24.0, 30.0);
        draw_pill_btn(
            canvas,
            state,
            restore_rect,
            &format!("Restore Removed Devices ({ignored_count})"),
            false,
            None,
            HitAction::RestoreIgnoredDevices,
            s,
        );
        y += 38.0;
    }

    let half_w = (w - 32.0) / 2.0;
    let diag_rect = RectF::new(12.0, y, half_w, 30.0);
    let quit_rect = RectF::new(12.0 + half_w + 8.0, y, half_w, 30.0);
    draw_pill_btn(canvas, state, diag_rect, "Copy Diagnostics", false, None, HitAction::CopyDiagnostics, s);
    draw_pill_btn(
        canvas,
        state,
        quit_rect,
        "Quit Batinfo",
        false,
        Some(t.danger_text),
        HitAction::Quit,
        s,
    );
    y += 38.0;

    if let Some(ref toast) = state.status_toast {
        canvas.draw_text(
            toast,
            "Segoe UI",
            11.0 * s,
            false,
            t.accent,
            srect(RectF::new(14.0, y, w - 28.0, 20.0), s),
            STRING_ALIGNMENT_NEAR,
            STRING_ALIGNMENT_NEAR,
            true,
        );
        y += 24.0;
    }

    let ver_label = if SettingsService::is_portable_mode() {
        format!("Batinfo v{} · Portable", env!("CARGO_PKG_VERSION"))
    } else {
        format!("Batinfo v{}", env!("CARGO_PKG_VERSION"))
    };
    canvas.draw_text(
        &ver_label,
        "Segoe UI",
        10.0 * s,
        false,
        t.text_secondary,
        srect(RectF::new(14.0, y + 2.0, w - 28.0, 16.0), s),
        STRING_ALIGNMENT_CENTER,
        STRING_ALIGNMENT_NEAR,
        true,
    );
    y += 20.0;

    y
}

fn draw_pill_btn(
    canvas: &Canvas,
    state: &mut PopupState,
    rect: RectF,
    label: &str,
    primary: bool,
    custom_fg: Option<Argb>,
    action: HitAction,
    s: f32,
) {
    let t = state.theme;
    let hovered = is_hovered(state.hover_pos, rect);
    let bg = if primary {
        t.accent
    } else if hovered {
        t.button_hover_bg
    } else {
        t.button_bg
    };
    let fg = custom_fg.unwrap_or(if primary { Argb::rgb(255, 255, 255) } else { t.text_primary });

    canvas.fill_rounded_rect(srect(rect, s), 6.0 * s, bg);
    canvas.draw_text(
        label,
        "Segoe UI Semibold",
        11.5 * s,
        true,
        fg,
        srect(rect, s),
        STRING_ALIGNMENT_CENTER,
        STRING_ALIGNMENT_CENTER,
        true,
    );
    push_body_hit_region(&mut state.hit_regions, rect, action);
}

/// Draws crisp, DPI-scaled vector icons inside the 38x38 device badge circle
/// (dedicated headset/headphones, mouse, keyboard, controller, earbuds, and battery glyphs).
fn draw_device_icon(canvas: &Canvas, circle: RectF, kind: PeripheralKind, color: Argb, s: f32) {
    let cx = circle.x + circle.width * 0.5;
    let cy = circle.y + circle.height * 0.5;
    let stroke = (1.8 * s).max(1.2);

    match kind {
        PeripheralKind::Headset => {
            // Headband arc
            canvas.draw_arc(
                srect(RectF::new(cx - 8.5, cy - 8.5, 17.0, 15.0), s),
                180.0,
                180.0,
                color,
                (2.1 * s).max(1.5),
            );
            // Left & right earcups
            canvas.fill_rounded_rect(srect(RectF::new(cx - 10.2, cy - 1.5, 4.4, 9.0), s), 2.0 * s, color);
            canvas.fill_rounded_rect(srect(RectF::new(cx + 5.8, cy - 1.5, 4.4, 9.0), s), 2.0 * s, color);
            // Subtle mic boom hint on left earcup
            canvas.draw_line(
                (cx - 7.5) * s,
                (cy + 7.2) * s,
                (cx - 2.0) * s,
                (cy + 9.4) * s,
                color,
                (1.4 * s).max(1.0),
            );
        }
        PeripheralKind::Mouse => {
            canvas.draw_rounded_rect(srect(RectF::new(cx - 6.0, cy - 9.0, 12.0, 18.0), s), 6.0 * s, color, stroke);
            canvas.draw_line(cx * s, (cy - 6.2) * s, cx * s, (cy - 2.0) * s, color, (2.0 * s).max(1.3));
        }
        PeripheralKind::Keyboard => {
            canvas.draw_rounded_rect(srect(RectF::new(cx - 10.5, cy - 6.2, 21.0, 12.4), s), 2.5 * s, color, stroke);
            // Keycap dots (top row + bottom spacebar)
            for i in 0..4 {
                let kx = cx - 7.2 + i as f32 * 4.2;
                canvas.fill_rounded_rect(srect(RectF::new(kx, cy - 3.2, 2.4, 2.2), s), 0.6 * s, color);
            }
            canvas.fill_rounded_rect(srect(RectF::new(cx - 5.2, cy + 1.2, 10.4, 2.2), s), 0.8 * s, color);
        }
        PeripheralKind::Controller => {
            canvas.draw_rounded_rect(srect(RectF::new(cx - 10.0, cy - 5.5, 20.0, 11.5), s), 5.0 * s, color, stroke);
            // D-pad (left)
            canvas.draw_line((cx - 6.8) * s, cy * s, (cx - 2.8) * s, cy * s, color, stroke);
            canvas.draw_line((cx - 4.8) * s, (cy - 2.0) * s, (cx - 4.8) * s, (cy + 2.0) * s, color, stroke);
            // Action buttons (right)
            canvas.fill_ellipse(srect(RectF::new(cx + 2.8, cy - 2.5, 2.4, 2.4), s), color);
            canvas.fill_ellipse(srect(RectF::new(cx + 5.6, cy + 0.2, 2.4, 2.4), s), color);
        }
        PeripheralKind::Earbuds => {
            canvas.fill_ellipse(srect(RectF::new(cx - 8.0, cy - 5.0, 5.5, 5.5), s), color);
            canvas.draw_line((cx - 5.2) * s, cy * s, (cx - 5.2) * s, (cy + 7.5) * s, color, (2.0 * s).max(1.3));
            canvas.fill_ellipse(srect(RectF::new(cx + 2.5, cy - 5.0, 5.5, 5.5), s), color);
            canvas.draw_line((cx + 5.2) * s, cy * s, (cx + 5.2) * s, (cy + 7.5) * s, color, (2.0 * s).max(1.3));
        }
        PeripheralKind::Other | PeripheralKind::Unknown => {
            canvas.draw_rounded_rect(srect(RectF::new(cx - 8.5, cy - 5.0, 15.0, 10.0), s), 2.0 * s, color, stroke);
            canvas.fill_rounded_rect(srect(RectF::new(cx + 7.2, cy - 2.2, 2.2, 4.4), s), 0.8 * s, color);
            canvas.fill_rounded_rect(srect(RectF::new(cx - 6.0, cy - 2.5, 8.0, 5.0), s), 1.0 * s, color);
        }
    }
}
