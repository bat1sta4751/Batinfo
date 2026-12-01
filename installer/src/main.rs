#![windows_subsystem = "windows"]
#![allow(non_snake_case, non_camel_case_types, dead_code)]

use std::ffi::c_void;
use std::fs;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;
use std::time::Duration;

const APP_NAME: &str = "Batinfo";
const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
const TRAY_HOST_CLASS: &str = "BatinfoTrayHostClass";

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const UNINSTALL_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Batinfo";

const EMBEDDED_EXE: &[u8] = include_bytes!("../../target/release/Batinfo.exe");
const EMBEDDED_ICO: &[u8] = include_bytes!("../../assets/batinfo.ico");

type Handle = *mut c_void;
type Hwnd = *mut c_void;
type Hinstance = *mut c_void;
type Hmenu = *mut c_void;
type Hbrush = *mut c_void;
type Hfont = *mut c_void;

const HKEY_CURRENT_USER: Handle = 0x8000_0001usize as Handle;
const KEY_WRITE: u32 = 0x20006;
const REG_SZ: u32 = 1;
const REG_DWORD: u32 = 4;

const WS_OVERLAPPED: u32 = 0x0000_0000;
const WS_CAPTION: u32 = 0x00C0_0000;
const WS_SYSMENU: u32 = 0x0008_0000;
const WS_MINIMIZEBOX: u32 = 0x0002_0000;
const WS_VISIBLE: u32 = 0x1000_0000;
const WS_CHILD: u32 = 0x4000_0000;
const WS_TABSTOP: u32 = 0x0001_0000;
const BS_AUTOCHECKBOX: u32 = 0x0003;
const BS_DEFPUSHBUTTON: u32 = 0x0001;
const BS_PUSHBUTTON: u32 = 0x0000;
const BM_GETCHECK: u32 = 0x00F0;
const BM_SETCHECK: u32 = 0x00F1;
const BST_CHECKED: usize = 1;

const WM_DESTROY: u32 = 0x0002;
const WM_CLOSE: u32 = 0x0010;
const WM_SETFONT: u32 = 0x0030;
const WM_COMMAND: u32 = 0x0111;

const SW_SHOW: i32 = 5;
const IDC_ARROW: *const u16 = 32512 as *const u16;
const SM_CXSCREEN: i32 = 0;
const SM_CYSCREEN: i32 = 1;

const MB_OK: u32 = 0x0000_0000;
const MB_YESNO: u32 = 0x0000_0004;
const MB_ICONERROR: u32 = 0x0000_0010;
const MB_ICONQUESTION: u32 = 0x0000_0020;
const MB_ICONINFORMATION: u32 = 0x0000_0040;
const MB_DEFBUTTON2: u32 = 0x0000_0100;
const IDYES: i32 = 6;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

const ID_CHK_STARTMENU: usize = 101;
const ID_CHK_DESKTOP: usize = 102;
const ID_CHK_STARTUP: usize = 103;
const ID_CHK_LAUNCH: usize = 104;
const ID_BTN_INSTALL: usize = 201;
const ID_BTN_CANCEL: usize = 202;

#[repr(C)]
#[derive(Clone, Copy)]
struct Guid {
    data1: u32,
    data2: u16,
    data3: u16,
    data4: [u8; 8],
}

const CLSID_SHELL_LINK: Guid = Guid {
    data1: 0x00021401,
    data2: 0x0000,
    data3: 0x0000,
    data4: [0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46],
};
const IID_ISHELL_LINK_W: Guid = Guid {
    data1: 0x000214F9,
    data2: 0x0000,
    data3: 0x0000,
    data4: [0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46],
};
const IID_IPERSIST_FILE: Guid = Guid {
    data1: 0x0000010B,
    data2: 0x0000,
    data3: 0x0000,
    data4: [0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46],
};

