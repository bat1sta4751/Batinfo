use std::fs;
use std::os::windows::process::CommandExt;
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::thread;
use std::time::Duration;

use crate::win32::{
    self, CREATE_NO_WINDOW, HKEY_CURRENT_USER, Handle, KEY_WRITE, RegCloseKey, RegCreateKeyExW,
    RegDeleteKeyW, RegDeleteValueW, RegOpenKeyExW, WM_CLOSE,
};

pub const APP_NAME: &str = "Batinfo";
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const TRAY_HOST_CLASS: &str = "BatinfoTrayHostClass";

pub const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
pub const UNINSTALL_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Batinfo";

#[cfg(not(test))]
pub const EMBEDDED_EXE: &[u8] = include_bytes!("../../target/release/Batinfo.exe");
#[cfg(test)]
pub const EMBEDDED_EXE: &[u8] = b"MZ-test-batinfo-payload";

pub const EMBEDDED_ICO: &[u8] = include_bytes!("../../assets/batinfo.ico");
pub const EMBEDDED_LICENSE: &str = include_str!("../../LICENSE");

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CliArgs {
    pub uninstall: bool,
    pub silent: bool,
    pub custom_dir: Option<PathBuf>,
    pub startup: bool,
    pub desktop: bool,
    pub launch: bool,
    pub remove_data: bool,
}

impl Default for CliArgs {
    fn default() -> Self {
        Self {
            uninstall: false,
            silent: false,
            custom_dir: None,
            startup: true,
            desktop: false,
            launch: true,
            remove_data: false,
        }
    }
}

pub fn parse_cli_args(args: &[String], exe_name_is_uninstall: bool) -> CliArgs {
    let mut parsed = CliArgs {
        uninstall: exe_name_is_uninstall,
        ..CliArgs::default()
    };

    let mut i = 0;
    while i < args.len() {
        let a = args[i].trim();
        let lower = a.to_ascii_lowercase();
        if lower == "--uninstall" || lower == "/u" {
            parsed.uninstall = true;
        } else if lower == "--silent" || lower == "/s" {
            parsed.silent = true;
        } else if lower == "--no-startup" {
            parsed.startup = false;
        } else if lower == "--desktop" {
            parsed.desktop = true;
        } else if lower == "--no-launch" {
            parsed.launch = false;
        } else if lower == "--remove-data" {
            parsed.remove_data = true;
        } else if let Some(val) = strip_prefix_ci(a, "--dir=").or_else(|| strip_prefix_ci(a, "/d=")) {
            let cleaned = val.trim().trim_matches('"');
            if !cleaned.is_empty() {
                parsed.custom_dir = Some(PathBuf::from(cleaned));
            }
        } else if (lower == "--dir" || lower == "/d") && i + 1 < args.len() {
            let cleaned = args[i + 1].trim().trim_matches('"');
            if !cleaned.is_empty() {
                parsed.custom_dir = Some(PathBuf::from(cleaned));
            }
            i += 1;
        }
        i += 1;
    }

    parsed
}

fn strip_prefix_ci<'a>(s: &'a str, prefix: &str) -> Option<&'a str> {
    if s.len() >= prefix.len() && s[..prefix.len()].eq_ignore_ascii_case(prefix) {
        Some(&s[prefix.len()..])
    } else {
        None
    }
}

#[derive(Debug, Clone)]
pub struct ExistingInstall {
    pub version: Option<String>,
    pub location: PathBuf,
}

pub fn detect_existing_install() -> Option<ExistingInstall> {
    let loc = win32::read_hkcu_string(UNINSTALL_KEY, "InstallLocation")?;
    let trimmed = loc.trim();
    if trimmed.is_empty() {
        return None;
    }
    let version = win32::read_hkcu_string(UNINSTALL_KEY, "DisplayVersion");
    Some(ExistingInstall {
        version,
        location: PathBuf::from(trimmed),
    })
}

pub fn default_install_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Users\Public"));
    base.join("Programs").join(APP_NAME)
}

