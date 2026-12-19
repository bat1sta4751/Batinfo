#![allow(non_snake_case, non_camel_case_types, dead_code)]

use std::ffi::c_void;
use std::sync::OnceLock;

use super::{
    Guid, Handle, OwnedHandle, from_wide_nul, load_library, load_proc, to_wide, win32,
};

const DIGCF_PRESENT: u32 = 0x0000_0002;
const DIGCF_DEVICEINTERFACE: u32 = 0x0000_0010;
const HIDP_STATUS_SUCCESS: u32 = 0x0011_0000;

pub const HIDP_INPUT: i32 = 0;
pub const HIDP_FEATURE: i32 = 2;

#[derive(Debug, Clone)]
pub struct HidDeviceDescriptor {
    pub device_path: String,
    pub vendor_id: u16,
    pub product_id: u16,
    pub version_number: u16,
    pub usage_page: u16,
    pub usage: u16,
    pub input_report_len: u16,
    pub output_report_len: u16,
    pub feature_report_len: u16,
    pub product_name: Option<String>,
    pub manufacturer: Option<String>,
    pub serial_number: Option<String>,
}

#[repr(C)]
struct SpDeviceInterfaceData {
    cb_size: u32,
    interface_class_guid: Guid,
    flags: u32,
    reserved: usize,
}

#[repr(C)]
struct HiddAttributes {
    size: u32,
    vendor_id: u16,
    product_id: u16,
    version_number: u16,
}

#[repr(C)]
struct HidpCaps {
    usage: u16,
    usage_page: u16,
    input_report_byte_length: u16,
    output_report_byte_length: u16,
    feature_report_byte_length: u16,
    reserved: [u16; 17],
    number_link_collection_nodes: u16,
    number_input_button_caps: u16,
    number_input_value_caps: u16,
    number_input_data_indices: u16,
    number_output_button_caps: u16,
    number_output_value_caps: u16,
    number_output_data_indices: u16,
    number_feature_button_caps: u16,
    number_feature_value_caps: u16,
    number_feature_data_indices: u16,
}

/// Exact 72-byte layout matching Windows SDK hidpi.h HIDP_VALUE_CAPS.
#[repr(C)]
#[derive(Clone, Copy)]
struct HidpValueCaps {
    usage_page: u16,         // 0
    report_id: u8,           // 2
    is_alias: u8,            // 3
    bit_field: u16,          // 4
    link_collection: u16,    // 6
    link_usage: u16,         // 8
    link_usage_page: u16,    // 10
    is_range: u8,            // 12
    is_string_range: u8,     // 13
    is_designator_range: u8, // 14
    is_absolute: u8,         // 15
    has_null: u8,            // 16
    reserved: u8,            // 17
    bit_size: u16,           // 18
    report_count: u16,       // 20
    reserved2: [u16; 5],     // 22..32
    units_exp: u32,          // 32
    units: u32,              // 36
    logical_min: i32,        // 40
    logical_max: i32,        // 44
    physical_min: i32,       // 48
    physical_max: i32,       // 52
    usage_min_or_usage: u16, // 56
    usage_max: u16,          // 58
    tail: [u16; 6],          // 60..72
}

struct HidApi {
    get_hid_guid: unsafe extern "system" fn(*mut Guid),
    get_attributes: unsafe extern "system" fn(Handle, *mut HiddAttributes) -> u8,
    get_preparsed_data: unsafe extern "system" fn(Handle, *mut *mut c_void) -> u8,
    free_preparsed_data: unsafe extern "system" fn(*mut c_void) -> u8,
    get_caps: unsafe extern "system" fn(*mut c_void, *mut HidpCaps) -> u32,
    get_value_caps: unsafe extern "system" fn(i32, *mut HidpValueCaps, *mut u16, *mut c_void) -> u32,
    get_usage_value: unsafe extern "system" fn(i32, u16, u16, u16, *mut u32, *mut c_void, *const u8, u32) -> u32,
    get_product_string: unsafe extern "system" fn(Handle, *mut u16, u32) -> u8,
    get_manufacturer_string: unsafe extern "system" fn(Handle, *mut u16, u32) -> u8,
    get_serial_string: unsafe extern "system" fn(Handle, *mut u16, u32) -> u8,
    get_feature: unsafe extern "system" fn(Handle, *mut u8, u32) -> u8,
    set_feature: unsafe extern "system" fn(Handle, *const u8, u32) -> u8,
    get_input_report: unsafe extern "system" fn(Handle, *mut u8, u32) -> u8,
    flush_queue: unsafe extern "system" fn(Handle) -> u8,

