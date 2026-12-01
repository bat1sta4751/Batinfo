#![allow(non_snake_case, non_camel_case_types)]

use std::collections::HashMap;
use std::sync::OnceLock;

use super::{Guid, from_wide_nul, load_library, load_proc, to_wide};

const CR_SUCCESS: u32 = 0;
const CM_GETIDLIST_FILTER_PRESENT: u32 = 0x0000_0100;
const CM_LOCATE_DEVNODE_NORMAL: u32 = 0x0000_0000;
const DN_STARTED: u32 = 0x0000_0008;

const DEVPROP_TYPE_BYTE: u32 = 0x0000_0003;
const DEVPROP_TYPE_UINT32: u32 = 0x0000_0007;
const DEVPROP_TYPE_GUID: u32 = 0x0000_000D;
const DEVPROP_TYPE_BOOLEAN: u32 = 0x0000_0011;
const DEVPROP_TYPE_STRING: u32 = 0x0000_0012;

#[repr(C)]
#[derive(Clone, Copy)]
struct DevPropKey {
    fmtid: Guid,
    pid: u32,
}

// DEVPKEY_Bluetooth_Battery = {104EA319-6EE2-4701-BD47-8DDBF425BBE5}, 2
const DEVPKEY_BLUETOOTH_BATTERY: DevPropKey = DevPropKey {
    fmtid: Guid::new(0x104EA319, 0x6EE2, 0x4701, [0xBD, 0x47, 0x8D, 0xDB, 0xF4, 0x25, 0xBB, 0xE5]),
    pid: 2,
};

// DEVPKEY_Device_IsConnected / DEVPKEY_Aep_IsConnected = {83DA6326-97A6-4088-9453-A1923F573B29}, 15
const DEVPKEY_DEVICE_IS_CONNECTED: DevPropKey = DevPropKey {
    fmtid: Guid::new(0x83DA6326, 0x97A6, 0x4088, [0x94, 0x53, 0xA1, 0x92, 0x3F, 0x57, 0x3B, 0x29]),
    pid: 15,
};

// DEVPKEY_Device_FriendlyName = {A45C254E-DF1C-4EFD-8020-67D146A850E0}, 14
const DEVPKEY_DEVICE_FRIENDLY_NAME: DevPropKey = DevPropKey {
    fmtid: Guid::new(0xA45C254E, 0xDF1C, 0x4EFD, [0x80, 0x20, 0x67, 0xD1, 0x46, 0xA8, 0x50, 0xE0]),
    pid: 14,
};

// DEVPKEY_Device_DeviceDesc = {A45C254E-DF1C-4EFD-8020-67D146A850E0}, 2
const DEVPKEY_DEVICE_DESC: DevPropKey = DevPropKey {
    fmtid: Guid::new(0xA45C254E, 0xDF1C, 0x4EFD, [0x80, 0x20, 0x67, 0xD1, 0x46, 0xA8, 0x50, 0xE0]),
    pid: 2,
};

// DEVPKEY_Device_ContainerId = {8C7ED206-3F8A-4827-B3AB-AE9E1FAEFC6C}, 2
const DEVPKEY_DEVICE_CONTAINER_ID: DevPropKey = DevPropKey {
    fmtid: Guid::new(0x8C7ED206, 0x3F8A, 0x4827, [0xB3, 0xAB, 0xAE, 0x9E, 0x1F, 0xAE, 0xFC, 0x6C]),
    pid: 2,
};

#[derive(Debug, Clone)]
pub struct PnpBatteryDevice {
    pub name: String,
    pub battery_percent: u8,
    pub is_connected: bool,
    pub container_id: Guid,
}

struct CfgMgrApi {
    get_id_list_size: unsafe extern "system" fn(*mut u32, *const u16, u32) -> u32,
    get_id_list: unsafe extern "system" fn(*const u16, *mut u16, u32, u32) -> u32,
    locate_devnode: unsafe extern "system" fn(*mut u32, *const u16, u32) -> u32,
    get_devnode_status: unsafe extern "system" fn(*mut u32, *mut u32, u32, u32) -> u32,
    get_devnode_property: unsafe extern "system" fn(u32, *const DevPropKey, *mut u32, *mut u8, *mut u32, u32) -> u32,
}

static CFGMGR_API: OnceLock<Option<CfgMgrApi>> = OnceLock::new();

