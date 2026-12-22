#![cfg_attr(
    all(not(debug_assertions), target_os = "windows"),
    windows_subsystem = "windows"
)]

mod cmds;
mod config;
mod core;
mod enhance;
mod feat;
mod mitm;
mod utils;

use crate::{
    config::Config,
    core::{commands, handle::Handle},
    utils::{init, resolve},
};
use tauri::{api, Manager, SystemTray};

rust_i18n::i18n!("../../locales");

#[cfg(feature = "deadlock-detection")]
fn deadlock_detection() {
    use parking_lot::deadlock;
    use std::{thread, time::Duration};
    use tracing::error;
    thread::spawn(move || loop {
        thread::sleep(Duration::from_secs(10));
        let deadlocks = deadlock::check_deadlock();
        if deadlocks.is_empty() {
            continue;
        }

        error!("{} deadlocks detected", deadlocks.len());
        for (i, threads) in deadlocks.iter().enumerate() {
            error!("Deadlock #{}", i);
            for t in threads {
                error!("Thread Id {:#?}", t.thread_id());
                error!("{:#?}", t.backtrace());
            }
        }
    });
}

/// deep-link 待发队列：前端还没就绪（静默启动/窗口关着）时先存着，
/// init-complete 后再发，免得 emit 到没人听的窗口丢掉
struct DeepLinkState {
    frontend_ready: bool,
    pending: Vec<String>,
}

static DEEP_LINK: std::sync::Mutex<DeepLinkState> = std::sync::Mutex::new(DeepLinkState {
    frontend_ready: false,
    pending: Vec::new(),
});

fn send_deep_link(handle: &tauri::AppHandle, url: String) {
    let mut state = DEEP_LINK.lock().unwrap();
    if state.frontend_ready {
        drop(state);
        let _ = handle.emit_all("scheme-request-received", url);
    } else {
        state.pending.push(url);
    }
}

fn main() -> std::io::Result<()> {
    #[cfg(feature = "deadlock-detection")]
    deadlock_detection();

    // Parse commands
    commands::parse().unwrap();

    // Should be in first place in order prevent single instance check block everything
    tauri_plugin_deep_link::prepare("moe.QDwbd.lucky");

    // 单例检测
    let singleton = utils::init::check_singleton_or_exit();

    // Use system locale as default
    let locale = {
        let locale = utils::help::get_system_locale();
        utils::help::mapping_to_i18n_key(&locale)
    };
    rust_i18n::set_locale(locale);

    crate::log_err!(init::init_config());

    // Panic Hook to show a panic dialog and save logs
    let default_panic = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        error!(format!("panic hook: {}", info));
        utils::dialog::panic_dialog(&format!("{}", info));
        default_panic(info);
    }));

    let verge = { Config::verge().latest().language.clone() };
    if let Some(language) = verge {
        rust_i18n::set_locale(language.as_str());
    }

    // Hold the guard until the end of the program. If another instance is already
    // running (for example from a pinned Windows taskbar icon), the new process
    // activates the existing window and exits without showing an error dialog.
    let _singleton = singleton;

    let builder = tauri::Builder::default()
        .system_tray(SystemTray::new())
        .setup(|app| {
            resolve::resolve_setup(app);
            // setup custom scheme
            let handle = app.handle().clone();
            // 前端就绪后把排队的 deep-link 发出去
            app.listen_global("init-complete", move |_| {
                log::info!(target: "app", "frontend init-complete event received");
                let pending = {
                    let mut state = DEEP_LINK.lock().unwrap();
                    state.frontend_ready = true;
                    std::mem::take(&mut state.pending)
                };
                if let Some(app_handle) = Handle::global().app_handle.lock().as_ref() {
                    for url in pending {
                        let _ = app_handle.emit_all("scheme-request-received", url);
                    }
                }
            });
            // For start new app from schema
            if let Some(url) = std::env::args()
                .nth(1)
                .filter(|url| url.starts_with("lucky://"))
            {
                log::info!(target: "app", "started with schema");
                if Config::verge().data().enable_silent_start.unwrap_or(true) {
                    resolve::create_window(&handle.clone());
                }
                send_deep_link(&handle, url);
            }
            log_err!(tauri_plugin_deep_link::register(
                "lucky",
                move |request| {
                    log::info!(target: "app", "scheme request received: {:?}", &request);
                    resolve::create_window(&handle.clone()); // create window if not exists
                    // 空参数只是二次启动唤起窗口，不是 deep-link
                    if request.starts_with("lucky://") {
                        send_deep_link(&handle, request);
                    }
                }
            ));
            Ok(())
        })
        .on_system_tray_event(core::tray::Tray::on_system_tray_event)
        .invoke_handler(tauri::generate_handler![
            // common
            cmds::get_sys_proxy,
            cmds::open_app_dir,
            cmds::open_logs_dir,
            cmds::open_web_url,
            cmds::open_core_dir,
            cmds::restart_sidecar,
            // clash
            cmds::get_clash_info,
            cmds::get_clash_logs,
            cmds::patch_clash_config,
            cmds::change_clash_core,
            cmds::get_runtime_yaml,
            cmds::get_runtime_exists,
            cmds::get_runtime_logs,
            cmds::clash_api_get_proxy_delay,
            cmds::uwp::invoke_uwp_tool,
            // updater
            cmds::fetch_latest_core_versions,
            cmds::update_core,
            cmds::get_core_version,
            // utils
            cmds::collect_logs,
            cmds::pick_background_image,
            cmds::pick_profile_file,
            // verge
            cmds::get_verge_config,
            cmds::patch_verge_config,
            // profile
            cmds::get_profiles,
            cmds::enhance_profiles,
            cmds::patch_profiles_config,
            cmds::view_profile,
            cmds::patch_profile,
            cmds::create_profile,
            cmds::import_profile,
            cmds::reorder_profile,
            cmds::update_profile,
            cmds::delete_profile,
            cmds::read_profile_file,
            cmds::save_profile_file,
            cmds::save_window_size_state,
            cmds::set_custom_app_dir,
            // service mode
            cmds::service::check_service,
            cmds::service::install_service,
            cmds::service::uninstall_service,
            cmds::is_portable,
            cmds::get_proxies,
            cmds::select_proxy,
            cmds::update_proxy_provider,
            cmds::restart_application,
            cmds::mitm_start,
            cmds::mitm_stop,
            cmds::mitm_status,
            cmds::mitm_export_ca,
        ]);

    let app = builder
        .build(tauri::generate_context!())
        .expect("error while running tauri application");

    app.run(|app_handle, e| match e {
        tauri::RunEvent::ExitRequested { api, .. } => {
            api.prevent_exit();
        }
        tauri::RunEvent::Exit => {
            resolve::resolve_reset();
            api::process::kill_children();
            app_handle.exit(0);
        }
        tauri::RunEvent::WindowEvent { label, event, .. } => {
            if label == "main" {
                match event {
                    tauri::WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                        core::tray::on_scale_factor_changed(scale_factor);
                    }
                    tauri::WindowEvent::CloseRequested { .. } | tauri::WindowEvent::Destroyed => {
                        DEEP_LINK.lock().unwrap().frontend_ready = false;
                        let _ = resolve::save_window_state(app_handle, true);
                    }
                    tauri::WindowEvent::Moved(_) | tauri::WindowEvent::Resized(_) => {
                        std::thread::sleep(std::time::Duration::from_nanos(1));
                        let _ = resolve::save_window_state(app_handle, false);
                    }
                    _ => {}
                }
            }
        }
        _ => {}
    });

    Ok(())
}
