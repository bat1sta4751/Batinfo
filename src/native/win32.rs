#![allow(non_snake_case, non_camel_case_types, dead_code)]

use std::ffi::c_void;
use std::sync::OnceLock;

use super::{
    Guid, Handle, Hbitmap, Hbrush, Hcursor, Hdc, Hicon, Hinstance, Hmenu, Hmodule, Hwnd,
    from_wide_nul, load_library, load_proc, to_wide,
};

pub const WM_DESTROY: u32 = 0x0002;
pub const WM_ACTIVATE: u32 = 0x0006;
pub const WM_SETFOCUS: u32 = 0x0007;
pub const WM_KILLFOCUS: u32 = 0x0008;
pub const WM_PAINT: u32 = 0x000F;
pub const WM_CLOSE: u32 = 0x0010;
pub const WM_ERASEBKGND: u32 = 0x0014;
pub const WM_SETTINGCHANGE: u32 = 0x001A;
pub const WM_SETCURSOR: u32 = 0x0020;
pub const WM_KEYDOWN: u32 = 0x0100;
pub const WM_COMMAND: u32 = 0x0111;
pub const WM_TIMER: u32 = 0x0113;
pub const WM_MOUSEMOVE: u32 = 0x0200;
pub const WM_LBUTTONDOWN: u32 = 0x0201;
pub const WM_LBUTTONUP: u32 = 0x0202;
pub const WM_RBUTTONUP: u32 = 0x0205;
pub const WM_MOUSEWHEEL: u32 = 0x020A;
pub const WM_POWERBROADCAST: u32 = 0x0218;
pub const WM_DEVICECHANGE: u32 = 0x0219;
pub const WM_MOUSELEAVE: u32 = 0x02A3;
pub const WM_APP: u32 = 0x8000;

pub const PBT_APMSUSPEND: usize = 0x0004;
pub const PBT_APMRESUMESUSPEND: usize = 0x0007;
pub const PBT_APMRESUMEAUTOMATIC: usize = 0x0012;

pub const WA_INACTIVE: usize = 0;
pub const VK_ESCAPE: usize = 0x1B;

pub const DBT_DEVNODES_CHANGED: usize = 0x0007;
pub const DBT_DEVICEARRIVAL: usize = 0x8000;
pub const DBT_DEVICEREMOVECOMPLETE: usize = 0x8004;
pub const DBT_DEVTYP_DEVICEINTERFACE: u32 = 5;
pub const DEVICE_NOTIFY_WINDOW_HANDLE: u32 = 0x0000_0000;

pub const WS_POPUP: u32 = 0x8000_0000;
pub const WS_EX_TOPMOST: u32 = 0x0000_0008;
pub const WS_EX_TOOLWINDOW: u32 = 0x0000_0080;

pub const SW_HIDE: i32 = 0;
pub const SW_SHOW: i32 = 5;

pub const SWP_NOACTIVATE: u32 = 0x0010;
pub const SWP_SHOWWINDOW: u32 = 0x0040;
pub const HWND_TOPMOST: Hwnd = -1isize as Hwnd;

pub const CS_HREDRAW: u32 = 0x0002;
pub const CS_VREDRAW: u32 = 0x0001;

pub const IDC_ARROW: *const u16 = 32512 as *const u16;
pub const IDC_HAND: *const u16 = 32649 as *const u16;

pub const NIM_ADD: u32 = 0x0000_0000;
pub const NIM_MODIFY: u32 = 0x0000_0001;
pub const NIM_DELETE: u32 = 0x0000_0002;
pub const NIF_MESSAGE: u32 = 0x0000_0001;
pub const NIF_ICON: u32 = 0x0000_0002;
pub const NIF_TIP: u32 = 0x0000_0004;
pub const NIF_INFO: u32 = 0x0000_0010;
pub const NIIF_WARNING: u32 = 0x0000_0002;
pub const NIIF_NOSOUND: u32 = 0x0000_0010;
pub const SM_CXSMICON: i32 = 49;

