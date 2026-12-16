use crate::{
    config::{Config, PrfItem, PrfSelected},
    core::{
        clash::proxies::{Proxies, ProxiesGuard, ProxiesGuardExt},
        handle::Handle,
    },
};
use base64::{engine::general_purpose::STANDARD as base64_standard, Engine as _};
use indexmap::IndexMap;
use tauri::SystemTrayMenu;
use tracing::{debug, error, warn};
use tracing_attributes::instrument;

#[instrument]
async fn loop_task() {
    loop {
        match ProxiesGuard::global().update().await {
            Ok(_) => {
                debug!("update proxies success");
            }
            Err(e) => {
                warn!("update proxies failed: {:?}", e);
            }
        }
        {
            let guard = ProxiesGuard::global().read();
            if guard.updated_at() == 0 {
                error!("proxies not updated yet!!!!");
                // TODO: add a error dialog or notification, and panic?
            }

        }
        tokio::time::sleep(tokio::time::Duration::from_secs(10)).await; // TODO: add a config to control the interval
    }
}

type GroupName = String;
type FromProxy = String;
type ToProxy = String;
type ProxySelectAction = (GroupName, FromProxy, ToProxy);
#[derive(PartialEq)]
enum TrayUpdateType {
    None,
    Full,
    Part(Vec<ProxySelectAction>),
}

struct TrayProxyItem {
    current: Option<String>,
    all: Vec<String>,
    r#type: String, // TODO: 转成枚举
}
type TrayProxies = IndexMap<String, TrayProxyItem>;

/// Convert raw proxies to tray proxies
fn to_tray_proxies(mode: &str, raw_proxies: &Proxies) -> TrayProxies {
    let mut tray_proxies = TrayProxies::new();
    if matches!(mode, "global" | "rule" | "script") {
        if mode == "global" || raw_proxies.proxies.is_empty() {
            let global = TrayProxyItem {
                current: raw_proxies.global.now.clone(),
                all: raw_proxies
                    .global
                    .all
                    .iter()
                    .map(|x| x.name.to_owned())
                    .collect(),
                r#type: "Selector".to_string(),
            };
            tray_proxies.insert("global".to_owned(), global);
        }
        for raw_group in raw_proxies.groups.iter() {
            let group = TrayProxyItem {
                current: raw_group.now.clone(),
                all: raw_group.all.iter().map(|x| x.name.to_owned()).collect(),
                r#type: raw_group.r#type.clone(),
            };
            tray_proxies.insert(raw_group.name.to_owned(), group);
        }
    }
    tray_proxies
}

fn diff_proxies(old_proxies: &TrayProxies, new_proxies: &TrayProxies) -> TrayUpdateType {
    // 1. check if the length of two map is different
    if old_proxies.len() != new_proxies.len() {
        return TrayUpdateType::Full;
    }
    // 2. check if the group matching
    let group_matching = new_proxies
        .keys()
        .cloned()
        .collect::<Vec<String>>()
        .iter()
        .zip(&old_proxies.keys().cloned().collect::<Vec<String>>())
        .filter(|&(new, old)| new == old)
        .count();
    if group_matching != old_proxies.len() {
        return TrayUpdateType::Full;
    }
    // 3. start checking the group content
    let mut actions = Vec::new();
    for (group, item) in new_proxies.iter() {
        let old_item = old_proxies.get(group).unwrap(); // safe to unwrap

        // check if the length of all list is different
        if item.all.len() != old_item.all.len() {
            return TrayUpdateType::Full;
        }

        // first diff the all list
        let all_matching = item
            .all
            .iter()
            .zip(&old_item.all)
            .filter(|&(new, old)| new == old)
            .count();
        if all_matching != old_item.all.len() {
            return TrayUpdateType::Full;
        }
        // then diff the current
        if item.current != old_item.current {
            match (old_item.current.clone(), item.current.clone()) {
                (Some(from), Some(to)) => actions.push((group.clone(), from, to)),
                // 有一边是空的就整表刷新，别 unwrap
                _ => return TrayUpdateType::Full,
            }
        }
    }
    if actions.is_empty() {
        TrayUpdateType::None
    } else {
        TrayUpdateType::Part(actions)
    }
}

