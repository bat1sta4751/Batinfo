use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use crate::gdiplus::{
    Argb, Canvas, PointF, RectF, STRING_ALIGNMENT_CENTER, STRING_ALIGNMENT_FAR,
    STRING_ALIGNMENT_NEAR,
};
use crate::ops::{
    self, APP_NAME, APP_VERSION, CliArgs, EMBEDDED_ICO, EMBEDDED_LICENSE, ExistingInstall,
    INSTALL_STEPS, InstallOptions, ProgressEvent, UNINSTALL_STEPS,
};
use crate::theme::ThemePalette;
use crate::win32::{
    self, CS_HREDRAW, CS_VREDRAW, DI_NORMAL, EN_CHANGE, ES_AUTOHSCROLL, GWLP_USERDATA, Hbrush,
    Hfont, Hicon, Hmenu, Hwnd, ICON_BIG, ICON_SMALL, IDC_ARROW, IDC_HAND, IDYES, MB_DEFBUTTON2,
    MB_ICONQUESTION, MB_YESNO, Msg, OPAQUE, PaintStruct, Rect, SM_CXSCREEN, SM_CYSCREEN, SRCCOPY,
    SW_HIDE, SW_SHOW, TME_LEAVE, TrackMouseEvent, VK_DOWN, VK_ESCAPE, VK_NEXT, VK_PRIOR,
    VK_RETURN, VK_UP, WM_APP, WM_CLOSE, WM_COMMAND, WM_CTLCOLOREDIT, WM_DESTROY, WM_ERASEBKGND,
    WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSELEAVE, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_PAINT,
    WM_SETCURSOR, WM_SETFONT, WM_SETICON, WM_SETTINGCHANGE, WM_TIMER, WS_CAPTION, WS_CHILD,
    WS_CLIPCHILDREN, WS_MINIMIZEBOX, WS_OVERLAPPED, WS_SYSMENU, WS_TABSTOP, WndClassExW,
};

const WIZARD_CLASS: &str = "BatinfoSetupWizardClass";
const LOGICAL_W: f32 = 656.0;
const LOGICAL_H: f32 = 452.0;
const SIDEBAR_W: f32 = 186.0;
const FOOTER_H: f32 = 62.0;

const ID_PATH_EDIT: usize = 301;
const WM_APP_WORKER_UPDATE: u32 = WM_APP + 10;
const TIMER_ANIM: usize = 1;