#[repr(C)]
struct WndClassExW {
    cbSize: u32,
    style: u32,
    lpfnWndProc: Option<unsafe extern "system" fn(Hwnd, u32, usize, isize) -> isize>,
    cbClsExtra: i32,
    cbWndExtra: i32,
    hInstance: Hinstance,
    hIcon: Handle,
    hCursor: Handle,
    hbrBackground: Hbrush,
    lpszMenuName: *const u16,
    lpszClassName: *const u16,
    hIconSm: Handle,
}

#[repr(C)]
#[derive(Default)]
struct Msg {
    hwnd: Hwnd,
    message: u32,
    wParam: usize,
    lParam: isize,
    time: u32,
    pt_x: i32,
    pt_y: i32,
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleHandleW(lpModuleName: *const u16) -> Hinstance;
}

#[link(name = "user32")]
unsafe extern "system" {
    fn RegisterClassExW(lpwcx: *const WndClassExW) -> u16;
    fn CreateWindowExW(
        dwExStyle: u32,
        lpClassName: *const u16,
        lpWindowName: *const u16,
        dwStyle: u32,
        x: i32,
        y: i32,
        nWidth: i32,
        nHeight: i32,
        hWndParent: Hwnd,
        hMenu: Hmenu,
        hInstance: Hinstance,
        lpParam: *mut c_void,
    ) -> Hwnd;
    fn DestroyWindow(hWnd: Hwnd) -> i32;
    fn DefWindowProcW(hWnd: Hwnd, msg: u32, wParam: usize, lParam: isize) -> isize;
    fn GetMessageW(lpMsg: *mut Msg, hWnd: Hwnd, wMsgFilterMin: u32, wMsgFilterMax: u32) -> i32;
    fn TranslateMessage(lpMsg: *const Msg) -> i32;
    fn DispatchMessageW(lpMsg: *const Msg) -> isize;
    fn IsDialogMessageW(hDlg: Hwnd, lpMsg: *const Msg) -> i32;
    fn PostQuitMessage(nExitCode: i32);
    fn ShowWindow(hWnd: Hwnd, nCmdShow: i32) -> i32;
    fn LoadCursorW(hInstance: Hinstance, lpCursorName: *const u16) -> Handle;
    fn GetSystemMetrics(nIndex: i32) -> i32;
    fn SendMessageW(hWnd: Hwnd, msg: u32, wParam: usize, lParam: isize) -> isize;
    fn GetDlgItem(hDlg: Hwnd, nIDDlgItem: i32) -> Hwnd;
    fn MessageBoxW(hWnd: Hwnd, lpText: *const u16, lpCaption: *const u16, uType: u32) -> i32;
    fn FindWindowW(lpClassName: *const u16, lpWindowName: *const u16) -> Hwnd;
    fn PostMessageW(hWnd: Hwnd, msg: u32, wParam: usize, lParam: isize) -> i32;
    fn SetWindowLongPtrW(hWnd: Hwnd, nIndex: i32, dwNewLong: isize) -> isize;
    fn GetWindowLongPtrW(hWnd: Hwnd, nIndex: i32) -> isize;
}

#[link(name = "gdi32")]
unsafe extern "system" {
    fn CreateFontW(
        cHeight: i32,
        cWidth: i32,
        cEscapement: i32,
        cOrientation: i32,
        cWeight: i32,
        bItalic: u32,
        bUnderline: u32,
        bStrikeOut: u32,
        iCharSet: u32,
        iOutPrecision: u32,
        iClipPrecision: u32,
        iQuality: u32,
        iPitchAndFamily: u32,
        pszFaceName: *const u16,
    ) -> Hfont;
    fn DeleteObject(ho: *mut c_void) -> i32;
}

