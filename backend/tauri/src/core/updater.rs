use std::{io::Cursor, path::Path, sync::OnceLock};

use super::CoreManager;
use crate::config::lucky::LuckyCore;
use anyhow::{anyhow, Result};
use flate2::read::GzDecoder;
use log::{debug, warn};
use runas::Command as RunasCommand;
use serde::{Deserialize, Serialize};
use tempfile::{tempdir, TempDir};
use tokio::{join, sync::RwLock, task::spawn_blocking};
use zip::ZipArchive;

/// 内核更新只从官方 MetaCubeX/mihomo 取：正式版 latest release、alpha Prerelease-Alpha，
/// 不经第三方 manifest/镜像（没有哈希可验，版本号和包名都由这里校验后自己拼）
pub struct Updater {
    latest: ManifestVersionLatest,
}

impl Default for Updater {
    fn default() -> Self {
        Self {
            latest: ManifestVersionLatest::default(),
        }
    }
}

/// 返回前端的字段名保持 mihomo / mihomo_alpha 不变
#[derive(Deserialize, Serialize, Default, Clone, Debug)]
pub struct ManifestVersionLatest {
    mihomo: String,
    mihomo_alpha: String,
}

/// 正式版版本号格式：^v\d+\.\d+\.\d+$
fn valid_stable_version(version: &str) -> bool {
    let rest = match version.strip_prefix('v') {
        Some(rest) => rest,
        None => return false,
    };
    let mut parts = rest.split('.');
    match (parts.next(), parts.next(), parts.next(), parts.next()) {
        (Some(a), Some(b), Some(c), None) => [a, b, c]
            .iter()
            .all(|part| !part.is_empty() && part.chars().all(|ch| ch.is_ascii_digit())),
        _ => false,
    }
}

/// alpha 版本号格式：^alpha-[0-9a-fA-F]+$（长度也限住，别拿超长字符串拼路径）
fn valid_alpha_version(version: &str) -> bool {
    match version.strip_prefix("alpha-") {
        Some(hash) => {
            !hash.is_empty() && hash.len() <= 40 && hash.chars().all(|ch| ch.is_ascii_hexdigit())
        }
        None => false,
    }
}

fn get_arch() -> Result<&'static str> {
    let env = {
        let arch = std::env::consts::ARCH;
        let os = std::env::consts::OS;
        (arch, os)
    };

    match env {
        ("x86_64", "windows") => Ok("windows-x86_64"),
        _ => anyhow::bail!("unsupported platform"),
    }
}