#[derive(Clone, Copy, PartialEq, Eq)]
enum WizardMode {
    Install,
    Uninstall,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum WizardPage {
    // Install flow
    Welcome,
    License,
    Location,
    Options,
    Installing,
    Finish,
    // Uninstall flow
    UninstallConfirm,
    Uninstalling,
    UninstallDone,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum HitAction {
    Back,
    Primary,
    Cancel,
    ToggleAcceptLicense,
    BrowseFolder,
    ResetDefaultFolder,
    ToggleStartMenu,
    ToggleDesktop,
    ToggleStartup,
    ToggleLaunchAfter,
    OpenInstalledFolder,
    RetryWorker,
    ToggleRemoveData,
    LicenseScrollTrack,
}

struct WorkerShared {
    target_percent: u32,
    completed_steps: usize,
    status_text: String,
    finished: bool,
    error: Option<String>,
    installed_exe: Option<PathBuf>,
}

impl Default for WorkerShared {
    fn default() -> Self {
        Self {
            target_percent: 0,
            completed_steps: 0,
            status_text: String::new(),
            finished: false,
            error: None,
            installed_exe: None,
        }
    }
}

struct WizardState {
    hwnd: Hwnd,
    mode: WizardMode,
    page: WizardPage,
    theme: ThemePalette,
    dpi: u32,

    // Native child path input
    path_edit: Hwnd,
    edit_font: Hfont,
    edit_bg_brush: Hbrush,
    suppress_edit_change: bool,

    // Loaded HICONs from embedded batinfo.ico
    icon_big: Hicon,
    icon_small: Hicon,
    icon_sidebar: Hicon,

    // Install configuration
    existing: Option<ExistingInstall>,
    install_dir_text: String,
    license_accepted: bool,
    opt_start_menu: bool,
    opt_desktop: bool,
    opt_startup: bool,
    opt_launch_after: bool,

    // Uninstall configuration
    uninstall_dir: PathBuf,
    uninstall_data_exists: bool,
    opt_remove_data: bool,
    uninstall_succeeded: bool,

    // License scrolling
    license_scroll: f32,
    license_max_scroll: f32,
    dragging_scrollbar: bool,
    drag_scroll_offset: f32,
    scrollbar_track: RectF,
    scrollbar_thumb: RectF,

    // Worker progress
    worker: Arc<Mutex<WorkerShared>>,
    display_percent: f32,
    installed_exe: Option<PathBuf>,

    // Interaction
    hover_pos: Option<(f32, f32)>,
    pressed_action: Option<HitAction>,
    tracking_mouse: bool,
    hit_regions: Vec<(RectF, HitAction, bool)>, // (rect, action, enabled)
}

impl WizardState {
    fn scale(&self) -> f32 {
        (self.dpi as f32 / 96.0).max(1.0)
    }

    fn refresh_theme(&mut self) {
        self.theme = ThemePalette::current();
        self.rebuild_edit_brush();
        win32::apply_modern_window_style(
            self.hwnd,
            self.theme.is_dark,
            self.theme.window_bg.to_bgr(),
            self.theme.text_primary.to_bgr(),
            self.theme.divider.to_bgr(),
        );
        if !self.path_edit.is_null() {
            unsafe {
                win32::InvalidateRect(self.path_edit, std::ptr::null(), 1);
            }
        }
        self.invalidate();
    }

    fn rebuild_edit_brush(&mut self) {
        if !self.edit_bg_brush.is_null() {
            unsafe {
                win32::DeleteObject(self.edit_bg_brush);
            }
        }
        self.edit_bg_brush = unsafe { win32::CreateSolidBrush(self.theme.input_bg.to_bgr()) };
    }

    fn invalidate(&self) {
        unsafe {
            win32::InvalidateRect(self.hwnd, std::ptr::null(), 0);
        }
    }

    fn set_page(&mut self, next: WizardPage) {
        self.page = next;
        self.pressed_action = None;
        self.dragging_scrollbar = false;

        let show_edit = matches!(next, WizardPage::Location);
        if !self.path_edit.is_null() {
            unsafe {
                win32::ShowWindow(self.path_edit, if show_edit { SW_SHOW } else { SW_HIDE });
            }
            if show_edit {
                self.suppress_edit_change = true;
                win32::set_window_text(self.path_edit, &self.install_dir_text);
                self.suppress_edit_change = false;
                self.position_path_edit();
            } else if unsafe { win32::GetFocus() } == self.path_edit {
                unsafe {
                    win32::SetFocus(self.hwnd);
                }
            }
        }

        self.invalidate();
    }

    fn position_path_edit(&self) {
        if self.path_edit.is_null() {
            return;
        }
        let s = self.scale();
        // Matches rounded input box drawn on Location page:
        // Box rect: x = SIDEBAR_W + 26 = 212, y = 132, w = 318, h = 36
        let ex = ((SIDEBAR_W + 36.0) * s).round() as i32;
        let ey = (141.0 * s).round() as i32;
        let ew = (302.0 * s).round() as i32;
        let eh = (19.0 * s).round() as i32;
        unsafe {
            win32::MoveWindow(self.path_edit, ex, ey, ew, eh, 1);
        }
    }

    fn sidebar_steps(&self) -> (&'static [&'static str], usize) {
        match self.mode {
            WizardMode::Install => {
                let idx = match self.page {
                    WizardPage::Welcome => 0,
                    WizardPage::License => 1,
                    WizardPage::Location => 2,
                    WizardPage::Options => 3,
                    WizardPage::Installing => 4,
                    WizardPage::Finish => 5,
                    _ => 0,
                };
                (&["Welcome", "License", "Location", "Options", "Installing", "Finish"], idx)
            }
            WizardMode::Uninstall => {
                let idx = match self.page {
                    WizardPage::UninstallConfirm => 0,
                    WizardPage::Uninstalling => 1,
                    WizardPage::UninstallDone => 2,
                    _ => 0,
                };
                (&["Confirm", "Removing", "Done"], idx)
            }
        }
    }

    fn is_busy(&self) -> bool {
        if matches!(self.page, WizardPage::Installing | WizardPage::Uninstalling) {
            if let Ok(w) = self.worker.lock() {
                return !w.finished;
            }
        }
        false
    }

    fn validated_dir(&self) -> Result<PathBuf, String> {
        ops::validate_install_dir(&self.install_dir_text)
    }

    fn primary_enabled(&self) -> bool {
        match self.page {
            WizardPage::Welcome => true,
            WizardPage::License => self.license_accepted,
            WizardPage::Location => self.validated_dir().is_ok(),
            WizardPage::Options => true,
            WizardPage::Installing => false,
            WizardPage::Finish => true,
            WizardPage::UninstallConfirm => true,
            WizardPage::Uninstalling => false,
            WizardPage::UninstallDone => true,
        }
    }

    fn start_install_worker(&mut self) {
        let Ok(dir) = self.validated_dir() else {
            return;
        };
        let opts = InstallOptions {
            install_dir: dir,
            start_menu: self.opt_start_menu,
            desktop: self.opt_desktop,
            startup: self.opt_startup,
        };
        {
            let mut w = self.worker.lock().unwrap();
            *w = WorkerShared {
                target_percent: 4,
                completed_steps: 0,
                status_text: "Preparing installation...".to_string(),
                finished: false,
                error: None,
                installed_exe: None,
            };
        }
        self.display_percent = 0.0;
        self.set_page(WizardPage::Installing);
        unsafe {
            win32::SetTimer(self.hwnd, TIMER_ANIM, 25, std::ptr::null());
        }

        let shared = Arc::clone(&self.worker);
        let hwnd_raw = self.hwnd as usize;
        thread::spawn(move || {
            let post = || unsafe {
                win32::PostMessageW(hwnd_raw as Hwnd, WM_APP_WORKER_UPDATE, 0, 0);
            };
            let res = ops::perform_install_with_progress(&opts, |ev: ProgressEvent| {
                if let Ok(mut w) = shared.lock() {
                    w.target_percent = ev.percent;
                    w.completed_steps = ev.step_index;
                    w.status_text = ev.status;
                }
                post();
                // Keep progress visibly legible across steps (~0.7s total)
                thread::sleep(Duration::from_millis(115));
            });

            if let Ok(mut w) = shared.lock() {
                w.finished = true;
                match res {
                    Ok(exe) => {
                        w.target_percent = 100;
                        w.completed_steps = INSTALL_STEPS.len();
                        w.status_text = "Installation complete!".to_string();
                        w.installed_exe = Some(exe);
                    }
                    Err(e) => {
                        w.error = Some(e);
                    }
                }
            }
            post();
        });
    }

    fn start_uninstall_worker(&mut self) {
        let dir = self.uninstall_dir.clone();
        let remove_data = self.opt_remove_data;
        {
            let mut w = self.worker.lock().unwrap();
            *w = WorkerShared {
                target_percent: 5,
                completed_steps: 0,
                status_text: "Preparing uninstallation...".to_string(),
                finished: false,
                error: None,
                installed_exe: None,
            };
        }
        self.display_percent = 0.0;
        self.set_page(WizardPage::Uninstalling);
        unsafe {
            win32::SetTimer(self.hwnd, TIMER_ANIM, 25, std::ptr::null());
        }

        let shared = Arc::clone(&self.worker);
        let hwnd_raw = self.hwnd as usize;
        thread::spawn(move || {
            let post = || unsafe {
                win32::PostMessageW(hwnd_raw as Hwnd, WM_APP_WORKER_UPDATE, 0, 0);
            };
            let res = ops::perform_uninstall_with_progress(&dir, remove_data, |ev: ProgressEvent| {
                if let Ok(mut w) = shared.lock() {
                    w.target_percent = ev.percent;
                    w.completed_steps = ev.step_index;
                    w.status_text = ev.status;
                }
                post();
                thread::sleep(Duration::from_millis(110));
            });

            if let Ok(mut w) = shared.lock() {
                w.finished = true;
                match res {
                    Ok(()) => {
                        w.target_percent = 100;
                        w.completed_steps = UNINSTALL_STEPS.len();
                        w.status_text = "Batinfo has been removed.".to_string();
                    }
                    Err(e) => {
                        w.error = Some(e);
                    }
                }
            }
            post();
        });
    }

    fn on_worker_tick(&mut self) {
        let (target, finished, has_err, exe) = {
            let w = self.worker.lock().unwrap();
            (w.target_percent as f32, w.finished, w.error.is_some(), w.installed_exe.clone())
        };

        let diff = target - self.display_percent;
        if diff.abs() < 0.8 {
            self.display_percent = target;
        } else {
            self.display_percent += (diff * 0.22).max(1.2);
            if self.display_percent > target {
                self.display_percent = target;
            }
        }

        if finished && !has_err && self.display_percent >= 99.5 {
            unsafe {
                win32::KillTimer(self.hwnd, TIMER_ANIM);
            }
            if let Some(p) = exe {
                self.installed_exe = Some(p);
            }
            match self.page {
                WizardPage::Installing => self.set_page(WizardPage::Finish),
                WizardPage::Uninstalling => {
                    self.uninstall_succeeded = true;
                    self.set_page(WizardPage::UninstallDone);
                }
                _ => self.invalidate(),
            }
            return;
        }

        if finished && has_err {
            unsafe {
                win32::KillTimer(self.hwnd, TIMER_ANIM);
            }
        }

        self.invalidate();
    }

    fn handle_action(&mut self, action: HitAction) {
        match action {
            HitAction::Back => match self.page {
                WizardPage::License => self.set_page(WizardPage::Welcome),
                WizardPage::Location => self.set_page(WizardPage::License),
                WizardPage::Options => self.set_page(WizardPage::Location),
                WizardPage::Installing if !self.is_busy() => self.set_page(WizardPage::Options),
                _ => {}
            },
            HitAction::Primary => {
                if !self.primary_enabled() {
                    return;
                }
                match self.page {
                    WizardPage::Welcome => self.set_page(WizardPage::License),
                    WizardPage::License => self.set_page(WizardPage::Location),
                    WizardPage::Location => self.set_page(WizardPage::Options),
                    WizardPage::Options => self.start_install_worker(),
                    WizardPage::Finish => {
                        if self.opt_launch_after {
                            if let Some(ref exe) = self.installed_exe {
                                ops::launch_batinfo(exe);
                            }
                        }
                        unsafe {
                            win32::DestroyWindow(self.hwnd);
                        }
                    }
                    WizardPage::UninstallConfirm => self.start_uninstall_worker(),
                    WizardPage::UninstallDone => unsafe {
                        win32::DestroyWindow(self.hwnd);
                    },
                    _ => {}
                }
            }
            HitAction::Cancel => {
                self.request_close();
            }
            HitAction::ToggleAcceptLicense => {
                self.license_accepted = !self.license_accepted;
                self.invalidate();
            }
            HitAction::BrowseFolder => {
                let current = PathBuf::from(self.install_dir_text.trim());
                if let Some(picked) = win32::pick_folder(
                    self.hwnd,
                    "Choose Batinfo Installation Folder",
                    &current,
                ) {
                    let normalized = ops::normalize_picked_folder(&picked);
                    self.install_dir_text = normalized.to_string_lossy().into_owned();
                    self.suppress_edit_change = true;
                    win32::set_window_text(self.path_edit, &self.install_dir_text);
                    self.suppress_edit_change = false;
                    self.invalidate();
                }
            }
            HitAction::ResetDefaultFolder => {
                self.install_dir_text = ops::default_install_dir().to_string_lossy().into_owned();
                self.suppress_edit_change = true;
                win32::set_window_text(self.path_edit, &self.install_dir_text);
                self.suppress_edit_change = false;
                self.invalidate();
            }
            HitAction::ToggleStartMenu => {
                self.opt_start_menu = !self.opt_start_menu;
                self.invalidate();
            }
            HitAction::ToggleDesktop => {
                self.opt_desktop = !self.opt_desktop;
                self.invalidate();
            }
            HitAction::ToggleStartup => {
                self.opt_startup = !self.opt_startup;
                self.invalidate();
            }
            HitAction::ToggleLaunchAfter => {
                self.opt_launch_after = !self.opt_launch_after;
                self.invalidate();
            }
            HitAction::OpenInstalledFolder => {
                if let Some(dir) = self.installed_exe.as_deref().and_then(|p| p.parent()) {
                    win32::open_folder_in_explorer(dir);
                }
            }
            HitAction::RetryWorker => {
                if self.mode == WizardMode::Install {
                    self.start_install_worker();
                } else {
                    self.start_uninstall_worker();
                }
            }
            HitAction::ToggleRemoveData => {
                self.opt_remove_data = !self.opt_remove_data;
                self.invalidate();
            }
            HitAction::LicenseScrollTrack => {}
        }
    }

    fn request_close(&mut self) {
        if self.is_busy() {
            return;
        }
        let needs_confirm = matches!(
            self.page,
            WizardPage::License | WizardPage::Location | WizardPage::Options
        );
        if needs_confirm {
            let res = win32::msgbox(
                self.hwnd,
                &format!("Exit {APP_NAME} Setup"),
                "Setup is not complete. Are you sure you want to cancel installation?",
                MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2,
            );
            if res != IDYES {
                return;
            }
        }
        unsafe {
            win32::DestroyWindow(self.hwnd);
        }
    }

    fn hit_test(&self, lx: f32, ly: f32) -> Option<(HitAction, bool)> {
        for (rect, action, enabled) in self.hit_regions.iter().rev() {
            if rect.contains(lx, ly) {
                return Some((*action, *enabled));
            }
        }
        None
    }

    fn paint(&mut self) {
        let mut ps = PaintStruct {
            hdc: std::ptr::null_mut(),
            fErase: 0,
            rcPaint: Rect::default(),
            fRestore: 0,
            fIncUpdate: 0,
            rgbReserved: [0; 32],
        };
        let hdc = unsafe { win32::BeginPaint(self.hwnd, &mut ps) };
        if hdc.is_null() {
            return;
        }

        let mut rc = Rect::default();
        unsafe {
            win32::GetClientRect(self.hwnd, &mut rc);
        }
        let cw = (rc.right - rc.left).max(1);
        let ch = (rc.bottom - rc.top).max(1);

        let mem_dc = unsafe { win32::CreateCompatibleDC(hdc) };
        let mem_bmp = unsafe { win32::CreateCompatibleBitmap(hdc, cw, ch) };
        let old_bmp = unsafe { win32::SelectObject(mem_dc, mem_bmp) };

        self.hit_regions.clear();

        if let Some(canvas) = Canvas::from_hdc(mem_dc) {
            self.draw_ui(&canvas, mem_dc, cw as f32, ch as f32);
        }

        unsafe {
            win32::BitBlt(hdc, 0, 0, cw, ch, mem_dc, 0, 0, SRCCOPY);
            win32::SelectObject(mem_dc, old_bmp);
            win32::DeleteObject(mem_bmp);
            win32::DeleteDC(mem_dc);
            win32::EndPaint(self.hwnd, &ps);
        }
    }

    fn draw_ui(&mut self, c: &Canvas, mem_dc: win32::Hdc, phys_w: f32, phys_h: f32) {
        let s = self.scale();
        let t = self.theme;
        let w = phys_w / s;
        let h = phys_h / s;

        c.clear(t.window_bg);

        // 1. Sidebar background + right vertical divider
        c.fill_rect(RectF::new(0.0, 0.0, SIDEBAR_W * s, h * s), t.sidebar_bg);
        c.draw_line(
            SIDEBAR_W * s,
            0.0,
            SIDEBAR_W * s,
            h * s,
            t.divider,
            (1.0 * s).max(1.0),
        );

        self.draw_sidebar(c, mem_dc, s, h);

        // 2. Content area + footer divider
        let footer_y = h - FOOTER_H;
        c.draw_line(
            SIDEBAR_W * s,
            footer_y * s,
            w * s,
            footer_y * s,
            t.divider,
            (1.0 * s).max(1.0),
        );

        let content_x = SIDEBAR_W + 26.0;
        let content_w = w - SIDEBAR_W - 52.0;

        match self.page {
            WizardPage::Welcome => self.draw_welcome(c, s, content_x, content_w),
            WizardPage::License => self.draw_license(c, s, content_x, content_w, footer_y),
            WizardPage::Location => self.draw_location(c, s, content_x, content_w),
            WizardPage::Options => self.draw_options(c, s, content_x, content_w),
            WizardPage::Installing => self.draw_progress(c, s, content_x, content_w, true),
            WizardPage::Finish => self.draw_finish(c, s, content_x, content_w),
            WizardPage::UninstallConfirm => self.draw_uninstall_confirm(c, s, content_x, content_w),
            WizardPage::Uninstalling => self.draw_progress(c, s, content_x, content_w, false),
            WizardPage::UninstallDone => self.draw_uninstall_done(c, s, content_x, content_w),
        }

        // 3. Footer buttons
        self.draw_footer(c, s, w, footer_y);
    }

    fn draw_sidebar(&self, c: &Canvas, mem_dc: win32::Hdc, s: f32, h: f32) {
        let t = self.theme;

        // Brand badge at top of sidebar
        let icon_box = RectF::new(22.0 * s, 22.0 * s, 42.0 * s, 42.0 * s);
        c.fill_rounded_rect(icon_box, 10.0 * s, t.card_bg);
        c.draw_rounded_rect(icon_box, 10.0 * s, t.card_border, 1.0 * s);

        if !self.icon_sidebar.is_null() {
            let ico_px = (28.0 * s).round() as i32;
            let ix = (29.0 * s).round() as i32;
            let iy = (29.0 * s).round() as i32;
            unsafe {
                win32::DrawIconEx(
                    mem_dc,
                    ix,
                    iy,
                    self.icon_sidebar,
                    ico_px,
                    ico_px,
                    0,
                    std::ptr::null_mut(),
                    DI_NORMAL,
                );
            }
        } else {
            // Vector fallback emblem (battery + bolt)
            self.draw_battery_emblem(c, 31.0 * s, 32.0 * s, 24.0 * s, t.accent);
        }

        c.draw_text(
            APP_NAME,
            RectF::new(74.0 * s, 22.0 * s, 100.0 * s, 22.0 * s),
            16.5 * s,
            true,
            t.text_primary,
            STRING_ALIGNMENT_NEAR,
            STRING_ALIGNMENT_CENTER,
        );

        let ver_badge = RectF::new(74.0 * s, 46.0 * s, 54.0 * s, 18.0 * s);
        c.fill_rounded_rect(ver_badge, 9.0 * s, t.accent.with_alpha(38));
        c.draw_text(
            &format!("v{APP_VERSION}"),
            ver_badge,
            10.5 * s,
            true,
            t.accent,
            STRING_ALIGNMENT_CENTER,
            STRING_ALIGNMENT_CENTER,
        );

        // Subtle divider under brand header
        c.draw_line(
            20.0 * s,
            82.0 * s,
            (SIDEBAR_W - 20.0) * s,
            82.0 * s,
            t.divider,
            1.0 * s,
        );

        // Step list
        let (steps, active_idx) = self.sidebar_steps();
        let start_y = 104.0;
        let step_gap = 38.0;
        let cx = 35.0;

        // Vertical connector lines between step circles
        for i in 0..steps.len().saturating_sub(1) {
            let y1 = start_y + (i as f32) * step_gap + 11.0;
            let y2 = start_y + ((i + 1) as f32) * step_gap - 11.0;
            let line_col = if i < active_idx { t.success } else { t.divider };
            c.draw_line(cx * s, y1 * s, cx * s, y2 * s, line_col, 1.5 * s);
        }

        for (i, label) in steps.iter().enumerate() {
            let cy = start_y + (i as f32) * step_gap;
            let is_done = i < active_idx
                || (self.page == WizardPage::Finish && i == active_idx)
                || (self.page == WizardPage::UninstallDone && i == active_idx);
            let is_active = i == active_idx && !is_done;

            if is_active {
                let row_pill = RectF::new(14.0 * s, (cy - 15.0) * s, (SIDEBAR_W - 28.0) * s, 30.0 * s);
                c.fill_rounded_rect(row_pill, 8.0 * s, t.accent.with_alpha(26));
            }

            let r = 10.0;
            if is_done {
                c.fill_ellipse((cx - r) * s, (cy - r) * s, (r * 2.0) * s, (r * 2.0) * s, t.success);
                c.draw_checkmark(cx * s, cy * s, 10.0 * s, Argb::rgb(255, 255, 255), 1.8 * s);
            } else if is_active {
                let col = if self.mode == WizardMode::Uninstall && i == 0 {
                    t.danger
                } else {
                    t.accent
                };
                c.fill_ellipse((cx - r) * s, (cy - r) * s, (r * 2.0) * s, (r * 2.0) * s, col);
                c.draw_text(
                    &format!("{}", i + 1),
                    RectF::new((cx - r) * s, (cy - r) * s, (r * 2.0) * s, (r * 2.0) * s),
                    11.0 * s,
                    true,
                    t.accent_text,
                    STRING_ALIGNMENT_CENTER,
                    STRING_ALIGNMENT_CENTER,
                );
            } else {
                c.fill_ellipse((cx - r) * s, (cy - r) * s, (r * 2.0) * s, (r * 2.0) * s, t.sidebar_bg);
                c.draw_ellipse(
                    (cx - r) * s,
                    (cy - r) * s,
                    (r * 2.0) * s,
                    (r * 2.0) * s,
                    t.card_border,
                    1.4 * s,
                );
                c.draw_text(
                    &format!("{}", i + 1),
                    RectF::new((cx - r) * s, (cy - r) * s, (r * 2.0) * s, (r * 2.0) * s),
                    10.5 * s,
                    false,
                    t.text_muted,
                    STRING_ALIGNMENT_CENTER,
                    STRING_ALIGNMENT_CENTER,
                );
            }

            let text_col = if is_active {
                t.text_primary
            } else if is_done {
                t.text_secondary
            } else {
                t.text_muted
            };
            c.draw_text(
                label,
                RectF::new(54.0 * s, (cy - 11.0) * s, (SIDEBAR_W - 64.0) * s, 22.0 * s),
                12.5 * s,
                is_active,
                text_col,
                STRING_ALIGNMENT_NEAR,
                STRING_ALIGNMENT_CENTER,
            );
        }

        // Sidebar footer note
        let foot_note = if self.mode == WizardMode::Install {
            "Per-user installation\nNo admin rights required"
        } else {
            "Batinfo Uninstaller\nClean per-user removal"
        };
        c.draw_text_wrapped(
            foot_note,
            RectF::new(22.0 * s, (h - 52.0) * s, (SIDEBAR_W - 36.0) * s, 36.0 * s),
            10.5 * s,
            false,
            t.text_muted,
            STRING_ALIGNMENT_NEAR,
            STRING_ALIGNMENT_CENTER,
        );
    }

    fn draw_battery_emblem(&self, c: &Canvas, x: f32, y: f32, size: f32, color: Argb) {
        c.draw_rounded_rect(RectF::new(x, y + size * 0.15, size * 0.85, size * 0.7), 3.0, color, 2.0);
        c.fill_rounded_rect(
            RectF::new(x + size * 0.87, y + size * 0.34, size * 0.13, size * 0.32),
            1.5,
            color,
        );
        let pts = [
            PointF { x: x + size * 0.48, y: y + size * 0.24 },
            PointF { x: x + size * 0.28, y: y + size * 0.54 },
            PointF { x: x + size * 0.43, y: y + size * 0.54 },
            PointF { x: x + size * 0.36, y: y + size * 0.78 },
            PointF { x: x + size * 0.58, y: y + size * 0.46 },
            PointF { x: x + size * 0.43, y: y + size * 0.46 },
        ];
        c.fill_polygon(&pts, Argb::rgb(250, 204, 21));
    }

    fn draw_page_header(&self, c: &Canvas, s: f32, x: f32, w: f32, title: &str, subtitle: &str) {
        let t = self.theme;
        c.draw_text(
            title,
            RectF::new(x * s, 22.0 * s, w * s, 30.0 * s),
            20.0 * s,
            true,
            t.text_primary,
            STRING_ALIGNMENT_NEAR,
            STRING_ALIGNMENT_CENTER,
        );
        c.draw_text_wrapped(
            subtitle,
            RectF::new(x * s, 54.0 * s, w * s, 34.0 * s),
            12.5 * s,
            false,
            t.text_secondary,
            STRING_ALIGNMENT_NEAR,
            STRING_ALIGNMENT_NEAR,
        );
    }

    fn draw_welcome(&self, c: &Canvas, s: f32, x: f32, w: f32) {
        let t = self.theme;
        let is_upgrade = self.existing.is_some();
        let heading = if is_upgrade {
            format!("Update {APP_NAME} to v{APP_VERSION}")
        } else {
            format!("Welcome to {APP_NAME} Setup")
        };
        let sub = "This wizard will guide you through installing Batinfo, a lightweight pure-Rust system tray monitor for your wireless peripherals.";
        self.draw_page_header(c, s, x, w, &heading, sub);

        let mut y = 104.0;

        if let Some(ref ex) = self.existing {
            let banner = RectF::new(x * s, y * s, w * s, 44.0 * s);
            c.fill_rounded_rect(banner, 8.0 * s, t.accent.with_alpha(26));
            c.draw_rounded_rect(banner, 8.0 * s, t.accent.with_alpha(95), 1.0 * s);
            let cur_v = ex.version.as_deref().unwrap_or("installed");
            let msg = format!(
                "Existing installation detected (v{cur_v}) — settings will be preserved."
            );
            c.draw_text(
                &msg,
                RectF::new((x + 14.0) * s, (y + 5.0) * s, (w - 28.0) * s, 18.0 * s),
                12.0 * s,
                true,
                t.accent,
                STRING_ALIGNMENT_NEAR,
                STRING_ALIGNMENT_CENTER,
            );
            c.draw_text(
                &ex.location.to_string_lossy(),
                RectF::new((x + 14.0) * s, (y + 23.0) * s, (w - 28.0) * s, 16.0 * s),
                11.0 * s,
                false,
                t.text_secondary,
                STRING_ALIGNMENT_NEAR,
                STRING_ALIGNMENT_CENTER,
            );
            y += 56.0;
        }

        // Highlights card
        let card_h = if is_upgrade { 176.0 } else { 204.0 };
        let card = RectF::new(x * s, y * s, w * s, card_h * s);
        c.fill_rounded_rect(card, 10.0 * s, t.card_bg);
        c.draw_rounded_rect(card, 10.0 * s, t.card_border, 1.0 * s);

        let bullets = [
            (
                "Zero bloat, native speed",
                "Single pure-Rust binary (~550 KB, ~3 MB RAM, near-0% idle CPU).",
            ),
            (
                "Multi-pin taskbar battery icons",
                "Pin live percentages & charging bolts straight onto your taskbar.",
            ),
            (
                "Broad wireless peripheral support",
                "Logitech, SteelSeries, Razer, Corsair, ASUS ROG, Glorious, HyperX, CompX, Royuan, PlayStation, Xbox, Nintendo & Bluetooth.",
            ),
        ];

        let mut by = y + 14.0;
        let row_step = if is_upgrade { 53.0 } else { 60.0 };
        for (title, desc) in bullets {
            c.fill_ellipse((x + 16.0) * s, (by + 4.0) * s, 7.0 * s, 7.0 * s, t.accent);
            c.draw_text(
                title,
                RectF::new((x + 32.0) * s, by * s, (w - 46.0) * s, 17.0 * s),
                12.5 * s,
                true,
                t.text_primary,
                STRING_ALIGNMENT_NEAR,
                STRING_ALIGNMENT_CENTER,
            );
            c.draw_text_wrapped(
                desc,
                RectF::new((x + 32.0) * s, (by + 17.0) * s, (w - 46.0) * s, 32.0 * s),
                11.2 * s,
                false,
                t.text_secondary,
                STRING_ALIGNMENT_NEAR,
                STRING_ALIGNMENT_NEAR,
            );
            by += row_step;
        }

        // Bottom prompt
        c.draw_text(
            "Click Next to review the license agreement and continue.",
            RectF::new(x * s, 350.0 * s, w * s, 22.0 * s),
            12.0 * s,
            false,
            t.text_muted,
            STRING_ALIGNMENT_NEAR,
            STRING_ALIGNMENT_CENTER,
        );
    }

    fn draw_license(&mut self, c: &Canvas, s: f32, x: f32, w: f32, footer_y: f32) {
        let t = self.theme;
        self.draw_page_header(
            c,
            s,
            x,
            w,
            "License Agreement",
            "Please review the GNU General Public License v3.0 before installing Batinfo.",
        );

        let box_x = x;
        let box_y = 92.0;
        let box_w = w;
        let box_h = footer_y - 166.0; // leaves room for accept checkbox below

        let box_rect = RectF::new(box_x * s, box_y * s, box_w * s, box_h * s);
        c.fill_rounded_rect(box_rect, 8.0 * s, t.input_bg);
        c.draw_rounded_rect(box_rect, 8.0 * s, t.card_border, 1.0 * s);

        let pad = 12.0;
        let sb_w = 10.0;
        let text_w = box_w - pad * 2.0 - sb_w - 6.0;
        let view_h = box_h - pad * 2.0;

        let font_px = 11.2 * s;
        let measured_phys = c.measure_wrapped_height(EMBEDDED_LICENSE, text_w * s, font_px, "Consolas");
        let content_h = (measured_phys / s) + 12.0;
        self.license_max_scroll = (content_h - view_h).max(0.0);
        self.license_scroll = self.license_scroll.clamp(0.0, self.license_max_scroll);

        let clip = RectF::new(
            (box_x + pad) * s,
            (box_y + pad) * s,
            text_w * s,
            view_h * s,
        );
        c.set_clip(clip);
        c.draw_mono_wrapped(
            EMBEDDED_LICENSE,
            RectF::new(
                (box_x + pad) * s,
                (box_y + pad - self.license_scroll) * s,
                text_w * s,
                (content_h + 24.0) * s,
            ),
            font_px,
            t.text_secondary,
        );
        c.reset_clip();

        // Scrollbar
        let track_x = box_x + box_w - sb_w - 5.0;
        let track_y = box_y + 8.0;
        let track_h = box_h - 16.0;
        self.scrollbar_track = RectF::new(track_x, track_y, sb_w, track_h);

        if self.license_max_scroll > 1.0 {
            c.fill_rounded_rect(
                RectF::new((track_x + 2.0) * s, track_y * s, (sb_w - 4.0) * s, track_h * s),
                3.0 * s,
                t.track_bg,
            );
            let ratio = (view_h / content_h).clamp(0.18, 1.0);
            let thumb_h = (track_h * ratio).max(26.0);
            let frac = self.license_scroll / self.license_max_scroll;
            let thumb_y = track_y + frac * (track_h - thumb_h);
            self.scrollbar_thumb = RectF::new(track_x, thumb_y, sb_w, thumb_h);

            let hovered_sb = self
                .hover_pos
                .map(|(hx, hy)| self.scrollbar_track.contains(hx, hy))
                .unwrap_or(false)
                || self.dragging_scrollbar;
            let thumb_col = if hovered_sb { t.accent } else { t.text_muted };
            c.fill_rounded_rect(
                RectF::new((track_x + 1.5) * s, thumb_y * s, (sb_w - 3.0) * s, thumb_h * s),
                3.5 * s,
                thumb_col,
            );
            self.hit_regions
                .push((self.scrollbar_track, HitAction::LicenseScrollTrack, true));
        } else {
            self.scrollbar_thumb = RectF::default();
        }

        // Accept checkbox row
        let chk_y = box_y + box_h + 16.0;
        let chk_rect = RectF::new(x, chk_y, w, 38.0);
        let hovered = self.is_hovered(chk_rect);
        c.fill_rounded_rect(
            RectF::new(chk_rect.x * s, chk_rect.y * s, chk_rect.width * s, chk_rect.height * s),
            8.0 * s,
            if hovered { t.card_hover_bg } else { t.card_bg },
        );
        c.draw_rounded_rect(
            RectF::new(chk_rect.x * s, chk_rect.y * s, chk_rect.width * s, chk_rect.height * s),
            8.0 * s,
            if self.license_accepted { t.accent } else { t.card_border },
            1.0 * s,
        );

        self.draw_checkbox_glyph(c, s, x + 14.0, chk_y + 10.0, self.license_accepted);
        c.draw_text(
            "I accept the terms of the GPL-3.0 License",
            RectF::new((x + 42.0) * s, chk_y * s, (w - 54.0) * s, 38.0 * s),
            12.5 * s,
            self.license_accepted,
            t.text_primary,
            STRING_ALIGNMENT_NEAR,
            STRING_ALIGNMENT_CENTER,
        );
        self.hit_regions
            .push((chk_rect, HitAction::ToggleAcceptLicense, true));
    }

    fn draw_location(&mut self, c: &Canvas, s: f32, x: f32, w: f32) {
        let t = self.theme;
        self.draw_page_header(
            c,
            s,
            x,
            w,
            "Choose Install Location",
            "Select the destination folder where Batinfo will be installed.",
        );

        c.draw_text(
            "Destination Folder",
            RectF::new(x * s, 106.0 * s, w * s, 20.0 * s),
            12.0 * s,
            true,
            t.text_primary,
            STRING_ALIGNMENT_NEAR,
            STRING_ALIGNMENT_CENTER,
        );

        // Input container (child EDIT sits cleanly inside this rounded frame)
        let validation = self.validated_dir();
        let input_w = w - 96.0;
        let input_rect = RectF::new(x, 132.0, input_w, 36.0);
        let border_col = if validation.is_err() {
            t.danger
        } else {
            t.card_border
        };
        c.fill_rounded_rect(
            RectF::new(input_rect.x * s, input_rect.y * s, input_rect.width * s, input_rect.height * s),
            7.0 * s,
            t.input_bg,
        );
        c.draw_rounded_rect(
            RectF::new(input_rect.x * s, input_rect.y * s, input_rect.width * s, input_rect.height * s),
            7.0 * s,
            border_col,
            1.2 * s,
        );

        // Browse button
        let browse_rect = RectF::new(x + input_w + 8.0, 132.0, 88.0, 36.0);
        self.draw_button(c, s, browse_rect, "Browse...", false, false, true, HitAction::BrowseFolder);

        // Reset to default link if different from default
        let default_str = ops::default_install_dir().to_string_lossy().into_owned();
        if !self.install_dir_text.trim().eq_ignore_ascii_case(&default_str) {
            let reset_rect = RectF::new(x, 174.0, 132.0, 22.0);
            let hov = self.is_hovered(reset_rect);
            c.draw_text(
                "Reset to default folder",
                RectF::new(reset_rect.x * s, reset_rect.y * s, reset_rect.width * s, reset_rect.height * s),
                11.5 * s,
                hov,
                if hov { t.accent_hover } else { t.accent },
                STRING_ALIGNMENT_NEAR,
                STRING_ALIGNMENT_CENTER,
            );
            self.hit_regions
                .push((reset_rect, HitAction::ResetDefaultFolder, true));
        }

        // Validation error or Disk Space card
        let card_y = 206.0;
        match validation {
            Err(err) => {
                let err_box = RectF::new(x * s, card_y * s, w * s, 54.0 * s);
                c.fill_rounded_rect(err_box, 8.0 * s, t.danger_soft);
                c.draw_rounded_rect(err_box, 8.0 * s, t.danger.with_alpha(120), 1.0 * s);
                c.draw_text_wrapped(
                    &err,
                    RectF::new((x + 14.0) * s, (card_y + 10.0) * s, (w - 28.0) * s, 36.0 * s),
                    12.0 * s,
                    false,
                    t.danger,
                    STRING_ALIGNMENT_NEAR,
                    STRING_ALIGNMENT_CENTER,
                );
            }
            Ok(ref path) => {
                let req = ops::required_install_bytes();
                let avail = win32::get_available_disk_bytes(path);

                let space_card = RectF::new(x * s, card_y * s, w * s, 84.0 * s);
                c.fill_rounded_rect(space_card, 10.0 * s, t.card_bg);
                c.draw_rounded_rect(space_card, 10.0 * s, t.card_border, 1.0 * s);

                c.draw_text(
                    "Disk Space",
                    RectF::new((x + 16.0) * s, (card_y + 12.0) * s, 140.0 * s, 18.0 * s),
                    12.0 * s,
                    true,
                    t.text_primary,
                    STRING_ALIGNMENT_NEAR,
                    STRING_ALIGNMENT_CENTER,
                );

                let req_str = ops::format_bytes(req);
                let avail_str = avail
                    .map(ops::format_bytes)
                    .unwrap_or_else(|| "Unknown".to_string());

                c.draw_text(
                    "Required:",
                    RectF::new((x + 16.0) * s, (card_y + 36.0) * s, 90.0 * s, 18.0 * s),
                    12.0 * s,
                    false,
                    t.text_secondary,
                    STRING_ALIGNMENT_NEAR,
                    STRING_ALIGNMENT_CENTER,
                );
                c.draw_text(
                    &req_str,
                    RectF::new((x + 106.0) * s, (card_y + 36.0) * s, 120.0 * s, 18.0 * s),
                    12.0 * s,
                    true,
                    t.text_primary,
                    STRING_ALIGNMENT_NEAR,
                    STRING_ALIGNMENT_CENTER,
                );

                c.draw_text(
                    "Available:",
                    RectF::new((x + 16.0) * s, (card_y + 56.0) * s, 90.0 * s, 18.0 * s),
                    12.0 * s,
                    false,
                    t.text_secondary,
                    STRING_ALIGNMENT_NEAR,
                    STRING_ALIGNMENT_CENTER,
                );
                let avail_col = match avail {
                    Some(b) if b >= req * 2 => t.success,
                    Some(_) => t.warning,
                    None => t.text_secondary,
                };
                c.draw_text(
                    &avail_str,
                    RectF::new((x + 106.0) * s, (card_y + 56.0) * s, 140.0 * s, 18.0 * s),
                    12.0 * s,
                    true,
                    avail_col,
                    STRING_ALIGNMENT_NEAR,
                    STRING_ALIGNMENT_CENTER,
                );
            }
        }

        c.draw_text_wrapped(
            "Files installed: Batinfo.exe, batinfo.ico, and Uninstall.exe.\nRegisters cleanly in Windows Settings \u{2192} Installed Apps.",
            RectF::new(x * s, 308.0 * s, w * s, 44.0 * s),
            11.5 * s,
            false,
            t.text_muted,
            STRING_ALIGNMENT_NEAR,
            STRING_ALIGNMENT_NEAR,
        );
    }

    fn draw_options(&mut self, c: &Canvas, s: f32, x: f32, w: f32) {
        let t = self.theme;
        self.draw_page_header(
            c,
            s,
            x,
            w,
            "Installation Options",
            "Choose shortcuts and startup preferences, then click Install.",
        );

        let items = [
            (
                "Create Start Menu shortcut",
                "Adds Batinfo to your Windows Start Menu for quick access.",
                self.opt_start_menu,
                HitAction::ToggleStartMenu,
            ),
            (
                "Create Desktop shortcut",
                "Places a Batinfo shortcut on your Desktop.",
                self.opt_desktop,
                HitAction::ToggleDesktop,
            ),
            (
                "Start automatically with Windows",
                "Launches Batinfo minimized in the system tray when you sign in.",
                self.opt_startup,
                HitAction::ToggleStartup,
            ),
        ];

        let mut y = 96.0;
        for (title, subtitle, checked, action) in items {
            let rect = RectF::new(x, y, w, 54.0);
            let hov = self.is_hovered(rect);
            c.fill_rounded_rect(
                RectF::new(rect.x * s, rect.y * s, rect.width * s, rect.height * s),
                9.0 * s,
                if hov { t.card_hover_bg } else { t.card_bg },
            );
            c.draw_rounded_rect(
                RectF::new(rect.x * s, rect.y * s, rect.width * s, rect.height * s),
                9.0 * s,
                if checked { t.accent.with_alpha(150) } else { t.card_border },
                1.0 * s,
            );

            self.draw_checkbox_glyph(c, s, x + 14.0, y + 18.0, checked);
            c.draw_text(
                title,
                RectF::new((x + 42.0) * s, (y + 8.0) * s, (w - 56.0) * s, 19.0 * s),
                12.5 * s,
                true,
                t.text_primary,
                STRING_ALIGNMENT_NEAR,
                STRING_ALIGNMENT_CENTER,
            );
            c.draw_text(
                subtitle,
                RectF::new((x + 42.0) * s, (y + 28.0) * s, (w - 56.0) * s, 17.0 * s),
                11.0 * s,
                false,
                t.text_secondary,
                STRING_ALIGNMENT_NEAR,
                STRING_ALIGNMENT_CENTER,
            );
            self.hit_regions.push((rect, action, true));
            y += 62.0;
        }

        // Compact Ready-to-Install Summary Card
        let sum_y = y + 6.0;
        let sum_rect = RectF::new(x * s, sum_y * s, w * s, 72.0 * s);
        c.fill_rounded_rect(sum_rect, 9.0 * s, t.sidebar_bg);
        c.draw_rounded_rect(sum_rect, 9.0 * s, t.card_border, 1.0 * s);

        c.draw_text(
            "Ready to install",
            RectF::new((x + 14.0) * s, (sum_y + 10.0) * s, (w - 28.0) * s, 17.0 * s),
            11.5 * s,
            true,
            t.accent,
            STRING_ALIGNMENT_NEAR,
            STRING_ALIGNMENT_CENTER,
        );
        c.draw_text(
            &format!("Folder: {}", self.install_dir_text.trim()),
            RectF::new((x + 14.0) * s, (sum_y + 30.0) * s, (w - 28.0) * s, 16.0 * s),
            11.0 * s,
            false,
            t.text_secondary,
            STRING_ALIGNMENT_NEAR,
            STRING_ALIGNMENT_CENTER,
        );
        let mut tasks = Vec::new();
        if self.opt_start_menu {
            tasks.push("Start Menu");
        }
        if self.opt_desktop {
            tasks.push("Desktop");
        }
        if self.opt_startup {
            tasks.push("Auto-start");
        }
        let task_line = if tasks.is_empty() {
            "Options: Core files only".to_string()
        } else {
            format!("Options: {}", tasks.join(" \u{00B7} "))
        };
        c.draw_text(
            &task_line,
            RectF::new((x + 14.0) * s, (sum_y + 48.0) * s, (w - 28.0) * s, 16.0 * s),
            11.0 * s,
            false,
            t.text_muted,
            STRING_ALIGNMENT_NEAR,
            STRING_ALIGNMENT_CENTER,
        );
    }

    fn draw_progress(&mut self, c: &Canvas, s: f32, x: f32, w: f32, is_install: bool) {
        let t = self.theme;
        let (completed, status, err) = {
            let wk = self.worker.lock().unwrap();
            (wk.completed_steps, wk.status_text.clone(), wk.error.clone())
        };

        let title = if err.is_some() {
            if is_install {
                "Installation Failed"
            } else {
                "Uninstallation Failed"
            }
        } else if is_install {
            "Installing Batinfo..."
        } else {
            "Removing Batinfo..."
        };

        let subtitle = if err.is_some() {
            "An error occurred while applying changes."
        } else if is_install {
            "Please wait while Batinfo is installed on your computer."
        } else {
            "Please wait while Batinfo is removed from your computer."
        };
        self.draw_page_header(c, s, x, w, title, subtitle);

        // Progress bar
        let bar_y = 104.0;
        let pct = self.display_percent.clamp(0.0, 100.0);
        c.draw_text(
            &status,
            RectF::new(x * s, bar_y * s, (w - 52.0) * s, 18.0 * s),
            12.0 * s,
            true,
            t.text_primary,
            STRING_ALIGNMENT_NEAR,
            STRING_ALIGNMENT_CENTER,
        );
        c.draw_text(
            &format!("{}%", pct.round() as u32),
            RectF::new((x + w - 48.0) * s, bar_y * s, 48.0 * s, 18.0 * s),
            12.0 * s,
            true,
            if err.is_some() { t.danger } else { t.accent },
            STRING_ALIGNMENT_FAR,
            STRING_ALIGNMENT_CENTER,
        );

        let track = RectF::new(x * s, (bar_y + 24.0) * s, w * s, 10.0 * s);
        c.fill_rounded_rect(track, 5.0 * s, t.track_bg);
        let fill_w = (w * (pct / 100.0)).max(if pct > 0.0 { 10.0 } else { 0.0 });
        if fill_w > 0.0 {
            let fill_col = if err.is_some() { t.danger } else { t.accent };
            c.fill_rounded_rect(
                RectF::new(x * s, (bar_y + 24.0) * s, fill_w * s, 10.0 * s),
                5.0 * s,
                fill_col,
            );
        }

        // Step checklist card
        let list_y = 152.0;
        let steps: &[&str] = if is_install { &INSTALL_STEPS } else { &UNINSTALL_STEPS };
        let card_h = if err.is_some() { 116.0 } else { 194.0 };
        let card = RectF::new(x * s, list_y * s, w * s, card_h * s);
        c.fill_rounded_rect(card, 10.0 * s, t.card_bg);
        c.draw_rounded_rect(card, 10.0 * s, t.card_border, 1.0 * s);

        let row_h = (card_h - 20.0) / (steps.len() as f32);
        for (i, label) in steps.iter().enumerate() {
            let ry = list_y + 10.0 + (i as f32) * row_h;
            let cy = ry + row_h * 0.5;
            let cx = x + 22.0;

            if i < completed {
                c.fill_ellipse((cx - 7.0) * s, (cy - 7.0) * s, 14.0 * s, 14.0 * s, t.success);
                c.draw_checkmark(cx * s, cy * s, 7.5 * s, Argb::rgb(255, 255, 255), 1.6 * s);
                c.draw_text(
                    label,
                    RectF::new((x + 38.0) * s, ry * s, (w - 50.0) * s, row_h * s),
                    11.5 * s,
                    false,
                    t.text_primary,
                    STRING_ALIGNMENT_NEAR,
                    STRING_ALIGNMENT_CENTER,
                );
            } else if i == completed && err.is_none() {
                c.fill_ellipse((cx - 6.0) * s, (cy - 6.0) * s, 12.0 * s, 12.0 * s, t.accent);
                c.draw_text(
                    label,
                    RectF::new((x + 38.0) * s, ry * s, (w - 50.0) * s, row_h * s),
                    11.5 * s,
                    true,
                    t.accent,
                    STRING_ALIGNMENT_NEAR,
                    STRING_ALIGNMENT_CENTER,
                );
            } else {
                c.draw_ellipse(
                    (cx - 6.0) * s,
                    (cy - 6.0) * s,
                    12.0 * s,
                    12.0 * s,
                    t.card_border,
                    1.3 * s,
                );
                c.draw_text(
                    label,
                    RectF::new((x + 38.0) * s, ry * s, (w - 50.0) * s, row_h * s),
                    11.5 * s,
                    false,
                    t.text_muted,
                    STRING_ALIGNMENT_NEAR,
                    STRING_ALIGNMENT_CENTER,
                );
            }
        }

        // Error box + Retry button if failed
        if let Some(ref e) = err {
            let ey = list_y + card_h + 12.0;
            let ebox = RectF::new(x * s, ey * s, w * s, 82.0 * s);
            c.fill_rounded_rect(ebox, 8.0 * s, t.danger_soft);
            c.draw_rounded_rect(ebox, 8.0 * s, t.danger.with_alpha(120), 1.0 * s);
            c.draw_text_wrapped(
                e,
                RectF::new((x + 12.0) * s, (ey + 8.0) * s, (w - 110.0) * s, 66.0 * s),
                11.2 * s,
                false,
                t.danger,
                STRING_ALIGNMENT_NEAR,
                STRING_ALIGNMENT_CENTER,
            );
            let retry_rect = RectF::new(x + w - 88.0, ey + 23.0, 76.0, 34.0);
            self.draw_button(c, s, retry_rect, "Retry", true, false, true, HitAction::RetryWorker);
        }
    }

    fn draw_finish(&mut self, c: &Canvas, s: f32, x: f32, w: f32) {
        let t = self.theme;

        // Big green success emblem
        let cx = x + 26.0;
        let cy = 50.0;
        c.fill_ellipse((cx - 24.0) * s, (cy - 24.0) * s, 48.0 * s, 48.0 * s, t.success_soft);
        c.fill_ellipse((cx - 17.0) * s, (cy - 17.0) * s, 34.0 * s, 34.0 * s, t.success);
        c.draw_checkmark(cx * s, cy * s, 16.0 * s, Argb::rgb(255, 255, 255), 2.6 * s);

        c.draw_text(
            &format!("{APP_NAME} v{APP_VERSION} Installed"),
            RectF::new((x + 64.0) * s, 26.0 * s, (w - 64.0) * s, 28.0 * s),
            20.0 * s,
            true,
            t.text_primary,
            STRING_ALIGNMENT_NEAR,
            STRING_ALIGNMENT_CENTER,
        );
        c.draw_text(
            "Batinfo has been installed successfully and is ready to use.",
            RectF::new((x + 64.0) * s, 54.0 * s, (w - 64.0) * s, 20.0 * s),
            12.2 * s,
            false,
            t.text_secondary,
            STRING_ALIGNMENT_NEAR,
            STRING_ALIGNMENT_CENTER,
        );

        // Installed details card
        let dir_str = self
            .installed_exe
            .as_deref()
            .and_then(|p| p.parent())
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_else(|| self.install_dir_text.clone());

        let card_y = 104.0;
        let card = RectF::new(x * s, card_y * s, w * s, 88.0 * s);
        c.fill_rounded_rect(card, 10.0 * s, t.card_bg);
        c.draw_rounded_rect(card, 10.0 * s, t.card_border, 1.0 * s);

        c.draw_text(
            "Install Location",
            RectF::new((x + 16.0) * s, (card_y + 12.0) * s, (w - 130.0) * s, 18.0 * s),
            11.5 * s,
            true,
            t.text_muted,
            STRING_ALIGNMENT_NEAR,
            STRING_ALIGNMENT_CENTER,
        );
        c.draw_text(
            &dir_str,
            RectF::new((x + 16.0) * s, (card_y + 32.0) * s, (w - 130.0) * s, 20.0 * s),
            12.0 * s,
            false,
            t.text_primary,
            STRING_ALIGNMENT_NEAR,
            STRING_ALIGNMENT_CENTER,
        );
        c.draw_text(
            "Uninstall anytime via Windows Settings \u{2192} Installed Apps.",
            RectF::new((x + 16.0) * s, (card_y + 56.0) * s, (w - 32.0) * s, 18.0 * s),
            11.0 * s,
            false,
            t.text_secondary,
            STRING_ALIGNMENT_NEAR,
            STRING_ALIGNMENT_CENTER,
        );

        let open_btn = RectF::new(x + w - 106.0, card_y + 16.0, 92.0, 30.0);
        self.draw_button(c, s, open_btn, "Open folder", false, false, true, HitAction::OpenInstalledFolder);

        // Launch after exit checkbox
        let chk_y = 212.0;
        let chk_rect = RectF::new(x, chk_y, w, 46.0);
        let hov = self.is_hovered(chk_rect);
        c.fill_rounded_rect(
            RectF::new(chk_rect.x * s, chk_rect.y * s, chk_rect.width * s, chk_rect.height * s),
            9.0 * s,
            if hov { t.card_hover_bg } else { t.card_bg },
        );
        c.draw_rounded_rect(
            RectF::new(chk_rect.x * s, chk_rect.y * s, chk_rect.width * s, chk_rect.height * s),
            9.0 * s,
            if self.opt_launch_after { t.accent } else { t.card_border },
            1.0 * s,
        );
        self.draw_checkbox_glyph(c, s, x + 14.0, chk_y + 14.0, self.opt_launch_after);
        c.draw_text(
            "Launch Batinfo now",
            RectF::new((x + 42.0) * s, chk_y * s, (w - 56.0) * s, 46.0 * s),
            13.0 * s,
            true,
            t.text_primary,
            STRING_ALIGNMENT_NEAR,
            STRING_ALIGNMENT_CENTER,
        );
        self.hit_regions
            .push((chk_rect, HitAction::ToggleLaunchAfter, true));

        // Quick usage tip
        c.draw_text_wrapped(
            "Tip: Left-click the Batinfo icon in your system tray to view battery levels or pin live percentages to your taskbar.",
            RectF::new(x * s, 278.0 * s, w * s, 44.0 * s),
            11.5 * s,
            false,
            t.text_muted,
            STRING_ALIGNMENT_NEAR,
            STRING_ALIGNMENT_NEAR,
        );
    }

    fn draw_uninstall_confirm(&mut self, c: &Canvas, s: f32, x: f32, w: f32) {
        let t = self.theme;
        self.draw_page_header(
            c,
            s,
            x,
            w,
            &format!("Uninstall {APP_NAME}"),
            "Remove Batinfo, its shortcuts, and its Windows startup entry from this computer.",
        );

        let card_y = 104.0;
        let card = RectF::new(x * s, card_y * s, w * s, 82.0 * s);
        c.fill_rounded_rect(card, 10.0 * s, t.card_bg);
        c.draw_rounded_rect(card, 10.0 * s, t.card_border, 1.0 * s);

        c.draw_text(
            "Installed Location",
            RectF::new((x + 16.0) * s, (card_y + 14.0) * s, (w - 32.0) * s, 18.0 * s),
            11.5 * s,
            true,
            t.text_muted,
            STRING_ALIGNMENT_NEAR,
            STRING_ALIGNMENT_CENTER,
        );
        c.draw_text(
            &self.uninstall_dir.to_string_lossy(),
            RectF::new((x + 16.0) * s, (card_y + 34.0) * s, (w - 32.0) * s, 20.0 * s),
            12.2 * s,
            false,
            t.text_primary,
            STRING_ALIGNMENT_NEAR,
            STRING_ALIGNMENT_CENTER,
        );
        c.draw_text(
            "Only Batinfo program files will be removed; other files in custom folders are untouched.",
            RectF::new((x + 16.0) * s, (card_y + 56.0) * s, (w - 32.0) * s, 18.0 * s),
            10.8 * s,
            false,
            t.text_secondary,
            STRING_ALIGNMENT_NEAR,
            STRING_ALIGNMENT_CENTER,
        );

        let opt_y = 204.0;
        let opt_rect = RectF::new(x, opt_y, w, 62.0);
        let enabled = self.uninstall_data_exists;
        let hov = enabled && self.is_hovered(opt_rect);
        c.fill_rounded_rect(
            RectF::new(opt_rect.x * s, opt_rect.y * s, opt_rect.width * s, opt_rect.height * s),
            9.0 * s,
            if hov { t.card_hover_bg } else { t.card_bg },
        );
        c.draw_rounded_rect(
            RectF::new(opt_rect.x * s, opt_rect.y * s, opt_rect.width * s, opt_rect.height * s),
            9.0 * s,
            if self.opt_remove_data { t.danger } else { t.card_border },
            1.0 * s,
        );
        self.draw_checkbox_glyph(c, s, x + 14.0, opt_y + 22.0, self.opt_remove_data && enabled);
        c.draw_text(
            "Also delete saved settings & device history",
            RectF::new((x + 42.0) * s, (opt_y + 10.0) * s, (w - 56.0) * s, 19.0 * s),
            12.5 * s,
            true,
            if enabled { t.text_primary } else { t.text_muted },
            STRING_ALIGNMENT_NEAR,
            STRING_ALIGNMENT_CENTER,
        );
        let sub_data = if enabled {
            format!("Removes {}", ops::data_dir().display())
        } else {
            "No saved settings folder found.".to_string()
        };
        c.draw_text(
            &sub_data,
            RectF::new((x + 42.0) * s, (opt_y + 32.0) * s, (w - 56.0) * s, 18.0 * s),
            11.0 * s,
            false,
            t.text_secondary,
            STRING_ALIGNMENT_NEAR,
            STRING_ALIGNMENT_CENTER,
        );
        if enabled {
            self.hit_regions
                .push((opt_rect, HitAction::ToggleRemoveData, true));
        }

        c.draw_text(
            "Click Uninstall to remove Batinfo from your computer.",
            RectF::new(x * s, 300.0 * s, w * s, 22.0 * s),
            12.0 * s,
            false,
            t.text_muted,
            STRING_ALIGNMENT_NEAR,
            STRING_ALIGNMENT_CENTER,
        );
    }

    fn draw_uninstall_done(&self, c: &Canvas, s: f32, x: f32, w: f32) {
        let t = self.theme;
        let cx = x + 26.0;
        let cy = 54.0;
        c.fill_ellipse((cx - 24.0) * s, (cy - 24.0) * s, 48.0 * s, 48.0 * s, t.success_soft);
        c.fill_ellipse((cx - 17.0) * s, (cy - 17.0) * s, 34.0 * s, 34.0 * s, t.success);
        c.draw_checkmark(cx * s, cy * s, 16.0 * s, Argb::rgb(255, 255, 255), 2.6 * s);

        c.draw_text(
            &format!("{APP_NAME} Uninstalled"),
            RectF::new((x + 64.0) * s, 30.0 * s, (w - 64.0) * s, 28.0 * s),
            20.0 * s,
            true,
            t.text_primary,
            STRING_ALIGNMENT_NEAR,
            STRING_ALIGNMENT_CENTER,
        );
        c.draw_text(
            "Batinfo has been cleanly removed from your computer.",
            RectF::new((x + 64.0) * s, 58.0 * s, (w - 64.0) * s, 20.0 * s),
            12.2 * s,
            false,
            t.text_secondary,
            STRING_ALIGNMENT_NEAR,
            STRING_ALIGNMENT_CENTER,
        );

        let note_y = 114.0;
        let card = RectF::new(x * s, note_y * s, w * s, 84.0 * s);
        c.fill_rounded_rect(card, 10.0 * s, t.card_bg);
        c.draw_rounded_rect(card, 10.0 * s, t.card_border, 1.0 * s);

        let detail = if self.opt_remove_data {
            "Program files, shortcuts, startup entry, Installed Apps registration, and saved user settings have all been removed."
        } else {
            "Program files, shortcuts, startup entry, and Installed Apps registration have been removed. Your saved settings were preserved in case you reinstall later."
        };
        c.draw_text_wrapped(
            detail,
            RectF::new((x + 16.0) * s, (note_y + 14.0) * s, (w - 32.0) * s, 56.0 * s),
            12.0 * s,
            false,
            t.text_secondary,
            STRING_ALIGNMENT_NEAR,
            STRING_ALIGNMENT_CENTER,
        );
    }

    fn draw_footer(&mut self, c: &Canvas, s: f32, w: f32, footer_y: f32) {
        let btn_h = 34.0;
        let btn_y = footer_y + (FOOTER_H - btn_h) * 0.5;
        let right_margin = 24.0;

        let show_back = matches!(
            self.page,
            WizardPage::License | WizardPage::Location | WizardPage::Options
        ) || (self.page == WizardPage::Installing && !self.is_busy());

        let show_cancel = !matches!(self.page, WizardPage::Finish | WizardPage::UninstallDone);
        let cancel_enabled = !self.is_busy();

        let (primary_label, primary_danger, show_primary) = match self.page {
            WizardPage::Welcome | WizardPage::License | WizardPage::Location => ("Next", false, true),
            WizardPage::Options => ("Install", false, true),
            WizardPage::Installing | WizardPage::Uninstalling => ("Installing...", false, false),
            WizardPage::Finish => ("Finish", false, true),
            WizardPage::UninstallConfirm => ("Uninstall", true, true),
            WizardPage::UninstallDone => ("Close", false, true),
        };

        let mut rx = w - right_margin;

        if show_cancel {
            let cw = 84.0;
            rx -= cw;
            let cancel_rect = RectF::new(rx, btn_y, cw, btn_h);
            self.draw_button(c, s, cancel_rect, "Cancel", false, false, cancel_enabled, HitAction::Cancel);
            rx -= 10.0;
        }

        if show_primary {
            let pw = if primary_label.len() > 7 { 104.0 } else { 96.0 };
            rx -= pw;
            let p_rect = RectF::new(rx, btn_y, pw, btn_h);
            let enabled = self.primary_enabled();
            self.draw_button(c, s, p_rect, primary_label, true, primary_danger, enabled, HitAction::Primary);
            rx -= 10.0;
        }

        if show_back {
            let bw = 84.0;
            rx -= bw;
            let back_rect = RectF::new(rx, btn_y, bw, btn_h);
            self.draw_button(c, s, back_rect, "Back", false, false, true, HitAction::Back);
        }
    }

    fn draw_checkbox_glyph(&self, c: &Canvas, s: f32, x: f32, y: f32, checked: bool) {
        let t = self.theme;
        let sz = 18.0;
        let r = RectF::new(x * s, y * s, sz * s, sz * s);
        if checked {
            c.fill_rounded_rect(r, 4.5 * s, t.accent);
            c.draw_checkmark((x + sz * 0.5) * s, (y + sz * 0.5) * s, 9.5 * s, t.accent_text, 1.9 * s);
        } else {
            c.fill_rounded_rect(r, 4.5 * s, t.input_bg);
            c.draw_rounded_rect(r, 4.5 * s, t.card_border, 1.4 * s);
        }
    }

    fn draw_button(
        &mut self,
        c: &Canvas,
        s: f32,
        rect: RectF,
        label: &str,
        primary: bool,
        danger: bool,
        enabled: bool,
        action: HitAction,
    ) {
        let t = self.theme;
        let hovered = enabled && self.is_hovered(rect);
        let pressed = enabled && self.pressed_action == Some(action);

        let (bg, border, fg) = if !enabled {
            (t.disabled_bg, t.divider, t.disabled_text)
        } else if primary && danger {
            let col = if pressed || hovered { t.danger_hover } else { t.danger };
            (col, col, t.accent_text)
        } else if primary {
            let col = if pressed || hovered { t.accent_hover } else { t.accent };
            (col, col, t.accent_text)
        } else {
            let col = if pressed || hovered {
                t.button_hover_bg
            } else {
                t.button_bg
            };
            (col, t.button_border, t.text_primary)
        };

        let sr = RectF::new(rect.x * s, rect.y * s, rect.width * s, rect.height * s);
        c.fill_rounded_rect(sr, 7.0 * s, bg);
        if !primary || !enabled {
            c.draw_rounded_rect(sr, 7.0 * s, border, 1.0 * s);
        }
        c.draw_text(
            label,
            sr,
            12.5 * s,
            primary,
            fg,
            STRING_ALIGNMENT_CENTER,
            STRING_ALIGNMENT_CENTER,
        );

        self.hit_regions.push((rect, action, enabled));
    }

    fn is_hovered(&self, rect: RectF) -> bool {
        self.hover_pos
            .map(|(hx, hy)| rect.contains(hx, hy))
            .unwrap_or(false)
    }

    fn scroll_license_by(&mut self, delta: f32) {
        if self.page != WizardPage::License || self.license_max_scroll <= 0.0 {
            return;
        }
        let next = (self.license_scroll + delta).clamp(0.0, self.license_max_scroll);
        if (next - self.license_scroll).abs() > 0.1 {
            self.license_scroll = next;
            self.invalidate();
        }
    }
}

pub fn run_wizard(cli: &CliArgs) {
    let hinst = unsafe { win32::GetModuleHandleW(std::ptr::null()) };
    let class_name = win32::to_wide(WIZARD_CLASS);

    let icon_big = win32::load_hicon_from_ico(EMBEDDED_ICO, 32);
    let icon_small = win32::load_hicon_from_ico(EMBEDDED_ICO, 16);
    let icon_sidebar = win32::load_hicon_from_ico(EMBEDDED_ICO, 48);

    let wc = WndClassExW {
        cbSize: std::mem::size_of::<WndClassExW>() as u32,
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: Some(wizard_wnd_proc),
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: hinst,
        hIcon: icon_big,
        hCursor: unsafe { win32::LoadCursorW(std::ptr::null_mut(), IDC_ARROW) },
        hbrBackground: std::ptr::null_mut(),
        lpszMenuName: std::ptr::null(),
        lpszClassName: class_name.as_ptr(),
        hIconSm: icon_small,
    };
    unsafe {
        win32::RegisterClassExW(&wc);
    }

    let mode = if cli.uninstall {
        WizardMode::Uninstall
    } else {
        WizardMode::Install
    };

    let title_str = match mode {
        WizardMode::Install => format!("{APP_NAME} v{APP_VERSION} Setup"),
        WizardMode::Uninstall => format!("Uninstall {APP_NAME}"),
    };
    let title = win32::to_wide(&title_str);

    let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_CLIPCHILDREN;

    // Create initially at logical size, then adjust with exact window DPI
    let hwnd = unsafe {
        win32::CreateWindowExW(
            0,
            class_name.as_ptr(),
            title.as_ptr(),
            style,
            100,
            100,
            LOGICAL_W as i32,
            LOGICAL_H as i32,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            hinst,
            std::ptr::null_mut(),
        )
    };
    if hwnd.is_null() {
        return;
    }

    let dpi = win32::get_dpi_for_window(hwnd);
    let scale = (dpi as f32 / 96.0).max(1.0);
    let mut rc = Rect {
        left: 0,
        top: 0,
        right: (LOGICAL_W * scale).round() as i32,
        bottom: (LOGICAL_H * scale).round() as i32,
    };
    win32::adjust_window_rect_for_dpi(&mut rc, style, 0, dpi);
    let win_w = rc.right - rc.left;
    let win_h = rc.bottom - rc.top;
    let sx = unsafe { win32::GetSystemMetrics(SM_CXSCREEN) };
    let sy = unsafe { win32::GetSystemMetrics(SM_CYSCREEN) };
    let x = ((sx - win_w) / 2).max(20);
    let y = ((sy - win_h) / 2).max(20);
    unsafe {
        win32::MoveWindow(hwnd, x, y, win_w, win_h, 0);
    }

    if !icon_big.is_null() {
        unsafe {
            win32::SendMessageW(hwnd, WM_SETICON, ICON_BIG, icon_big as isize);
        }
    }
    if !icon_small.is_null() {
        unsafe {
            win32::SendMessageW(hwnd, WM_SETICON, ICON_SMALL, icon_small as isize);
        }
    }

    let theme = ThemePalette::current();
    win32::apply_modern_window_style(
        hwnd,
        theme.is_dark,
        theme.window_bg.to_bgr(),
        theme.text_primary.to_bgr(),
        theme.divider.to_bgr(),
    );

    let existing = ops::detect_existing_install();
    let initial_dir = cli
        .custom_dir
        .clone()
        .or_else(|| existing.as_ref().map(|e| e.location.clone()))
        .unwrap_or_else(ops::default_install_dir);

    let uninstall_dir = ops::resolve_uninstall_dir();
    let data_exists = ops::data_dir().exists();

    // Create native EDIT control for Destination Folder page (hidden until Step 3)
    let edit_cls = win32::to_wide("EDIT");
    let edit_text = win32::to_wide(&initial_dir.to_string_lossy());
    let path_edit = unsafe {
        win32::CreateWindowExW(
            0,
            edit_cls.as_ptr(),
            edit_text.as_ptr(),
            WS_CHILD | WS_TABSTOP | ES_AUTOHSCROLL,
            0,
            0,
            200,
            20,
            hwnd,
            ID_PATH_EDIT as Hmenu,
            hinst,
            std::ptr::null_mut(),
        )
    };

    let face = win32::to_wide("Segoe UI");
    let edit_font = unsafe {
        win32::CreateFontW(
            -(14.0 * scale).round() as i32,
            0,
            0,
            0,
            400,
            0,
            0,
            0,
            1,
            0,
            0,
            5,
            0,
            face.as_ptr(),
        )
    };
    if !path_edit.is_null() && !edit_font.is_null() {
        unsafe {
            win32::SendMessageW(path_edit, WM_SETFONT, edit_font as usize, 1);
        }
    }

    let edit_bg_brush = unsafe { win32::CreateSolidBrush(theme.input_bg.to_bgr()) };

    let start_page = match mode {
        WizardMode::Install => WizardPage::Welcome,
        WizardMode::Uninstall => WizardPage::UninstallConfirm,
    };

    let state = Box::new(WizardState {
        hwnd,
        mode,
        page: start_page,
        theme,
        dpi,
        path_edit,
        edit_font,
        edit_bg_brush,
        suppress_edit_change: false,
        icon_big,
        icon_small,
        icon_sidebar,
        existing,
        install_dir_text: initial_dir.to_string_lossy().into_owned(),
        license_accepted: false,
        opt_start_menu: true,
        opt_desktop: cli.desktop,
        opt_startup: cli.startup,
        opt_launch_after: cli.launch,
        uninstall_dir,
        uninstall_data_exists: data_exists,
        opt_remove_data: cli.remove_data && data_exists,
        uninstall_succeeded: false,
        license_scroll: 0.0,
        license_max_scroll: 0.0,
        dragging_scrollbar: false,
        drag_scroll_offset: 0.0,
        scrollbar_track: RectF::default(),
        scrollbar_thumb: RectF::default(),
        worker: Arc::new(Mutex::new(WorkerShared::default())),
        display_percent: 0.0,
        installed_exe: None,
        hover_pos: None,
        pressed_action: None,
        tracking_mouse: false,
        hit_regions: Vec::new(),
    });
    state.position_path_edit();

    let raw_ptr = Box::into_raw(state);
    unsafe {
        win32::SetWindowLongPtrW(hwnd, GWLP_USERDATA, raw_ptr as isize);
        win32::ShowWindow(hwnd, SW_SHOW);
        win32::UpdateWindow(hwnd);
    }

    let mut msg = Msg::default();
    while unsafe { win32::GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) } > 0 {
        // Intercept Enter/Escape even when the child EDIT box has focus
        if msg.message == WM_KEYDOWN && (msg.wParam == VK_RETURN || msg.wParam == VK_ESCAPE) {
            unsafe {
                win32::SendMessageW(hwnd, WM_KEYDOWN, msg.wParam, msg.lParam);
            }
            continue;
        }
        unsafe {
            win32::TranslateMessage(&msg);
            win32::DispatchMessageW(&msg);
        }
    }
}

