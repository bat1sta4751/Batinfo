#![cfg_attr(not(test), windows_subsystem = "windows")]

mod models;
mod native;
mod providers;
mod services;
mod ui;

use native::{OwnedHandle, to_wide, win32};

const SINGLE_INSTANCE_MUTEX: &str = r"Local\Batinfo_PeripheralBatteryMonitor_SingleInstance";

fn main() {
    let mutex_name = to_wide(SINGLE_INSTANCE_MUTEX);
    let _mutex = OwnedHandle(unsafe { win32::CreateMutexW(std::ptr::null_mut(), 1, mutex_name.as_ptr()) });
    if unsafe { win32::GetLastError() } == win32::ERROR_ALREADY_EXISTS {
        return;
    }

    win32::enable_dpi_awareness();
    ui::tray::run_tray_app();
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use std::time::Instant;

    use crate::models::{ChargeState, ConnectionKind, DeviceBatteryInfo, PeripheralKind};
    use crate::native::{win32, xinput};
    use crate::providers::{
        asus_rog, attack_shark, corsair, glorious, hyperx, logitech, nintendo, playstation, razer, royuan,
        standard_hid, steelseries, xbox,
    };
    use crate::services::monitor::{build_effective_snapshot, deduplicate_devices};
    use crate::services::settings::{SettingsService, parse_settings};
    use crate::services::tray_icon::render_tray_icon;
    use crate::ui::tray::{build_tray_tooltip, evaluate_low_battery_alerts};

    #[test]
    fn test_logitech_unified_battery_discharging() {
        let resp = [0x11, 0x01, 0x05, 0x1A, 78, 0x04, 0x00];
        let (pct, state) = logitech::parse_unified_battery(&resp).expect("should parse");
        assert_eq!(pct, 78);
        assert_eq!(state, ChargeState::Discharging);
    }

    #[test]
    fn test_logitech_unified_battery_coarse_fallback() {
        let resp = [0x11, 0x01, 0x05, 0x1A, 0, 0x08, 0x01];
        let (pct, state) = logitech::parse_unified_battery(&resp).expect("should parse fallback");
        assert_eq!(pct, 95);
        assert_eq!(state, ChargeState::Charging);
    }

    #[test]
    fn test_logitech_battery_status_full() {
        let resp = [0x11, 0x01, 0x04, 0x0A, 100, 90, 0x03];
        let (pct, state) = logitech::parse_battery_status(&resp).expect("should parse");
        assert_eq!(pct, 100);
        assert_eq!(state, ChargeState::Full);
    }

    #[test]
    fn test_logitech_battery_voltage_curve() {
        let mv: u16 = 3989;
        let resp = [0x11, 0x01, 0x06, 0x0A, (mv >> 8) as u8, (mv & 0xFF) as u8, 0x80];
        let (pct, state) = logitech::parse_battery_voltage(&resp).expect("should parse");
        assert_eq!(pct, 80);
        assert_eq!(state, ChargeState::Charging);
        assert_eq!(logitech::millivolts_to_percent(4200), 100);
        assert_eq!(logitech::millivolts_to_percent(3400), 1);
    }

    #[test]
    fn test_razer_feature_report_crc_and_response() {
        let req = razer::build_feature_report(0x1F, 0x07, 0x80, 91);
        assert_eq!(req.len(), 91);
        assert_eq!(req[2], 0x1F);
        assert_eq!(req[89], 0x85);

        let mut resp = vec![0u8; 91];
        resp[1] = 0x02;
        resp[7] = 0x07;
        resp[8] = 0x80;
        resp[10] = 204;
        assert_eq!(razer::parse_battery_response(&resp), Some(80));

        let mut chg = vec![0u8; 91];
        chg[1] = 0x02;
        chg[7] = 0x07;
        chg[8] = 0x84;
        chg[10] = 0x01;
        assert_eq!(razer::parse_charging_response(&chg), Some(true));

        // Disconnected dongle responses: 0x04 timeout or 0x02 with raw=0
        let mut timeout = vec![0u8; 91];
        timeout[1] = 0x04;
        assert!(razer::is_dongle_disconnected_response(&timeout));
        assert!(!razer::is_serial_response_alive(&timeout));

        let mut zero_bat = vec![0u8; 91];
        zero_bat[1] = 0x02;
        zero_bat[7] = 0x07;
        zero_bat[8] = 0x80;
        zero_bat[10] = 0x00;
        assert!(razer::is_dongle_disconnected_response(&zero_bat));

        let mut alive_serial = vec![0u8; 91];
        alive_serial[1] = 0x02;
        alive_serial[7] = 0x00;
        alive_serial[8] = 0x82;
        alive_serial[9] = b'P';
        assert!(razer::is_serial_response_alive(&alive_serial));
    }

    #[test]
    fn test_steelseries_nova_and_mouse() {
        let nova = [0x00, 0xB0, 0x01, 0x03, 0x01, 0x00];
        let (pct, state, online) = steelseries::parse_arctis_nova(&nova).expect("should parse nova");
        assert!(online);
        assert_eq!(pct, 75);
        assert_eq!(state, ChargeState::Charging);

        let mouse = [0x00, 0xD2, 0x80 | 64, 0x00];
        let (m_pct, m_state, m_online) = steelseries::parse_wireless_mouse(&mouse, 0xD2).expect("should parse mouse");
        assert!(m_online);
        assert_eq!(m_pct, Some(64));
        assert_eq!(m_state, ChargeState::Charging);

        // Modern SteelSeries 5%-step encoding (Aerox / Prime / Apex Pro Wireless: 1..=21 -> (v-1)*5%)
        let kb_step = [0x00, 0x92, 17, 0x00];
        assert_eq!(steelseries::parse_wireless_mouse(&kb_step, 0x92), Some((Some(80), ChargeState::Discharging, true)));
        let kb_full = [0x00, 0xD2, 0x80 | 21, 0x00];
        assert_eq!(steelseries::parse_wireless_mouse(&kb_full, 0xD2), Some((Some(100), ChargeState::Full, true)));
        let kb_off = [0x00, 0xD2, 0x00, 0x00];
        assert_eq!(steelseries::parse_wireless_mouse(&kb_off, 0xD2), Some((None, ChargeState::Unknown, false)));

        // Arctis Nova 3P / Nova 5 0xB0 percentage-in-byte-3 layout (`b0 03 03 61` = 97% discharging)
        let nova3p = [0x00, 0xB0, 0x03, 0x03, 0x61, 0x03, 0x64, 0x00];
        let (n3_pct, n3_state, n3_online) = steelseries::parse_arctis_nova_percent(&nova3p).expect("nova 3p");
        assert!(n3_online);
        assert_eq!(n3_pct, 97);
        assert_eq!(n3_state, ChargeState::Discharging);

        // Nova 3P / 5 offline (`b0 02 ...`)
        let nova_off = [0x00, 0xB0, 0x02, 0x00, 0x00, 0x00];
        let (_, _, off_online) = steelseries::parse_arctis_nova_percent(&nova_off).expect("nova off");
        assert!(!off_online);
    }

    #[test]
    fn test_attack_shark_beken_and_compx_parsing() {
        // Attack Shark X11 (Beken 1D57:FA60, UP=0x000A, In=5) Interrupt-IN Report 0x03 variants
        let x11_std = [0x03, 0x55, 0x40, 0x01, 0x50];
        assert_eq!(attack_shark::parse_beken_report03(&x11_std), Some((80, ChargeState::Discharging)));

        let x11_e5 = [0x03, 0xE5, 0x40, 0x01, 0x4A];
        assert_eq!(attack_shark::parse_beken_report03(&x11_e5), Some((74, ChargeState::Discharging)));

        let x11_pro_dis = [0x03, 0xA9, 0x41, 0x01, 0x64];
        assert_eq!(attack_shark::parse_beken_report03(&x11_pro_dis), Some((100, ChargeState::Discharging)));

        let x11_pro_chg = [0x03, 0xA9, 0x41, 0x03, 0x42];
        assert_eq!(attack_shark::parse_beken_report03(&x11_pro_chg), Some((66, ChargeState::Charging)));

        let x11_pro_full = [0x03, 0xA9, 0x41, 0x03, 0x64];
        assert_eq!(attack_shark::parse_beken_report03(&x11_pro_full), Some((100, ChargeState::Full)));

        // Invalid / non-battery frames must be ignored
        assert_eq!(attack_shark::parse_beken_report03(&[0x03, 0x00, 0x40, 0x01, 0x50]), None);
        assert_eq!(attack_shark::parse_beken_report03(&[0x03, 0x55, 0x40, 0x01, 0x00]), None);
        assert_eq!(attack_shark::parse_beken_report03(&[0x03, 0x55, 0x40, 0x01, 0x65]), None);
        assert_eq!(attack_shark::parse_beken_report03(&[0x03, 0x55, 0x10, 0x01, 0x50]), None);

        // Generic dongle USB name cleanup ("2.4G Wireless Device" -> "Attack Shark X11")
        assert_eq!(
            attack_shark::clean_mouse_name(Some("2.4G Wireless Device"), "Attack Shark X11"),
            "Attack Shark X11"
        );
        assert_eq!(
            attack_shark::clean_mouse_name(Some("Attack Shark X11 2.4G Receiver"), "Attack Shark X11"),
            "Attack Shark X11"
        );

        // CompX 17-byte Report 0x08/0x04 request + response
        let req = attack_shark::build_compx_battery_request(17);
        assert_eq!(req.len(), 17);
        assert_eq!(req[0], 0x08);
        assert_eq!(req[1], 0x04);
        assert_eq!(req[16], 0x49);

        let resp = [0x08, 0x04, 0x00, 0x00, 0x00, 0x02, 0x23, 0x00, 0x0E, 0x94, 0, 0, 0, 0, 0, 0, 0x82];
        assert_eq!(attack_shark::parse_compx_battery_response(&resp), Some((Some(35), false, true)));

        let resp_off = [0x08, 0x04, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        assert_eq!(attack_shark::parse_compx_battery_response(&resp_off), Some((None, false, false)));
    }

    #[test]
    fn test_hyperx_wireless_headset_parsing() {
        let c2 = [0x06, 0x00, 0xBB, 0x02, 0, 0, 0, 82];
        assert_eq!(hyperx::parse_cloud_ii_response(&c2), Some((Some(82), ChargeState::Discharging, true)));

        let alpha = [0x21, 0xBB, 0x0B, 64, 0];
        assert_eq!(hyperx::parse_cloud_alpha_response(&alpha), Some((Some(64), ChargeState::Discharging, true)));

        let c3 = [0x66, 0x89, 0, 0, 91, 0x01];
        assert_eq!(hyperx::parse_cloud_iii_response(&c3), Some((Some(91), ChargeState::Charging, true)));
    }

    #[test]
    fn test_corsair_legacy_and_slipstream() {
        let legacy = [0xC9, 0x64, 0x80 | 92, 0x00, 0x04];
        let (pct, state) = corsair::parse_legacy_headset(&legacy).expect("should parse legacy");
        assert_eq!(pct, 92);
        assert_eq!(state, ChargeState::Charging);

        let tenths: u16 = 845;
        let slip = [0x00, 0x09, 0x02, 0x00, (tenths & 0xFF) as u8, (tenths >> 8) as u8, 0x00];
        assert_eq!(corsair::parse_slipstream_battery(&slip), Some(85));

        // Corsair Virtuoso Wireless / SE / XT with numbered Input Report ID (0x01 / 0x02)
        let virt_rid1 = [0x01, 0x09, 0x02, 0x00, 0x20, 0x03, 0x00]; // 800 = 80%
        assert_eq!(corsair::parse_slipstream_battery(&virt_rid1), Some(80));

        // Virtuoso with [0x00, 0x02] framing prefix
        let virt_pref = [0x00, 0x02, 0x09, 0x02, 0x00, 0xE8, 0x03, 0x00]; // 1000 = 100%
        assert_eq!(corsair::parse_slipstream_battery(&virt_pref), Some(100));

        // Virtuoso dongle alive, headset powered off (Bragi error byte = 0x05)
        let virt_off = [0x01, 0x09, 0x02, 0x05, 0x00, 0x00, 0x00];
        assert_eq!(
            corsair::parse_bragi_property_reply(&virt_off, 0x09),
            Some(corsair::BragiPropertyReply::DeviceOffline)
        );
    }

    #[test]
    fn test_dualsense_and_dualshock4() {
        let mut usb = vec![0u8; 64];
        usb[0] = 0x01;
        usb[53] = 0x17;
        assert_eq!(playstation::parse_dualsense_report(&usb), Some((75, ChargeState::Charging)));

        let mut bt = vec![0u8; 78];
        bt[0] = 0x31;
        bt[54] = 0x2A;
        assert_eq!(playstation::parse_dualsense_report(&bt), Some((100, ChargeState::Full)));

        let mut ds4_usb = vec![0u8; 64];
        ds4_usb[0] = 0x01;
        ds4_usb[30] = 0x16;
        assert_eq!(playstation::parse_dualshock4_report(&ds4_usb), Some((60, ChargeState::Charging)));

        let mut ds4_bt = vec![0u8; 78];
        ds4_bt[0] = 0x11;
        ds4_bt[32] = 0x04;
        assert_eq!(playstation::parse_dualshock4_report(&ds4_bt), Some((45, ChargeState::Discharging)));
    }

    #[test]
    fn test_xbox_and_standard_hid() {
        let (pct, state, conn, approx) =
            xbox::map_xinput_battery(xinput::BATTERY_TYPE_NIMH, xinput::BATTERY_LEVEL_MEDIUM);
        assert_eq!(pct, Some(65));
        assert_eq!(state, ChargeState::Discharging);
        assert_eq!(conn, ConnectionKind::UsbDongle);
        assert!(approx);

        let (w_pct, w_state, w_conn, w_approx) =
            xbox::map_xinput_battery(xinput::BATTERY_TYPE_WIRED, xinput::BATTERY_LEVEL_FULL);
        assert_eq!(w_pct, None);
        assert_eq!(w_state, ChargeState::WiredNoBattery);
        assert_eq!(w_conn, ConnectionKind::Wired);
        assert!(!w_approx);

        assert_eq!(standard_hid::normalize_range(128, 0, 255), 50);
        assert_eq!(standard_hid::normalize_range(10, 0, 10), 100);
    }

    #[test]
    fn test_cache_merge_prevents_razer_wired_dongle_duplication() {
        let tmp = std::env::temp_dir().join(format!("batinfo_cache_test_{}.json", std::process::id()));
        let svc = SettingsService::new(Some(tmp.clone()));
        let cache = std::sync::Mutex::new(std::collections::HashMap::new());

        let dongle = DeviceBatteryInfo {
            id: "razer:007B".into(),
            name: "Razer Viper Ultimate".into(),
            provider_name: "Razer Wireless".into(),
            kind: PeripheralKind::Mouse,
            connection: ConnectionKind::UsbDongle,
            battery_percent: Some(30),
            is_approximate: false,
            charge_state: ChargeState::Discharging,
            is_online: true,
            is_last_known: false,
            offline_cached_percent: None,
            vendor_id: 0x1532,
            product_id: 0x007B,
            last_updated: Instant::now(),
            precision_rank: 95,
        };
        assert!(crate::services::monitor::merge_into_cache(&cache, &svc, vec![dongle]));
        assert_eq!(cache.lock().unwrap().len(), 1);

        // Plugging in USB charger switches to wired PID / canonical ID -> must replace, NOT duplicate
        let wired_charging = DeviceBatteryInfo {
            id: "razer:viper_ultimate".into(),
            name: "Razer Viper Ultimate".into(),
            provider_name: "Razer Wireless".into(),
            kind: PeripheralKind::Mouse,
            connection: ConnectionKind::Wired,
            battery_percent: Some(43),
            is_approximate: false,
            charge_state: ChargeState::Charging,
            is_online: true,
            is_last_known: false,
            offline_cached_percent: None,
            vendor_id: 0x1532,
            product_id: 0x007A,
            last_updated: Instant::now(),
            precision_rank: 95,
        };
        assert!(crate::services::monitor::merge_into_cache(&cache, &svc, vec![wired_charging.clone()]));
        let guard = cache.lock().unwrap();
        assert_eq!(guard.len(), 1);
        let entry = guard.values().next().unwrap();
        assert_eq!(entry.charge_state, ChargeState::Charging);
        assert_eq!(entry.connection, ConnectionKind::Wired);
        assert_eq!(entry.battery_percent, Some(43));
        drop(guard);

        // Identical subsequent poll should report changed = false (no unnecessary UI redraws)
        assert!(!crate::services::monitor::merge_into_cache(&cache, &svc, vec![wired_charging]));

        let _ = std::fs::remove_file(tmp);
    }

    #[test]
    fn test_remove_disconnected_and_ignored_devices() {
        let tmp = std::env::temp_dir().join(format!("batinfo_remove_test_{}.json", std::process::id()));
        let svc = std::sync::Arc::new(SettingsService::new(Some(tmp.clone())));
        svc.remember_device_name("old:kb", "Old Disconnected Keyboard");
        svc.toggle_pinned_tray_device("old:kb");
        svc.set_device_alert_enabled("old:kb", true);

        let monitor = crate::services::monitor::BatteryMonitorService::new(std::sync::Arc::clone(&svc));
        let manage = monitor.get_manage_snapshot();
        assert_eq!(manage.len(), 1);
        assert!(!manage[0].is_online);
        assert_eq!(manage[0].name, "Old Disconnected Keyboard");

        // Removing disconnected device clears saved pin, alert, and remembered name without ignoring it
        monitor.remove_device("old:kb", false);
        assert!(monitor.get_manage_snapshot().is_empty());
        assert!(!svc.is_device_pinned("old:kb"));
        assert!(!svc.is_device_ignored("old:kb"));

        // Removing an online device adds it to ignored_devices until restored
        monitor.remove_device("bt:phone", true);
        assert!(svc.is_device_ignored("bt:phone"));
        assert_eq!(svc.ignored_device_count(), 1);
        svc.clear_ignored_devices();
        assert!(!svc.is_device_ignored("bt:phone"));

        let _ = std::fs::remove_file(tmp);
    }

    #[test]
    fn test_deduplication_prefers_higher_precision() {
        let xinput_dev = DeviceBatteryInfo {
            id: "xinput:gamepad:0".into(),
            name: "Xbox Controller".into(),
            provider_name: "Xbox (XInput)".into(),
            kind: PeripheralKind::Controller,
            connection: ConnectionKind::UsbDongle,
            battery_percent: Some(65),
            is_approximate: true,
            charge_state: ChargeState::Discharging,
            is_online: true,
            is_last_known: false,
            offline_cached_percent: None,
            vendor_id: 0x045E,
            product_id: 0,
            last_updated: Instant::now(),
            precision_rank: 60,
        };
        let bt_dev = DeviceBatteryInfo {
            id: "bt:1234".into(),
            name: "Xbox Wireless Controller".into(),
            provider_name: "Bluetooth".into(),
            kind: PeripheralKind::Controller,
            connection: ConnectionKind::Bluetooth,
            battery_percent: Some(73),
            is_approximate: false,
            charge_state: ChargeState::Discharging,
            is_online: true,
            is_last_known: false,
            offline_cached_percent: None,
            vendor_id: 0,
            product_id: 0,
            last_updated: Instant::now(),
            precision_rank: 75,
        };

        let deduped = deduplicate_devices(vec![xinput_dev, bt_dev]);
        assert_eq!(deduped.len(), 1);
        assert_eq!(deduped[0].battery_percent, Some(73));
        assert_eq!(deduped[0].provider_name, "Bluetooth");
    }

    #[test]
    fn test_settings_roundtrip_multi_pin_and_alerts() {
        let tmp = std::env::temp_dir().join(format!("batinfo_rs_test_{}.json", std::process::id()));
        let svc = SettingsService::new(Some(tmp.clone()));
        assert!(svc.is_device_selected("dev1"));

        svc.set_device_selected("dev1", false);
        assert!(svc.toggle_pinned_tray_device("dev2"));
        assert!(svc.toggle_pinned_tray_device("dev3"));
        svc.set_device_alert_enabled("dev2", true);
        svc.set_device_alert_threshold("dev2", 25);
        svc.set_device_alert_enabled("dev3", true);
        svc.set_device_alert_threshold("dev3", 15);
        svc.set_poll_interval(0); // Smart Auto
        svc.set_auto_detect_state(false);
        svc.set_hide_offline_devices(true);
        svc.set_remember_last_battery(true);
        svc.remember_device_battery("dev2", 77, PeripheralKind::Mouse, ConnectionKind::UsbDongle);

        let reloaded = SettingsService::new(Some(tmp.clone()));
        assert!(!reloaded.is_device_selected("dev1"));
        assert!(reloaded.is_device_selected("dev2"));
        assert!(reloaded.is_device_pinned("dev2"));
        assert!(reloaded.is_device_pinned("dev3"));
        assert_eq!(reloaded.pinned_tray_device_ids(), vec!["dev2".to_string(), "dev3".to_string()]);
        assert_eq!(reloaded.get_device_alert("dev2").enabled, true);
        assert_eq!(reloaded.get_device_alert("dev2").threshold_percent, 25);
        assert_eq!(reloaded.get_device_alert("dev3").threshold_percent, 15);
        assert_eq!(reloaded.poll_interval_seconds(), 0);
        assert!(!reloaded.auto_detect_state());
        assert!(reloaded.hide_offline_devices());
        assert!(reloaded.remember_last_battery());
        let saved_bat = reloaded.get_last_known_battery("dev2").expect("saved battery");
        assert_eq!(saved_bat.percent, 77);
        assert_eq!(saved_bat.kind, PeripheralKind::Mouse);
        assert_eq!(saved_bat.connection, ConnectionKind::UsbDongle);

        // Legacy v1 single PinnedTrayDeviceId compatibility (new flags default to true / false / false)
        let legacy = parse_settings(r#"{ "PinnedTrayDeviceId": "razer:007B", "PollIntervalSeconds": 60 }"#)
            .expect("legacy parse");
        assert_eq!(legacy.pinned_tray_device_ids, vec!["razer:007B".to_string()]);
        assert!(legacy.auto_detect_state);
        assert!(!legacy.hide_offline_devices);
        assert!(!legacy.remember_last_battery);

        let _ = std::fs::remove_file(tmp);
    }

    #[test]
    fn test_per_device_low_battery_alerts_and_hysteresis() {
        let tmp = std::env::temp_dir().join(format!("batinfo_alert_test_{}.json", std::process::id()));
        let svc = SettingsService::new(Some(tmp.clone()));
        svc.set_device_alert_enabled("kb", true);
        svc.set_device_alert_threshold("kb", 25);
        svc.set_device_alert_enabled("mouse", true);
        svc.set_device_alert_threshold("mouse", 15);
        // headset alert left disabled

        let make_dev = |id: &str, name: &str, pct: u8, state: ChargeState| DeviceBatteryInfo {
            id: id.into(),
            name: name.into(),
            provider_name: "Test".into(),
            kind: PeripheralKind::Other,
            connection: ConnectionKind::UsbDongle,
            battery_percent: Some(pct),
            is_approximate: false,
            charge_state: state,
            is_online: true,
            is_last_known: false,
            offline_cached_percent: None,
            vendor_id: 0,
            product_id: 0,
            last_updated: Instant::now(),
            precision_rank: 90,
        };

        let mut alerted = HashSet::new();

        // Poll 1: kb at 20% (<= 25%, fires), mouse at 20% (> 15%, no fire), headset at 10% (disabled, no fire)
        let poll1 = vec![
            make_dev("kb", "Yunzii B75 Pro", 20, ChargeState::Discharging),
            make_dev("mouse", "Razer Viper", 20, ChargeState::Discharging),
            make_dev("headset", "WH-CH720N", 10, ChargeState::Discharging),
        ];
        let fired1 = evaluate_low_battery_alerts(&poll1, &svc, &mut alerted);
        assert_eq!(fired1.len(), 1);
        assert_eq!(fired1[0].device_id, "kb");
        assert_eq!(fired1[0].threshold, 25);

        // Poll 2: kb still at 19% (must NOT re-fire), mouse drops to 15% (fires!)
        let poll2 = vec![
            make_dev("kb", "Yunzii B75 Pro", 19, ChargeState::Discharging),
            make_dev("mouse", "Razer Viper", 15, ChargeState::Discharging),
        ];
        let fired2 = evaluate_low_battery_alerts(&poll2, &svc, &mut alerted);
        assert_eq!(fired2.len(), 1);
        assert_eq!(fired2[0].device_id, "mouse");

        // Poll 3: kb plugs in and charges (resets hysteresis), mouse still 14%
        let poll3 = vec![
            make_dev("kb", "Yunzii B75 Pro", 22, ChargeState::Charging),
            make_dev("mouse", "Razer Viper", 14, ChargeState::Discharging),
        ];
        let fired3 = evaluate_low_battery_alerts(&poll3, &svc, &mut alerted);
        assert!(fired3.is_empty());

        // Poll 4: kb unplugs at 24% (<= 25%, fires again because charging reset hysteresis)
        let poll4 = vec![make_dev("kb", "Yunzii B75 Pro", 24, ChargeState::Discharging)];
        let fired4 = evaluate_low_battery_alerts(&poll4, &svc, &mut alerted);
        assert_eq!(fired4.len(), 1);
        assert_eq!(fired4[0].device_id, "kb");

        let _ = std::fs::remove_file(tmp);
    }

    #[test]
    fn test_tray_icon_rendering_and_tooltip_clamp() {
        let dev = DeviceBatteryInfo {
            id: "logitech:1".into(),
            name: "PRO X SUPERLIGHT 2".into(),
            provider_name: "Logitech HID++".into(),
            kind: PeripheralKind::Mouse,
            connection: ConnectionKind::UsbDongle,
            battery_percent: Some(88),
            is_approximate: false,
            charge_state: ChargeState::Discharging,
            is_online: true,
            is_last_known: false,
            offline_cached_percent: None,
            vendor_id: 0x046D,
            product_id: 0xC547,
            last_updated: Instant::now(),
            precision_rank: 100,
        };

        let default_icon = render_tray_icon(None, std::slice::from_ref(&dev), false).expect("default icon");
        unsafe { win32::DestroyIcon(default_icon); }

        // Test 1-digit, 2-digit, 3-digit (100%), charging, wired plug, sleeping, and unknown small-taskbar icons
        for (pct, state, online, light) in [
            (Some(5), ChargeState::Discharging, true, false),
            (Some(8), ChargeState::Charging, true, false),
            (Some(43), ChargeState::Charging, true, false),
            (Some(43), ChargeState::Charging, true, true),
            (Some(69), ChargeState::Discharging, false, false),
            (Some(88), ChargeState::Discharging, true, true),
            (Some(100), ChargeState::Full, true, false),
            (None, ChargeState::WiredNoBattery, true, false),
            (None, ChargeState::Unknown, false, true),
        ] {
            let mut sample = dev.clone();
            sample.battery_percent = pct;
            sample.charge_state = state;
            sample.is_online = online;
            let icon = render_tray_icon(Some(&sample), std::slice::from_ref(&sample), light)
                .expect("pinned icon");
            unsafe { win32::DestroyIcon(icon); }
        }

        let many: Vec<DeviceBatteryInfo> = (1..=10)
            .map(|i| {
                let mut d = dev.clone();
                d.id = format!("d{i}");
                d.name = format!("Super Long Peripheral Name Number {i}");
                d
            })
            .collect();
        let tip = build_tray_tooltip(&many);
        assert!(tip.chars().count() <= 127);
    }

    #[test]
    fn test_royuan_receiver_status_parsing() {
        let req = royuan::build_status_request(65);
        assert_eq!(req.len(), 65);
        assert_eq!(req[0], 0x00);
        assert_eq!(req[1], 0xF7);
        assert_eq!(req[8], 0x08);

        // Real capture from Yunzii B75 Pro (VID=3151 PID=4011): 0x45 = 69%, online, keyboard link
        let resp = [0x00, 0x00, 0x45, 0x00, 0x00, 0x01, 0x01, 0x01, 0x00, 0x00];
        let parsed = royuan::parse_receiver_status(&resp).expect("should parse royuan status");
        assert!(parsed.keyboard_present);
        assert!(parsed.keyboard_online);
        assert_eq!(parsed.keyboard_percent, Some(69));
        assert_eq!(parsed.keyboard_charge_state, ChargeState::Discharging);
        assert!(!parsed.mouse_present);

        // Sleeping capture from Yunzii B75 Pro: resp[4]=0x01 (RF silent), cached 69% still present
        let sleeping = [0x00, 0x00, 0x45, 0x00, 0x01, 0x01, 0x01, 0x01, 0x00, 0x00];
        let parsed_sleep = royuan::parse_receiver_status(&sleeping).expect("should parse sleeping");
        assert!(parsed_sleep.keyboard_present);
        assert!(!parsed_sleep.keyboard_online);
        assert_eq!(parsed_sleep.keyboard_percent, Some(69));

        // 0xFB link-state parsing (off vs on vs echoed 0xF7)
        assert_eq!(royuan::parse_link_state_fb(&[0x00, 0x00, 0x64, 0x00, 0x01, 0x00]), Some(false));
        assert_eq!(royuan::parse_link_state_fb(&[0x00, 0x00, 0x64, 0x01, 0x01, 0x00]), Some(true));
        assert_eq!(royuan::parse_link_state_fb(&[0x00, 0x00, 0x46, 0x00, 0x00, 0x01]), None);

        // Link state machine: Awake -> Sleeping (within 10m) -> Off (after 10m) -> Awake again
        let t0 = Instant::now();
        let mut st = royuan::RoyuanLinkState::default();
        assert_eq!(st.resolve(true, false, Some(70), t0), (Some(70), true));
        assert_eq!(
            st.resolve(false, false, Some(70), t0 + std::time::Duration::from_secs(60)),
            (Some(70), false) // Sleeping with cached 70%
        );
        assert_eq!(
            st.resolve(false, false, Some(70), t0 + std::time::Duration::from_secs(11 * 60)),
            (None, false) // Off / Disconnected after 10m RF-silent
        );
        assert_eq!(
            st.resolve(false, true, Some(70), t0 + std::time::Duration::from_secs(12 * 60)),
            (None, false) // Explicitly off via 0xFB
        );
        assert_eq!(
            st.resolve(true, false, Some(70), t0 + std::time::Duration::from_secs(13 * 60)),
            (Some(70), true) // Back awake
        );
    }

    #[test]
    fn test_logitech_headset_adc_and_adaptive_polling() {
        // Logitech HID++ 0x1F20 ADC measurement (G533/G933/G935/G733/PRO X Wireless)
        let mv: u16 = 3989; // ~80%
        let adc_dis = [0x11, 0xFF, 0x08, 0x0A, (mv >> 8) as u8, (mv & 0xFF) as u8, 0x01];
        assert_eq!(logitech::parse_adc_measurement(&adc_dis), Some((80, ChargeState::Discharging)));

        let adc_chg = [0x11, 0xFF, 0x08, 0x0A, (mv >> 8) as u8, (mv & 0xFF) as u8, 0x03];
        assert_eq!(logitech::parse_adc_measurement(&adc_chg), Some((80, ChargeState::Charging)));

        let adc_off = [0x11, 0xFF, 0x08, 0x0A, 0x00, 0x00, 0x00];
        assert_eq!(logitech::parse_adc_measurement(&adc_off), None);

        // Canonical ID deduplication across wireless/wired Logitech names
        assert_eq!(
            logitech::canonical_logitech_id("PRO X SUPERLIGHT 2"),
            logitech::canonical_logitech_id("PRO X SUPERLIGHT 2 Wireless")
        );

        // Smart Auto adaptive polling: 5s when popup open or recent activity, 30s when idle in background
        use std::time::Duration;
        use crate::services::monitor::compute_effective_poll_interval;
        assert_eq!(compute_effective_poll_interval(0, true, Duration::from_secs(120)), Duration::from_secs(5));
        assert_eq!(compute_effective_poll_interval(0, false, Duration::from_secs(10)), Duration::from_secs(5));
        assert_eq!(compute_effective_poll_interval(0, false, Duration::from_secs(45)), Duration::from_secs(30));
        assert_eq!(compute_effective_poll_interval(15, false, Duration::from_secs(90)), Duration::from_secs(15));
    }

    #[test]
    fn test_remember_last_battery_when_disconnected() {
        let tmp = std::env::temp_dir().join(format!("batinfo_remember_bat_{}.json", std::process::id()));
        let svc = SettingsService::new(Some(tmp.clone()));
        let cache = std::sync::Mutex::new(std::collections::HashMap::new());

        // 1. Online device reading is automatically saved to LastKnownBattery
        let mouse_online = DeviceBatteryInfo {
            id: "razer:viper_v3_pro".into(),
            name: "Razer Viper V3 Pro".into(),
            provider_name: "Razer Wireless".into(),
            kind: PeripheralKind::Mouse,
            connection: ConnectionKind::UsbDongle,
            battery_percent: Some(68),
            is_approximate: false,
            charge_state: ChargeState::Discharging,
            is_online: true,
            is_last_known: false,
            offline_cached_percent: None,
            vendor_id: 0x1532,
            product_id: 0x00C1,
            last_updated: Instant::now(),
            precision_rank: 95,
        };
        crate::services::monitor::merge_into_cache(&cache, &svc, vec![mouse_online]);

        // Also simulate a paired Bluetooth headset offline on first run (Windows cached 84%)
        let bt_offline = DeviceBatteryInfo {
            id: "bt:sony_wh".into(),
            name: "WH-CH720N".into(),
            provider_name: "Bluetooth".into(),
            kind: PeripheralKind::Headset,
            connection: ConnectionKind::Bluetooth,
            battery_percent: None,
            is_approximate: false,
            charge_state: ChargeState::Unknown,
            is_online: false,
            is_last_known: false,
            offline_cached_percent: Some(84),
            vendor_id: 0,
            product_id: 0,
            last_updated: Instant::now(),
            precision_rank: 75,
        };

        // Mouse turns off -> dongle reports offline with battery_percent: None
        let mouse_offline = DeviceBatteryInfo {
            id: "razer:viper_v3_pro".into(),
            name: "Razer Viper V3 Pro".into(),
            provider_name: "Razer Wireless".into(),
            kind: PeripheralKind::Mouse,
            connection: ConnectionKind::UsbDongle,
            battery_percent: None,
            is_approximate: false,
            charge_state: ChargeState::Unknown,
            is_online: false,
            is_last_known: false,
            offline_cached_percent: None,
            vendor_id: 0x1532,
            product_id: 0x00C1,
            last_updated: Instant::now(),
            precision_rank: 95,
        };
        crate::services::monitor::merge_into_cache(&cache, &svc, vec![mouse_offline, bt_offline]);

        // Also persist a Logitech mouse that isn't even present in live cache (e.g. after reboot)
        svc.remember_device_name("logitech:proxsuperlight2", "PRO X SUPERLIGHT 2");
        svc.remember_device_battery(
            "logitech:proxsuperlight2",
            12,
            PeripheralKind::Mouse,
            ConnectionKind::UsbDongle,
        );

        // Feature OFF (default): offline devices keep None ("Off" / "--") and vanished devices aren't restored
        let snap_off = build_effective_snapshot(cache.lock().unwrap().values().cloned().collect(), &svc);
        assert_eq!(snap_off.len(), 2);
        assert!(snap_off.iter().all(|d| d.battery_percent.is_none() && !d.is_last_known));

        // Feature ON: offline devices show their remembered percentages + vanished device restored
        svc.set_remember_last_battery(true);
        let snap_on = build_effective_snapshot(cache.lock().unwrap().values().cloned().collect(), &svc);
        assert_eq!(snap_on.len(), 3);

        let razer = snap_on.iter().find(|d| d.id == "razer:viper_v3_pro").unwrap();
        assert_eq!(razer.battery_percent, Some(68));
        assert!(razer.is_last_known);
        assert_eq!(razer.status_label(), "68% (Last known)");
        assert_eq!(razer.short_percent_label(), "68%");

        let bt = snap_on.iter().find(|d| d.id == "bt:sony_wh").unwrap();
        assert_eq!(bt.battery_percent, Some(84));
        assert!(bt.is_last_known);

        let logi = snap_on.iter().find(|d| d.id == "logitech:proxsuperlight2").unwrap();
        assert_eq!(logi.battery_percent, Some(12));
        assert!(logi.is_last_known);
        assert_eq!(logi.kind, PeripheralKind::Mouse);

        // Low-battery alerts must NOT fire for stale last-known offline percentages
        svc.set_device_alert_enabled("logitech:proxsuperlight2", true);
        svc.set_device_alert_threshold("logitech:proxsuperlight2", 25);
        let mut alerted = HashSet::new();
        let fired = evaluate_low_battery_alerts(&snap_on, &svc, &mut alerted);
        assert!(fired.is_empty());

        // Removing the device clears its remembered battery too
        svc.remove_device_data("logitech:proxsuperlight2", false);
        assert!(svc.get_last_known_battery("logitech:proxsuperlight2").is_none());

        let _ = std::fs::remove_file(tmp);
    }

    #[test]
    fn test_asus_rog_nintendo_and_glorious_parsers() {
        // ASUS ROG wireless mouse (0x12, 0x07): byte[5] = 85%, byte[10] = 0 (discharging)
        let mut rog_dis = vec![0u8; 64];
        rog_dis[1] = 0x12;
        rog_dis[2] = 0x07;
        rog_dis[5] = 85;
        assert_eq!(
            asus_rog::parse_asus_battery_response(&rog_dis, 0x07),
            Some((85, ChargeState::Discharging, true))
        );

        // ASUS ROG charging: byte[5] = 62%, byte[10] = 1
        let mut rog_chg = vec![0u8; 64];
        rog_chg[1] = 0x12;
        rog_chg[2] = 0x07;
        rog_chg[5] = 62;
        rog_chg[10] = 0x01;
        assert_eq!(
            asus_rog::parse_asus_battery_response(&rog_chg, 0x07),
            Some((62, ChargeState::Charging, true))
        );

        // ASUS ROG keyboard (0x12, 0x01) offline (0%)
        let mut rog_off = vec![0u8; 64];
        rog_off[1] = 0x12;
        rog_off[2] = 0x01;
        rog_off[5] = 0;
        assert_eq!(
            asus_rog::parse_asus_battery_response(&rog_off, 0x01),
            Some((0, ChargeState::Unknown, false))
        );

        // Nintendo Switch Pro Controller / Joy-Con Input Report 0x30
        // 0x60 = Medium (75%), discharging, battery-powered
        assert_eq!(
            nintendo::parse_nintendo_input_report(&[0x30, 0x01, 0x60, 0x00]),
            Some((75, ChargeState::Discharging, false))
        );
        // 0x51 = Low (50%) + charging bit (0x10) + USB power (0x01)
        assert_eq!(
            nintendo::parse_nintendo_input_report(&[0x21, 0x02, 0x51, 0x00]),
            Some((50, ChargeState::Charging, true))
        );
        // 0x91 = Full (100%) + charging bit (0x10) + USB power (0x01)
        assert_eq!(
            nintendo::parse_nintendo_input_report(&[0x30, 0x03, 0x91, 0x00]),
            Some((100, ChargeState::Full, true))
        );
        // Unrelated report ID ignored
        assert_eq!(nintendo::parse_nintendo_input_report(&[0x3F, 0x01, 0x80]), None);

        // Glorious Model O/D Wireless 0x83 request & response
        let g_req = glorious::build_glorious_battery_request(65);
        assert_eq!(g_req.len(), 65);
        assert_eq!(g_req[6], 0x83);

        let mut g_dis = vec![0u8; 65];
        g_dis[1] = 0xA1;
        g_dis[4] = 0x02;
        g_dis[6] = 0x83;
        g_dis[7] = 0x00;
        g_dis[8] = 73;
        assert_eq!(
            glorious::parse_glorious_battery_response(&g_dis),
            Some((Some(73), ChargeState::Discharging, true))
        );

        let mut g_chg = g_dis.clone();
        g_chg[7] = 0x01;
        g_chg[8] = 91;
        assert_eq!(
            glorious::parse_glorious_battery_response(&g_chg),
            Some((Some(91), ChargeState::Charging, true))
        );

        let mut g_sleep = g_dis.clone();
        g_sleep[7] = 0x03;
        assert_eq!(
            glorious::parse_glorious_battery_response(&g_sleep),
            Some((None, ChargeState::Unknown, false))
        );
    }

    #[test]
    fn test_utf8_tooltip_truncation_and_offline_alert_suppression() {
        let long_utf8_name = format!("Café™ Gaming Headset 日本語 {} ⚡", "é".repeat(60));
        let dev = DeviceBatteryInfo {
            id: "utf8:hs".into(),
            name: long_utf8_name,
            provider_name: "Test".into(),
            kind: PeripheralKind::Headset,
            connection: ConnectionKind::Bluetooth,
            battery_percent: Some(10),
            is_approximate: false,
            charge_state: ChargeState::Discharging,
            is_online: false,
            is_last_known: false,
            offline_cached_percent: None,
            vendor_id: 0,
            product_id: 0,
            last_updated: Instant::now(),
            precision_rank: 90,
        };

        let tip = build_tray_tooltip(&[dev.clone(), dev.clone()]);
        assert!(tip.chars().count() <= 127);

        let tmp = std::env::temp_dir().join(format!("batinfo_offline_alert_{}.json", std::process::id()));
        let svc = SettingsService::new(Some(tmp.clone()));
        svc.set_device_alert_enabled("utf8:hs", true);
        svc.set_device_alert_threshold("utf8:hs", 25);
        let mut alerted = HashSet::new();
        assert!(evaluate_low_battery_alerts(&[dev], &svc, &mut alerted).is_empty());
        let _ = std::fs::remove_file(tmp);
    }

    #[test]
    fn test_vanished_device_moves_percent_to_offline_cached() {
        let tmp = std::env::temp_dir().join(format!("batinfo_vanish_test_{}.json", std::process::id()));
        let svc = SettingsService::new(Some(tmp.clone()));
        let cache = std::sync::Mutex::new(std::collections::HashMap::new());

        let online = DeviceBatteryInfo {
            id: "logitech:gpro".into(),
            name: "G PRO X".into(),
            provider_name: "Logitech HID++".into(),
            kind: PeripheralKind::Mouse,
            connection: ConnectionKind::UsbDongle,
            battery_percent: Some(55),
            is_approximate: false,
            charge_state: ChargeState::Discharging,
            is_online: true,
            is_last_known: false,
            offline_cached_percent: None,
            vendor_id: 0x046D,
            product_id: 0xC547,
            last_updated: Instant::now(),
            precision_rank: 100,
        };
        assert!(crate::services::monitor::merge_into_cache(&cache, &svc, vec![online]));
        // Device disappears on next poll
        assert!(crate::services::monitor::merge_into_cache(&cache, &svc, vec![]));

        let raw_list: Vec<DeviceBatteryInfo> = cache.lock().unwrap().values().cloned().collect();
        assert_eq!(raw_list.len(), 1);
        assert!(!raw_list[0].is_online);
        assert_eq!(raw_list[0].battery_percent, None);
        assert_eq!(raw_list[0].offline_cached_percent, Some(55));

        // RememberLastBattery OFF -> stays None
        let snap_off = build_effective_snapshot(raw_list.clone(), &svc);
        assert_eq!(snap_off[0].battery_percent, None);
        assert!(!snap_off[0].is_last_known);

        // RememberLastBattery ON -> restores 55% as Last known
        svc.set_remember_last_battery(true);
        let snap_on = build_effective_snapshot(raw_list, &svc);
        assert_eq!(snap_on[0].battery_percent, Some(55));
        assert!(snap_on[0].is_last_known);

        let _ = std::fs::remove_file(tmp);
    }

    #[test]
    fn test_bluetooth_hid_path_and_asus_compact_layout() {
        use crate::native::hid::is_bluetooth_hid_path;
        assert!(is_bluetooth_hid_path(r"\\?\hid#{00001124-0000-1000-8000-00805f9b34fb}_vid&0002057e"));
        assert!(is_bluetooth_hid_path(r"\\?\hid#{00001812-0000-1000-8000-00805f9b34fb}_dev_vid&02046d"));
        assert!(is_bluetooth_hid_path(r"\\?\hid#bthenum#1234"));
        assert!(!is_bluetooth_hid_path(r"\\?\hid#vid_057e&pid_2009#6&1234&0&0000"));

        // Compact ASUS ROG layout: pct in offset+3 (byte[4]=85), charging flag in offset+4 (byte[5]=1)
        let mut rog_compact = vec![0u8; 64];
        rog_compact[1] = 0x12;
        rog_compact[2] = 0x07;
        rog_compact[4] = 85;
        rog_compact[5] = 1;
        assert_eq!(
            asus_rog::parse_asus_battery_response(&rog_compact, 0x07),
            Some((85, ChargeState::Charging, true))
        );

        // Standard layout at 1% discharging must NOT be misinterpreted as compact layout
        let mut rog_one_pct = vec![0u8; 64];
        rog_one_pct[1] = 0x12;
        rog_one_pct[2] = 0x07;
        rog_one_pct[5] = 1;
        assert_eq!(
            asus_rog::parse_asus_battery_response(&rog_one_pct, 0x07),
            Some((1, ChargeState::Discharging, true))
        );
    }

    #[test]
    #[ignore]
    fn diag_dump_connected_devices() {
        let settings = std::sync::Arc::new(SettingsService::new(None));
        let monitor = crate::services::monitor::BatteryMonitorService::new(settings);
        println!("{}", monitor.build_diagnostic_report());
    }
}
