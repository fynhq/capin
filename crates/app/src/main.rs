#![cfg_attr(
    all(target_os = "windows", not(debug_assertions)),
    windows_subsystem = "windows"
)]

mod aux_window;
mod build_info;
mod capture_history;
mod capture_panels;
mod chrome_theme;
mod control_bar;
mod display;
mod editor;
mod editor_state;
mod effects;
mod hotkey;
mod i18n;
mod icons;
mod image_util;
mod logging;
mod ocr_queue;
mod overlay;
mod overlay_ui;
mod paths;
mod persist;
mod pin;
mod record;
mod record_sidecar;
mod record_spotlight;
mod region_outline;
mod scroll;
mod selection_geometry;
mod settings;
mod settings_actions;
mod settings_state;
mod shortcut_text;
mod storage;
mod text_scan;
mod theme;
mod tray;
mod ui;
mod window_frame;
mod windows;

use logging::{log_error, log_info, log_warn};

fn main() {
    #[cfg(target_os = "macos")]
    if std::env::args_os().skip(1).any(|argument| {
        argument.as_os_str() == std::ffi::OsStr::new(platform_ocr::VISION_WORKER_ARG)
    }) {
        platform_ocr::run_vision_worker();
        return;
    }
    logging::init();
    log_info!(
        "app",
        "capin {} starting on {} ({})",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH
    );

    if !storage::acquire_single_instance() {
        log_warn!("app", "another instance is already running");
        return;
    }
    gpui_kit::application()
        .with_quit_mode(gpui_kit::QuitMode::Explicit)
        .run(|cx| {
            gpui_kit::init(cx);
            overlay::init(cx);
            cx.set_reduce_motion(platform_window::reduce_motion());
            platform_window::set_macos_accessory_activation_policy();
            #[cfg(target_os = "macos")]
            if !platform_window::accessibility_trusted() {
                let granted = platform_window::request_accessibility_permission();
                log_info!(
                    "app",
                    "accessibility permission request returned granted={granted}"
                );
            }
            settings_state::apply_startup_autostart();

            if !tray::install(cx) {
                log_error!("app", "tray icon is required for normal startup");
                cx.quit();
                return;
            }
            hotkey::install(cx);
            cx.background_executor()
                .spawn(async { core_annotate::warmup_text_engine() })
                .detach();
            pin::restore(cx);
            tray::refresh_menu();

            let args: Vec<String> = std::env::args().skip(1).collect();
            let settings_requested = args.iter().any(|argument| argument == "--settings");
            let capture_requested = args.iter().any(|argument| argument == "--capture");
            log_info!(
                "app",
                "startup flags: settings={settings_requested} capture={capture_requested} argc={}",
                args.len()
            );
            if settings_requested {
                settings::open_settings(cx);
            } else if capture_requested {
                overlay::open_overlays(cx);
            }
        });
    settings_state::flush();
    log_info!("app", "event loop exited");
}