pub const MF_STRING: u32 = 0x0000_0000;
pub const MF_CHECKED: u32 = 0x0000_0008;
pub const MF_POPUP: u32 = 0x0000_0010;
pub const MF_SEPARATOR: u32 = 0x0000_0800;
pub const TPM_RIGHTBUTTON: u32 = 0x0002;
pub const TPM_RETURNCMD: u32 = 0x0100;
pub const TPM_NONOTIFY: u32 = 0x0080;

pub const GWLP_USERDATA: i32 = -21;
pub const MONITOR_DEFAULTTONEAREST: u32 = 2;
pub const TME_LEAVE: u32 = 0x0000_0002;

pub const HKEY_CURRENT_USER: Handle = 0x8000_0001usize as Handle;
pub const KEY_READ: u32 = 0x20019;
pub const KEY_WRITE: u32 = 0x20006;
pub const REG_SZ: u32 = 1;
pub const REG_DWORD: u32 = 4;

pub const CF_UNICODETEXT: u32 = 13;
pub const GMEM_MOVEABLE: u32 = 0x0002;
pub const SRCCOPY: u32 = 0x00CC_0020;

pub const MB_YESNO: u32 = 0x0000_0004;
pub const MB_ICONWARNING: u32 = 0x0000_0030;
pub const MB_DEFBUTTON2: u32 = 0x0000_0100;
pub const MB_SETFOREGROUND: u32 = 0x0001_0000;
pub const MB_TOPMOST: u32 = 0x0004_0000;
pub const IDYES: i32 = 6;

pub const ERROR_ALREADY_EXISTS: u32 = 183;
pub const ERROR_IO_PENDING: u32 = 997;
pub const WAIT_OBJECT_0: u32 = 0;

pub const GENERIC_READ: u32 = 0x8000_0000;
pub const GENERIC_WRITE: u32 = 0x4000_0000;
pub const FILE_SHARE_READ: u32 = 0x0000_0001;
pub const FILE_SHARE_WRITE: u32 = 0x0000_0002;
pub const OPEN_EXISTING: u32 = 3;
pub const FILE_FLAG_OVERLAPPED: u32 = 0x4000_0000;

pub type WndProc = unsafe extern "system" fn(Hwnd, u32, usize, isize) -> isize;

#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Rect {
    pub fn width(&self) -> i32 {
        self.right - self.left
    }
    pub fn height(&self) -> i32 {
        self.bottom - self.top
    }
    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.left && x < self.right && y >= self.top && y < self.bottom
    }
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
    pub pt: Point,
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
pub struct NotifyIconDataW {
    pub cbSize: u32,
    pub hWnd: Hwnd,
    pub uID: u32,
    pub uFlags: u32,
    pub uCallbackMessage: u32,
    pub hIcon: Hicon,
    pub szTip: [u16; 128],
    pub dwState: u32,
    pub dwStateMask: u32,
    pub szInfo: [u16; 256],
    pub uTimeoutOrVersion: u32,
    pub szInfoTitle: [u16; 64],
    pub dwInfoFlags: u32,
    pub guidItem: Guid,
    pub hBalloonIcon: Hicon,
}

#[repr(C)]
pub struct MonitorInfo {
    pub cbSize: u32,
    pub rcMonitor: Rect,
    pub rcWork: Rect,
    pub dwFlags: u32,
}

#[repr(C)]
pub struct TrackMouseEventStruct {
    pub cbSize: u32,
    pub dwFlags: u32,
    pub hwndTrack: Hwnd,
    pub dwHoverTime: u32,
}

#[repr(C)]
pub struct DevBroadcastDeviceInterfaceW {
    pub dbcc_size: u32,
    pub dbcc_devicetype: u32,
    pub dbcc_reserved: u32,
    pub dbcc_classguid: Guid,
    pub dbcc_name: u16,
}

#[repr(C)]
pub struct Overlapped {
    pub Internal: usize,
    pub InternalHigh: usize,
    pub Offset: u32,
    pub OffsetHigh: u32,
    pub hEvent: Handle,
}

