use crate::{
    config::*,
    core::{tasks::jobs::ProfilesJobGuard, updater::ManifestVersionLatest, *},
    feat, ret_err,
    utils::{
        candy, dirs, help,
        resolve::{self, save_window_state},
    },
    wrap_err,
};
use anyhow::{Context, Result};
use chrono::Local;
use log::debug;
use serde_yaml::Mapping;
use std::collections::{HashMap, VecDeque};
use sysproxy::Sysproxy;

use tauri::api::dialog::FileDialogBuilder;

type CmdResult<T = ()> = Result<T, String>;

#[tauri::command]
pub fn get_profiles() -> CmdResult<IProfiles> {
    Ok(Config::profiles().data().clone())
}

#[tauri::command]
pub fn is_portable() -> CmdResult<bool> {
    Ok(crate::utils::dirs::get_portable_flag())
}

#[tauri::command]
pub async fn enhance_profiles() -> CmdResult {
    wrap_err!(CoreManager::global().update_config().await)?;
    handle::Handle::refresh_clash();
    Ok(())
}

#[tauri::command]
pub async fn import_profile(url: String, option: Option<PrfOption>) -> CmdResult {
    let item = wrap_err!(PrfItem::from_url(&url, None, None, option).await)?;
    wrap_err!(Config::profiles().data().append_item(item))?;
    ProfilesJobGuard::global().lock().refresh();
    Ok(())
}

#[tauri::command]
pub async fn create_profile(item: PrfItem, file_data: Option<String>) -> CmdResult {
    let item = wrap_err!(PrfItem::from(item, file_data).await)?;
    wrap_err!(Config::profiles().data().append_item(item))?;
    ProfilesJobGuard::global().lock().refresh();
    Ok(())
}

#[tauri::command]
pub async fn reorder_profile(active_id: String, over_id: String) -> CmdResult {
    wrap_err!(Config::profiles().data().reorder(active_id, over_id))
}

#[tauri::command]
pub async fn update_profile(index: String, option: Option<PrfOption>) -> CmdResult {
    let res = wrap_err!(feat::update_profile(index, option).await);
    ProfilesJobGuard::global().lock().refresh();
    res
}

#[tauri::command]
pub async fn delete_profile(index: String) -> CmdResult {
    let should_update = wrap_err!({ Config::profiles().data().delete_item(index) })?;
    ProfilesJobGuard::global().lock().refresh();
    if should_update {
        wrap_err!(CoreManager::global().update_config().await)?;
        handle::Handle::refresh_clash();
    }

    Ok(())
}

/// 修改profiles的
#[tauri::command]
pub async fn patch_profiles_config(profiles: IProfiles) -> CmdResult {
    let _guard = crate::config::patch_lock().lock().await;
    if let Err(err) = Config::profiles().draft().patch_config(profiles) {
        Config::profiles().discard();
        return Err(format!("{err}"));
    }

    match CoreManager::global().update_config().await {
        Ok(_) => {
            handle::Handle::refresh_clash();
            Config::profiles().apply();
            wrap_err!(Config::profiles().data().save_file())?;
            Ok(())
        }
        Err(err) => {
            Config::profiles().discard();
            log::error!(target: "app", "{err}");
            Err(format!("{err}"))
        }
    }
}

/// 修改某个profile item的
#[tauri::command]
pub fn patch_profile(index: String, profile: PrfItem) -> CmdResult {
    wrap_err!(Config::profiles().data().patch_item(index, profile))?;
    ProfilesJobGuard::global().lock().refresh();
    Ok(())
}

#[tauri::command]
pub fn view_profile(app_handle: tauri::AppHandle, index: String) -> CmdResult {
    let file = {
        wrap_err!(Config::profiles().latest().get_item(&index))?
            .file
            .clone()
            .ok_or("the file field is null")
    }?;

    let path = wrap_err!(dirs::profile_path(&file))?;
    if !path.exists() {
        ret_err!("the file not found");
    }

    wrap_err!(help::open_file(app_handle, path))
}

#[tauri::command]
pub fn read_profile_file(index: String) -> CmdResult<String> {
    let profiles = Config::profiles();
    let profiles = profiles.latest();
    let item = wrap_err!(profiles.get_item(&index))?;
    let data = wrap_err!(item.read_file())?;
    Ok(data)
}

