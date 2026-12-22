use crate::{config::Config, log_err};
use anyhow::{anyhow, Result};
use auto_launch::{AutoLaunch, AutoLaunchBuilder};
use once_cell::sync::OnceCell;
use parking_lot::Mutex;
use std::sync::Arc;
use sysproxy::Sysproxy;
use tauri::{async_runtime::Mutex as TokioMutex, utils::platform::current_exe};

pub struct Sysopt {
    /// current system proxy setting
    cur_sysproxy: Arc<Mutex<Option<Sysproxy>>>,

    /// record the original system proxy
    /// recover it when exit
    old_sysproxy: Arc<Mutex<Option<Sysproxy>>>,

    /// helps to auto launch the app
    auto_launch: Arc<Mutex<Option<AutoLaunch>>>,

    /// record whether the guard async is running or not
    guard_state: Arc<TokioMutex<bool>>,
}

static DEFAULT_BYPASS: &str = "localhost;127.*;192.168.*;10.*;172.16.*;<local>";

impl Sysopt {
    pub fn global() -> &'static Sysopt {
        static SYSOPT: OnceCell<Sysopt> = OnceCell::new();

        SYSOPT.get_or_init(|| Sysopt {
            cur_sysproxy: Arc::new(Mutex::new(None)),
            old_sysproxy: Arc::new(Mutex::new(None)),
            auto_launch: Arc::new(Mutex::new(None)),
            guard_state: Arc::new(TokioMutex::new(false)),
        })
    }

    /// init the sysproxy
    pub fn init_sysproxy(&self) -> Result<()> {
        let port = Config::verge()
            .latest()
            .verge_mixed_port
            .unwrap_or(Config::lucky().data().get_mixed_port());

        let (enable, bypass) = {
            let verge = Config::verge();
            let verge = verge.latest();
            (
                verge.enable_system_proxy.unwrap_or(false),
                verge.system_proxy_bypass.clone(),
            )
        };

        let current = Sysproxy {
            enable,
            host: String::from("127.0.0.1"),
            port,
            bypass: bypass.unwrap_or(DEFAULT_BYPASS.into()),
            auto_config_url: None,
        };

        if enable {
            // 只在第一次记录原代理，后面再 init 时当前系统代理已经是自己设的了
            let first = self.cur_sysproxy.lock().is_none();
            let old = if first {
                Sysproxy::get_system_proxy().ok()
            } else {
                None
            };
            current.set_system_proxy()?;

            if first {
                *self.old_sysproxy.lock() = old;
            }
            *self.cur_sysproxy.lock() = Some(current);
        }

        // run the system proxy guard
        self.guard_proxy();
        Ok(())
    }

    /// update the system proxy
    pub fn update_sysproxy(&self) -> Result<()> {
        let mut cur_sysproxy = self.cur_sysproxy.lock();
        let old_sysproxy = self.old_sysproxy.lock();

        // old 为 None（当初没读到原代理）也要走下面，才能关掉；只有 cur 没有才 init
        if cur_sysproxy.is_none() {
            drop(cur_sysproxy);
            drop(old_sysproxy);
            return self.init_sysproxy();
        }

        let (enable, bypass) = {
            let verge = Config::verge();
            let verge = verge.latest();
            (
                verge.enable_system_proxy.unwrap_or(false),
                verge.system_proxy_bypass.clone(),
            )
        };
        let mut sysproxy = cur_sysproxy.clone().unwrap();

        sysproxy.enable = enable;
        // 关系统代理时把原来的 PAC 恢复回去
        if !enable {
            sysproxy.auto_config_url = old_sysproxy
                .as_ref()
                .and_then(|old| old.auto_config_url.clone());
        }
        sysproxy.bypass = bypass.unwrap_or(DEFAULT_BYPASS.into());
        // 改端口后 cur 里的 port 也要跟上
        sysproxy.port = Config::verge()
            .latest()
            .verge_mixed_port
            .unwrap_or(Config::lucky().data().get_mixed_port());

        // 设置成功了才更新记录，失败别把状态弄丢
        sysproxy.set_system_proxy()?;
        *cur_sysproxy = Some(sysproxy);

        Ok(())
    }

    /// reset the sysproxy
    pub fn reset_sysproxy(&self) -> Result<()> {
        let mut cur_guard = self.cur_sysproxy.lock();
        let mut old_guard = self.old_sysproxy.lock();

        // 先克隆出来试，成功了才清记录，失败还能重试
        let cur_sysproxy = cur_guard.clone();

        if let Some(mut old) = old_guard.clone() {
            // 如果原代理和当前代理 端口一致，就disable关闭，否则就恢复原代理设置
            // 当前没有设置代理的时候，不确定旧设置是否和当前一致，全关了
            let port_same = cur_sysproxy.map_or(true, |cur| old.port == cur.port);

            if old.enable && port_same {
                old.enable = false;
                log::info!(target: "app", "reset proxy by disabling the original proxy");
            } else {
                log::info!(target: "app", "reset proxy to the original proxy");
            }

            old.set_system_proxy()?;
        } else if let Some(mut cur @ Sysproxy { enable: true, .. }) = cur_sysproxy {
            // 没有原代理，就按现在的代理设置disable即可
            log::info!(target: "app", "reset proxy by disabling the current proxy");
            cur.enable = false;
            cur.set_system_proxy()?;
        } else {
            log::info!(target: "app", "reset proxy with no action");
        }

        *cur_guard = None;
        *old_guard = None;
        Ok(())
    }

    /// init the auto launch
    pub fn init_launch(&self) -> Result<()> {
        let enable = { Config::verge().latest().enable_auto_launch };
        let enable = enable.unwrap_or(false);

        let app_exe = current_exe()?;
        let app_exe = dunce::canonicalize(app_exe)?;
        let app_name = app_exe
            .file_stem()
            .and_then(|f| f.to_str())
            .ok_or(anyhow!("failed to get file stem"))?;

        let app_path = app_exe
            .as_os_str()
            .to_str()
            .ok_or(anyhow!("failed to get app_path"))?
            .to_string();

        // fix issue #26
        let app_path = format!("\"{app_path}\"");

        let auto = AutoLaunchBuilder::new()
            .set_app_name(app_name)
            .set_app_path(&app_path)
            .build()?;

        // 避免在开发时将自启动关了
        #[cfg(feature = "verge-dev")]
        if !enable {
            return Ok(());
        }

        if enable {
            auto.enable()?;
        } else {
            // 配置关着就清掉可能残留的自启项，关失败忽略（和 update_launch 一致）
            log_err!(auto.disable());
        }

        *self.auto_launch.lock() = Some(auto);

        Ok(())
    }

    /// update the startup
    pub fn update_launch(&self) -> Result<()> {
        let auto_launch = self.auto_launch.lock();

        if auto_launch.is_none() {
            drop(auto_launch);
            return self.init_launch();
        }
        let enable = { Config::verge().latest().enable_auto_launch };
        let enable = enable.unwrap_or(false);
        let auto_launch = auto_launch.as_ref().unwrap();

        match enable {
            true => auto_launch.enable()?,
            false => log_err!(auto_launch.disable()), // 忽略关闭的错误
        };

        Ok(())
    }

    /// launch a system proxy guard
    /// read config from file directly
    pub fn guard_proxy(&self) {
        use tokio::time::{sleep, Duration};

        let guard_state = self.guard_state.clone();
        let cur_sysproxy = self.cur_sysproxy.clone();

        tauri::async_runtime::spawn(async move {
            // if it is running, exit
            let mut state = guard_state.lock().await;
            if *state {
                return;
            }
            *state = true;
            drop(state);

            // default duration is 10s
            let mut wait_secs = 10u64;

            loop {
                sleep(Duration::from_secs(wait_secs)).await;

                let (enable, guard, guard_duration) = {
                    let verge = Config::verge();
                    let verge = verge.latest();
                    (
                        verge.enable_system_proxy.unwrap_or(false),
                        verge.enable_proxy_guard.unwrap_or(false),
                        verge.proxy_guard_duration.unwrap_or(10),
                    )
                };

                // stop loop
                if !enable || !guard {
                    break;
                }

                // update duration，至少 1 秒，免得 0 时忙循环
                wait_secs = guard_duration.max(1);

                log::debug!(target: "app", "try to guard the system proxy");

                // 持 cur 锁再复查一遍才设置：关代理/退出 reset 也持这把锁，
                // 免得刚关掉又被 guard 打开（竞态）；port/bypass 也在锁内重读免得用旧值
                let _cur_guard = cur_sysproxy.lock();
                let (enable, guard, bypass, port) = {
                    let verge = Config::verge();
                    let verge = verge.latest();
                    (
                        verge.enable_system_proxy.unwrap_or(false),
                        verge.enable_proxy_guard.unwrap_or(false),
                        verge.system_proxy_bypass.clone(),
                        verge
                            .verge_mixed_port
                            .unwrap_or(Config::lucky().data().get_mixed_port()),
                    )
                };
                if enable && guard {
                    let sysproxy = Sysproxy {
                        enable: true,
                        host: "127.0.0.1".into(),
                        port,
                        bypass: bypass.unwrap_or(DEFAULT_BYPASS.into()),
                        auto_config_url: None,
                    };
                    log_err!(sysproxy.set_system_proxy());
                }
            }

            let mut state = guard_state.lock().await;
            *state = false;
            drop(state);

            // 关了又马上开时，刚才那次 guard_proxy 可能因为 state=true 直接退出了，
            // 这里再检查一次，该守护就重新拉起来
            let (enable, guard) = {
                let verge = Config::verge();
                let verge = verge.latest();
                (
                    verge.enable_system_proxy.unwrap_or(false),
                    verge.enable_proxy_guard.unwrap_or(false),
                )
            };
            if enable && guard {
                Sysopt::global().guard_proxy();
            }
        });
    }
}
