#![allow(non_snake_case, non_camel_case_types, dead_code)]

use std::ffi::c_void;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

pub type Handle = *mut c_void;
pub type Hwnd = *mut c_void;
pub type Hinstance = *mut c_void;
pub type Hmodule = *mut c_void;
pub type Hmenu = *mut c_void;
pub type Hbrush = *mut c_void;
pub type Hfont = *mut c_void;
pub type Hdc = *mut c_void;
pub type Hbitmap = *mut c_void;
pub type Hicon = *mut c_void;
pub type Hcursor = *mut c_void;

pub const HKEY_CURRENT_USER: Handle = 0x8000_0001usize as Handle;
pub const KEY_READ: u32 = 0x20019;
pub const KEY_WRITE: u32 = 0x20006;
pub const REG_SZ: u32 = 1;
pub const REG_DWORD: u32 = 4;

pub const CS_HREDRAW: u32 = 0x0002;
pub const CS_VREDRAW: u32 = 0x0001;

pub const WS_OVERLAPPED: u32 = 0x0000_0000;
pub const WS_CAPTION: u32 = 0x00C0_0000;
pub const WS_SYSMENU: u32 = 0x0008_0000;
pub const WS_MINIMIZEBOX: u32 = 0x0002_0000;
pub const WS_VISIBLE: u32 = 0x1000_0000;
pub const WS_CHILD: u32 = 0x4000_0000;
pub const WS_TABSTOP: u32 = 0x0001_0000;
pub const WS_CLIPCHILDREN: u32 = 0x0200_0000;
pub const ES_AUTOHSCROLL: u32 = 0x0080;

pub const WM_DESTROY: u32 = 0x0002;
pub const WM_PAINT: u32 = 0x000F;
pub const WM_CLOSE: u32 = 0x0010;
pub const WM_ERASEBKGND: u32 = 0x0014;
pub const WM_SETTINGCHANGE: u32 = 0x001A;
pub const WM_SETCURSOR: u32 = 0x0020;
pub const WM_SETFONT: u32 = 0x0030;
pub const WM_SETICON: u32 = 0x0080;
pub const WM_KEYDOWN: u32 = 0x0100;
pub const WM_COMMAND: u32 = 0x0111;
pub const WM_TIMER: u32 = 0x0113;
pub const WM_CTLCOLOREDIT: u32 = 0x0133;
pub const WM_MOUSEMOVE: u32 = 0x0200;
pub const WM_LBUTTONDOWN: u32 = 0x0201;
pub const WM_LBUTTONUP: u32 = 0x0202;
pub const WM_MOUSEWHEEL: u32 = 0x020A;
pub const WM_MOUSELEAVE: u32 = 0x02A3;
pub const WM_APP: u32 = 0x8000;

pub const EN_CHANGE: u16 = 0x0300;
pub const ICON_SMALL: usize = 0;
pub const ICON_BIG: usize = 1;

pub const VK_RETURN: usize = 0x0D;
pub const VK_ESCAPE: usize = 0x1B;
pub const VK_PRIOR: usize = 0x21;
pub const VK_NEXT: usize = 0x22;
pub const VK_UP: usize = 0x26;
pub const VK_DOWN: usize = 0x28;

pub const SW_HIDE: i32 = 0;
pub const SW_SHOW: i32 = 5;
pub const SW_SHOWNORMAL: i32 = 1;

pub const IDC_ARROW: *const u16 = 32512 as *const u16;
pub const IDC_HAND: *const u16 = 32649 as *const u16;

pub const SM_CXSCREEN: i32 = 0;
pub const SM_CYSCREEN: i32 = 1;
pub const GWLP_USERDATA: i32 = -21;
pub const TME_LEAVE: u32 = 0x0000_0002;
pub const SRCCOPY: u32 = 0x00CC_0020;
pub const DI_NORMAL: u32 = 0x0003;
pub const HTCLIENT: isize = 1;
pub const OPAQUE: i32 = 2;