#[tauri::command]
pub fn save_profile_file(index: String, file_data: Option<String>) -> CmdResult {
    if file_data.is_none() {
        return Ok(());
    }

    let profiles = Config::profiles();
    let profiles = profiles.latest();
    let item = wrap_err!(profiles.get_item(&index))?;
    wrap_err!(item.save_file(file_data.unwrap()))
}

#[tauri::command]
pub fn get_clash_info() -> CmdResult<ClashInfo> {
    Ok(Config::clash().latest().get_client_info())
}

#[tauri::command]
pub fn get_runtime_yaml() -> CmdResult<String> {
    let runtime = Config::runtime();
    let runtime = runtime.latest();
    let config = runtime.config.as_ref();
    wrap_err!(config
        .ok_or(anyhow::anyhow!("failed to parse config to yaml file"))
        .and_then(
            |config| serde_yaml::to_string(config).context("failed to convert config to yaml")
        ))
}

#[tauri::command]
pub fn get_runtime_exists() -> CmdResult<Vec<String>> {
    Ok(Config::runtime().latest().exists_keys.clone())
}

#[tauri::command]
pub fn get_runtime_logs() -> CmdResult<HashMap<String, Vec<(String, String)>>> {
    Ok(Config::runtime().latest().chain_logs.clone())
}

#[tauri::command]
pub async fn patch_clash_config(payload: Mapping) -> CmdResult {
    wrap_err!(feat::patch_clash(payload).await)?;
    feat::update_proxies_buff(None);
    Ok(())
}

#[tauri::command]
pub fn get_verge_config() -> CmdResult<IVerge> {
    Ok(Config::verge().data().clone())
}

#[tauri::command]
pub async fn patch_verge_config(payload: IVerge) -> CmdResult {
    wrap_err!(feat::patch_verge(payload).await)
}

#[tauri::command]
pub async fn change_clash_core(clash_core: Option<lucky::ClashCore>) -> CmdResult {
    wrap_err!(CoreManager::global().change_core(clash_core).await)
}

/// restart the sidecar
#[tauri::command]
pub async fn restart_sidecar() -> CmdResult {
    wrap_err!(CoreManager::global().run_core().await)
}

/// get the system proxy
#[tauri::command]
pub fn get_sys_proxy() -> CmdResult<Mapping> {
    let current = wrap_err!(Sysproxy::get_system_proxy())?;

    let mut map = Mapping::new();
    map.insert("enable".into(), current.enable.into());
    map.insert(
        "server".into(),
        format!("{}:{}", current.host, current.port).into(),
    );
    map.insert("bypass".into(), current.bypass.into());

    Ok(map)
}

#[tauri::command]
pub fn get_clash_logs() -> CmdResult<VecDeque<String>> {
    Ok(logger::Logger::global().get_log())
}

#[tauri::command]
pub fn open_app_dir() -> CmdResult<()> {
    let app_dir = wrap_err!(dirs::app_home_dir())?;
    wrap_err!(open::that(app_dir))
}

#[tauri::command]
pub fn open_core_dir() -> CmdResult<()> {
    let core_dir = wrap_err!(tauri::utils::platform::current_exe())?;
    let core_dir = core_dir
        .parent()
        .ok_or("failed to get core dir".to_string())?;
    wrap_err!(open::that(core_dir))
}

#[tauri::command]
pub fn open_logs_dir() -> CmdResult<()> {
    let log_dir = wrap_err!(dirs::app_logs_dir())?;
    wrap_err!(open::that(log_dir))
}

#[tauri::command]
pub fn open_web_url(url: String) -> CmdResult<()> {
    let lower = url.to_ascii_lowercase();
    if !lower.starts_with("http://") && !lower.starts_with("https://") {
        return Err("only http/https url is allowed".into());
    }
    wrap_err!(open::that(url))
}

#[tauri::command]
pub fn save_window_size_state() -> CmdResult<()> {
    let handle = handle::Handle::global()
        .app_handle
        .lock()
        .clone()
        .ok_or("app handle not found")?;
    wrap_err!(save_window_state(&handle, true))
}

#[tauri::command]
pub async fn fetch_latest_core_versions() -> CmdResult<ManifestVersionLatest> {
    let mut updater = updater::Updater::global().write().await; // It is intended to block here
    wrap_err!(updater.fetch_latest().await)?;
    Ok(updater.get_latest_versions())
}

