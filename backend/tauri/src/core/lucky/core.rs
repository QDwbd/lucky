use super::api;
use crate::{
    config::{lucky::LuckyCore, Config, ConfigType},
    core::logger::Logger,
    log_err,
    utils::dirs,
};
use anyhow::{bail, Context, Result};
use once_cell::sync::OnceCell;
use parking_lot::Mutex;
use std::{
    fs,
    io::Write,
    sync::Arc,
    time::{Duration, Instant},
};
use sysinfo::{Pid, System};
use tauri::api::process::{Command, CommandChild, CommandEvent};
use tokio::time::sleep;

use crate::core::win_service;

#[derive(Debug)]
pub struct CoreManager {
    sidecar: Arc<Mutex<Option<CommandChild>>>,

    use_service_mode: Arc<Mutex<bool>>,

    /// run_core 串行执行，避免并发重启起两个内核
    run_lock: Arc<tokio::sync::Mutex<()>>,

    /// 用户是否希望内核在跑，主动停掉后不要被 recover 拉回来
    want_running: Arc<Mutex<bool>>,

    /// recover 只排一个，免得多个失败各排一个反复重启
    recover_scheduled: Arc<Mutex<bool>>,

    /// 连续 recover 次数，超上限就停，免得内核秒崩时无限重启刷日志
    recover_failures: Arc<Mutex<u32>>,

    /// 内核启动时刻，活得够久再崩就不算连续失败
    core_started_at: Arc<Mutex<Option<Instant>>>,
}

impl CoreManager {
    pub fn global() -> &'static CoreManager {
        static CORE_MANAGER: OnceCell<CoreManager> = OnceCell::new();

