pub mod asus_rog;
pub mod attack_shark;
pub mod bluetooth_pnp;
pub mod corsair;
pub mod glorious;
pub mod hyperx;
pub mod logitech;
pub mod nintendo;
pub mod playstation;
pub mod razer;
pub mod royuan;
pub mod standard_hid;
pub mod steelseries;
pub mod xbox;

use crate::models::{DeviceBatteryInfo, PeripheralKind};
use crate::native::hid::HidDeviceDescriptor;

pub trait BatteryProvider: Send + Sync {
    fn query(&self, hid_devices: &[HidDeviceDescriptor]) -> Vec<DeviceBatteryInfo>;
}

pub fn classify_device(name: Option<&str>, usage_page: u16, usage: u16) -> PeripheralKind {
    if let Some(raw) = name {
        let n = raw.to_ascii_lowercase();
        if n.contains("dualsense")
            || n.contains("dualshock")
            || n.contains("xbox")
            || n.contains("controller")
            || n.contains("gamepad")
            || n.contains("8bitdo")
            || n.contains("joy-con")
            || n.contains("switch pro")
            || n.contains("nintendo")
            || n.contains("snes")
            || n.contains("n64")
        {
            return PeripheralKind::Controller;
        }
        if n.contains("airpods")
            || n.contains("buds")
            || n.contains("earbud")
            || n.contains("gamebuds")
            || n.contains("wf-")
            || n.contains("wave beam")
            || n.contains("freebuds")
        {
            return PeripheralKind::Earbuds;
        }
        if n.contains("headset")
            || n.contains("headphone")
            || n.contains("arctis")
            || n.contains("nova")
            || n.contains("virtuoso")
            || n.contains("hs55")
            || n.contains("hs65")
            || n.contains("hs70")
            || n.contains("hs80")
            || n.contains("void")
            || n.contains("blackshark")
            || n.contains("barracuda")
            || n.contains("kraken")
            || n.contains("kaira")
            || n.contains("nari")
            || n.contains("cloud")
            || n.contains("g435")
            || n.contains("g522")
            || n.contains("g533")
            || n.contains("g535")
            || n.contains("g733")
            || n.contains("g735")
            || n.contains("g933")
            || n.contains("g935")
            || n.contains("zone wireless")
            || n.contains("zone vibe")
            || n.contains("astro")
            || n.contains("inzone")
            || n.contains("stealth")
            || n.contains("bose")
            || n.contains("sennheiser")
            || n.contains("momentum")
            || n.contains("wh-")
            || n.contains("audio")
        {
            return PeripheralKind::Headset;
        }
        if n.contains("keyboard")
            || n.contains("keychron")
            || n.contains("nuphy")
            || n.contains("epomaker")
            || n.contains("yunzii")
            || n.contains("aula")
            || n.contains("wooting")
            || n.contains("g613")
            || n.contains("g715")
            || n.contains("g915")
            || n.contains("pro x tkl")
            || n.contains("mx keys")
            || n.contains("mx mechanical")
            || n.contains("wave keys")
            || n.contains("pop keys")
            || n.contains("pebble keys")
            || n.contains("k860")
            || n.contains("k780")
            || n.contains("k650")
            || n.contains("k380")
            || n.contains("blackwidow")
            || n.contains("deathstalker")
            || n.contains("huntsman")
            || n.contains("pro type")
            || n.contains("apex")
            || n.contains("k57")
            || n.contains("k63")
            || n.contains("k65")
            || n.contains("k70")
            || n.contains("k100")
            || n.contains("alloy")
            || n.contains("azoth")
            || n.contains("falchion")
            || n.contains("claymore")
            || n.contains("scope ii")
            || n.contains("akko")
            || n.contains("monsgeek")
        {
            return PeripheralKind::Keyboard;
        }
        if n.contains("mouse")
            || n.contains("superlight")
            || n.contains("g pro")
            || n.contains("g502")
            || n.contains("g305")
            || n.contains("g303")
            || n.contains("g309")
            || n.contains("g603")
            || n.contains("g604")
            || n.contains("g703")
            || n.contains("g903")
            || n.contains("mx master")
            || n.contains("mx anywhere")
            || n.contains("mx vertical")
            || n.contains("mx ergo")
            || n.contains("lift")
            || n.contains("viper")
            || n.contains("deathadder")
            || n.contains("basilisk")
            || n.contains("naga")
            || n.contains("orochi")
            || n.contains("cobra")
            || n.contains("pro click")
            || n.contains("atheris")
            || n.contains("aerox")
            || n.contains("rival")
            || n.contains("prime")
            || n.contains("dark core")
            || n.contains("darkstar")
            || n.contains("nightsabre")
            || n.contains("harpoon")
            || n.contains("ironclaw")
            || n.contains("scimitar")
            || n.contains("sabre")
            || n.contains("katar")
            || n.contains("m75")
            || n.contains("pulsefire")
            || n.contains("attack shark")
            || n.contains("vxe")
            || n.contains("vgn")
            || n.contains("darmoshark")
            || n.contains("zaopin")
            || n.contains("pulsar")
            || n.contains("lamzu")
            || n.contains("glorious")
            || n.contains("mchose")
            || n.contains("ajazz")
            || n.contains("wlmouse")
            || n.contains("beast x")
            || n.contains("scyrox")
            || n.contains("atk ")
            || n.contains("harpe")
            || n.contains("keris")
            || n.contains("gladius")
            || n.contains("spatha")
            || n.contains("chakram")
            || n.contains("pugio")
            || n.contains("strix impact")
            || n.contains("lancehead")
            || n.contains("mamba")
        {
            return PeripheralKind::Mouse;
        }
    }

    if usage_page == 0x01 {
        return match usage {
            0x02 => PeripheralKind::Mouse,
            0x06 | 0x07 => PeripheralKind::Keyboard,
            0x04 | 0x05 => PeripheralKind::Controller,
            _ => PeripheralKind::Unknown,
        };
    }

    if usage_page == 0x0C {
        return PeripheralKind::Headset;
    }

    PeripheralKind::Unknown
}