#[tauri::command]
pub async fn get_core_version(core_type: lucky::ClashCore) -> CmdResult<String> {
    match tokio::task::spawn_blocking(move || resolve::resolve_core_version(&core_type)).await {
        Ok(Ok(version)) => Ok(version),
        Ok(Err(err)) => Err(format!("{err}")),
        Err(err) => Err(format!("{err}")),
    }
}

/// pick a local image file to use as the global background
#[tauri::command]
pub async fn pick_background_image() -> CmdResult<Option<String>> {
    let (tx, rx) = tokio::sync::oneshot::channel::<Option<std::path::PathBuf>>();

    FileDialogBuilder::new()
        .set_title("Choose a background image")
        .add_filter(
            "Image",
            &["png", "jpg", "jpeg", "bmp", "gif", "webp", "avif"],
        )
        .pick_file(move |path| {
            let _ = tx.send(path);
        });

    match rx.await {
        Ok(Some(path)) => Ok(Some(path.to_string_lossy().to_string())),
        Ok(None) => Ok(None),
        Err(_) => Err("failed to pick the background image".into()),
    }
}

/// pick a local profile file with the native dialog and read its content.
/// returns (file name, content), or None when the user cancels.
/// the webview file input does not open its dialog on first launch,
/// so this must not go through the frontend.
#[tauri::command]
pub async fn pick_profile_file() -> CmdResult<Option<(String, String)>> {
    let (tx, rx) = tokio::sync::oneshot::channel::<Option<std::path::PathBuf>>();

    FileDialogBuilder::new()
        .set_title("Choose a profile file")
        .add_filter("YAML", &["yaml", "yml"])
        .pick_file(move |path| {
            let _ = tx.send(path);
        });

    match rx.await {
        Ok(Some(path)) => {
            let name = path
                .file_name()
                .map(|name| name.to_string_lossy().to_string())
                .unwrap_or_default();
            let content = std::fs::read_to_string(&path)
                .map_err(|err| format!("failed to read the profile file: {err}"))?;
            Ok(Some((name, content)))
        }
        Ok(None) => Ok(None),
        Err(_) => Err("failed to pick the profile file".into()),
    }
}

#[tauri::command]
pub async fn collect_logs() -> CmdResult {
    let now = Local::now().format("%Y-%m-%d");
    let fname = format!("{}-log", now);
    let (tx, rx) = tokio::sync::oneshot::channel::<Option<std::path::PathBuf>>();
    FileDialogBuilder::new()
        .add_filter("archive files", &["zip"])
        .set_file_name(&fname)
        .set_title("Save log archive")
        .save_file(move |file_path| {
            let _ = tx.send(file_path);
        });
    match rx.await {
        Ok(Some(path)) => {
            debug!("{:#?}", path.as_os_str());
            wrap_err!(candy::collect_logs(&path))
        }
        Ok(None) => Ok(()),
        Err(_) => Err("failed to save log archive".into()),
    }
}

#[tauri::command]
pub async fn update_core(core_type: lucky::ClashCore) -> CmdResult {
    // 用写锁，免得两个更新并发互相覆盖
    wrap_err!(
        updater::Updater::global()
            .write()
            .await
            .update_core(&core_type)
            .await
    )
}

#[tauri::command]
pub async fn clash_api_get_proxy_delay(
    name: String,
    url: Option<String>,
) -> CmdResult<clash::api::DelayRes> {
    match clash::api::get_proxy_delay(name, url).await {
        Ok(res) => Ok(res),
        Err(err) => Err(err.to_string()),
    }
}

#[tauri::command]
pub async fn get_proxies() -> CmdResult<crate::core::clash::proxies::Proxies> {
    use crate::core::clash::proxies::{ProxiesGuard, ProxiesGuardExt};
    {
        let guard = ProxiesGuard::global().read();
        if guard.is_updated() {
            return Ok(guard.inner().clone());
        }
    }
    match ProxiesGuard::global().update().await {
        Ok(_) => {
            let proxies = ProxiesGuard::global().read().inner().clone();
            Ok(proxies)
        }
        Err(err) => Err(err.to_string()),
    }
}

#[tauri::command]
pub async fn select_proxy(group: String, name: String) -> CmdResult<()> {
    use crate::core::clash::proxies::{ProxiesGuard, ProxiesGuardExt};
    wrap_err!(ProxiesGuard::global().select_proxy(&group, &name).await)?;
    Ok(())
}