    setup_get_class_devs: unsafe extern "system" fn(*const Guid, *const u16, Handle, u32) -> Handle,
    setup_enum_interfaces: unsafe extern "system" fn(Handle, *mut c_void, *const Guid, u32, *mut SpDeviceInterfaceData) -> i32,
    setup_get_detail: unsafe extern "system" fn(Handle, *mut SpDeviceInterfaceData, *mut c_void, u32, *mut u32, *mut c_void) -> i32,
    setup_destroy_list: unsafe extern "system" fn(Handle) -> i32,
}

static HID_API: OnceLock<Option<HidApi>> = OnceLock::new();

fn api() -> Option<&'static HidApi> {
    HID_API
        .get_or_init(|| unsafe {
            let hid = load_library("hid.dll");
            let setup = load_library("setupapi.dll");
            if hid.is_null() || setup.is_null() {
                return None;
            }
            Some(HidApi {
                get_hid_guid: load_proc(hid, b"HidD_GetHidGuid\0")?,
                get_attributes: load_proc(hid, b"HidD_GetAttributes\0")?,
                get_preparsed_data: load_proc(hid, b"HidD_GetPreparsedData\0")?,
                free_preparsed_data: load_proc(hid, b"HidD_FreePreparsedData\0")?,
                get_caps: load_proc(hid, b"HidP_GetCaps\0")?,
                get_value_caps: load_proc(hid, b"HidP_GetValueCaps\0")?,
                get_usage_value: load_proc(hid, b"HidP_GetUsageValue\0")?,
                get_product_string: load_proc(hid, b"HidD_GetProductString\0")?,
                get_manufacturer_string: load_proc(hid, b"HidD_GetManufacturerString\0")?,
                get_serial_string: load_proc(hid, b"HidD_GetSerialNumberString\0")?,
                get_feature: load_proc(hid, b"HidD_GetFeature\0")?,
                set_feature: load_proc(hid, b"HidD_SetFeature\0")?,
                get_input_report: load_proc(hid, b"HidD_GetInputReport\0")?,
                flush_queue: load_proc(hid, b"HidD_FlushQueue\0")?,

                setup_get_class_devs: load_proc(setup, b"SetupDiGetClassDevsW\0")?,
                setup_enum_interfaces: load_proc(setup, b"SetupDiEnumDeviceInterfaces\0")?,
                setup_get_detail: load_proc(setup, b"SetupDiGetDeviceInterfaceDetailW\0")?,
                setup_destroy_list: load_proc(setup, b"SetupDiDestroyDeviceInfoList\0")?,
            })
        })
        .as_ref()
}

pub fn get_hid_guid() -> Option<Guid> {
    let api = api()?;
    let mut guid = Guid::default();
    unsafe { (api.get_hid_guid)(&mut guid) };
    Some(guid)
}

/// Returns true if a Windows HID device interface path belongs to a Classic Bluetooth (`00001124`)
/// or Bluetooth Low Energy (`00001812` / `bth`) transport.
pub fn is_bluetooth_hid_path(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    lower.contains("bth") || lower.contains("00001124-") || lower.contains("00001812-")
}