#[link(name = "advapi32")]
unsafe extern "system" {
    fn RegCreateKeyExW(
        hKey: Handle,
        lpSubKey: *const u16,
        reserved: u32,
        lpClass: *const u16,
        dwOptions: u32,
        samDesired: u32,
        lpSecurityAttributes: *mut c_void,
        phkResult: *mut Handle,
        lpdwDisposition: *mut u32,
    ) -> i32;
    fn RegOpenKeyExW(
        hKey: Handle,
        lpSubKey: *const u16,
        ulOptions: u32,
        samDesired: u32,
        phkResult: *mut Handle,
    ) -> i32;
    fn RegSetValueExW(
        hKey: Handle,
        lpValueName: *const u16,
        reserved: u32,
        dwType: u32,
        lpData: *const u8,
        cbData: u32,
    ) -> i32;
    fn RegDeleteValueW(hKey: Handle, lpValueName: *const u16) -> i32;
    fn RegDeleteKeyW(hKey: Handle, lpSubKey: *const u16) -> i32;
    fn RegCloseKey(hKey: Handle) -> i32;
}

#[link(name = "ole32")]
unsafe extern "system" {
    fn CoInitializeEx(pvReserved: *mut c_void, dwCoInit: u32) -> i32;
    fn CoUninitialize();
    fn CoCreateInstance(
        rclsid: *const Guid,
        pUnkOuter: *mut c_void,
        dwClsContext: u32,
        riid: *const Guid,
        ppv: *mut *mut c_void,
    ) -> i32;
}

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn msgbox(owner: Hwnd, title: &str, body: &str, flags: u32) -> i32 {
    let wt = to_wide(title);
    let wb = to_wide(body);
    unsafe { MessageBoxW(owner, wb.as_ptr(), wt.as_ptr(), flags) }
}

fn install_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Users\Public"));
    base.join("Programs").join(APP_NAME)
}

fn data_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Users\Public"));
    base.join(APP_NAME)
}

fn start_menu_shortcut_path() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|p| {
        PathBuf::from(p)
            .join("Microsoft")
            .join("Windows")
            .join("Start Menu")
            .join("Programs")
            .join("Batinfo.lnk")
    })
}

fn desktop_shortcut_path() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE").map(|p| PathBuf::from(p).join("Desktop").join("Batinfo.lnk"))
}

fn stop_running_batinfo() {
    let cls = to_wide(TRAY_HOST_CLASS);
    for _ in 0..10 {
        let hwnd = unsafe { FindWindowW(cls.as_ptr(), std::ptr::null()) };
        if hwnd.is_null() {
            break;
        }
        unsafe {
            PostMessageW(hwnd, WM_CLOSE, 0, 0);
        }
        thread::sleep(Duration::from_millis(150));
    }
    thread::sleep(Duration::from_millis(150));
}