#[tauri::command]
pub async fn update_proxy_provider(name: String) -> CmdResult<()> {
    use crate::core::clash::{
        api,
        proxies::{ProxiesGuard, ProxiesGuardExt},
    };
    wrap_err!(api::update_providers_proxies_group(&name).await)?;
    wrap_err!(ProxiesGuard::global().update().await)?;
    Ok(())
}

#[tauri::command]
pub async fn set_custom_app_dir(app_handle: tauri::AppHandle, path: String) -> CmdResult {
    use crate::utils::{self, dialog::migrate_dialog, winreg::set_app_dir};
    use rust_i18n::t;
    use std::path::PathBuf;

    let path_str = path.clone();
    let path = PathBuf::from(path);

    // show a dialog to ask whether to migrate the data
    let res =
        tauri::async_runtime::spawn_blocking(move || {
            let msg = t!("dialog.custom_app_dir_migrate", path = path_str).to_string();

            if migrate_dialog(&msg) {
                let app_exe = tauri::utils::platform::current_exe()?;
                let app_exe = dunce::canonicalize(app_exe)?.to_string_lossy().to_string();
                // PowerShell 单引号字符串里单引号要写成两个，免得路径带 ' 时注入/报错
                let app_exe = app_exe.replace('\'', "''");
                let path_str = path_str.replace('\'', "''");
                // 等 PowerShell 返回：用户取消 UAC 时 Start-Process 报错，
                // 这时不能退出应用（迁移根本没发生）
                let status = std::process::Command::new("powershell")
                    .arg("-Command")
                    .arg(
                        format!(
                            r#"try {{ Start-Process '{}' -ArgumentList 'migrate-home-dir','"{}"' -Verb runAs -ErrorAction Stop }} catch {{ exit 1 }}"#,
                            app_exe.as_str(),
                            path_str.as_str()
                        )
                        .as_str(),
                    )
                    .status()?;
                if !status.success() {
                    anyhow::bail!("failed to start elevated migration process");
                }
                utils::help::quit_application(&app_handle);
            } else {
                set_app_dir(&path)?;
            }
            Ok::<_, anyhow::Error>(())
        })
        .await;
    wrap_err!(wrap_err!(res)?)?;
    Ok(())
}

#[tauri::command]
pub fn restart_application(app_handle: tauri::AppHandle) -> CmdResult {
    crate::utils::help::restart_application(&app_handle);
    Ok(())
}

pub mod uwp {
    use super::{wrap_err, CmdResult};
    use crate::core::win_uwp;

    #[tauri::command]
    pub async fn invoke_uwp_tool() -> CmdResult {
        wrap_err!(win_uwp::invoke_uwptools().await)
    }
}

pub mod service {
    use super::{wrap_err, CmdResult};
    use crate::core::win_service;

    #[tauri::command]
    pub async fn check_service() -> CmdResult<win_service::JsonResponse> {
        wrap_err!(win_service::check_service().await)
    }

    #[tauri::command]
    pub async fn install_service() -> CmdResult {
        wrap_err!(win_service::install_service().await)
    }

    #[tauri::command]
    pub async fn uninstall_service() -> CmdResult {
        wrap_err!(win_service::uninstall_service().await)
    }
}

#[tauri::command]
pub fn mitm_start() -> CmdResult {
    let verge = Config::verge();
    let verge = verge.latest();
    let settings = crate::mitm::MitmSettings {
        whitelist: verge.mitm_whitelist.clone().unwrap_or_default(),
        rewrites: verge.mitm_rewrites.clone().unwrap_or_default(),
        script: verge.mitm_script.clone().unwrap_or_default(),
        mixed_port: Config::clash().latest().get_mixed_port(),
    };
    drop(verge);
    wrap_err!(crate::mitm::start(settings))
}

#[tauri::command]
pub fn mitm_stop() -> CmdResult {
    crate::mitm::stop();
    Ok(())
}

#[tauri::command]
pub fn mitm_status() -> CmdResult<bool> {
    Ok(crate::mitm::is_running())
}

#[tauri::command]
pub fn mitm_export_ca() -> CmdResult<String> {
    wrap_err!(crate::mitm::export_ca())
}