pub fn open_device(path: &str, read: bool, write: bool, overlapped: bool) -> OwnedHandle {
    let mut access = 0u32;
    if read {
        access |= win32::GENERIC_READ;
    }
    if write {
        access |= win32::GENERIC_WRITE;
    }
    let flags = if overlapped { win32::FILE_FLAG_OVERLAPPED } else { 0 };
    let wide = to_wide(path);
    let h = unsafe {
        win32::CreateFileW(
            wide.as_ptr(),
            access,
            win32::FILE_SHARE_READ | win32::FILE_SHARE_WRITE,
            std::ptr::null_mut(),
            win32::OPEN_EXISTING,
            flags,
            std::ptr::null_mut(),
        )
    };
    OwnedHandle(h)
}

pub fn flush_queue(handle: &OwnedHandle) {
    if let Some(api) = api() {
        unsafe {
            let _ = (api.flush_queue)(handle.0);
        }
    }
}

pub fn get_feature(handle: &OwnedHandle, buf: &mut [u8]) -> bool {
    let Some(api) = api() else { return false };
    unsafe { (api.get_feature)(handle.0, buf.as_mut_ptr(), buf.len() as u32) != 0 }
}

pub fn set_feature(handle: &OwnedHandle, buf: &[u8]) -> bool {
    let Some(api) = api() else { return false };
    unsafe { (api.set_feature)(handle.0, buf.as_ptr(), buf.len() as u32) != 0 }
}

pub fn get_input_report(handle: &OwnedHandle, buf: &mut [u8]) -> bool {
    let Some(api) = api() else { return false };
    unsafe { (api.get_input_report)(handle.0, buf.as_mut_ptr(), buf.len() as u32) != 0 }
}