pub fn resolve_uninstall_dir() -> PathBuf {
    if let Some(existing) = detect_existing_install() {
        return existing.location;
    }
    if let Ok(exe) = std::env::current_exe() {
        let is_uninstaller = exe
            .file_name()
            .map(|n| n.to_string_lossy().to_ascii_lowercase().contains("uninstall"))
            .unwrap_or(false);
        if is_uninstaller {
            if let Some(parent) = exe.parent() {
                return parent.to_path_buf();
            }
        }
    }
    default_install_dir()
}

pub fn data_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Users\Public"));
    base.join(APP_NAME)
}

pub fn start_menu_shortcut_path() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|p| {
        PathBuf::from(p)
            .join("Microsoft")
            .join("Windows")
            .join("Start Menu")
            .join("Programs")
            .join("Batinfo.lnk")
    })
}

pub fn desktop_shortcut_path() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE").map(|p| PathBuf::from(p).join("Desktop").join("Batinfo.lnk"))
}

pub fn required_install_bytes() -> u64 {
    let self_size = std::env::current_exe()
        .ok()
        .and_then(|p| fs::metadata(p).ok())
        .map(|m| m.len())
        .unwrap_or(900_000);
    (EMBEDDED_EXE.len() as u64) + (EMBEDDED_ICO.len() as u64) + self_size
}

pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.1} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.0} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

/// Normalize a user-picked folder: if the user selected a generic parent folder
/// (like `C:\Apps` or `D:\Programs`) that does not already end in `Batinfo`,
/// append `\Batinfo` unless `Batinfo.exe` already exists directly inside it.
pub fn normalize_picked_folder(picked: &Path) -> PathBuf {
    let ends_with_app = picked
        .file_name()
        .map(|n| n.to_string_lossy().eq_ignore_ascii_case(APP_NAME))
        .unwrap_or(false);
    if ends_with_app || picked.join("Batinfo.exe").exists() {
        picked.to_path_buf()
    } else {
        picked.join(APP_NAME)
    }
}

pub fn validate_install_dir(raw: &str) -> Result<PathBuf, String> {
    let trimmed = raw.trim().trim_matches('"');
    if trimmed.is_empty() {
        return Err("Please enter an installation folder.".to_string());
    }
    let bad_chars = ['<', '>', '|', '"', '?', '*'];
    if trimmed.chars().any(|c| bad_chars.contains(&c))
        || trimmed.char_indices().any(|(idx, c)| c == ':' && idx != 1)
    {
        return Err("Install path contains invalid characters.".to_string());
    }
    let path = PathBuf::from(trimmed);
    if !path.is_absolute() {
        return Err("Please enter a full absolute path (e.g. C:\\Users\\...\\Batinfo).".to_string());
    }

    // Reject bare drive roots like `C:\` so we never scatter files into a drive root.
    let normal_count = path
        .components()
        .filter(|c| matches!(c, Component::Normal(_)))
        .count();
    if normal_count == 0 {
        return Err("Please choose a subfolder instead of a drive root.".to_string());
    }
    Ok(path)
}

pub fn stop_running_batinfo() {
    let cls = win32::to_wide(TRAY_HOST_CLASS);
    for _ in 0..12 {
        let hwnd = unsafe { win32::FindWindowW(cls.as_ptr(), std::ptr::null()) };
        if hwnd.is_null() {
            break;
        }
        unsafe {
            win32::PostMessageW(hwnd, WM_CLOSE, 0, 0);
        }
        thread::sleep(Duration::from_millis(120));
    }
    thread::sleep(Duration::from_millis(120));
}