#[link(name = "kernel32")]
unsafe extern "system" {
    pub fn GetModuleHandleW(lpModuleName: *const u16) -> Hinstance;
    pub fn LoadLibraryW(lpLibFileName: *const u16) -> Hmodule;
    pub fn GetProcAddress(hModule: Hmodule, lpProcName: *const i8) -> *mut c_void;
    pub fn CloseHandle(hObject: Handle) -> i32;
    pub fn GetLastError() -> u32;
    pub fn GetCurrentProcess() -> Handle;
    pub fn CreateMutexW(lpMutexAttributes: *mut c_void, bInitialOwner: i32, lpName: *const u16) -> Handle;
    pub fn CreateEventW(lpEventAttributes: *mut c_void, bManualReset: i32, bInitialState: i32, lpName: *const u16) -> Handle;
    pub fn CreateFileW(
        lpFileName: *const u16,
        dwDesiredAccess: u32,
        dwShareMode: u32,
        lpSecurityAttributes: *mut c_void,
        dwCreationDisposition: u32,
        dwFlagsAndAttributes: u32,
        hTemplateFile: Handle,
    ) -> Handle;
    pub fn ReadFile(
        hFile: Handle,
        lpBuffer: *mut u8,
        nNumberOfBytesToRead: u32,
        lpNumberOfBytesRead: *mut u32,
        lpOverlapped: *mut Overlapped,
    ) -> i32;
    pub fn WriteFile(
        hFile: Handle,
        lpBuffer: *const u8,
        nNumberOfBytesToWrite: u32,
        lpNumberOfBytesWritten: *mut u32,
        lpOverlapped: *mut Overlapped,
    ) -> i32;
    pub fn GetOverlappedResult(
        hFile: Handle,
        lpOverlapped: *mut Overlapped,
        lpNumberOfBytesTransferred: *mut u32,
        bWait: i32,
    ) -> i32;
    pub fn CancelIoEx(hFile: Handle, lpOverlapped: *mut Overlapped) -> i32;
    pub fn WaitForSingleObject(hHandle: Handle, dwMilliseconds: u32) -> u32;
    pub fn GlobalAlloc(uFlags: u32, dwBytes: usize) -> Handle;
    pub fn GlobalLock(hMem: Handle) -> *mut c_void;
    pub fn GlobalUnlock(hMem: Handle) -> i32;
    pub fn GlobalFree(hMem: Handle) -> Handle;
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
    pub fn DestroyWindow(hWnd: Hwnd) -> i32;
    pub fn DefWindowProcW(hWnd: Hwnd, msg: u32, wParam: usize, lParam: isize) -> isize;
    pub fn RegisterWindowMessageW(lpString: *const u16) -> u32;
    pub fn GetMessageW(lpMsg: *mut Msg, hWnd: Hwnd, wMsgFilterMin: u32, wMsgFilterMax: u32) -> i32;
    pub fn TranslateMessage(lpMsg: *const Msg) -> i32;
    pub fn DispatchMessageW(lpMsg: *const Msg) -> isize;
    pub fn PostMessageW(hWnd: Hwnd, msg: u32, wParam: usize, lParam: isize) -> i32;
    pub fn PostQuitMessage(nExitCode: i32);
    pub fn ShowWindow(hWnd: Hwnd, nCmdShow: i32) -> i32;
    pub fn IsWindowVisible(hWnd: Hwnd) -> i32;
    pub fn SetWindowPos(hWnd: Hwnd, hWndInsertAfter: Hwnd, x: i32, y: i32, cx: i32, cy: i32, uFlags: u32) -> i32;
    pub fn SetForegroundWindow(hWnd: Hwnd) -> i32;
    pub fn InvalidateRect(hWnd: Hwnd, lpRect: *const Rect, bErase: i32) -> i32;
    pub fn BeginPaint(hWnd: Hwnd, lpPaint: *mut PaintStruct) -> Hdc;
    pub fn EndPaint(hWnd: Hwnd, lpPaint: *const PaintStruct) -> i32;
    pub fn GetClientRect(hWnd: Hwnd, lpRect: *mut Rect) -> i32;
    pub fn GetCursorPos(lpPoint: *mut Point) -> i32;
    pub fn GetSystemMetrics(nIndex: i32) -> i32;
    pub fn MonitorFromPoint(pt: Point, dwFlags: u32) -> Handle;
    pub fn GetMonitorInfoW(hMonitor: Handle, lpmi: *mut MonitorInfo) -> i32;
    pub fn LoadCursorW(hInstance: Hinstance, lpCursorName: *const u16) -> Hcursor;
    pub fn SetCursor(hCursor: Hcursor) -> Hcursor;
    pub fn DestroyIcon(hIcon: Hicon) -> i32;
    pub fn SetWindowLongPtrW(hWnd: Hwnd, nIndex: i32, dwNewLong: isize) -> isize;
    pub fn GetWindowLongPtrW(hWnd: Hwnd, nIndex: i32) -> isize;
    pub fn CreatePopupMenu() -> Hmenu;
    pub fn DestroyMenu(hMenu: Hmenu) -> i32;
    pub fn AppendMenuW(hMenu: Hmenu, uFlags: u32, uIDNewItem: usize, lpNewItem: *const u16) -> i32;
    pub fn TrackPopupMenu(
        hMenu: Hmenu,
        uFlags: u32,
        x: i32,
        y: i32,
        nReserved: i32,
        hWnd: Hwnd,
        prcRect: *const Rect,
    ) -> i32;
    pub fn RegisterDeviceNotificationW(hRecipient: Hwnd, notificationFilter: *const c_void, flags: u32) -> Handle;
    pub fn UnregisterDeviceNotification(handle: Handle) -> i32;
    pub fn TrackMouseEvent(lpEventTrack: *mut TrackMouseEventStruct) -> i32;
    pub fn SetTimer(hWnd: Hwnd, nIDEvent: usize, uElapse: u32, lpTimerFunc: *mut c_void) -> usize;
    pub fn KillTimer(hWnd: Hwnd, uIDEvent: usize) -> i32;
    pub fn OpenClipboard(hWndNewOwner: Hwnd) -> i32;
    pub fn EmptyClipboard() -> i32;
    pub fn SetClipboardData(uFormat: u32, hMem: Handle) -> Handle;
    pub fn CloseClipboard() -> i32;
    pub fn MessageBoxW(hWnd: Hwnd, lpText: *const u16, lpCaption: *const u16, uType: u32) -> i32;
}

