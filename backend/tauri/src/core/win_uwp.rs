use crate::utils::dirs;
use anyhow::{bail, Result};
use deelevate::{PrivilegeLevel, Token};
use runas::Command as RunasCommand;
use std::process::Command as StdCommand;

pub async fn invoke_uwptools() -> Result<()> {
    // UAC 弹窗会阻塞，放阻塞线程里跑
    tokio::task::spawn_blocking(invoke_uwptools_blocking)
        .await
        .map_err(|err| anyhow::anyhow!("{err}"))?
}

fn invoke_uwptools_blocking() -> Result<()> {
    let resource_dir = dirs::app_resources_dir()?;
    let tool_path = resource_dir.join("enableLoopback.exe");

    if !tool_path.exists() {
        bail!("enableLoopback exe not found");
    }

    let token = Token::with_current_process()?;
    let level = token.privilege_level()?;

    let status = match level {
        PrivilegeLevel::NotPrivileged => RunasCommand::new(tool_path).status()?,
        _ => StdCommand::new(tool_path).status()?,
    };
    if !status.success() {
        bail!("failed to invoke uwp tool with status {}", status);
    }

    Ok(())
}