pub fn register_uninstall_entry(dir: &Path, ico_path: &Path, uninstaller_path: &Path) {
    let wkey = win32::to_wide(UNINSTALL_KEY);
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
        win32::reg_set_sz(hkey, "DisplayName", APP_NAME);
        win32::reg_set_sz(hkey, "DisplayVersion", APP_VERSION);
        win32::reg_set_sz(hkey, "Publisher", "Batinfo");
        win32::reg_set_sz(hkey, "URLInfoAbout", "https://github.com/bat1sta4751/Batinfo");
        win32::reg_set_sz(hkey, "InstallLocation", &dir.to_string_lossy());
        win32::reg_set_sz(hkey, "DisplayIcon", &ico_path.to_string_lossy());
        win32::reg_set_sz(
            hkey,
            "UninstallString",
            &format!("\"{}\" --uninstall", uninstaller_path.display()),
        );
        win32::reg_set_sz(
            hkey,
            "QuietUninstallString",
            &format!("\"{}\" --uninstall --silent", uninstaller_path.display()),
        );
        win32::reg_set_dword(hkey, "EstimatedSize", (required_install_bytes() / 1024).max(1) as u32);
        win32::reg_set_dword(hkey, "NoModify", 1);
        win32::reg_set_dword(hkey, "NoRepair", 1);
        RegCloseKey(hkey);
    }
}

pub fn set_run_at_startup(exe_path: Option<&Path>) {
    let wkey = win32::to_wide(RUN_KEY);
    let wval = win32::to_wide(APP_NAME);
    let mut hkey: Handle = std::ptr::null_mut();
    unsafe {
        if RegOpenKeyExW(HKEY_CURRENT_USER, wkey.as_ptr(), 0, KEY_WRITE, &mut hkey) != 0 {
            return;
        }
        match exe_path {
            Some(p) => win32::reg_set_sz(hkey, APP_NAME, &format!("\"{}\" --minimized", p.display())),
            None => {
                RegDeleteValueW(hkey, wval.as_ptr());
            }
        }
        RegCloseKey(hkey);
    }
}

#[derive(Debug, Clone)]
pub struct InstallOptions {
    pub install_dir: PathBuf,
    pub start_menu: bool,
    pub desktop: bool,
    pub startup: bool,
}

#[derive(Debug, Clone)]
pub struct ProgressEvent {
    pub percent: u32,
    pub step_index: usize,
    pub status: String,
}

pub const INSTALL_STEPS: [&str; 6] = [
    "Stopping any running Batinfo instance",
    "Preparing destination folder",
    "Extracting Batinfo executable and icon",
    "Installing uninstaller",
    "Configuring shortcuts and startup",
    "Registering in Windows Installed Apps",
];

pub const UNINSTALL_STEPS: [&str; 5] = [
    "Stopping running Batinfo instance",
    "Removing startup entry and shortcuts",
    "Unregistering from Windows Installed Apps",
    "Removing Batinfo program files",
    "Finalizing cleanup",
];

pub fn perform_install_with_progress<F>(opts: &InstallOptions, mut on_progress: F) -> Result<PathBuf, String>
where
    F: FnMut(ProgressEvent),
{
    on_progress(ProgressEvent {
        percent: 8,
        step_index: 0,
        status: INSTALL_STEPS[0].to_string(),
    });
    stop_running_batinfo();

    on_progress(ProgressEvent {
        percent: 22,
        step_index: 1,
        status: format!("Creating {}", opts.install_dir.display()),
    });
    fs::create_dir_all(&opts.install_dir)
        .map_err(|e| format!("Could not create install folder ({}): {e}", opts.install_dir.display()))?;

    let exe_path = opts.install_dir.join("Batinfo.exe");
    let ico_path = opts.install_dir.join("batinfo.ico");
    let uninstall_path = opts.install_dir.join("Uninstall.exe");

    on_progress(ProgressEvent {
        percent: 45,
        step_index: 2,
        status: "Writing Batinfo.exe and batinfo.ico".to_string(),
    });
    fs::write(&exe_path, EMBEDDED_EXE).map_err(|e| {
        format!(
            "Could not write Batinfo.exe: {e}\nMake sure Batinfo is closed and the folder is writable."
        )
    })?;
    fs::write(&ico_path, EMBEDDED_ICO)
        .map_err(|e| format!("Could not write batinfo.ico: {e}"))?;

    on_progress(ProgressEvent {
        percent: 68,
        step_index: 3,
        status: "Installing Uninstall.exe".to_string(),
    });
    if let Ok(self_exe) = std::env::current_exe() {
        if !same_path(&self_exe, &uninstall_path) {
            fs::copy(&self_exe, &uninstall_path)
                .map_err(|e| format!("Could not install Uninstall.exe: {e}"))?;
        }
    }

    on_progress(ProgressEvent {
        percent: 84,
        step_index: 4,
        status: "Creating shortcuts & Windows startup settings".to_string(),
    });
    if opts.start_menu {
        if let Some(lnk) = start_menu_shortcut_path() {
            win32::create_shortcut(&lnk, &exe_path, &ico_path, "Lightweight peripheral battery monitor");
        }
    }
    if opts.desktop {
        if let Some(lnk) = desktop_shortcut_path() {
            win32::create_shortcut(&lnk, &exe_path, &ico_path, "Lightweight peripheral battery monitor");
        }
    }
    set_run_at_startup(if opts.startup { Some(&exe_path) } else { None });

    on_progress(ProgressEvent {
        percent: 96,
        step_index: 5,
        status: "Registering Batinfo in Installed Apps".to_string(),
    });
    register_uninstall_entry(&opts.install_dir, &ico_path, &uninstall_path);

    on_progress(ProgressEvent {
        percent: 100,
        step_index: INSTALL_STEPS.len(),
        status: "Installation complete!".to_string(),
    });

    Ok(exe_path)
}