#[instrument]
pub async fn proxies_updated_receiver() {
    let (mut rx, mut tray_proxies_holder) = {
        let guard = ProxiesGuard::global().read();
        let proxies = guard.inner().to_owned();
        let mode = crate::utils::config::get_current_clash_mode();
        (
            guard.get_receiver(),
            to_tray_proxies(mode.as_str(), &proxies),
        )
    };

    loop {
        match rx.recv().await {
            Ok(_) => {
                debug!("proxies updated");
                if Handle::global().app_handle.lock().is_none() {
                    warn!("app handle not found");
                    continue;
                }
                Handle::mutate_proxies();
                {
                    let is_tray_selector_enabled =
                        Config::verge().latest().clash_tray_selector.unwrap_or(true);
                    if !is_tray_selector_enabled {
                        continue;
                    }
                }
                // Do diff check
                let mode = crate::utils::config::get_current_clash_mode();
                let current_tray_proxies =
                    to_tray_proxies(mode.as_str(), ProxiesGuard::global().read().inner());

                match diff_proxies(&tray_proxies_holder, &current_tray_proxies) {
                    TrayUpdateType::Full => {
                        debug!("should do full update");
                        tray_proxies_holder = current_tray_proxies;
                        match Handle::update_systray() {
                            Ok(_) => {
                                debug!("update systray success");
                            }
                            Err(e) => {
                                warn!("update systray failed: {:?}", e);
                            }
                        }
                    }
                    TrayUpdateType::Part(action_list) => {
                        debug!("should do partial update, op list: {:?}", action_list);
                        tray_proxies_holder = current_tray_proxies;
                        platform_impl::update_selected_proxies(&action_list);
                        debug!("update selected proxies success");
                    }
                    _ => {}
                }
            }
            Err(e) => {
                warn!("proxies updated receiver failed: {:?}", e);
            }
        }
    }
}

pub fn setup_proxies() {
    tauri::async_runtime::spawn(loop_task());
    tauri::async_runtime::spawn(proxies_updated_receiver());
}

mod platform_impl {
    use super::{ProxySelectAction, TrayProxyItem};
    use crate::core::{clash::proxies::ProxiesGuard, handle::Handle};
    use base64::{engine::general_purpose::STANDARD as base64_standard, Engine as _};
    use tauri::{CustomMenuItem, SystemTrayMenu, SystemTrayMenuItem, SystemTraySubmenu};
    use tracing::warn;

    pub fn generate_group_selector(group_name: &str, group: &TrayProxyItem) -> SystemTraySubmenu {
        let mut group_menu = SystemTrayMenu::new();
        for item in group.all.iter() {
            let mut sub_item = CustomMenuItem::new(
                format!(
                    "select_proxy_{}_{}",
                    base64_standard.encode(group_name),
                    base64_standard.encode(item)
                ),
                item.clone(),
            );
            if let Some(now) = group.current.clone() {
                if now == item.as_str() {
                    sub_item = sub_item.selected();
                }
            }

            if !matches!(group.r#type.as_str(), "Selector" | "Fallback") {
                sub_item = sub_item.disabled();
            }

            group_menu = group_menu.add_item(sub_item);
        }
        SystemTraySubmenu::new(group_name.to_string(), group_menu)
    }

    pub fn generate_selectors(
        menu: &SystemTrayMenu,
        proxies: &super::TrayProxies,
    ) -> SystemTrayMenu {
        let mut menu = menu.to_owned();
        if proxies.is_empty() {
            return menu.add_item(CustomMenuItem::new("no_proxies", "No Proxies"));
        }
        for (group, item) in proxies.iter() {
            let group_menu = generate_group_selector(group, item);
            menu = menu.add_submenu(group_menu);
        }
        menu
    }