pub const MB_OK: u32 = 0x0000_0000;
pub const MB_YESNO: u32 = 0x0000_0004;
pub const MB_ICONERROR: u32 = 0x0000_0010;
pub const MB_ICONQUESTION: u32 = 0x0000_0020;
pub const MB_ICONINFORMATION: u32 = 0x0000_0040;
pub const MB_DEFBUTTON2: u32 = 0x0000_0100;
pub const IDYES: i32 = 6;

pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub type WndProc = unsafe extern "system" fn(Hwnd, u32, usize, isize) -> isize;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Guid {
    pub data1: u32,
    pub data2: u16,
    pub data3: u16,
    pub data4: [u8; 8],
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

const CLSID_FILE_OPEN_DIALOG: Guid = Guid {
    data1: 0xDC1C_5A9C,
    data2: 0xE88A,
    data3: 0x4DDE,
    data4: [0xA5, 0xA1, 0x60, 0xF8, 0x2A, 0x20, 0xAE, 0xF7],
};
const IID_IFILE_OPEN_DIALOG: Guid = Guid {
    data1: 0xD57C_7288,
    data2: 0xD4AD,
    data3: 0x4768,
    data4: [0xBE, 0x02, 0x9D, 0x96, 0x95, 0x32, 0xD9, 0x60],
};
const IID_ISHELL_ITEM: Guid = Guid {
    data1: 0x4382_6D1E,
    data2: 0xE718,
    data3: 0x42EE,
    data4: [0xBC, 0x55, 0xA1, 0xE2, 0x61, 0xC3, 0x7B, 0xFE],
};

const FOS_PICKFOLDERS: u32 = 0x0000_0020;
const FOS_FORCEFILESYSTEM: u32 = 0x0000_0040;
const FOS_PATHMUSTEXIST: u32 = 0x0000_0800;
const SIGDN_FILESYSPATH: u32 = 0x8005_8000;

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

#[repr(C)]
pub struct WndClassExW {
    pub cbSize: u32,
    pub style: u32,
    pub lpfnWndProc: Option<WndProc>,
    pub cbClsExtra: i32,
    pub cbWndExtra: i32,
    pub hInstance: Hinstance,
    pub hIcon: Hicon,
    pub hCursor: Hcursor,
    pub hbrBackground: Hbrush,
    pub lpszMenuName: *const u16,
    pub lpszClassName: *const u16,
    pub hIconSm: Hicon,
}

#[repr(C)]
#[derive(Default)]
pub struct Msg {
    pub hwnd: Hwnd,
    pub message: u32,
    pub wParam: usize,
    pub lParam: isize,
    pub time: u32,
    pub pt_x: i32,
    pub pt_y: i32,
}

#[repr(C)]
pub struct PaintStruct {
    pub hdc: Hdc,
    pub fErase: i32,
    pub rcPaint: Rect,
    pub fRestore: i32,
    pub fIncUpdate: i32,
    pub rgbReserved: [u8; 32],
}

#[repr(C)]
pub struct TrackMouseEvent {
    pub cbSize: u32,
    pub dwFlags: u32,
    pub hwndTrack: Hwnd,
    pub dwHoverTime: u32,
}

#[repr(C)]
struct BrowseInfoW {
    hwndOwner: Hwnd,
    pidlRoot: *const c_void,
    pszDisplayName: *mut u16,
    lpszTitle: *const u16,
    ulFlags: u32,
    lpfn: *const c_void,
    lParam: isize,
    iImage: i32,
}

#[link(name = "kernel32")]
unsafe extern "system" {
    pub fn GetModuleHandleW(lpModuleName: *const u16) -> Hinstance;
    pub fn LoadLibraryW(lpLibFileName: *const u16) -> Hmodule;
    pub fn GetProcAddress(hModule: Hmodule, lpProcName: *const u8) -> *const c_void;
    pub fn GetDiskFreeSpaceExW(
        lpDirectoryName: *const u16,
        lpFreeBytesAvailableToCaller: *mut u64,
        lpTotalNumberOfBytes: *mut u64,
        lpTotalNumberOfFreeBytes: *mut u64,
    ) -> i32;
}

#[link(name = "user32")]
unsafe extern "system" {
    pub fn RegisterClassExW(lpwcx: *const WndClassExW) -> u16;
    pub fn CreateWindowExW(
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
    pub fn AdjustWindowRectEx(lpRect: *mut Rect, dwStyle: u32, bMenu: i32, dwExStyle: u32) -> i32;
    pub fn DestroyWindow(hWnd: Hwnd) -> i32;
    pub fn DefWindowProcW(hWnd: Hwnd, msg: u32, wParam: usize, lParam: isize) -> isize;
    pub fn GetMessageW(lpMsg: *mut Msg, hWnd: Hwnd, wMsgFilterMin: u32, wMsgFilterMax: u32) -> i32;
    pub fn TranslateMessage(lpMsg: *const Msg) -> i32;
    pub fn DispatchMessageW(lpMsg: *const Msg) -> isize;
    pub fn PostQuitMessage(nExitCode: i32);
    pub fn ShowWindow(hWnd: Hwnd, nCmdShow: i32) -> i32;
    pub fn UpdateWindow(hWnd: Hwnd) -> i32;
    pub fn MoveWindow(hWnd: Hwnd, x: i32, y: i32, w: i32, h: i32, repaint: i32) -> i32;
    pub fn InvalidateRect(hWnd: Hwnd, lpRect: *const Rect, bErase: i32) -> i32;
    pub fn BeginPaint(hWnd: Hwnd, lpPaint: *mut PaintStruct) -> Hdc;
    pub fn EndPaint(hWnd: Hwnd, lpPaint: *const PaintStruct) -> i32;
    pub fn GetClientRect(hWnd: Hwnd, lpRect: *mut Rect) -> i32;
    pub fn LoadCursorW(hInstance: Hinstance, lpCursorName: *const u16) -> Hcursor;
    pub fn SetCursor(hCursor: Hcursor) -> Hcursor;
    pub fn GetSystemMetrics(nIndex: i32) -> i32;
    pub fn SendMessageW(hWnd: Hwnd, msg: u32, wParam: usize, lParam: isize) -> isize;
    pub fn PostMessageW(hWnd: Hwnd, msg: u32, wParam: usize, lParam: isize) -> i32;
    pub fn SetWindowTextW(hWnd: Hwnd, lpString: *const u16) -> i32;
    pub fn GetWindowTextLengthW(hWnd: Hwnd) -> i32;
    pub fn GetWindowTextW(hWnd: Hwnd, lpString: *mut u16, nMaxCount: i32) -> i32;
    pub fn SetFocus(hWnd: Hwnd) -> Hwnd;
    pub fn GetFocus() -> Hwnd;
    pub fn SetCapture(hWnd: Hwnd) -> Hwnd;
    pub fn ReleaseCapture() -> i32;
    pub fn TrackMouseEvent(lpEventTrack: *mut TrackMouseEvent) -> i32;
    pub fn SetTimer(hWnd: Hwnd, nIDEvent: usize, uElapse: u32, lpTimerFunc: *const c_void) -> usize;
    pub fn KillTimer(hWnd: Hwnd, uIDEvent: usize) -> i32;
    pub fn MessageBoxW(hWnd: Hwnd, lpText: *const u16, lpCaption: *const u16, uType: u32) -> i32;
    pub fn FindWindowW(lpClassName: *const u16, lpWindowName: *const u16) -> Hwnd;
    pub fn SetWindowLongPtrW(hWnd: Hwnd, nIndex: i32, dwNewLong: isize) -> isize;
    pub fn GetWindowLongPtrW(hWnd: Hwnd, nIndex: i32) -> isize;
    pub fn CreateIconFromResourceEx(
        presbits: *const u8,
        dwResSize: u32,
        fIcon: i32,
        dwVer: u32,
        cxDesired: i32,
        cyDesired: i32,
        flags: u32,
    ) -> Hicon;
    pub fn DestroyIcon(hIcon: Hicon) -> i32;
    pub fn DrawIconEx(
        hdc: Hdc,
        xLeft: i32,
        yTop: i32,
        hIcon: Hicon,
        cxWidth: i32,
        cyWidth: i32,
        istepIfAniCur: u32,
        hbrFlickerFreeDraw: Hbrush,
        diFlags: u32,
    ) -> i32;
}

#[link(name = "gdi32")]
unsafe extern "system" {
    pub fn CreateCompatibleDC(hdc: Hdc) -> Hdc;
    pub fn DeleteDC(hdc: Hdc) -> i32;
    pub fn CreateCompatibleBitmap(hdc: Hdc, cx: i32, cy: i32) -> Hbitmap;
    pub fn SelectObject(hdc: Hdc, h: *mut c_void) -> *mut c_void;
    pub fn BitBlt(
        hdc: Hdc,
        x: i32,
        y: i32,
        cx: i32,
        cy: i32,
        hdcSrc: Hdc,
        x1: i32,
        y1: i32,
        rop: u32,
    ) -> i32;
    pub fn CreateSolidBrush(color: u32) -> Hbrush;
    pub fn SetTextColor(hdc: Hdc, color: u32) -> u32;
    pub fn SetBkColor(hdc: Hdc, color: u32) -> u32;
    pub fn SetBkMode(hdc: Hdc, mode: i32) -> i32;
    pub fn CreateFontW(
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
    pub fn DeleteObject(ho: *mut c_void) -> i32;
}

#[link(name = "advapi32")]
unsafe extern "system" {
    pub fn RegCreateKeyExW(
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
    pub fn RegOpenKeyExW(
        hKey: Handle,
        lpSubKey: *const u16,
        ulOptions: u32,
        samDesired: u32,
        phkResult: *mut Handle,
    ) -> i32;
    pub fn RegQueryValueExW(
        hKey: Handle,
        lpValueName: *const u16,
        lpReserved: *mut u32,
        lpType: *mut u32,
        lpData: *mut u8,
        lpcbData: *mut u32,
    ) -> i32;
    pub fn RegSetValueExW(
        hKey: Handle,
        lpValueName: *const u16,
        reserved: u32,
        dwType: u32,
        lpData: *const u8,
        cbData: u32,
    ) -> i32;
    pub fn RegDeleteValueW(hKey: Handle, lpValueName: *const u16) -> i32;
    pub fn RegDeleteKeyW(hKey: Handle, lpSubKey: *const u16) -> i32;
    pub fn RegCloseKey(hKey: Handle) -> i32;
}

#[link(name = "ole32")]
unsafe extern "system" {
    pub fn CoInitializeEx(pvReserved: *mut c_void, dwCoInit: u32) -> i32;
    pub fn CoUninitialize();
    pub fn CoCreateInstance(
        rclsid: *const Guid,
        pUnkOuter: *mut c_void,
        dwClsContext: u32,
        riid: *const Guid,
        ppv: *mut *mut c_void,
    ) -> i32;
    pub fn CoTaskMemFree(pv: *mut c_void);
}

#[link(name = "shell32")]
unsafe extern "system" {
    pub fn ShellExecuteW(
        hwnd: Hwnd,
        lpOperation: *const u16,
        lpFile: *const u16,
        lpParameters: *const u16,
        lpDirectory: *const u16,
        nShowCmd: i32,
    ) -> Hinstance;
    fn SHBrowseForFolderW(lpbi: *mut BrowseInfoW) -> *mut c_void;
    fn SHGetPathFromIDListW(pidl: *const c_void, pszPath: *mut u16) -> i32;
}

pub fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn from_wide_nul(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

pub fn from_wide_ptr(ptr: *const u16) -> String {
    if ptr.is_null() {
        return String::new();
    }
    let mut len = 0usize;
    unsafe {
        while *ptr.add(len) != 0 && len < 32768 {
            len += 1;
        }
        String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len))
    }
}

pub fn load_library(name: &str) -> Hmodule {
    let w = to_wide(name);
    unsafe { LoadLibraryW(w.as_ptr()) }
}

pub unsafe fn load_proc<T: Copy>(module: Hmodule, name_nul: &[u8]) -> Option<T> {
    if module.is_null() {
        return None;
    }
    let ptr = unsafe { GetProcAddress(module, name_nul.as_ptr()) };
    if ptr.is_null() {
        None
    } else {
        Some(unsafe { std::mem::transmute_copy(&ptr) })
    }
}

pub fn msgbox(owner: Hwnd, title: &str, body: &str, flags: u32) -> i32 {
    let wt = to_wide(title);
    let wb = to_wide(body);
    unsafe { MessageBoxW(owner, wb.as_ptr(), wt.as_ptr(), flags) }
}

pub fn enable_dpi_awareness() {
    type SetDpiCtxFn = unsafe extern "system" fn(isize) -> i32;
    let user32 = load_library("user32.dll");
    if let Some(f) = unsafe { load_proc::<SetDpiCtxFn>(user32, b"SetProcessDpiAwarenessContext\0") } {
        unsafe {
            let _ = f(-4isize); // DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2
        }
    }
}

pub fn get_dpi_for_window(hwnd: Hwnd) -> u32 {
    type GetDpiFn = unsafe extern "system" fn(Hwnd) -> u32;
    static FN: OnceLock<Option<GetDpiFn>> = OnceLock::new();
    let f = *FN.get_or_init(|| {
        let user32 = load_library("user32.dll");
        unsafe { load_proc(user32, b"GetDpiForWindow\0") }
    });
    if let Some(func) = f {
        let dpi = unsafe { func(hwnd) };
        if dpi >= 96 {
            return dpi;
        }
    }
    96
}

pub fn adjust_window_rect_for_dpi(rc: &mut Rect, style: u32, ex_style: u32, dpi: u32) {
    type AdjForDpiFn = unsafe extern "system" fn(*mut Rect, u32, i32, u32, u32) -> i32;
    static FN: OnceLock<Option<AdjForDpiFn>> = OnceLock::new();
    let f = *FN.get_or_init(|| {
        let user32 = load_library("user32.dll");
        unsafe { load_proc(user32, b"AdjustWindowRectExForDpi\0") }
    });
    if let Some(func) = f {
        if unsafe { func(rc, style, 0, ex_style, dpi) } != 0 {
            return;
        }
    }
    unsafe {
        let _ = AdjustWindowRectEx(rc, style, 0, ex_style);
    }
}

pub fn apply_modern_window_style(
    hwnd: Hwnd,
    dark_mode: bool,
    caption_bgr: u32,
    text_bgr: u32,
    border_bgr: u32,
) {
    type DwmSetAttrFn = unsafe extern "system" fn(Hwnd, u32, *const c_void, u32) -> i32;
    static FN: OnceLock<Option<DwmSetAttrFn>> = OnceLock::new();
    let f = *FN.get_or_init(|| {
        let dwm = load_library("dwmapi.dll");
        unsafe { load_proc(dwm, b"DwmSetWindowAttribute\0") }
    });
    if let Some(dwm_set) = f {
        unsafe {
            let dark: i32 = if dark_mode { 1 } else { 0 };
            let _ = dwm_set(hwnd, 20, &dark as *const i32 as *const c_void, 4);
            let corner: i32 = 2; // DWMWCP_ROUND
            let _ = dwm_set(hwnd, 33, &corner as *const i32 as *const c_void, 4);
            let _ = dwm_set(hwnd, 34, &border_bgr as *const u32 as *const c_void, 4);
            let _ = dwm_set(hwnd, 35, &caption_bgr as *const u32 as *const c_void, 4);
            let _ = dwm_set(hwnd, 36, &text_bgr as *const u32 as *const c_void, 4);
        }
    }
}

pub fn get_window_text(hwnd: Hwnd) -> String {
    unsafe {
        let len = GetWindowTextLengthW(hwnd);
        if len <= 0 {
            return String::new();
        }
        let mut buf = vec![0u16; (len + 2) as usize];
        GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
        from_wide_nul(&buf)
    }
}

pub fn set_window_text(hwnd: Hwnd, text: &str) {
    let w = to_wide(text);
    unsafe {
        SetWindowTextW(hwnd, w.as_ptr());
    }
}

pub fn read_hkcu_dword(subkey: &str, value_name: &str) -> Option<u32> {
    let mut hkey: Handle = std::ptr::null_mut();
    let sub = to_wide(subkey);
    let val = to_wide(value_name);
    unsafe {
        if RegOpenKeyExW(HKEY_CURRENT_USER, sub.as_ptr(), 0, KEY_READ, &mut hkey) != 0 {
            return None;
        }
        let mut dtype: u32 = 0;
        let mut data: u32 = 0;
        let mut size: u32 = 4;
        let res = RegQueryValueExW(
            hkey,
            val.as_ptr(),
            std::ptr::null_mut(),
            &mut dtype,
            &mut data as *mut u32 as *mut u8,
            &mut size,
        );
        RegCloseKey(hkey);
        if res == 0 && dtype == REG_DWORD {
            Some(data)
        } else {
            None
        }
    }
}

pub fn read_hkcu_string(subkey: &str, value_name: &str) -> Option<String> {
    let mut hkey: Handle = std::ptr::null_mut();
    let sub = to_wide(subkey);
    let val = to_wide(value_name);
    unsafe {
        if RegOpenKeyExW(HKEY_CURRENT_USER, sub.as_ptr(), 0, KEY_READ, &mut hkey) != 0 {
            return None;
        }
        let mut dtype: u32 = 0;
        let mut size: u32 = 0;
        let res = RegQueryValueExW(
            hkey,
            val.as_ptr(),
            std::ptr::null_mut(),
            &mut dtype,
            std::ptr::null_mut(),
            &mut size,
        );
        if res != 0 || dtype != REG_SZ || size == 0 || size > 4096 {
            RegCloseKey(hkey);
            return None;
        }
        let mut buf = vec![0u16; (size as usize + 1) / 2];
        let res2 = RegQueryValueExW(
            hkey,
            val.as_ptr(),
            std::ptr::null_mut(),
            &mut dtype,
            buf.as_mut_ptr() as *mut u8,
            &mut size,
        );
        RegCloseKey(hkey);
        if res2 == 0 {
            Some(from_wide_nul(&buf))
        } else {
            None
        }
    }
}

pub fn reg_set_sz(hkey: Handle, name: &str, value: &str) {
    let wn = to_wide(name);
    let wv = to_wide(value);
    unsafe {
        RegSetValueExW(
            hkey,
            wn.as_ptr(),
            0,
            REG_SZ,
            wv.as_ptr() as *const u8,
            (wv.len() * 2) as u32,
        );
    }
}

pub fn reg_set_dword(hkey: Handle, name: &str, value: u32) {
    let wn = to_wide(name);
    unsafe {
        RegSetValueExW(
            hkey,
            wn.as_ptr(),
            0,
            REG_DWORD,
            &value as *const u32 as *const u8,
            4,
        );
    }
}

/// Extract the best-matching icon frame from a standard `.ico` file buffer.
pub fn select_ico_frame(ico_bytes: &[u8], desired_px: u32) -> Option<&[u8]> {
    if ico_bytes.len() < 6 {
        return None;
    }
    let reserved = u16::from_le_bytes([ico_bytes[0], ico_bytes[1]]);
    let ico_type = u16::from_le_bytes([ico_bytes[2], ico_bytes[3]]);
    let count = u16::from_le_bytes([ico_bytes[4], ico_bytes[5]]) as usize;
    if reserved != 0 || ico_type != 1 || count == 0 || ico_bytes.len() < 6 + count * 16 {
        return None;
    }

    let mut best: Option<(i32, usize, usize)> = None;
    for i in 0..count {
        let base = 6 + i * 16;
        let w = if ico_bytes[base] == 0 {
            256u32
        } else {
            ico_bytes[base] as u32
        };
        let size = u32::from_le_bytes([
            ico_bytes[base + 8],
            ico_bytes[base + 9],
            ico_bytes[base + 10],
            ico_bytes[base + 11],
        ]) as usize;
        let offset = u32::from_le_bytes([
            ico_bytes[base + 12],
            ico_bytes[base + 13],
            ico_bytes[base + 14],
            ico_bytes[base + 15],
        ]) as usize;
        if offset.saturating_add(size) > ico_bytes.len() || size == 0 {
            continue;
        }
        // Prefer exact match, otherwise smallest frame >= desired_px, else largest smaller frame.
        let score = if w >= desired_px {
            (w - desired_px) as i32
        } else {
            10_000 + (desired_px - w) as i32
        };
        if best.map(|(bs, _, _)| score < bs).unwrap_or(true) {
            best = Some((score, offset, size));
        }
    }

    best.map(|(_, offset, size)| &ico_bytes[offset..offset + size])
}

pub fn load_hicon_from_ico(ico_bytes: &[u8], desired_px: i32) -> Hicon {
    let Some(frame) = select_ico_frame(ico_bytes, desired_px.max(16) as u32) else {
        return std::ptr::null_mut();
    };
    unsafe {
        CreateIconFromResourceEx(
            frame.as_ptr(),
            frame.len() as u32,
            1,
            0x0003_0000,
            desired_px,
            desired_px,
            0,
        )
    }
}

pub fn get_available_disk_bytes(path: &Path) -> Option<u64> {
    // Walk up until an existing ancestor directory is found so non-existent leaf folders still resolve.
    let mut probe = path.to_path_buf();
    while !probe.exists() {
        if !probe.pop() {
            break;
        }
    }
    let query = if probe.as_os_str().is_empty() {
        path.to_string_lossy().into_owned()
    } else {
        probe.to_string_lossy().into_owned()
    };
    if query.is_empty() {
        return None;
    }
    let w = to_wide(&query);
    let mut avail: u64 = 0;
    let mut total: u64 = 0;
    let mut free: u64 = 0;
    let ok = unsafe { GetDiskFreeSpaceExW(w.as_ptr(), &mut avail, &mut total, &mut free) };
    if ok != 0 { Some(avail) } else { None }
}

pub fn open_folder_in_explorer(dir: &Path) {
    let verb = to_wide("open");
    let target = to_wide(&dir.to_string_lossy());
    unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            target.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        );
    }
}

/// Opens the modern Windows folder picker (`IFileOpenDialog` + `FOS_PICKFOLDERS`),
/// falling back to `SHBrowseForFolderW` if COM initialization or dialog creation fails.
pub fn pick_folder(owner: Hwnd, title: &str, initial_dir: &Path) -> Option<PathBuf> {
    if let Some(p) = pick_folder_vista(owner, title, initial_dir) {
        return Some(p);
    }
    None
}

fn pick_folder_vista(owner: Hwnd, title: &str, initial_dir: &Path) -> Option<PathBuf> {
    unsafe {
        let hr_init = CoInitializeEx(std::ptr::null_mut(), 2); // COINIT_APARTMENTTHREADED
        let should_uninit = hr_init == 0 || hr_init == 1;

        let mut dialog: *mut c_void = std::ptr::null_mut();
        let hr = CoCreateInstance(
            &CLSID_FILE_OPEN_DIALOG,
            std::ptr::null_mut(),
            0x17, // CLSCTX_ALL
            &IID_IFILE_OPEN_DIALOG,
            &mut dialog,
        );
        if hr < 0 || dialog.is_null() {
            if should_uninit {
                CoUninitialize();
            }
            return pick_folder_legacy(owner, title);
        }

        let vtbl = *(dialog as *const *const *const c_void);
        type ReleaseFn = unsafe extern "system" fn(*mut c_void) -> u32;
        type ShowFn = unsafe extern "system" fn(*mut c_void, Hwnd) -> i32;
        type SetOptionsFn = unsafe extern "system" fn(*mut c_void, u32) -> i32;
        type GetOptionsFn = unsafe extern "system" fn(*mut c_void, *mut u32) -> i32;
        type SetFolderFn = unsafe extern "system" fn(*mut c_void, *mut c_void) -> i32;
        type SetTitleFn = unsafe extern "system" fn(*mut c_void, *const u16) -> i32;
        type GetResultFn = unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> i32;

        let release: ReleaseFn = std::mem::transmute(*vtbl.add(2));
        let show: ShowFn = std::mem::transmute(*vtbl.add(3));
        let set_options: SetOptionsFn = std::mem::transmute(*vtbl.add(9));
        let get_options: GetOptionsFn = std::mem::transmute(*vtbl.add(10));
        let set_folder: SetFolderFn = std::mem::transmute(*vtbl.add(12));
        let set_title: SetTitleFn = std::mem::transmute(*vtbl.add(17));
        let get_result: GetResultFn = std::mem::transmute(*vtbl.add(20));

        let mut opts: u32 = 0;
        let _ = get_options(dialog, &mut opts);
        let _ = set_options(dialog, opts | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST);

        let wtitle = to_wide(title);
        let _ = set_title(dialog, wtitle.as_ptr());

        // Try to set initial folder to the closest existing ancestor
        let mut seed = initial_dir.to_path_buf();
        while !seed.exists() {
            if !seed.pop() {
                break;
            }
        }
        if seed.exists() {
            type CreateItemFn =
                unsafe extern "system" fn(*const u16, *mut c_void, *const Guid, *mut *mut c_void) -> i32;
            let shell32 = load_library("shell32.dll");
            if let Some(create_item) = load_proc::<CreateItemFn>(shell32, b"SHCreateItemFromParsingName\0") {
                let wseed = to_wide(&seed.to_string_lossy());
                let mut item: *mut c_void = std::ptr::null_mut();
                if create_item(wseed.as_ptr(), std::ptr::null_mut(), &IID_ISHELL_ITEM, &mut item) >= 0
                    && !item.is_null()
                {
                    let _ = set_folder(dialog, item);
                    let ivtbl = *(item as *const *const *const c_void);
                    let irelease: ReleaseFn = std::mem::transmute(*ivtbl.add(2));
                    irelease(item);
                }
            }
        }

        let mut picked = None;
        if show(dialog, owner) >= 0 {
            let mut item: *mut c_void = std::ptr::null_mut();
            if get_result(dialog, &mut item) >= 0 && !item.is_null() {
                let ivtbl = *(item as *const *const *const c_void);
                type GetDisplayNameFn =
                    unsafe extern "system" fn(*mut c_void, u32, *mut *mut u16) -> i32;
                let get_name: GetDisplayNameFn = std::mem::transmute(*ivtbl.add(5));
                let irelease: ReleaseFn = std::mem::transmute(*ivtbl.add(2));

                let mut raw_path: *mut u16 = std::ptr::null_mut();
                if get_name(item, SIGDN_FILESYSPATH, &mut raw_path) >= 0 && !raw_path.is_null() {
                    let s = from_wide_ptr(raw_path);
                    CoTaskMemFree(raw_path as *mut c_void);
                    if !s.is_empty() {
                        picked = Some(PathBuf::from(s));
                    }
                }
                irelease(item);
            }
        }

        release(dialog);
        if should_uninit {
            CoUninitialize();
        }
        picked
    }
}

fn pick_folder_legacy(owner: Hwnd, title: &str) -> Option<PathBuf> {
    let wtitle = to_wide(title);
    let mut display = vec![0u16; 260];
    let mut bi = BrowseInfoW {
        hwndOwner: owner,
        pidlRoot: std::ptr::null(),
        pszDisplayName: display.as_mut_ptr(),
        lpszTitle: wtitle.as_ptr(),
        ulFlags: 0x0041, // BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE
        lpfn: std::ptr::null(),
        lParam: 0,
        iImage: 0,
    };
    unsafe {
        let pidl = SHBrowseForFolderW(&mut bi);
        if pidl.is_null() {
            return None;
        }
        let mut path_buf = vec![0u16; 1024];
        let ok = SHGetPathFromIDListW(pidl, path_buf.as_mut_ptr()) != 0;
        CoTaskMemFree(pidl);
        if ok {
            let s = from_wide_nul(&path_buf);
            if !s.is_empty() {
                return Some(PathBuf::from(s));
            }
        }
        None
    }
}

pub fn create_shortcut(lnk_path: &Path, target_exe: &Path, icon_path: &Path, description: &str) -> bool {
    unsafe {
        let hr_init = CoInitializeEx(std::ptr::null_mut(), 2);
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