pub fn launch_batinfo(exe_path: &Path) {
    let _ = Command::new(exe_path).spawn();
}

pub fn perform_uninstall_with_progress<F>(
    install_dir: &Path,
    remove_data: bool,
    mut on_progress: F,
) -> Result<(), String>
where
    F: FnMut(ProgressEvent),
{
    on_progress(ProgressEvent {
        percent: 15,
        step_index: 0,
        status: UNINSTALL_STEPS[0].to_string(),
    });
    stop_running_batinfo();

    on_progress(ProgressEvent {
        percent: 38,
        step_index: 1,
        status: UNINSTALL_STEPS[1].to_string(),
    });
    set_run_at_startup(None);
    if let Some(lnk) = start_menu_shortcut_path() {
        let _ = fs::remove_file(lnk);
    }
    if let Some(lnk) = desktop_shortcut_path() {
        let _ = fs::remove_file(lnk);
    }

    on_progress(ProgressEvent {
        percent: 58,
        step_index: 2,
        status: UNINSTALL_STEPS[2].to_string(),
    });
    let wkey = win32::to_wide(UNINSTALL_KEY);
    unsafe {
        RegDeleteKeyW(HKEY_CURRENT_USER, wkey.as_ptr());
    }

    on_progress(ProgressEvent {
        percent: 78,
        step_index: 3,
        status: format!("Removing files from {}", install_dir.display()),
    });
    let _ = fs::remove_file(install_dir.join("Batinfo.exe"));
    let _ = fs::remove_file(install_dir.join("batinfo.ico"));

    if remove_data {
        let user_data = data_dir();
        if user_data.exists() {
            let _ = fs::remove_dir_all(&user_data);
        }
    }

    on_progress(ProgressEvent {
        percent: 94,
        step_index: 4,
        status: "Scheduling final cleanup".to_string(),
    });
    let uninstall_exe = install_dir.join("Uninstall.exe");
    let running_self = std::env::current_exe().ok();
    let is_self_in_dir = running_self
        .as_deref()
        .map(|s| same_path(s, &uninstall_exe))
        .unwrap_or(false);

    if !is_self_in_dir {
        let _ = fs::remove_file(&uninstall_exe);
        // Remove the install folder only if empty (safe for custom folders)
        let _ = fs::remove_dir(install_dir);
    }

    on_progress(ProgressEvent {
        percent: 100,
        step_index: UNINSTALL_STEPS.len(),
        status: "Batinfo has been uninstalled.".to_string(),
    });
    Ok(())
}

