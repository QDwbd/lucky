use super::{config::LuckyReqwestProxyExt, dirs::app_logs_dir};
use anyhow::{bail, Result};
use std::path::Path;
use zip::ZipWriter;

pub fn collect_logs(target_path: &Path) -> Result<()> {
    let logs_dir = app_logs_dir()?;
    // 日志文件叫 lucky.<日期>.app.log，把现有的都收进去
    let mut paths = Vec::new();
    for entry in std::fs::read_dir(&logs_dir)? {
        let path = entry?.path();
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_default();
        if name.starts_with("lucky.") && name.ends_with(".app.log") {
            paths.push(path);
        }
    }
    if paths.is_empty() {
        bail!("no log files found");
    }
    paths.sort();
    let file = std::fs::File::create(target_path)?;
    let mut zip = ZipWriter::new(file);
    for path in paths {
        let file_name = path
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_default();
        zip.start_file(file_name, Default::default())?;
        let mut file = std::fs::File::open(path)?;
        std::io::copy(&mut file, &mut zip)?;
    }
    zip.finish()?;
    Ok(())
}

// TODO: 添加自定义 User-Agent 等配置，说白了就是重构一下 prfitem 的那坨代码
pub fn get_reqwest_client() -> Result<reqwest::Client> {
    let builder = reqwest::ClientBuilder::new();
    let app_version = super::dirs::get_app_version();
    let client = builder
        .swift_set_lucky_proxy()
        .timeout(std::time::Duration::from_secs(300))
        .user_agent(format!("lucky/{}", app_version))
        .build()?;
    Ok(client)
}