    pub fn setup_tray(menu: &mut SystemTrayMenu) -> SystemTrayMenu {
        let mut menu = menu.to_owned();
        let is_tray_selector_enabled = crate::config::Config::verge()
            .latest()
            .clash_tray_selector
            .unwrap_or(true);
        if !is_tray_selector_enabled {
            return menu;
        }
        // TODO: support submenu
        menu = menu.add_native_item(SystemTrayMenuItem::Separator);
        let proxies = ProxiesGuard::global().read().inner().to_owned();
        let mode = crate::utils::config::get_current_clash_mode();
        let tray_proxies = super::to_tray_proxies(mode.as_str(), &proxies);
        generate_selectors(&menu, &tray_proxies)
    }

    pub fn update_selected_proxies(actions: &[ProxySelectAction]) {
        let app_handle = Handle::global().app_handle.lock();
        let tray = match app_handle.as_ref() {
            Some(app_handle) => app_handle.tray_handle(),
            None => return,
        };
        for action in actions {
            let from = format!(
                "select_proxy_{}_{}",
                base64_standard.encode(&action.0),
                base64_standard.encode(&action.1)
            );
            let to = format!(
                "select_proxy_{}_{}",
                base64_standard.encode(&action.0),
                base64_standard.encode(&action.2)
            );

            match tray.try_get_item(&from) {
                Some(item) => {
                    let _ = item.set_selected(false);
                }
                None => {
                    warn!("failed to deselect, item not found: {}", from);
                }
            }
            match tray.try_get_item(&to) {
                Some(item) => {
                    let _ = item.set_selected(true);
                }
                None => {
                    warn!("failed to select, item not found: {}", to);
                }
            }
        }
    }
}

pub trait SystemTrayMenuProxiesExt {
    fn setup_proxies(&mut self) -> Self;
}

impl SystemTrayMenuProxiesExt for SystemTrayMenu {
    fn setup_proxies(&mut self) -> Self {
        platform_impl::setup_tray(self)
    }
}

#[instrument]
pub fn on_system_tray_event(event: &str) {
    if !event.starts_with("select_proxy_") {
        return; // bypass non-select event
    }
    let parts: Vec<&str> = event.split('_').collect();
    if parts.len() != 4 {
        return; // bypass invalid event
    }

    let group = match base64_standard.decode(parts[2]).map(String::from_utf8) {
        Ok(Ok(group)) => group,
        _ => return,
    };
    let name = match base64_standard.decode(parts[3]).map(String::from_utf8) {
        Ok(Ok(name)) => name,
        _ => return,
    };
    // 别在托盘事件里 block_on 冻住界面
    tauri::async_runtime::spawn(async move {
        match ProxiesGuard::global().select_proxy(&group, &name).await {
            Ok(_) => {
                debug!("select proxy success: {} {}", group, name);
                // 和前端选节点一样落盘 selected，免得重启/切 profile 后被旧记录盖回去
                // 托盘里 global 组键是小写，前端 selected 里存的是 GLOBAL
                let group_name = if group == "global" {
                    "GLOBAL".to_string()
                } else {
                    group.clone()
                };
                if let Some(uid) = Config::profiles().data().get_current() {
                    let mut selected = Config::profiles()
                        .data()
                        .get_item(&uid)
                        .ok()
                        .and_then(|item| item.selected.clone())
                        .unwrap_or_default();
                    match selected
                        .iter_mut()
                        .find(|e| e.name.as_deref() == Some(group_name.as_str()))
                    {
                        Some(entry) => entry.now = Some(name.clone()),
                        None => selected.push(PrfSelected {
                            name: Some(group_name),
                            now: Some(name.clone()),
                        }),
                    }
                    if let Err(e) = Config::profiles().data().patch_item(
                        uid,
                        PrfItem {
                            selected: Some(selected),
                            ..PrfItem::default()
                        },
                    ) {
                        error!("save selected proxy failed: {:?}", e);
                    }
                }
            }
            Err(e) => error!("select proxy failed, {} {}: {:?}", group, name, e),
        }
    });
}