/// Removes `Uninstall.exe` and (if empty) `install_dir`. When invoked from `Uninstall.exe`
/// itself, spawns a hidden retry loop so deletion succeeds after the process exits.
pub fn schedule_self_delete(install_dir: &Path) {
    let uninstall_exe = install_dir.join("Uninstall.exe");
    let is_self_in_dir = std::env::current_exe()
        .ok()
        .as_deref()
        .map(|s| same_path(s, &uninstall_exe))
        .unwrap_or(false);

    if !is_self_in_dir {
        let _ = fs::remove_file(&uninstall_exe);
        let _ = fs::remove_dir(install_dir);
        return;
    }

    let uninst_str = uninstall_exe.to_string_lossy().replace('"', "");
    let dir_str = install_dir.to_string_lossy().replace('"', "");
    let _ = Command::new("cmd.exe")
        .args([
            "/C",
            &format!(
                "for /L %i in (1,1,15) do (ping 127.0.0.1 -n 2 >NUL & del /F /Q \"{uninst_str}\" >NUL 2>&1 & if not exist \"{uninst_str}\" (rmdir \"{dir_str}\" >NUL 2>&1 & exit /b))"
            ),
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .spawn();
}

fn same_path(a: &Path, b: &Path) -> bool {
    a.to_string_lossy().eq_ignore_ascii_case(&b.to_string_lossy())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_parses_silent_custom_dir_and_flags() {
        let args = vec![
            "/S".to_string(),
            "/D=D:\\Apps\\Batinfo".to_string(),
            "--desktop".to_string(),
            "--no-startup".to_string(),
            "--no-launch".to_string(),
        ];
        let parsed = parse_cli_args(&args, false);
        assert!(parsed.silent);
        assert!(!parsed.uninstall);
        assert_eq!(parsed.custom_dir, Some(PathBuf::from(r"D:\Apps\Batinfo")));
        assert!(parsed.desktop);
        assert!(!parsed.startup);
        assert!(!parsed.launch);
    }

    #[test]
    fn cli_parses_uninstall_and_remove_data() {
        let args = vec!["--uninstall".to_string(), "--silent".to_string(), "--remove-data".to_string()];
        let parsed = parse_cli_args(&args, false);
        assert!(parsed.uninstall);
        assert!(parsed.silent);
        assert!(parsed.remove_data);

        let by_name = parse_cli_args(&[], true);
        assert!(by_name.uninstall);
    }

    #[test]
    fn validate_dir_rejects_empty_relative_root_and_invalid_chars() {
        assert!(validate_install_dir("").is_err());
        assert!(validate_install_dir("   ").is_err());
        assert!(validate_install_dir("relative\\Batinfo").is_err());
        assert!(validate_install_dir(r"C:\").is_err());
        assert!(validate_install_dir(r"C:\Apps\Bat*info").is_err());
        assert!(validate_install_dir(r"C:\Apps\Bad:Dir").is_err());

        let ok = validate_install_dir(r"C:\Users\Alice\AppData\Local\Programs\Batinfo");
        assert!(ok.is_ok());
        assert_eq!(ok.unwrap(), PathBuf::from(r"C:\Users\Alice\AppData\Local\Programs\Batinfo"));
    }

    #[test]
    fn normalize_picked_folder_appends_batinfo_when_needed() {
        assert_eq!(
            normalize_picked_folder(Path::new(r"D:\Tools")),
            PathBuf::from(r"D:\Tools\Batinfo")
        );
        assert_eq!(
            normalize_picked_folder(Path::new(r"D:\Tools\Batinfo")),
            PathBuf::from(r"D:\Tools\Batinfo")
        );
        assert_eq!(
            normalize_picked_folder(Path::new(r"D:\Tools\batinfo")),
            PathBuf::from(r"D:\Tools\batinfo")
        );
    }

    #[test]
    fn format_bytes_human_readable() {
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(2048), "2 KB");
        assert_eq!(format_bytes(1_572_864), "1.5 MB");
        assert_eq!(format_bytes(5_368_709_120), "5.0 GB");
    }

    #[test]
    fn embedded_ico_selects_valid_png_frames() {
        let frame16 = win32::select_ico_frame(EMBEDDED_ICO, 16).expect("16px frame");
        assert!(frame16.starts_with(b"\x89PNG"));
        let frame48 = win32::select_ico_frame(EMBEDDED_ICO, 48).expect("48px frame");
        assert!(frame48.starts_with(b"\x89PNG"));
    }
}