fn api() -> Option<&'static CfgMgrApi> {
    CFGMGR_API
        .get_or_init(|| unsafe {
            let m = load_library("cfgmgr32.dll");
            if m.is_null() {
                return None;
            }
            Some(CfgMgrApi {
                get_id_list_size: load_proc(m, b"CM_Get_Device_ID_List_SizeW\0")?,
                get_id_list: load_proc(m, b"CM_Get_Device_ID_ListW\0")?,
                locate_devnode: load_proc(m, b"CM_Locate_DevNodeW\0")?,
                get_devnode_status: load_proc(m, b"CM_Get_DevNode_Status\0")?,
                get_devnode_property: load_proc(m, b"CM_Get_DevNode_PropertyW\0")?,
            })
        })
        .as_ref()
}

pub fn enumerate_pnp_battery_devices() -> Vec<PnpBatteryDevice> {
    let mut results = Vec::new();
    let Some(api) = api() else {
        return results;
    };

    let mut char_count = 0u32;
    if unsafe { (api.get_id_list_size)(&mut char_count, std::ptr::null(), CM_GETIDLIST_FILTER_PRESENT) }
        != CR_SUCCESS
        || char_count == 0
    {
        return results;
    }

    let mut buf = vec![0u16; char_count as usize];
    if unsafe { (api.get_id_list)(std::ptr::null(), buf.as_mut_ptr(), char_count, CM_GETIDLIST_FILTER_PRESENT) }
        != CR_SUCCESS
    {
        return results;
    }

    struct RawBatNode {
        name: String,
        battery_percent: u8,
        container_id: Guid,
        own_connected: Option<bool>,
        dn_started: bool,
    }

    // Track DEVPKEY_Device_IsConnected ({83DA6326-...} 15) on parent BTHENUM\Dev_* and BTHLE\Dev_* nodes
    // by ContainerId as a fallback for child nodes that don't expose IsConnected directly.
    let mut dev_node_connected: HashMap<String, bool> = HashMap::new();
    let mut raw_nodes: Vec<RawBatNode> = Vec::new();

    let mut pos = 0usize;
    while pos < buf.len() {
        let Some(rel_end) = buf[pos..].iter().position(|&c| c == 0) else {
            break;
        };
        if rel_end == 0 {
            break;
        }
        let instance_id = String::from_utf16_lossy(&buf[pos..pos + rel_end]);
        pos += rel_end + 1;

        let upper = instance_id.to_ascii_uppercase();
        if !upper.starts_with("BTH") {
            continue;
        }

        let wide_id = to_wide(&instance_id);
        let mut dev_inst = 0u32;
        if unsafe { (api.locate_devnode)(&mut dev_inst, wide_id.as_ptr(), CM_LOCATE_DEVNODE_NORMAL) } != CR_SUCCESS {
            continue;
        }

        let own_connected = try_get_bool_prop(api, dev_inst, DEVPKEY_DEVICE_IS_CONNECTED);
        let bat_opt = try_get_battery_percent(api, dev_inst);

        if own_connected.is_none() && bat_opt.is_none() {
            continue;
        }

        let container_id = try_get_guid_prop(api, dev_inst, DEVPKEY_DEVICE_CONTAINER_ID);
        let is_parent_dev = upper.starts_with(r"BTHENUM\DEV_") || upper.starts_with(r"BTHLE\DEV_");
        if is_parent_dev {
            if let Some(conn) = own_connected {
                if !container_id.is_zero() {
                    let key = container_id.to_hex();
                    dev_node_connected
                        .entry(key)
                        .and_modify(|existing| *existing = *existing || conn)
                        .or_insert(conn);
                }
            }
        }

        let Some(pct) = bat_opt else {
            continue;
        };

        let mut status = 0u32;
        let mut problem = 0u32;
        let dn_started = unsafe { (api.get_devnode_status)(&mut status, &mut problem, dev_inst, 0) } == CR_SUCCESS
            && (status & DN_STARTED) != 0;

        let name = try_get_string_prop(api, dev_inst, DEVPKEY_DEVICE_FRIENDLY_NAME)
            .or_else(|| try_get_string_prop(api, dev_inst, DEVPKEY_DEVICE_DESC))
            .unwrap_or(instance_id);

        raw_nodes.push(RawBatNode {
            name: name.trim().to_string(),
            battery_percent: pct,
            container_id,
            own_connected,
            dn_started,
        });
    }

    for node in raw_nodes {
        let parent_state = if !node.container_id.is_zero() {
            dev_node_connected.get(&node.container_id.to_hex()).copied()
        } else {
            None
        };

        // Trust the battery node's own DEVPKEY_Device_IsConnected first (critical so disconnected HFP or
        // BLE Dev_* nodes accurately report false instead of stale cached percentages), falling back to
        // the parent BTH*\Dev_* node's IsConnected, then DN_STARTED.
        let is_connected = match (node.own_connected, parent_state) {
            (Some(c), _) => c,
            (None, Some(c)) => c,
            (None, None) => node.dn_started,
        };

        results.push(PnpBatteryDevice {
            name: node.name,
            battery_percent: node.battery_percent,
            is_connected,
            container_id: node.container_id,
        });
    }

    results
}