#[link(name = "gdi32")]
unsafe extern "system" {
    pub fn CreateCompatibleDC(hdc: Hdc) -> Hdc;
    pub fn DeleteDC(hdc: Hdc) -> i32;
    pub fn CreateCompatibleBitmap(hdc: Hdc, cx: i32, cy: i32) -> Hbitmap;
    pub fn SelectObject(hdc: Hdc, h: *mut c_void) -> *mut c_void;
    pub fn DeleteObject(ho: *mut c_void) -> i32;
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
}

#[link(name = "shell32")]
unsafe extern "system" {
    pub fn Shell_NotifyIconW(dwMessage: u32, lpData: *const NotifyIconDataW) -> i32;
}

#[link(name = "advapi32")]
unsafe extern "system" {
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
    pub fn RegCloseKey(hKey: Handle) -> i32;
}

// --- Dynamic wrappers for optional / version-specific Windows APIs ---

pub fn enable_dpi_awareness() {
    type SetDpiCtxFn = unsafe extern "system" fn(isize) -> i32;
    let user32 = load_library("user32.dll");
    if let Some(f) = unsafe { load_proc::<SetDpiCtxFn>(user32, b"SetProcessDpiAwarenessContext\0") } {
        // DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2 = -4
        unsafe {
            let _ = f(-4isize);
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

pub fn apply_modern_window_style(hwnd: Hwnd, dark_mode: bool, border_bgr: Option<u32>) {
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

            // DWMWA_WINDOW_CORNER_PREFERENCE (33) = DWMWCP_ROUND (2)
            let corner: i32 = 2;
            let _ = dwm_set(hwnd, 33, &corner as *const i32 as *const c_void, 4);

            if let Some(bgr) = border_bgr {
                let _ = dwm_set(hwnd, 34, &bgr as *const u32 as *const c_void, 4);
            }
        }
    }
}

pub fn trim_working_set() {
    type EmptyWsFn = unsafe extern "system" fn(Handle) -> i32;
    static FN: OnceLock<Option<EmptyWsFn>> = OnceLock::new();
    let f = *FN.get_or_init(|| {
        let psapi = load_library("psapi.dll");
        unsafe { load_proc(psapi, b"EmptyWorkingSet\0") }
    });
    if let Some(empty_ws) = f {
        unsafe {
            let _ = empty_ws(GetCurrentProcess());
        }
    }
}

pub fn register_hid_notifications(hwnd: Hwnd, hid_guid: Guid) -> Handle {
    let filter = DevBroadcastDeviceInterfaceW {
        dbcc_size: std::mem::size_of::<DevBroadcastDeviceInterfaceW>() as u32,
        dbcc_devicetype: DBT_DEVTYP_DEVICEINTERFACE,
        dbcc_reserved: 0,
        dbcc_classguid: hid_guid,
        dbcc_name: 0,
    };
    unsafe {
        RegisterDeviceNotificationW(
            hwnd,
            &filter as *const _ as *const c_void,
            DEVICE_NOTIFY_WINDOW_HANDLE,
        )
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

pub fn write_hkcu_string(subkey: &str, value_name: &str, value: &str) -> bool {
    let mut hkey: Handle = std::ptr::null_mut();
    let sub = to_wide(subkey);
    let val = to_wide(value_name);
    let wide_val = to_wide(value);
    unsafe {
        if RegOpenKeyExW(HKEY_CURRENT_USER, sub.as_ptr(), 0, KEY_WRITE, &mut hkey) != 0 {
            return false;
        }
        let res = RegSetValueExW(
            hkey,
            val.as_ptr(),
            0,
            REG_SZ,
            wide_val.as_ptr() as *const u8,
            (wide_val.len() * 2) as u32,
        );
        RegCloseKey(hkey);
        res == 0
    }
}

pub fn delete_hkcu_value(subkey: &str, value_name: &str) -> bool {
    let mut hkey: Handle = std::ptr::null_mut();
    let sub = to_wide(subkey);
    let val = to_wide(value_name);
    unsafe {
        if RegOpenKeyExW(HKEY_CURRENT_USER, sub.as_ptr(), 0, KEY_WRITE, &mut hkey) != 0 {
            return false;
        }
        let res = RegDeleteValueW(hkey, val.as_ptr());
        RegCloseKey(hkey);
        res == 0 || res == 2 // ERROR_FILE_NOT_FOUND
    }
}

pub fn set_clipboard_text(text: &str) -> bool {
    let wide = to_wide(text);
    let byte_len = wide.len() * 2;
    unsafe {
        if OpenClipboard(std::ptr::null_mut()) == 0 {
            return false;
        }
        EmptyClipboard();
        let hmem = GlobalAlloc(GMEM_MOVEABLE, byte_len);
        if hmem.is_null() {
            CloseClipboard();
            return false;
        }
        let ptr = GlobalLock(hmem);
        if ptr.is_null() {
            GlobalFree(hmem);
            CloseClipboard();
            return false;
        }
        std::ptr::copy_nonoverlapping(wide.as_ptr() as *const u8, ptr as *mut u8, byte_len);
        GlobalUnlock(hmem);
        let ok = !SetClipboardData(CF_UNICODETEXT, hmem).is_null();
        if !ok {
            GlobalFree(hmem);
        }
        CloseClipboard();
        ok
    }
}

pub fn confirm_dialog(owner: Hwnd, title: &str, message: &str) -> bool {
    let wide_title = to_wide(title);
    let wide_msg = to_wide(message);
    let flags = MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2 | MB_SETFOREGROUND | MB_TOPMOST;
    unsafe { MessageBoxW(owner, wide_msg.as_ptr(), wide_title.as_ptr(), flags) == IDYES }
}
