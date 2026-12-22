mod chain;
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


pub fn enhance() -> Result<(Mapping, Vec<String>, HashMap<String, ResultLog>)> {

    let lucky_config = { Config::lucky().latest().0.clone() };

    let (enable_tun, enable_builtin, enable_filter) = {
        let verge = Config::verge();
        let verge = verge.latest();
        (
            verge.enable_tun_mode.unwrap_or(false),
            verge.enable_builtin_enhanced.unwrap_or(true),
            verge.enable_lucky_fields.unwrap_or(true),
        )
    };


    let (mut config, chain, valid) = {
        let profiles = Config::profiles();
        let profiles = profiles.latest();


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

    let mut result_map = HashMap::new();
    let mut exists_keys = use_keys(&config);

    let valid = use_valid_fields(valid);

    config = use_lowercase(config);
    config = use_filter(config, &valid, enable_filter);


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


    lucky_config
        .iter()

        .filter(|(k, _)| HANDLE_FIELDS.contains(&k.as_str().unwrap_or_default()))
        .for_each(|(key, value)| {

            let k = key.as_str().unwrap_or_default();
            if (k == "external-ui" || k == "external-ui-url") && config.contains_key(key) {
                return;
            }
            config.insert(key.to_owned(), value.clone());
        });

    let lucky_fields = use_lucky_fields();


    if enable_builtin {
        ChainItem::builtin().into_iter().for_each(|item| {
            log::debug!(target: "app", "run builtin script {}", item.uid);

            if let ChainType::Script(script) = item.data {
                match use_script(script, config.to_owned()) {
                    Ok((res_config, _)) => {
                        config = use_filter(res_config, &lucky_fields, enable_filter);
                    }
                    Err(err) => {
                        log::error!(target: "app", "builtin script error `{err}`");
                    }
                }
            }
        });
    }

    config = use_filter(config, &lucky_fields, enable_filter);
    config = use_tun(config, enable_tun);
    config = use_sort(config, enable_filter);

    let mut exists_set = HashSet::new();
    exists_set.extend(exists_keys.into_iter().filter(|s| lucky_fields.contains(s)));
    exists_keys = exists_set.into_iter().collect();

    Ok((config, exists_keys, result_map))
}