fn try_get_battery_percent(api: &CfgMgrApi, dev_inst: u32) -> Option<u8> {
    let mut prop_type = 0u32;
    let mut size = 4u32;
    let mut buf = [0u8; 4];
    let cr = unsafe {
        (api.get_devnode_property)(
            dev_inst,
            &DEVPKEY_BLUETOOTH_BATTERY,
            &mut prop_type,
            buf.as_mut_ptr(),
            &mut size,
            0,
        )
    };
    if cr != CR_SUCCESS || size == 0 {
        return None;
    }
    if prop_type == DEVPROP_TYPE_BYTE && size >= 1 && buf[0] <= 100 {
        return Some(buf[0]);
    }
    if prop_type == DEVPROP_TYPE_UINT32 && size >= 4 {
        let v = u32::from_le_bytes(buf);
        if v <= 100 {
            return Some(v as u8);
        }
    }
    None
}

fn try_get_bool_prop(api: &CfgMgrApi, dev_inst: u32, key: DevPropKey) -> Option<bool> {
    let mut prop_type = 0u32;
    let mut size = 4u32;
    let mut buf = [0u8; 4];
    let cr = unsafe {
        (api.get_devnode_property)(dev_inst, &key, &mut prop_type, buf.as_mut_ptr(), &mut size, 0)
    };
    if cr != CR_SUCCESS || size == 0 {
        return None;
    }
    if prop_type == DEVPROP_TYPE_BOOLEAN || prop_type == DEVPROP_TYPE_BYTE {
        // Windows DEVPROP_TRUE = 0xFF (-1), DEVPROP_FALSE = 0x00
        return Some(buf[0] != 0);
    }
    if prop_type == DEVPROP_TYPE_UINT32 && size >= 4 {
        return Some(u32::from_le_bytes(buf) != 0);
    }
    None
}

fn try_get_string_prop(api: &CfgMgrApi, dev_inst: u32, key: DevPropKey) -> Option<String> {
    let mut prop_type = 0u32;
    let mut size = 0u32;
    unsafe {
        let _ = (api.get_devnode_property)(dev_inst, &key, &mut prop_type, std::ptr::null_mut(), &mut size, 0);
    }
    if size == 0 || size > 1024 || prop_type != DEVPROP_TYPE_STRING {
        return None;
    }
    let mut buf = vec![0u8; size as usize];
    if unsafe { (api.get_devnode_property)(dev_inst, &key, &mut prop_type, buf.as_mut_ptr(), &mut size, 0) }
        != CR_SUCCESS
    {
        return None;
    }
    let wide: Vec<u16> = buf
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .collect();
    let s = from_wide_nul(&wide).trim().to_string();
    if s.is_empty() { None } else { Some(s) }
}

fn try_get_guid_prop(api: &CfgMgrApi, dev_inst: u32, key: DevPropKey) -> Guid {
    let mut prop_type = 0u32;
    let mut size = 16u32;
    let mut buf = [0u8; 16];
    let cr = unsafe {
        (api.get_devnode_property)(dev_inst, &key, &mut prop_type, buf.as_mut_ptr(), &mut size, 0)
    };
    if cr == CR_SUCCESS && prop_type == DEVPROP_TYPE_GUID && size == 16 {
        Guid {
            data1: u32::from_le_bytes([buf[0], buf[1], buf[2], buf[3]]),
            data2: u16::from_le_bytes([buf[4], buf[5]]),
            data3: u16::from_le_bytes([buf[6], buf[7]]),
            data4: [buf[8], buf[9], buf[10], buf[11], buf[12], buf[13], buf[14], buf[15]],
        }
    } else {
        Guid::default()
    }
}
