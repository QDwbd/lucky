use std::{
    io::ErrorKind,
    path::{Path, PathBuf},
};

use anyhow::Result;
use winreg::{enums::*, RegKey};

pub fn get_app_dir() -> Result<Option<PathBuf>> {
    let hcu = RegKey::predef(HKEY_CURRENT_USER);
    let key = match hcu.open_subkey("Software\\lucky") {
        Ok(key) => key,
        Err(e) => {
            if let ErrorKind::NotFound = e.kind() {
                return Ok(None);
            }
            return Err(e.into());
        }
    };
    let path: String = match key.get_value("AppDir") {
        Ok(path) => path,
        // 键在但值被删了就当没设置，回退默认目录
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    if path.is_empty() {
        return Ok(None);
    }
    Ok(Some(PathBuf::from(path)))
}

pub fn set_app_dir(path: &Path) -> Result<()> {
    let hcu = RegKey::predef(HKEY_CURRENT_USER);
    let (key, _) = hcu.create_subkey("Software\\lucky")?;
    let path = path
        .to_str()
        .ok_or_else(|| anyhow::anyhow!("invalid app dir path"))?;
    key.set_value("AppDir", &path)?;
    Ok(())
}
