pub mod cfgmgr;
pub mod gdiplus;
pub mod hid;
pub mod win32;
pub mod xinput;

use std::ffi::c_void;

pub type Handle = *mut c_void;
pub type Hwnd = *mut c_void;
pub type Hdc = *mut c_void;
pub type Hicon = *mut c_void;
pub type Hmenu = *mut c_void;
pub type Hinstance = *mut c_void;
pub type Hmodule = *mut c_void;
pub type Hbitmap = *mut c_void;
pub type Hbrush = *mut c_void;
pub type Hcursor = *mut c_void;

pub const INVALID_HANDLE_VALUE: Handle = -1isize as Handle;

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Guid {
    pub data1: u32,
    pub data2: u16,
    pub data3: u16,
    pub data4: [u8; 8],
}

impl Guid {
    pub const fn new(data1: u32, data2: u16, data3: u16, data4: [u8; 8]) -> Self {
        Self {
            data1,
            data2,
            data3,
            data4,
        }
    }

    pub fn is_zero(&self) -> bool {
        self.data1 == 0 && self.data2 == 0 && self.data3 == 0 && self.data4 == [0; 8]
    }

    pub fn to_hex(&self) -> String {
        format!(
            "{:08x}{:04x}{:04x}{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
            self.data1,
            self.data2,
            self.data3,
            self.data4[0],
            self.data4[1],
            self.data4[2],
            self.data4[3],
            self.data4[4],
            self.data4[5],
            self.data4[6],
            self.data4[7]
        )
    }
}

pub fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn from_wide_nul(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

pub struct OwnedHandle(pub Handle);

impl OwnedHandle {
    pub fn is_valid(&self) -> bool {
        !self.0.is_null() && self.0 != INVALID_HANDLE_VALUE
    }
}

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        if self.is_valid() {
            unsafe {
                win32::CloseHandle(self.0);
            }
            self.0 = std::ptr::null_mut();
        }
    }
}

pub unsafe fn load_proc<T>(module: Hmodule, name: &[u8]) -> Option<T> {
    if module.is_null() {
        return None;
    }
    let ptr = unsafe { win32::GetProcAddress(module, name.as_ptr() as *const i8) };
    if ptr.is_null() {
        None
    } else {
        Some(unsafe { std::mem::transmute_copy(&ptr) })
    }
}

pub fn load_library(name: &str) -> Hmodule {
    let wide = to_wide(name);
    unsafe { win32::LoadLibraryW(wide.as_ptr()) }
}
