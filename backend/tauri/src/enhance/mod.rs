mod chain;
mod features;
mod field;
mod merge;
mod script;
mod tun;

use self::field::*;

use self::{chain::*, merge::*, script::*, tun::*};
use crate::config::Config;
use anyhow::{Context, Result};
use serde_yaml::Mapping;
use std::collections::{HashMap, HashSet};

type ResultLog = Vec<(String, String)>;

/// Enhance mode
/// 返回最终配置、该配置包含的键、和script执行的结果
/// 当前 profile 读失败直接报错，不拿空配置冒充正常（chain/script 失败仍只记日志）
pub fn enhance() -> Result<(Mapping, Vec<String>, HashMap<String, ResultLog>)> {
    // config.yaml 的配置
    let clash_config = { Config::clash().latest().0.clone() };

    let (enable_tun, enable_builtin, enable_filter, enable_auto_group, enable_rules_import, process_rules) = {
        let verge = Config::verge();
        let verge = verge.latest();
        (
            verge.enable_tun_mode.unwrap_or(false),
            verge.enable_builtin_enhanced.unwrap_or(true),
            verge.enable_clash_fields.unwrap_or(true),
            verge.enable_auto_group.unwrap_or(true),
            verge.enable_rules_import.unwrap_or(false),
            verge.process_rules.clone().unwrap_or_default(),
        )
    };

    // 从profiles里拿东西
    let (mut config, chain, valid) = {
        let profiles = Config::profiles();
        let profiles = profiles.latest();

        // 没选当前 profile 时 current_mapping 返回空 Mapping 不报错；
        // 选了但文件丢失/损坏必须报错，别静默生成空配置覆盖旧运行配置
        let current = profiles
            .current_mapping()
            .context("failed to load current profile")?;

        let chain = match profiles.chain.as_ref() {
            Some(chain) => chain
                .iter()
                .filter_map(|uid| match profiles.get_item(uid) {
                    Ok(item) => Some(item),
                    Err(err) => {
                        log::error!(target: "app", "chain profile not found: {err}");
                        None
                    }
                })
                .filter_map(<Option<ChainItem>>::from)
                .collect::<Vec<ChainItem>>(),
            None => vec![],
        };

        let valid = profiles.valid.clone().unwrap_or_default();

        (current, chain, valid)
    };

    let mut result_map = HashMap::new(); // 保存脚本日志
    let mut exists_keys = use_keys(&config); // 保存出现过的keys

    let valid = use_valid_fields(valid);
    // 主 profile 和 merge/script 一样先转小写，免得 DNS:/Rules: 被过滤丢掉
    config = use_lowercase(config);
    config = use_filter(config, &valid, enable_filter);

    // 处理用户的profile
    chain.into_iter().for_each(|item| match item.data {
        ChainType::Merge(merge) => {
            exists_keys.extend(use_keys(&merge));
            config = use_merge(merge, config.to_owned());
            config = use_filter(config.to_owned(), &valid, enable_filter);
        }
        ChainType::Script(script) => {
            let mut logs = vec![];

            match use_script(script, config.to_owned()) {
                Ok((res_config, res_logs)) => {
                    exists_keys.extend(use_keys(&res_config));
                    config = use_filter(res_config, &valid, enable_filter);
                    logs.extend(res_logs);
                }
                Err(err) => {
                    log::error!(target: "app", "script {} failed: {err}", item.uid);
                    logs.push(("exception".into(), err.to_string()));
                }
            }

            result_map.insert(item.uid, logs);
        }
    });

    // 合并默认的config
    clash_config
        .iter()
        // only guarded fields should be overwritten
        .filter(|(k, _)| HANDLE_FIELDS.contains(&k.as_str().unwrap_or_default()))
        .for_each(|(key, value)| {
            config.insert(key.to_owned(), value.clone());
        });

    let clash_fields = use_clash_fields();

    // 内建脚本最后跑
    if enable_builtin {
        ChainItem::builtin().into_iter().for_each(|item| {
            log::debug!(target: "app", "run builtin script {}", item.uid);

            if let ChainType::Script(script) = item.data {
                match use_script(script, config.to_owned()) {
                    Ok((res_config, _)) => {
                        config = use_filter(res_config, &clash_fields, enable_filter);
                    }
                    Err(err) => {
                        log::error!(target: "app", "builtin script error `{err}`");
                    }
                }
            }
        });
    }

    config = use_filter(config, &clash_fields, enable_filter);
    config = features::use_features(
        config,
        enable_auto_group,
        enable_rules_import,
        &process_rules,
    );
    config = use_tun(config, enable_tun);
    config = use_sort(config, enable_filter);

    let mut exists_set = HashSet::new();
    exists_set.extend(exists_keys.into_iter().filter(|s| clash_fields.contains(s)));
    exists_keys = exists_set.into_iter().collect();

    Ok((config, exists_keys, result_map))
}
