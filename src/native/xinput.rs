#![allow(non_snake_case, non_camel_case_types, dead_code)]

use std::sync::OnceLock;

use super::{load_library, load_proc};

pub const ERROR_SUCCESS: u32 = 0;

pub const BATTERY_DEVTYPE_GAMEPAD: u8 = 0x00;
pub const BATTERY_TYPE_DISCONNECTED: u8 = 0x00;
pub const BATTERY_TYPE_WIRED: u8 = 0x01;
pub const BATTERY_TYPE_ALKALINE: u8 = 0x02;
pub const BATTERY_TYPE_NIMH: u8 = 0x03;

pub const BATTERY_LEVEL_EMPTY: u8 = 0x00;
pub const BATTERY_LEVEL_LOW: u8 = 0x01;
pub const BATTERY_LEVEL_MEDIUM: u8 = 0x02;
pub const BATTERY_LEVEL_FULL: u8 = 0x03;

#[repr(C)]
#[derive(Default)]
pub struct XInputGamepad {
    pub buttons: u16,
    pub left_trigger: u8,
    pub right_trigger: u8,
    pub thumb_lx: i16,
    pub thumb_ly: i16,
    pub thumb_rx: i16,
    pub thumb_ry: i16,
}

#[repr(C)]
#[derive(Default)]
pub struct XInputState {
    pub packet_number: u32,
    pub gamepad: XInputGamepad,
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
pub struct XInputBatteryInformation {
    pub battery_type: u8,
    pub battery_level: u8,
}

struct XInputApi {
    get_state: unsafe extern "system" fn(u32, *mut XInputState) -> u32,
    get_battery: unsafe extern "system" fn(u32, u8, *mut XInputBatteryInformation) -> u32,
}

static XINPUT_API: OnceLock<Option<XInputApi>> = OnceLock::new();

fn api() -> Option<&'static XInputApi> {
    XINPUT_API
        .get_or_init(|| unsafe {
            let m = load_library("xinput1_4.dll");
            if m.is_null() {
                return None;
            }
            Some(XInputApi {
                get_state: load_proc(m, b"XInputGetState\0")?,
                get_battery: load_proc(m, b"XInputGetBatteryInformation\0")?,
            })
        })
        .as_ref()
}

pub fn get_gamepad_battery(user_index: u32) -> Option<XInputBatteryInformation> {
    let api = api()?;
    let mut state = XInputState::default();
    if unsafe { (api.get_state)(user_index, &mut state) } != ERROR_SUCCESS {
        return None;
    }
    let mut bat = XInputBatteryInformation::default();
    if unsafe { (api.get_battery)(user_index, BATTERY_DEVTYPE_GAMEPAD, &mut bat) } != ERROR_SUCCESS {
        return None;
    }
    Some(bat)
}