impl Updater {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn global() -> &'static RwLock<Self> {
        static INSTANCE: OnceLock<RwLock<Updater>> = OnceLock::new();
        INSTANCE.get_or_init(|| RwLock::new(Updater::new()))
    }

    pub fn get_latest_versions(&self) -> ManifestVersionLatest {
        self.latest.clone()
    }

    pub async fn fetch_latest(&mut self) -> Result<()> {
        let (mihomo, mihomo_alpha) =
            join!(Self::get_mihomo_version(), Self::get_mihomo_alpha_version());
        log::debug!("mihomo version: {:?}", mihomo);
        log::debug!("mihomo alpha version: {:?}", mihomo_alpha);
        // 两个都成功才写，免得 alpha 失败时 stable 已更新、状态不一致
        self.latest = ManifestVersionLatest {
            mihomo: mihomo?,
            mihomo_alpha: mihomo_alpha?,
        };
        Ok(())
    }

    /// 正式版：官方 latest release 跳转后的 tag 就是版本号
    async fn get_mihomo_version() -> Result<String> {
        let client = crate::utils::candy::get_reqwest_client()?;
        let res = client
            .get("https://github.com/MetaCubeX/mihomo/releases/latest")
            .send()
            .await?;
        let status_code = res.status();
        if !status_code.is_success() {
            anyhow::bail!(
                "failed to get mihomo version: response status is {}, expected 200",
                status_code
            );
        }
        // 跳转后地址形如 .../releases/tag/v1.19.35，最后一段就是 tag
        let tag = res
            .url()
            .path()
            .rsplit('/')
            .next()
            .unwrap_or_default()
            .to_string();
        if !valid_stable_version(&tag) {
            anyhow::bail!("unexpected mihomo version: {tag}");
        }
        Ok(tag)
    }

    async fn get_mihomo_alpha_version() -> Result<String> {
        let client = crate::utils::candy::get_reqwest_client()?;
        let res = client
            .get("https://github.com/MetaCubeX/mihomo/releases/download/Prerelease-Alpha/version.txt")
            .send()
            .await?;
        let status_code = res.status();
        if !status_code.is_success() {
            anyhow::bail!(
                "failed to get mihomo alpha version: response status is {}, expected 200",
                status_code
            );
        }
        let version = res.text().await?.trim().to_string();
        if !valid_alpha_version(&version) {
            anyhow::bail!("unexpected mihomo alpha version: {version}");
        }
        Ok(version)
    }

    pub async fn update_core(&self, core_type: &LuckyCore) -> Result<()> {
        let current_core = crate::config::Config::verge()
            .latest()
            .lucky_core
            .clone()
            .unwrap_or_default();
        let tmp_dir = tempdir()?;
        // 1. download core
        debug!("downloading core");
        let artifact = self.download_core(core_type, &tmp_dir).await?;
        // 2. decompress core
        debug!("decompressing core");
        let core_type_ref = core_type.clone();
        let tmp_dir_path = tmp_dir.path().to_owned();
        let artifact_ref = artifact.clone();
        spawn_blocking(move || {
            decompress_and_set_permission(&core_type_ref, &tmp_dir_path, &artifact_ref)
        })
        .await??;
        // 3. if core is used, close it
        if current_core == *core_type {
            tokio::task::spawn_blocking(move || CoreManager::global().stop_core()).await??;
        }
        // 4. replace core
        let target_core = format!("{}.exe", core_type);
        let core_dir = tauri::utils::platform::current_exe()?;
        let core_dir = core_dir.parent().ok_or(anyhow!("failed to get core dir"))?;
        let target_core = core_dir.join(target_core);
        debug!("copying core to {:?}", target_core);
        // 覆盖前先把旧内核备份到临时目录：拷贝中途失败会把目标文件写坏，
        // 有备份才能真正回滚旧内核。备份失败就不动旧内核，直接报错
        let backup_core = tmp_dir.path().join("old-core.exe");
        let backup = if target_core.exists() {
            match std::fs::copy(&target_core, &backup_core) {
                Ok(_) => Some(backup_core),
                Err(err) => {
                    if current_core == *core_type {
                        let _ = CoreManager::global().run_core().await;
                    }
                    return Err(anyhow!("failed to backup old core: {err}"));
                }
            }
        } else {
            None
        };
        let tmp_core_path = tmp_dir.path().join(core_type.clone().to_string());
        let copy_res = copy_core_file(tmp_core_path, target_core.clone()).await;
        if let Err(err) = copy_res {
            // 拷贝失败先恢复旧内核，再把刚才停掉的内核拉回来
            if let Some(backup) = backup {
                if let Err(restore_err) = copy_core_file(backup, target_core).await {
                    warn!("failed to restore old core: {restore_err}");
                }
            }
            if current_core == *core_type {
                let _ = CoreManager::global().run_core().await;
            }
            return Err(err);
        }

        // 5. if core is used before, restart it
        if current_core == *core_type {
            CoreManager::global().run_core().await?;
        }
        Ok(())
    }

    async fn download_core(&self, core_type: &LuckyCore, tmp_dir: &TempDir) -> Result<String> {
        let arch = get_arch()?;
        debug!("download core: {} in arch {}", core_type, arch);
        // 版本号先校验格式再拼包名/地址；没先 fetch_latest 时版本号为空，在这里明确报错
        let (version, tag) = match core_type {
            LuckyCore::Mihomo => {
                let version = &self.latest.mihomo;
                if !valid_stable_version(version) {
                    anyhow::bail!("fetch latest versions first");
                }
                (version.clone(), version.clone())
            }
            LuckyCore::MihomoAlpha => {
                let version = &self.latest.mihomo_alpha;
                if !valid_alpha_version(version) {
                    anyhow::bail!("fetch latest versions first");
                }
                (version.clone(), "Prerelease-Alpha".to_string())
            }
        };
        // 只支持 Windows x86_64（get_arch 已校验），包名与 manifest/version.json 现用模板一致
        let artifact = format!("mihomo-windows-amd64-compatible-{version}.zip");
        debug!("artifact: {}", artifact);
        let url = format!("https://github.com/MetaCubeX/mihomo/releases/download/{tag}/{artifact}");
        debug!("url: {}", url);
        let file_path = tmp_dir.path().join(&artifact);
        debug!("file path: {:?}", file_path);
        let mut dst = std::fs::File::create(&file_path)?;

        let client = crate::utils::candy::get_reqwest_client()?;
        let res = client.get(url).send().await?;
        let status_code = res.status();
        if !status_code.is_success() {
            anyhow::bail!(
                "failed to download core: response status is {}, expected 200",
                status_code
            );
        }
        if res.content_length().map_or(false, |len| len > 200 * 1024 * 1024) {
            anyhow::bail!("core artifact is too large");
        }
        let mut res = res;
        let mut downloaded = 0usize;
        while let Some(chunk) = res.chunk().await? {
            downloaded += chunk.len();
            if downloaded > 200 * 1024 * 1024 {
                anyhow::bail!("core artifact is too large");
            }
            std::io::copy(&mut Cursor::new(chunk), &mut dst)?;
        }
        Ok(artifact)
    }
}

