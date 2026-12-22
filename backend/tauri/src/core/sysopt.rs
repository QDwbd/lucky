use crate::{config::Config, log_err};
use anyhow::{anyhow, Result};
use auto_launch::{AutoLaunch, AutoLaunchBuilder};
use once_cell::sync::OnceCell;
use parking_lot::Mutex;
use std::sync::Arc;
use sysproxy::Sysproxy;
use tauri::{async_runtime::Mutex as TokioMutex, utils::platform::current_exe};

pub struct Sysopt {

    cur_sysproxy: Arc<Mutex<Option<Sysproxy>>>,


    old_sysproxy: Arc<Mutex<Option<Sysproxy>>>,


    auto_launch: Arc<Mutex<Option<AutoLaunch>>>,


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


        self.guard_proxy();
        Ok(())
    }


    pub fn update_sysproxy(&self) -> Result<()> {
        let mut cur_sysproxy = self.cur_sysproxy.lock();
        let old_sysproxy = self.old_sysproxy.lock();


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

        if !enable {
            sysproxy.auto_config_url = old_sysproxy
                .as_ref()
                .and_then(|old| old.auto_config_url.clone());
        }
        sysproxy.bypass = bypass.unwrap_or(DEFAULT_BYPASS.into());

        sysproxy.port = Config::verge()
            .latest()
            .verge_mixed_port
            .unwrap_or(Config::lucky().data().get_mixed_port());


        sysproxy.set_system_proxy()?;
        *cur_sysproxy = Some(sysproxy);

        Ok(())
    }


    pub fn reset_sysproxy(&self) -> Result<()> {
        let mut cur_guard = self.cur_sysproxy.lock();
        let mut old_guard = self.old_sysproxy.lock();


        let cur_sysproxy = cur_guard.clone();

        if let Some(mut old) = old_guard.clone() {


            let port_same = cur_sysproxy.map_or(true, |cur| old.port == cur.port);

            if old.enable && port_same {
                old.enable = false;
                log::info!(target: "app", "reset proxy by disabling the original proxy");
            } else {
                log::info!(target: "app", "reset proxy to the original proxy");
            }

            old.set_system_proxy()?;
        } else if let Some(mut cur @ Sysproxy { enable: true, .. }) = cur_sysproxy {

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


        let app_path = format!("\"{app_path}\"");

        let auto = AutoLaunchBuilder::new()
            .set_app_name(app_name)
            .set_app_path(&app_path)
            .build()?;


        #[cfg(feature = "verge-dev")]
        if !enable {
            return Ok(());
        }

        if enable {
            auto.enable()?;
        } else {

            log_err!(auto.disable());
        }

        *self.auto_launch.lock() = Some(auto);

        Ok(())
    }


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
            false => log_err!(auto_launch.disable()),
        };

        Ok(())
    }


    pub fn guard_proxy(&self) {
        use tokio::time::{sleep, Duration};

        let guard_state = self.guard_state.clone();
        let cur_sysproxy = self.cur_sysproxy.clone();

        tauri::async_runtime::spawn(async move {

            let mut state = guard_state.lock().await;
            if *state {
                return;
            }
            *state = true;
            drop(state);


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


                if !enable || !guard {
                    break;
                }


                wait_secs = guard_duration.max(1);

                log::debug!(target: "app", "try to guard the system proxy");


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