pub fn enumerate_devices() -> Vec<HidDeviceDescriptor> {
    let mut results = Vec::new();
    let Some(api) = api() else {
        return results;
    };

    let mut hid_guid = Guid::default();
    unsafe { (api.get_hid_guid)(&mut hid_guid) };

    let info_set = unsafe {
        (api.setup_get_class_devs)(
            &hid_guid,
            std::ptr::null(),
            std::ptr::null_mut(),
            DIGCF_PRESENT | DIGCF_DEVICEINTERFACE,
        )
    };
    if info_set.is_null() || info_set == super::INVALID_HANDLE_VALUE {
        return results;
    }

    let mut iface_data = SpDeviceInterfaceData {
        cb_size: std::mem::size_of::<SpDeviceInterfaceData>() as u32,
        interface_class_guid: Guid::default(),
        flags: 0,
        reserved: 0,
    };

    let mut index = 0u32;
    loop {
        let ok = unsafe {
            (api.setup_enum_interfaces)(info_set, std::ptr::null_mut(), &hid_guid, index, &mut iface_data)
        };
        if ok == 0 {
            break;
        }
        index += 1;

        let mut required_size = 0u32;
        unsafe {
            let _ = (api.setup_get_detail)(
                info_set,
                &mut iface_data,
                std::ptr::null_mut(),
                0,
                &mut required_size,
                std::ptr::null_mut(),
            );
        }
        if required_size <= 4 || required_size > 4096 {
            continue;
        }

        let mut detail_buf = vec![0u8; required_size as usize];
        let cb_size: u32 = if std::mem::size_of::<usize>() == 8 { 8 } else { 6 };
        detail_buf[..4].copy_from_slice(&cb_size.to_ne_bytes());

        let ok_detail = unsafe {
            (api.setup_get_detail)(
                info_set,
                &mut iface_data,
                detail_buf.as_mut_ptr() as *mut c_void,
                required_size,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        if ok_detail == 0 {
            continue;
        }

        let wide_slice = unsafe {
            std::slice::from_raw_parts(
                detail_buf.as_ptr().add(4) as *const u16,
                (detail_buf.len() - 4) / 2,
            )
        };
        let path = from_wide_nul(wide_slice);
        if path.is_empty() {
            continue;
        }

        if let Some(desc) = inspect_device(api, path) {
            results.push(desc);
        }
    }

    unsafe {
        let _ = (api.setup_destroy_list)(info_set);
    }
    results
}

fn inspect_device(api: &HidApi, device_path: String) -> Option<HidDeviceDescriptor> {
    let handle = open_device(&device_path, false, false, false);
    if !handle.is_valid() {
        return None;
    }

    let mut attrs = HiddAttributes {
        size: std::mem::size_of::<HiddAttributes>() as u32,
        vendor_id: 0,
        product_id: 0,
        version_number: 0,
    };
    if unsafe { (api.get_attributes)(handle.0, &mut attrs) } == 0 {
        return None;
    }

    let (mut usage_page, mut usage, mut in_len, mut out_len, mut feat_len) = (0, 0, 0, 0, 0);
    let mut preparsed: *mut c_void = std::ptr::null_mut();
    if unsafe { (api.get_preparsed_data)(handle.0, &mut preparsed) } != 0 && !preparsed.is_null() {
        let mut caps: HidpCaps = unsafe { std::mem::zeroed() };
        if unsafe { (api.get_caps)(preparsed, &mut caps) } == HIDP_STATUS_SUCCESS {
            usage_page = caps.usage_page;
            usage = caps.usage;
            in_len = caps.input_report_byte_length;
            out_len = caps.output_report_byte_length;
            feat_len = caps.feature_report_byte_length;
        }
        unsafe {
            let _ = (api.free_preparsed_data)(preparsed);
        }
    }

    Some(HidDeviceDescriptor {
        device_path,
        vendor_id: attrs.vendor_id,
        product_id: attrs.product_id,
        version_number: attrs.version_number,
        usage_page,
        usage,
        input_report_len: in_len,
        output_report_len: out_len,
        feature_report_len: feat_len,
        product_name: read_hid_string(handle.0, api.get_product_string),
        manufacturer: None,
        serial_number: read_hid_string(handle.0, api.get_serial_string),
    })
}

fn read_hid_string(
    handle: Handle,
    reader: unsafe extern "system" fn(Handle, *mut u16, u32) -> u8,
) -> Option<String> {
    let mut buf = [0u16; 128];
    if unsafe { reader(handle, buf.as_mut_ptr(), (buf.len() * 2) as u32) } == 0 {
        return None;
    }
    let s = from_wide_nul(&buf).trim().to_string();
    if s.is_empty() { None } else { Some(s) }
}

pub fn try_read_standard_usage_value(
    handle: &OwnedHandle,
    report_type: i32,
    target_usage_page: u16,
    target_usage: u16,
) -> Option<(u32, i32, i32)> {
    let api = api()?;
    let mut preparsed: *mut c_void = std::ptr::null_mut();
    if unsafe { (api.get_preparsed_data)(handle.0, &mut preparsed) } == 0 || preparsed.is_null() {
        return None;
    }

    let result = (|| {
        let mut caps: HidpCaps = unsafe { std::mem::zeroed() };
        if unsafe { (api.get_caps)(preparsed, &mut caps) } != HIDP_STATUS_SUCCESS {
            return None;
        }

        let mut count = if report_type == HIDP_FEATURE {
            caps.number_feature_value_caps
        } else {
            caps.number_input_value_caps
        };
        let report_len = if report_type == HIDP_FEATURE {
            caps.feature_report_byte_length
        } else {
            caps.input_report_byte_length
        } as usize;

        if count == 0 || report_len == 0 {
            return None;
        }

        let mut vcaps: Vec<HidpValueCaps> = vec![unsafe { std::mem::zeroed() }; count as usize];
        if unsafe { (api.get_value_caps)(report_type, vcaps.as_mut_ptr(), &mut count, preparsed) }
            != HIDP_STATUS_SUCCESS
        {
            return None;
        }

        for cap in &vcaps[..count as usize] {
            if cap.usage_page != target_usage_page {
                continue;
            }
            let matches = if cap.is_range != 0 {
                target_usage >= cap.usage_min_or_usage && target_usage <= cap.usage_max
            } else {
                cap.usage_min_or_usage == target_usage
            };
            if !matches {
                continue;
            }

            let mut report = vec![0u8; report_len];
            report[0] = cap.report_id;
            let ok = if report_type == HIDP_FEATURE {
                unsafe { (api.get_feature)(handle.0, report.as_mut_ptr(), report.len() as u32) != 0 }
            } else {
                unsafe { (api.get_input_report)(handle.0, report.as_mut_ptr(), report.len() as u32) != 0 }
            };
            if !ok {
                continue;
            }

            let mut raw_val = 0u32;
            if unsafe {
                (api.get_usage_value)(
                    report_type,
                    target_usage_page,
                    cap.link_collection,
                    target_usage,
                    &mut raw_val,
                    preparsed,
                    report.as_ptr(),
                    report.len() as u32,
                )
            } == HIDP_STATUS_SUCCESS
            {
                return Some((raw_val, cap.logical_min, cap.logical_max));
            }
        }
        None
    })();

    unsafe {
        let _ = (api.free_preparsed_data)(preparsed);
    }
    result
}

pub fn write_overlapped(handle: &OwnedHandle, buf: &[u8], timeout_ms: u32) -> i32 {
    let evt = OwnedHandle(unsafe { win32::CreateEventW(std::ptr::null_mut(), 1, 0, std::ptr::null()) });
    if !evt.is_valid() {
        return -1;
    }

    let mut ov = win32::Overlapped {
        Internal: 0,
        InternalHigh: 0,
        Offset: 0,
        OffsetHigh: 0,
        hEvent: evt.0,
    };
    let mut written = 0u32;
    let ok = unsafe { win32::WriteFile(handle.0, buf.as_ptr(), buf.len() as u32, &mut written, &mut ov) };
    if ok != 0 {
        return written as i32;
    }

    if unsafe { win32::GetLastError() } != win32::ERROR_IO_PENDING {
        return -1;
    }

    let wait = unsafe { win32::WaitForSingleObject(evt.0, timeout_ms) };
    if wait == win32::WAIT_OBJECT_0
        && unsafe { win32::GetOverlappedResult(handle.0, &mut ov, &mut written, 0) } != 0
    {
        return written as i32;
    }

    unsafe {
        let _ = win32::CancelIoEx(handle.0, &mut ov);
    }
    -1
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadResult {
    Data(usize),
    Timeout,
    Error,
}

pub fn read_overlapped_status(handle: &OwnedHandle, buf: &mut [u8], timeout_ms: u32) -> ReadResult {
    let evt = OwnedHandle(unsafe { win32::CreateEventW(std::ptr::null_mut(), 1, 0, std::ptr::null()) });
    if !evt.is_valid() {
        return ReadResult::Error;
    }

    let mut ov = win32::Overlapped {
        Internal: 0,
        InternalHigh: 0,
        Offset: 0,
        OffsetHigh: 0,
        hEvent: evt.0,
    };
    let mut bytes_read = 0u32;
    let ok = unsafe { win32::ReadFile(handle.0, buf.as_mut_ptr(), buf.len() as u32, &mut bytes_read, &mut ov) };
    if ok != 0 {
        return ReadResult::Data(bytes_read as usize);
    }

    if unsafe { win32::GetLastError() } != win32::ERROR_IO_PENDING {
        return ReadResult::Error;
    }

    let wait = unsafe { win32::WaitForSingleObject(evt.0, timeout_ms) };
    if wait == win32::WAIT_OBJECT_0 {
        if unsafe { win32::GetOverlappedResult(handle.0, &mut ov, &mut bytes_read, 0) } != 0 {
            return ReadResult::Data(bytes_read as usize);
        }
        return ReadResult::Error;
    }

    unsafe {
        let _ = win32::CancelIoEx(handle.0, &mut ov);
    }
    ReadResult::Timeout
}

pub fn read_overlapped(handle: &OwnedHandle, buf: &mut [u8], timeout_ms: u32) -> i32 {
    match read_overlapped_status(handle, buf, timeout_ms) {
        ReadResult::Data(n) => n as i32,
        ReadResult::Timeout | ReadResult::Error => -1,
    }
}