/// 把下载好的内核拷到目标位置，普通拷贝失败就提权拷贝
async fn copy_core_file(
    tmp_core_path: std::path::PathBuf,
    target_core: std::path::PathBuf,
) -> Result<()> {
    match std::fs::copy(tmp_core_path.clone(), target_core.clone()) {
        Ok(_) => {}
        Err(err) => {
            warn!(
                "failed to copy core: {}, trying to use elevated permission to copy and override core",
                err
            );
            let mut target_core_str = target_core
                .to_str()
                .ok_or_else(|| anyhow!("invalid target core path"))?
                .to_string();
            if target_core_str.starts_with("\\\\?\\") {
                target_core_str = target_core_str[4..].to_string();
            }
            debug!("tmp core path: {:?}", tmp_core_path);
            debug!("target core path: {:?}", target_core_str);
            let tmp_core_str = tmp_core_path
                .to_str()
                .ok_or_else(|| anyhow!("invalid tmp core path"))?
                .to_string();
            // cmd 特殊字符在路径里时提权拷贝不可靠，直接报错别赌
            if tmp_core_str
                .chars()
                .chain(target_core_str.chars())
                .any(|c| matches!(c, '"' | '&' | '|' | '<' | '>' | '^' | '%'))
            {
                anyhow::bail!("core path contains unsupported characters");
            }
            // 防止 UAC 弹窗堵塞主线程
            let status_code = tokio::task::spawn_blocking(move || {
                {
                    RunasCommand::new("cmd")
                        .args(&["/C", "copy", "/Y", &tmp_core_str, &target_core_str])
                        .status()
                }
            })
            .await??;
            if !status_code.success() {
                anyhow::bail!("failed to copy core: {}", status_code);
            }
        }
    }
    Ok(())
}

fn decompress_and_set_permission(
    core_type: &LuckyCore,
    tmp_path: &Path,
    fname: &str,
) -> Result<()> {
    let mut buff = Vec::<u8>::new();
    let path = tmp_path.join(fname);
    debug!("decompressing file: {:?}", path);
    let mut tmp_file = std::fs::File::open(path)?;
    debug!("file size: {}", tmp_file.metadata()?.len());
    // 解压后给个上限，防压缩炸弹
    const MAX_CORE_SIZE: u64 = 500 * 1024 * 1024;
    match fname {
        fname if fname.ends_with(".gz") => {
            debug!("decompressing gz file");
            let mut decompressor = GzDecoder::new(tmp_file);
            std::io::copy(
                &mut std::io::Read::take(&mut decompressor, MAX_CORE_SIZE + 1),
                &mut buff,
            )?;
        }
        fname if fname.ends_with(".zip") => {
            debug!("decompressing zip file");
            let mut archive = ZipArchive::new(tmp_file)?;
            let len = archive.len();
            for i in 0..len {
                let mut file = archive.by_index(i)?;
                let file_name = file.name();
                debug!("Filename: {}", file_name);
                // TODO: 在 enum 做点魔法
                if file_name.contains("mihomo") || file_name.contains("lucky") {
                    debug!("extract file: {}", file_name);
                    debug!("extract file size: {}", file.size());
                    if file.size() > MAX_CORE_SIZE {
                        anyhow::bail!("core file in zip is too large");
                    }
                    std::io::copy(
                        &mut std::io::Read::take(&mut file, MAX_CORE_SIZE + 1),
                        &mut buff,
                    )?;
                    break;
                }
                if i == len - 1 {
                    anyhow::bail!("failed to find core file in a zip archive");
                }
            }
        }
        _ => {
            debug!("directly copying file");
            std::io::copy(
                &mut std::io::Read::take(&mut tmp_file, MAX_CORE_SIZE + 1),
                &mut buff,
            )?;
        }
    };
    if buff.len() as u64 > MAX_CORE_SIZE {
        anyhow::bail!("decompressed core is too large");
    }
    if buff.is_empty() {
        anyhow::bail!("decompressed core is empty");
    }
    let tmp_core = tmp_path.join(core_type.clone().to_string());
    debug!("writing core to {:?} ({} bytes)", tmp_core, buff.len());
    let mut core_file = std::fs::File::create(&tmp_core)?;
    std::io::copy(&mut buff.as_slice(), &mut core_file)?;
    Ok(())
}