fn create_shortcut(lnk_path: &Path, target_exe: &Path, icon_path: &Path, description: &str) -> bool {
    unsafe {
        let hr_init = CoInitializeEx(std::ptr::null_mut(), 2); // COINIT_APARTMENTTHREADED
        let should_uninit = hr_init == 0 || hr_init == 1;

        let mut shell_link: *mut c_void = std::ptr::null_mut();
        let hr = CoCreateInstance(
            &CLSID_SHELL_LINK,
            std::ptr::null_mut(),
            1, // CLSCTX_INPROC_SERVER
            &IID_ISHELL_LINK_W,
            &mut shell_link,
        );
        if hr < 0 || shell_link.is_null() {
            if should_uninit {
                CoUninitialize();
            }
            return false;
        }

        let vtbl = *(shell_link as *const *const *const c_void);

        type SetStrFn = unsafe extern "system" fn(*mut c_void, *const u16) -> i32;
        type SetIconFn = unsafe extern "system" fn(*mut c_void, *const u16, i32) -> i32;
        type QueryIfFn = unsafe extern "system" fn(*mut c_void, *const Guid, *mut *mut c_void) -> i32;
        type ReleaseFn = unsafe extern "system" fn(*mut c_void) -> u32;

        let set_path: SetStrFn = std::mem::transmute(*vtbl.add(20));
        let set_workdir: SetStrFn = std::mem::transmute(*vtbl.add(9));
        let set_desc: SetStrFn = std::mem::transmute(*vtbl.add(7));
        let set_icon: SetIconFn = std::mem::transmute(*vtbl.add(17));
        let query_if: QueryIfFn = std::mem::transmute(*vtbl.add(0));
        let release: ReleaseFn = std::mem::transmute(*vtbl.add(2));

        let w_target = to_wide(&target_exe.to_string_lossy());
        let w_dir = to_wide(&target_exe.parent().unwrap_or(Path::new(".")).to_string_lossy());
        let w_desc = to_wide(description);
        let w_icon = to_wide(&icon_path.to_string_lossy());

        let _ = set_path(shell_link, w_target.as_ptr());
        let _ = set_workdir(shell_link, w_dir.as_ptr());
        let _ = set_desc(shell_link, w_desc.as_ptr());
        let _ = set_icon(shell_link, w_icon.as_ptr(), 0);

        let mut persist: *mut c_void = std::ptr::null_mut();
        let mut ok = false;
        if query_if(shell_link, &IID_IPERSIST_FILE, &mut persist) >= 0 && !persist.is_null() {
            let p_vtbl = *(persist as *const *const *const c_void);
            type SaveFn = unsafe extern "system" fn(*mut c_void, *const u16, i32) -> i32;
            let save: SaveFn = std::mem::transmute(*p_vtbl.add(6));
            let p_release: ReleaseFn = std::mem::transmute(*p_vtbl.add(2));

            if let Some(parent) = lnk_path.parent() {
                let _ = fs::create_dir_all(parent);
            }
            let w_lnk = to_wide(&lnk_path.to_string_lossy());
            ok = save(persist, w_lnk.as_ptr(), 1) >= 0;
            p_release(persist);
        }

        release(shell_link);
        if should_uninit {
            CoUninitialize();
        }
        ok
    }
}

fn reg_set_sz(hkey: Handle, name: &str, value: &str) {
    let wn = to_wide(name);
    let wv = to_wide(value);
    unsafe {
        RegSetValueExW(hkey, wn.as_ptr(), 0, REG_SZ, wv.as_ptr() as *const u8, (wv.len() * 2) as u32);
    }
}

fn reg_set_dword(hkey: Handle, name: &str, value: u32) {
    let wn = to_wide(name);
    unsafe {
        RegSetValueExW(hkey, wn.as_ptr(), 0, REG_DWORD, &value as *const u32 as *const u8, 4);
    }
}

fn register_uninstall_entry(dir: &Path, ico_path: &Path, uninstaller_path: &Path) {
    let wkey = to_wide(UNINSTALL_KEY);
    let mut hkey: Handle = std::ptr::null_mut();
    let mut disp = 0u32;
    unsafe {
        if RegCreateKeyExW(
            HKEY_CURRENT_USER,
            wkey.as_ptr(),
            0,
            std::ptr::null(),
            0,
            KEY_WRITE,
            std::ptr::null_mut(),
            &mut hkey,
            &mut disp,
        ) != 0
        {
            return;
        }
        reg_set_sz(hkey, "DisplayName", APP_NAME);
        reg_set_sz(hkey, "DisplayVersion", APP_VERSION);
        reg_set_sz(hkey, "Publisher", "Batinfo");
        reg_set_sz(hkey, "InstallLocation", &dir.to_string_lossy());
        reg_set_sz(hkey, "DisplayIcon", &ico_path.to_string_lossy());
        reg_set_sz(
            hkey,
            "UninstallString",
            &format!("\"{}\" --uninstall", uninstaller_path.display()),
        );
        reg_set_dword(hkey, "EstimatedSize", ((EMBEDDED_EXE.len() + EMBEDDED_ICO.len()) / 1024) as u32);
        reg_set_dword(hkey, "NoModify", 1);
        reg_set_dword(hkey, "NoRepair", 1);
        RegCloseKey(hkey);
    }
}

