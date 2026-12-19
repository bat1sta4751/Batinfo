#![windows_subsystem = "windows"]

mod gdiplus;
mod ops;
mod theme;
mod win32;
mod wizard;

use ops::InstallOptions;

fn main() {
    win32::enable_dpi_awareness();

    let args: Vec<String> = std::env::args().skip(1).collect();
    let exe_is_uninstall = std::env::current_exe()
        .ok()
        .and_then(|p| {
            p.file_name()
                .map(|n| n.to_string_lossy().to_ascii_lowercase().contains("uninstall"))
        })
        .unwrap_or(false);

    let cli = ops::parse_cli_args(&args, exe_is_uninstall);

    if cli.silent {
        if cli.uninstall {
            let dir = ops::resolve_uninstall_dir();
            if ops::perform_uninstall_with_progress(&dir, cli.remove_data, |_| {}).is_ok() {
                ops::schedule_self_delete(&dir);
            }
        } else {
            let install_dir = cli
                .custom_dir
                .clone()
                .or_else(|| ops::detect_existing_install().map(|e| e.location))
                .unwrap_or_else(ops::default_install_dir);
            let opts = InstallOptions {
                install_dir,
                start_menu: true,
                desktop: cli.desktop,
                startup: cli.startup,
            };
            if let Ok(exe) = ops::perform_install_with_progress(&opts, |_| {}) {
                if cli.launch {
                    ops::launch_batinfo(&exe);
                }
            }
        }
        return;
    }

    wizard::run_wizard(&cli);
}
