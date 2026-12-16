use crate::{
    config::PrfItem,
    utils::{dirs, help},
};
use serde_yaml::Mapping;
use std::fs;

#[derive(Debug, Clone)]
pub struct ChainItem {
    pub uid: String,
    pub data: ChainType,
}

#[derive(Debug, Clone)]
pub enum ChainType {
    Merge(Mapping),
    Script(String),
}

impl From<&PrfItem> for Option<ChainItem> {
    fn from(item: &PrfItem) -> Self {
        let itype = item.itype.as_ref()?.as_str();
        let file = item.file.clone()?;
        let uid = item.uid.clone().unwrap_or("".into());
        let path = match dirs::profile_path(&file) {
            Ok(path) => path,
            Err(err) => {
                log::error!(target: "app", "invalid chain profile file: {err}");
                return None;
            }
        };

        if !path.exists() {
            log::error!(target: "app", "chain profile file not found: {:?}", path);
            return None;
        }

        match itype {
            "script" => match fs::read_to_string(&path) {
                Ok(data) => Some(ChainItem {
                    uid,
                    data: ChainType::Script(data),
                }),
                Err(err) => {
                    log::error!(target: "app", "failed to read script {:?}: {err}", path);
                    None
                }
            },
            "merge" => match help::read_merge_mapping(&path) {
                Ok(data) => Some(ChainItem {
                    uid,
                    data: ChainType::Merge(data),
                }),
                Err(err) => {
                    log::error!(target: "app", "failed to read merge {:?}: {err}", path);
                    None
                }
            },
            _ => None,
        }
    }
}

impl ChainItem {
    /// 内建支持一些脚本
    pub fn builtin() -> Vec<ChainItem> {
        // meta 的一些处理
        let meta_guard =
            ChainItem::to_script("verge_meta_guard", include_str!("./builtin/meta_guard.js"));

        // meta 1.13.2 alpn string 转 数组
        let hy_alpn =
            ChainItem::to_script("verge_hy_alpn", include_str!("./builtin/meta_hy_alpn.js"));

        vec![hy_alpn, meta_guard]
    }

    pub fn to_script<U: Into<String>, D: Into<String>>(uid: U, data: D) -> Self {
        Self {
            uid: uid.into(),
            data: ChainType::Script(data.into()),
        }
    }
}