fn loword_signed(lparam: isize) -> f32 {
    (lparam as u32 & 0xFFFF) as i16 as f32
}

fn hiword_signed(lparam: isize) -> f32 {
    ((lparam as u32 >> 16) & 0xFFFF) as i16 as f32
}

unsafe extern "system" fn wizard_wnd_proc(
    hwnd: Hwnd,
    msg: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    let ptr = unsafe { win32::GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *mut WizardState;
    if ptr.is_null() {
        return unsafe { win32::DefWindowProcW(hwnd, msg, wparam, lparam) };
    }
    let st = unsafe { &mut *ptr };

    match msg {
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            st.paint();
            0
        }
        WM_CTLCOLOREDIT => {
            let hdc = wparam as win32::Hdc;
            unsafe {
                win32::SetTextColor(hdc, st.theme.text_primary.to_bgr());
                win32::SetBkColor(hdc, st.theme.input_bg.to_bgr());
                win32::SetBkMode(hdc, OPAQUE);
            }
            st.edit_bg_brush as isize
        }
        WM_COMMAND => {
            let id = wparam & 0xFFFF;
            let code = ((wparam >> 16) & 0xFFFF) as u16;
            if id == ID_PATH_EDIT && code == EN_CHANGE && !st.suppress_edit_change {
                st.install_dir_text = win32::get_window_text(st.path_edit);
                st.invalidate();
            }
            0
        }
        WM_SETTINGCHANGE => {
            st.refresh_theme();
            0
        }
        WM_TIMER => {
            if wparam == TIMER_ANIM {
                st.on_worker_tick();
            }
            0
        }
        WM_APP_WORKER_UPDATE => {
            st.on_worker_tick();
            0
        }
        WM_MOUSEMOVE => {
            if !st.tracking_mouse {
                let mut tme = TrackMouseEvent {
                    cbSize: std::mem::size_of::<TrackMouseEvent>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                unsafe {
                    win32::TrackMouseEvent(&mut tme);
                }
                st.tracking_mouse = true;
            }
            let s = st.scale();
            let lx = loword_signed(lparam) / s;
            let ly = hiword_signed(lparam) / s;
            st.hover_pos = Some((lx, ly));

            if st.dragging_scrollbar && st.license_max_scroll > 0.0 {
                let track = st.scrollbar_track;
                let thumb_h = st.scrollbar_thumb.height;
                let usable = (track.height - thumb_h).max(1.0);
                let top = (ly - st.drag_scroll_offset - track.y).clamp(0.0, usable);
                st.license_scroll = (top / usable) * st.license_max_scroll;
            }

            st.invalidate();
            0
        }
        WM_MOUSELEAVE => {
            st.tracking_mouse = false;
            st.hover_pos = None;
            st.invalidate();
            0
        }
        WM_SETCURSOR => {
            if (lparam & 0xFFFF) as isize == win32::HTCLIENT {
                let is_hand = st
                    .hover_pos
                    .and_then(|(lx, ly)| st.hit_test(lx, ly))
                    .map(|(_, enabled)| enabled)
                    .unwrap_or(false)
                    || st.dragging_scrollbar;
                let cur = unsafe {
                    win32::LoadCursorW(
                        std::ptr::null_mut(),
                        if is_hand { IDC_HAND } else { IDC_ARROW },
                    )
                };
                unsafe {
                    win32::SetCursor(cur);
                }
                return 1;
            }
            unsafe { win32::DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        WM_LBUTTONDOWN => {
            let s = st.scale();
            let lx = loword_signed(lparam) / s;
            let ly = hiword_signed(lparam) / s;

            if st.page == WizardPage::License && st.scrollbar_track.contains(lx, ly) && st.license_max_scroll > 0.0 {
                if st.scrollbar_thumb.contains(lx, ly) {
                    st.dragging_scrollbar = true;
                    st.drag_scroll_offset = ly - st.scrollbar_thumb.y;
                } else {
                    let track = st.scrollbar_track;
                    let thumb_h = st.scrollbar_thumb.height;
                    let usable = (track.height - thumb_h).max(1.0);
                    let top = (ly - thumb_h * 0.5 - track.y).clamp(0.0, usable);
                    st.license_scroll = (top / usable) * st.license_max_scroll;
                    st.dragging_scrollbar = true;
                    st.drag_scroll_offset = thumb_h * 0.5;
                }
                unsafe {
                    win32::SetCapture(hwnd);
                }
                st.invalidate();
                return 0;
            }

            if let Some((action, enabled)) = st.hit_test(lx, ly) {
                if enabled {
                    st.pressed_action = Some(action);
                    unsafe {
                        win32::SetCapture(hwnd);
                    }
                    st.invalidate();
                }
            }
            0
        }
        WM_LBUTTONUP => {
            let s = st.scale();
            let lx = loword_signed(lparam) / s;
            let ly = hiword_signed(lparam) / s;

            if st.dragging_scrollbar {
                st.dragging_scrollbar = false;
                unsafe {
                    win32::ReleaseCapture();
                }
                st.invalidate();
                return 0;
            }

            if let Some(pressed) = st.pressed_action.take() {
                unsafe {
                    win32::ReleaseCapture();
                }
                if let Some((action, enabled)) = st.hit_test(lx, ly) {
                    if enabled && action == pressed {
                        st.handle_action(action);
                        return 0;
                    }
                }
                st.invalidate();
            }
            0
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam >> 16) as u16) as i16 as f32;
            if st.page == WizardPage::License {
                st.scroll_license_by(-(delta / 120.0) * 36.0);
            }
            0
        }
        WM_KEYDOWN => {
            match wparam {
                VK_RETURN => {
                    if st.primary_enabled() {
                        st.handle_action(HitAction::Primary);
                    }
                }
                VK_ESCAPE => {
                    st.request_close();
                }
                VK_DOWN => st.scroll_license_by(28.0),
                VK_UP => st.scroll_license_by(-28.0),
                VK_NEXT => st.scroll_license_by(120.0),
                VK_PRIOR => st.scroll_license_by(-120.0),
                _ => {}
            }
            0
        }
        WM_CLOSE => {
            st.request_close();
            0
        }
        WM_DESTROY => {
            unsafe {
                win32::KillTimer(hwnd, TIMER_ANIM);
                win32::SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            }
            let boxed = unsafe { Box::from_raw(ptr) };
            unsafe {
                if !boxed.edit_font.is_null() {
                    win32::DeleteObject(boxed.edit_font);
                }
                if !boxed.edit_bg_brush.is_null() {
                    win32::DeleteObject(boxed.edit_bg_brush);
                }
                if !boxed.icon_big.is_null() {
                    win32::DestroyIcon(boxed.icon_big);
                }
                if !boxed.icon_small.is_null() {
                    win32::DestroyIcon(boxed.icon_small);
                }
                if !boxed.icon_sidebar.is_null() {
                    win32::DestroyIcon(boxed.icon_sidebar);
                }
                if boxed.uninstall_succeeded {
                    ops::schedule_self_delete(&boxed.uninstall_dir);
                }
                win32::PostQuitMessage(0);
            }
            0
        }
        _ => unsafe { win32::DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}