fn set_run_at_startup(exe_path: Option<&Path>) {
    let wkey = to_wide(RUN_KEY);
    let wval = to_wide(APP_NAME);
    let mut hkey: Handle = std::ptr::null_mut();
    unsafe {
        if RegOpenKeyExW(HKEY_CURRENT_USER, wkey.as_ptr(), 0, KEY_WRITE, &mut hkey) != 0 {
            return;
        }
        match exe_path {
            Some(p) => reg_set_sz(hkey, APP_NAME, &format!("\"{}\" --minimized", p.display())),
            None => {
                RegDeleteValueW(hkey, wval.as_ptr());
            }
        }
        RegCloseKey(hkey);
    }
}

struct InstallOptions {
    start_menu: bool,
    desktop: bool,
    startup: bool,
    launch: bool,
}

fn perform_install(opts: &InstallOptions) -> Result<PathBuf, String> {
    stop_running_batinfo();

    let dir = install_dir();
    fs::create_dir_all(&dir).map_err(|e| format!("Could not create install folder: {e}"))?;

    let exe_path = dir.join("Batinfo.exe");
    let ico_path = dir.join("batinfo.ico");
    let uninstall_path = dir.join("Uninstall.exe");

    fs::write(&exe_path, EMBEDDED_EXE).map_err(|e| format!("Could not write Batinfo.exe: {e}"))?;
    fs::write(&ico_path, EMBEDDED_ICO).map_err(|e| format!("Could not write batinfo.ico: {e}"))?;

    if let Ok(self_exe) = std::env::current_exe() {
        if self_exe != uninstall_path {
            let _ = fs::copy(&self_exe, &uninstall_path);
        }
    }

    if opts.start_menu {
        if let Some(lnk) = start_menu_shortcut_path() {
            create_shortcut(&lnk, &exe_path, &ico_path, "Lightweight peripheral battery monitor");
        }
    }
    if opts.desktop {
        if let Some(lnk) = desktop_shortcut_path() {
            create_shortcut(&lnk, &exe_path, &ico_path, "Lightweight peripheral battery monitor");
        }
    }

    set_run_at_startup(if opts.startup { Some(&exe_path) } else { None });
    register_uninstall_entry(&dir, &ico_path, &uninstall_path);

    if opts.launch {
        let _ = Command::new(&exe_path).spawn();
    }

    Ok(exe_path)
}

fn perform_uninstall(silent: bool) {
    if !silent {
        let res = msgbox(
            std::ptr::null_mut(),
            &format!("Uninstall {APP_NAME} v{APP_VERSION}"),
            "Are you sure you want to uninstall Batinfo from your computer?",
            MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2,
        );
        if res != IDYES {
            return;
        }
    }

    stop_running_batinfo();
    set_run_at_startup(None);

    if let Some(lnk) = start_menu_shortcut_path() {
        let _ = fs::remove_file(lnk);
    }
    if let Some(lnk) = desktop_shortcut_path() {
        let _ = fs::remove_file(lnk);
    }

    let wkey = to_wide(UNINSTALL_KEY);
    unsafe {
        RegDeleteKeyW(HKEY_CURRENT_USER, wkey.as_ptr());
    }

    let dir = install_dir();
    let _ = fs::remove_file(dir.join("Batinfo.exe"));
    let _ = fs::remove_file(dir.join("batinfo.ico"));

    let user_data = data_dir();
    if user_data.exists() && !silent {
        let rm_cfg = msgbox(
            std::ptr::null_mut(),
            "Remove Saved Settings?",
            "Also delete your saved Batinfo device selections, pins, and alert settings?",
            MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2,
        );
        if rm_cfg == IDYES {
            let _ = fs::remove_dir_all(&user_data);
        }
    }

    // Schedule clean self-removal of the install folder (including Uninstall.exe) after exit
    let dir_str = dir.to_string_lossy().replace('"', "");
    let _ = Command::new("cmd.exe")
        .args(["/C", &format!("ping 127.0.0.1 -n 3 >NUL & rmdir /S /Q \"{dir_str}\"")])
        .creation_flags(CREATE_NO_WINDOW)
        .spawn();

    if !silent {
        msgbox(
            std::ptr::null_mut(),
            &format!("{APP_NAME} Uninstalled"),
            "Batinfo has been removed from your computer.",
            MB_OK | MB_ICONINFORMATION,
        );
    }
}