        CORE_MANAGER.get_or_init(|| CoreManager {
            sidecar: Arc::new(Mutex::new(None)),
            use_service_mode: Arc::new(Mutex::new(false)),
            run_lock: Arc::new(tokio::sync::Mutex::new(())),
            want_running: Arc::new(Mutex::new(false)),
            recover_scheduled: Arc::new(Mutex::new(false)),
            recover_failures: Arc::new(Mutex::new(0)),
            core_started_at: Arc::new(Mutex::new(None)),
        })
    }

    pub fn init(&self) -> Result<()> {
        // kill old lucky process
        let _ = dirs::lucky_pid_path()
            .and_then(|path| fs::read(path).map(|p| p.to_vec()).context(""))
            .and_then(|pid| String::from_utf8_lossy(&pid).parse().context(""))
            .map(|pid| {
                let mut system = System::new();
                system.refresh_all();
                if let Some(proc) = system.process(Pid::from_u32(pid)) {
                    // 名字对上且和本程序在同一目录才杀，pid 被复用时别误杀
                    let name = proc.name().trim_end_matches(".exe");
                    let same_dir = match (proc.exe(), std::env::current_exe()) {
                        (Some(exe), Ok(cur)) => exe.parent() == cur.parent(),
                        _ => false,
                    };
                    if same_dir && matches!(name, "mihomo" | "mihomo-alpha" | "lucky" | "lucky-meta")
                    {
                        log::debug!(target: "app", "kill old lucky process");
                        proc.kill();
                    }
                }
            });

        tauri::async_runtime::spawn(async {
            // 启动lucky
            log_err!(Self::global().run_core().await);
        });

        Ok(())
    }

    /// 检查配置是否正确
    pub async fn check_config(&self) -> Result<()> {
        // 校验文件是固定名，串行跑免得互相覆盖
        static CHECK_LOCK: once_cell::sync::OnceCell<tokio::sync::Mutex<()>> =
            once_cell::sync::OnceCell::new();
        let _guard = CHECK_LOCK
            .get_or_init(|| tokio::sync::Mutex::new(()))
            .lock()
            .await;

        let config_path = Config::generate_file(ConfigType::Check)?;
        let config_path = dirs::path_to_str(&config_path)?.to_string();

        let lucky_core = { Config::verge().latest().lucky_core.clone() };
        let lucky_core = lucky_core.unwrap_or(LuckyCore::Mihomo).to_string();

        let app_dir = dirs::app_home_dir()?;
        let app_dir = dirs::path_to_str(&app_dir)?.to_string();
        log::debug!(target: "app", "check config in `{lucky_core}`");

        // 放阻塞线程里跑并给超时，别占住 async worker
        let check = tokio::task::spawn_blocking(move || {
            Command::new_sidecar(lucky_core)?
                .args(["-t", "-d", &app_dir, "-f", &config_path])
                .output()
                .map_err(anyhow::Error::from)
        });
        let output = match tokio::time::timeout(Duration::from_secs(30), check).await {
            Ok(joined) => joined.map_err(|err| anyhow::anyhow!("{err}"))??,
            Err(_) => bail!("check config timeout"),
        };

        if !output.status.success() {
            let error = api::parse_check_output(output.stdout.clone());
            let error = match !error.is_empty() {
                true => error,
                false => output.stdout.clone(),
            };
            Logger::global().set_log(output.stdout);
            bail!("{error}");
        }

        Ok(())
    }

    /// 启动核心，失败了延迟重试（主动停掉的不会重试）
    pub async fn run_core(&'static self) -> Result<()> {
        *self.want_running.lock() = true;
        *self.recover_failures.lock() = 0;
        // 启动失败直接报错，不自动重试，免得配置坏了还无限拉起
        self.run_core_inner().await
    }

    async fn run_core_inner(&self) -> Result<()> {
        let _guard = self.run_lock.lock().await;
        // 排队期间被主动停掉就别启动了
        if !*self.want_running.lock() {
            return Ok(());
        }

        let mut should_kill = match self.sidecar.lock().take() {
            Some(child) => {
                log::debug!(target: "app", "stop the core by sidecar");
                let _ = child.kill();
                true
            }
            None => false,
        };

        if *self.use_service_mode.lock() {
            log::debug!(target: "app", "stop the core by service");
            log_err!(win_service::stop_core_by_service().await);
            should_kill = true;
        }

        // 这里得等一会儿
        if should_kill {
            sleep(Duration::from_millis(500)).await;
        }

        // 检查端口是否可用，端口被改了要重新生成运行配置并保存
        let port_changed = Config::lucky()
            .latest()
            .prepare_external_controller_port()?;
        if port_changed {
            Config::generate()?;
            log_err!(Config::lucky().data().save_config());
        }

        let config_path = Config::generate_file(ConfigType::Run)?;

        {
            // 服务模式
            let enable = { Config::verge().latest().enable_service_mode };
            let enable = enable.unwrap_or(false);

            *self.use_service_mode.lock() = enable;

            if enable {
                // 服务模式启动失败就直接运行 sidecar
                log::debug!(target: "app", "try to run core in service mode");
                let res = async {
                    win_service::check_service().await?;
                    win_service::run_core_by_service(&config_path).await
                }
                .await;
                match res {
                    Ok(_) => return Ok(()),
                    Err(err) => {
                        // 修改这个值，免得stop出错
                        *self.use_service_mode.lock() = false;
                        log::error!(target: "app", "{err}");
                    }
                }
            }
        }

        let app_dir = dirs::app_home_dir()?;
        let app_dir = dirs::path_to_str(&app_dir)?;

        let lucky_core = { Config::verge().latest().lucky_core.clone() };
        let lucky_core = lucky_core.unwrap_or(LuckyCore::Mihomo);
        let is_lucky = matches!(&lucky_core, LuckyCore::Mihomo);

        let config_path = dirs::path_to_str(&config_path)?;

        // fix #212
        let args = match &lucky_core {
            LuckyCore::Mihomo | LuckyCore::MihomoAlpha => {
                vec!["-m", "-d", app_dir, "-f", config_path]
            }
        };

        // 启动途中被主动停掉就别再拉起来
        if !*self.want_running.lock() {
            return Ok(());
        }

        let cmd = Command::new_sidecar(lucky_core)?;
        let (mut rx, cmd_child) = cmd.args(args).spawn()?;
        let child_pid = cmd_child.pid();

        // 将pid写入文件中
        crate::log_err!((|| {
            let pid = cmd_child.pid();
            let path = dirs::lucky_pid_path()?;
            fs::File::create(path)
                .context("failed to create the pid file")?
                .write(format!("{pid}").as_bytes())
                .context("failed to write pid to the file")?;
            <Result<()>>::Ok(())
        })());

        let mut sidecar = self.sidecar.lock();
        *sidecar = Some(cmd_child);
        drop(sidecar);
        *self.core_started_at.lock() = Some(Instant::now());

        // spawn 期间被主动停掉的话，把刚拉起的内核杀掉
        if !*self.want_running.lock() {
            if let Some(child) = self.sidecar.lock().take() {
                let _ = child.kill();
            }
            return Ok(());
        }

        tauri::async_runtime::spawn(async move {
            while let Some(event) = rx.recv().await {
                match event {
                    CommandEvent::Stdout(line) => {
                        if is_lucky {
                            let stdout = api::parse_log(line.clone());
                            log::info!(target: "app", "[lucky]: {stdout}");
                        } else {
                            log::info!(target: "app", "[lucky]: {line}");
                        };
                        Logger::global().set_log(line);
                    }
                    CommandEvent::Stderr(err) => {
                        log::error!(target: "app", "[lucky]: {err}");
                        Logger::global().set_log(err);
                    }
                    CommandEvent::Error(err) => {
                        log::error!(target: "app", "[lucky]: {err}");
                        Logger::global().set_log(err);
                    }
                    CommandEvent::Terminated(_) => {
                        log::info!(target: "app", "lucky core terminated");
                        CoreManager::global().on_core_terminated(child_pid);
                        break;
                    }
                    _ => {}
                }
            }
        });

        Ok(())
    }

    /// 内核进程结束时调用。只有当前 sidecar 就是这个进程（没人主动停它、
    /// 也没有新内核顶替）才当崩溃处理，避免误杀新内核或复活已停的内核
    fn on_core_terminated(&'static self, pid: u32) {
        // 服务模式不管
        if *self.use_service_mode.lock() {
            return;
        }

        {
            let mut sidecar = self.sidecar.lock();
            match sidecar.as_ref() {
                Some(child) if child.pid() == pid => {
                    *sidecar = None;
                }
                _ => return,
            }
        }
        // 活过 60 秒再崩是新故障，不算连续失败
        if self
            .core_started_at
            .lock()
            .map_or(false, |t| t.elapsed() >= Duration::from_secs(60))
        {
            *self.recover_failures.lock() = 0;
        }
        self.recover_core();
    }

    /// 延迟重启内核，期间被主动停掉或已有新内核就不动
    fn recover_core(&'static self) {
        {
            let mut scheduled = self.recover_scheduled.lock();
            if *scheduled {
                return;
            }
            *scheduled = true;
        }
        tauri::async_runtime::spawn(async move {
            sleep(Duration::from_millis(6666)).await;
            *self.recover_scheduled.lock() = false;

            if *self.want_running.lock() && self.sidecar.lock().is_none() {
                {
                    let mut failures = self.recover_failures.lock();
                    if *failures >= 5 {
                        log::error!(
                            target: "app",
                            "lucky core keeps crashing, stop recovering"
                        );
                        return;
                    }
                    *failures += 1;
                }
                log::info!(target: "app", "recover lucky core");

                if let Err(err) = self.run_core_inner().await {
                    log::error!(target: "app", "failed to recover lucky core: {err}");
                    // spawn 失败也重试，次数由上面的上限管着
                    self.recover_core();
                }
            }
        });
    }

    /// 停止核心运行
    pub fn stop_core(&self) -> Result<()> {
        *self.want_running.lock() = false;
        if *self.use_service_mode.lock() {
            log::debug!(target: "app", "stop the core by service");
            tauri::async_runtime::block_on(async move {
                log_err!(win_service::stop_core_by_service().await);
            });
            return Ok(());
        }

        let mut sidecar = self.sidecar.lock();
        if let Some(child) = sidecar.take() {
            log::debug!(target: "app", "stop the core by sidecar");
            let _ = child.kill();
        }
        Ok(())
    }

    /// 切换核心
    pub async fn change_core(&self, lucky_core: Option<LuckyCore>) -> Result<()> {
        let _guard = crate::config::patch_lock().lock().await;
        let lucky_core = lucky_core.ok_or(anyhow::anyhow!("lucky core is null"))?;

        log::debug!(target: "app", "change core to `{lucky_core}`");

        Config::verge().draft().lucky_core = Some(lucky_core);

        // 更新配置，失败就丢掉 verge draft，别让没切换成功的核心留在 latest() 里
        if let Err(err) = Config::generate() {
            Config::verge().discard();
            return Err(err);
        }

        if let Err(err) = self.check_config().await {
            Config::verge().discard();
            Config::runtime().discard();
            return Err(err);
        }

        // 清掉旧日志
        Logger::global().clear_log();

        match Self::global().run_core().await {
            Ok(_) => {
                Config::verge().apply();
                Config::runtime().apply();
                log_err!(Config::verge().latest().save_file());
                Ok(())
            }
            Err(err) => {
                Config::verge().discard();
                Config::runtime().discard();
                Err(err)
            }
        }
    }

    /// 更新proxies那些
    /// 如果涉及端口和外部控制则需要重启
    pub async fn update_config(&self) -> Result<()> {
        log::debug!(target: "app", "try to update lucky config");

        // 更新配置
        Config::generate()?;

        // 检查配置是否正常
        self.check_config().await?;

        // 更新运行时配置
        let path = Config::generate_file(ConfigType::Run)?;
        let path = dirs::path_to_str(&path)?;

        // 发送请求 发送5次
        for i in 0..5 {
            match api::put_configs(path).await {
                Ok(_) => break,
                Err(err) => {
                    if i < 4 {
                        log::info!(target: "app", "{err}");
                    } else {
                        bail!(err);
                    }
                }
            }
            sleep(Duration::from_millis(250)).await;
        }

        Ok(())
    }
}