unsafe extern "system" fn setup_wnd_proc(hwnd: Hwnd, msg: u32, wparam: usize, lparam: isize) -> isize {
    match msg {
        WM_COMMAND => {
            let id = wparam & 0xFFFF;
            if id == ID_BTN_CANCEL {
                unsafe {
                    DestroyWindow(hwnd);
                }
                return 0;
            }
            if id == ID_BTN_INSTALL {
                let checked = |ctrl_id: usize| -> bool {
                    let h = unsafe { GetDlgItem(hwnd, ctrl_id as i32) };
                    unsafe { SendMessageW(h, BM_GETCHECK, 0, 0) as usize == BST_CHECKED }
                };
                let opts = InstallOptions {
                    start_menu: checked(ID_CHK_STARTMENU),
                    desktop: checked(ID_CHK_DESKTOP),
                    startup: checked(ID_CHK_STARTUP),
                    launch: checked(ID_CHK_LAUNCH),
                };
                match perform_install(&opts) {
                    Ok(exe_path) => {
                        msgbox(
                            hwnd,
                            &format!("{APP_NAME} v{APP_VERSION} Installed"),
                            &format!(
                                "Batinfo was installed successfully to:\n{}\n\nYou can uninstall it anytime from Windows Settings → Installed Apps.",
                                exe_path.parent().unwrap_or(Path::new("")).display()
                            ),
                            MB_OK | MB_ICONINFORMATION,
                        );
                        unsafe {
                            DestroyWindow(hwnd);
                        }
                    }
                    Err(err) => {
                        msgbox(hwnd, "Installation Failed", &err, MB_OK | MB_ICONERROR);
                    }
                }
                return 0;
            }
            0
        }
        WM_DESTROY => {
            let font = unsafe { GetWindowLongPtrW(hwnd, -21) } as Hfont;
            if !font.is_null() {
                unsafe {
                    DeleteObject(font);
                }
            }
            unsafe {
                PostQuitMessage(0);
            }
            0
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

fn run_setup_gui() {
    let hinst = unsafe { GetModuleHandleW(std::ptr::null()) };
    let class_name = to_wide("BatinfoSetupWindowClass");

    let wc = WndClassExW {
        cbSize: std::mem::size_of::<WndClassExW>() as u32,
        style: 0,
        lpfnWndProc: Some(setup_wnd_proc),
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: hinst,
        hIcon: std::ptr::null_mut(),
        hCursor: unsafe { LoadCursorW(std::ptr::null_mut(), IDC_ARROW) },
        hbrBackground: (15 + 1) as Hbrush, // COLOR_BTNFACE + 1
        lpszMenuName: std::ptr::null(),
        lpszClassName: class_name.as_ptr(),
        hIconSm: std::ptr::null_mut(),
    };
    unsafe {
        RegisterClassExW(&wc);
    }

    let w = 440;
    let h = 295;
    let sx = unsafe { GetSystemMetrics(SM_CXSCREEN) };
    let sy = unsafe { GetSystemMetrics(SM_CYSCREEN) };
    let x = ((sx - w) / 2).max(40);
    let y = ((sy - h) / 2).max(40);

    let title = to_wide(&format!("{APP_NAME} v{APP_VERSION} Setup"));
    let hwnd = unsafe {
        CreateWindowExW(
            0,
            class_name.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX,
            x,
            y,
            w,
            h,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            hinst,
            std::ptr::null_mut(),
        )
    };
    if hwnd.is_null() {
        return;
    }

    let face = to_wide("Segoe UI");
    let font = unsafe { CreateFontW(-14, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, face.as_ptr()) };
    let bold_font = unsafe { CreateFontW(-18, 0, 0, 0, 600, 0, 0, 0, 1, 0, 0, 5, 0, face.as_ptr()) };
    unsafe {
        SetWindowLongPtrW(hwnd, -21, font as isize);
    }

    let add_ctrl = |cls: &str, text: &str, style: u32, cx: i32, cy: i32, cw: i32, ch: i32, id: usize, f: Hfont| -> Hwnd {
        let wc_str = to_wide(cls);
        let wt_str = to_wide(text);
        let ctrl = unsafe {
            CreateWindowExW(
                0,
                wc_str.as_ptr(),
                wt_str.as_ptr(),
                WS_CHILD | WS_VISIBLE | style,
                cx,
                cy,
                cw,
                ch,
                hwnd,
                id as Hmenu,
                hinst,
                std::ptr::null_mut(),
            )
        };
        unsafe {
            SendMessageW(ctrl, WM_SETFONT, f as usize, 1);
        }
        ctrl
    };

    add_ctrl("STATIC", &format!("Install {APP_NAME} v{APP_VERSION}"), 0, 22, 18, 390, 26, 0, bold_font);
    add_ctrl(
        "STATIC",
        &format!(
            "Lightweight background peripheral battery monitor.\nInstall location: {}",
            install_dir().display()
        ),
        0,
        22,
        48,
        396,
        38,
        0,
        font,
    );

    let chk1 = add_ctrl(
        "BUTTON",
        "Create Start Menu shortcut",
        BS_AUTOCHECKBOX | WS_TABSTOP,
        22,
        98,
        360,
        22,
        ID_CHK_STARTMENU,
        font,
    );
    let _chk2 = add_ctrl(
        "BUTTON",
        "Create Desktop shortcut",
        BS_AUTOCHECKBOX | WS_TABSTOP,
        22,
        124,
        360,
        22,
        ID_CHK_DESKTOP,
        font,
    );
    let chk3 = add_ctrl(
        "BUTTON",
        "Start automatically with Windows",
        BS_AUTOCHECKBOX | WS_TABSTOP,
        22,
        150,
        360,
        22,
        ID_CHK_STARTUP,
        font,
    );
    let chk4 = add_ctrl(
        "BUTTON",
        "Launch Batinfo after installation",
        BS_AUTOCHECKBOX | WS_TABSTOP,
        22,
        176,
        360,
        22,
        ID_CHK_LAUNCH,
        font,
    );

    unsafe {
        SendMessageW(chk1, BM_SETCHECK, BST_CHECKED, 0);
        SendMessageW(chk3, BM_SETCHECK, BST_CHECKED, 0);
        SendMessageW(chk4, BM_SETCHECK, BST_CHECKED, 0);
    }

    add_ctrl(
        "BUTTON",
        "Install",
        BS_DEFPUSHBUTTON | WS_TABSTOP,
        220,
        216,
        96,
        30,
        ID_BTN_INSTALL,
        font,
    );
    add_ctrl(
        "BUTTON",
        "Cancel",
        BS_PUSHBUTTON | WS_TABSTOP,
        326,
        216,
        88,
        30,
        ID_BTN_CANCEL,
        font,
    );

    unsafe {
        ShowWindow(hwnd, SW_SHOW);
    }

    let mut msg = Msg::default();
    while unsafe { GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) } > 0 {
        unsafe {
            if IsDialogMessageW(hwnd, &mut msg) == 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }
    unsafe {
        DeleteObject(bold_font);
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let is_uninstall_exe = std::env::current_exe()
        .ok()
        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_ascii_lowercase().contains("uninstall")))
        .unwrap_or(false);

    let want_uninstall = is_uninstall_exe
        || args
            .iter()
            .any(|a| a.eq_ignore_ascii_case("--uninstall") || a.eq_ignore_ascii_case("/U"));
    let silent = args
        .iter()
        .any(|a| a.eq_ignore_ascii_case("--silent") || a.eq_ignore_ascii_case("/S"));

    if want_uninstall {
        perform_uninstall(silent);
        return;
    }

    if silent {
        let _ = perform_install(&InstallOptions {
            start_menu: true,
            desktop: false,
            startup: true,
            launch: true,
        });
        return;
    }

    run_setup_gui();
}
