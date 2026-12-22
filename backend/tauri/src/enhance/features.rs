use serde_yaml::{Mapping, Value};

/// 自动选择组名（与安卓版一致）
pub const AUTO_GROUP: &str = "自动选择";

const RULE_PROVIDERS: [(&str, &str); 3] = [
    (
        "ai",
        "https://raw.githubusercontent.com/QDwbd/rules/main/rule/Clash/AI/AI.yaml",
    ),
    (
        "chinamax",
        "https://raw.githubusercontent.com/QDwbd/rules/main/rule/Clash/ChinaMax/ChinaMax.yaml",
    ),
    (
        "global",
        "https://raw.githubusercontent.com/QDwbd/rules/main/rule/Clash/Global/Global.yaml",
    ),
];

fn group_name(group: &Value) -> Option<&str> {
    group.as_mapping()?.get("name")?.as_str()
}

fn group_type(group: &Value) -> Option<&str> {
    group.as_mapping()?.get("type")?.as_str()
}

fn is_true(group: &Value, key: &str) -> bool {
    group
        .as_mapping()
        .and_then(|m| m.get(key))
        .and_then(Value::as_bool)
        .unwrap_or(false)
}

/// 第一批功能注入：自动选择组 / QDwbd/rules 规则导入 / 按进程分流。
/// 只改内存中的运行配置，不动订阅文件。
pub fn use_features(
    mut config: Mapping,
    enable_auto_group: bool,
    enable_rules_import: bool,
    process_rules: &[String],
) -> Mapping {
    let mut groups: Vec<Value> = config
        .get("proxy-groups")
        .and_then(Value::as_sequence)
        .cloned()
        .unwrap_or_default();

    let first_select = groups
        .iter()
        .find(|g| group_type(g) == Some("select") && group_name(g) != Some(AUTO_GROUP))
        .and_then(group_name)
        .map(str::to_string);

    if enable_auto_group {
        ensure_auto_group(&mut groups, &mut config);
        // 加进每个 select 组成员末尾（不重复）
        for group in groups.iter_mut() {
            if group_type(group) != Some("select") || group_name(group) == Some(AUTO_GROUP) {
                continue;
            }
            if let Some(map) = group.as_mapping_mut() {
                let members = map
                    .entry(Value::from("proxies"))
                    .or_insert_with(|| Value::Sequence(vec![]));
                if let Some(seq) = members.as_sequence_mut() {
                    if !seq.iter().any(|v| v.as_str() == Some(AUTO_GROUP)) {
                        seq.push(Value::from(AUTO_GROUP));
                    }
                }
            }
        }
        config.insert(Value::from("proxy-groups"), Value::Sequence(groups));
    }

    // 代理目标：自动选择开着用自动选择，否则首个 select 组，都没有就 DIRECT
    let proxy_target = if enable_auto_group {
        AUTO_GROUP.to_string()
    } else {
        first_select.unwrap_or_else(|| "DIRECT".into())
    };

    let mut prepend: Vec<String> = vec![];

    // 按进程分流优先，放在最前面
    for line in process_rules {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Some((name, target)) = line.split_once(',') else {
            continue;
        };
        let (name, target) = (name.trim(), target.trim());
        if name.is_empty() || target.is_empty() {
            continue;
        }
        let target = if target.eq_ignore_ascii_case("PROXY") {
            proxy_target.as_str()
        } else {
            target
        };
        prepend.push(format!("PROCESS-NAME,{name},{target}"));
    }
    if !prepend.is_empty() {
        // 没有这个 mihomo 可能不查进程，PROCESS-NAME 就不生效
        config.insert(Value::from("find-process-mode"), Value::from("always"));
    }

    if enable_rules_import {
        let mut providers = config
            .get("rule-providers")
            .and_then(Value::as_mapping)
            .cloned()
            .unwrap_or_default();
        for (name, url) in RULE_PROVIDERS {
            let mut provider = Mapping::new();
            provider.insert(Value::from("type"), Value::from("http"));
            provider.insert(Value::from("behavior"), Value::from("classical"));
            provider.insert(Value::from("format"), Value::from("yaml"));
            provider.insert(Value::from("url"), Value::from(url));
            provider.insert(
                Value::from("path"),
                Value::from(format!("./ruleset/{name}.yaml")),
            );
            provider.insert(Value::from("interval"), Value::from(86400));
            providers.insert(Value::from(name), Value::Mapping(provider));
        }
        config.insert(Value::from("rule-providers"), Value::Mapping(providers));

        prepend.push(format!("RULE-SET,ai,{proxy_target}"));
        prepend.push("RULE-SET,chinamax,DIRECT".into());
        prepend.push(format!("RULE-SET,global,{proxy_target}"));
    }

    if !prepend.is_empty() {
        let mut rules: Vec<Value> = prepend.into_iter().map(Value::from).collect();
        if let Some(existing) = config.get("rules").and_then(Value::as_sequence) {
            rules.extend(existing.iter().cloned());
        }
        config.insert(Value::from("rules"), Value::Sequence(rules));
    }

    config
}

/// 没有「自动选择」组时注入；已有 include-all 的 url-test 组则改名统一并同步引用
fn ensure_auto_group(groups: &mut Vec<Value>, config: &mut Mapping) {
    if groups.iter().any(|g| group_name(g) == Some(AUTO_GROUP)) {
        return;
    }

    let existing = groups.iter().position(|g| {
        group_type(g) == Some("url-test") && is_true(g, "include-all")
    });

    if let Some(index) = existing {
        let old_name = group_name(&groups[index]).unwrap_or_default().to_string();
        if let Some(map) = groups[index].as_mapping_mut() {
            map.insert(Value::from("name"), Value::from(AUTO_GROUP));
        }
        if !old_name.is_empty() {
            // 同步其他组的成员引用
            for group in groups.iter_mut() {
                if let Some(seq) = group
                    .as_mapping_mut()
                    .and_then(|m| m.get_mut("proxies"))
                    .and_then(Value::as_sequence_mut)
                {
                    for member in seq.iter_mut() {
                        if member.as_str() == Some(old_name.as_str()) {
                            *member = Value::from(AUTO_GROUP);
                        }
                    }
                }
            }
            // 同步 rules 里的目标引用（只换目标段，不动 payload）
            if let Some(rules) = config
                .get_mut("rules")
                .and_then(Value::as_sequence_mut)
            {
                for rule in rules.iter_mut() {
                    if let Some(text) = rule.as_str() {
                        let mut parts: Vec<&str> = text.split(',').collect();
                        let mut changed = false;
                        for part in parts.iter_mut().skip(1) {
                            if *part == old_name {
                                *part = AUTO_GROUP;
                                changed = true;
                            }
                        }
                        if changed {
                            *rule = Value::from(parts.join(","));
                        }
                    }
                }
            }
        }
        return;
    }

    let mut group = Mapping::new();
    group.insert(Value::from("name"), Value::from(AUTO_GROUP));
    group.insert(Value::from("type"), Value::from("url-test"));
    group.insert(Value::from("include-all"), Value::from(true));
    group.insert(
        Value::from("url"),
        Value::from("https://www.gstatic.com/generate_204"),
    );
    group.insert(Value::from("interval"), Value::from(300));
    group.insert(Value::from("tolerance"), Value::from(50));
    groups.push(Value::Mapping(group));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(yaml: &str) -> Mapping {
        serde_yaml::from_str(yaml).unwrap()
    }

    #[test]
    fn injects_auto_group_and_prepends_rules() {
        let config = parse(
            "proxy-groups:\n  - name: 节点选择\n    type: select\n    proxies: [DIRECT]\nrules:\n  - MATCH,节点选择\n",
        );
        let out = use_features(
            config,
            true,
            true,
            &["chrome.exe,DIRECT".into(), "game.exe,PROXY".into()],
        );
        let groups = out["proxy-groups"].as_sequence().unwrap();
        assert_eq!(groups.len(), 2);
        assert_eq!(group_name(&groups[1]), Some(AUTO_GROUP));
        let members = groups[0]["proxies"].as_sequence().unwrap();
        assert_eq!(members.last().unwrap().as_str(), Some(AUTO_GROUP));

        let rules: Vec<&str> = out["rules"]
            .as_sequence()
            .unwrap()
            .iter()
            .filter_map(Value::as_str)
            .collect();
        assert_eq!(
            rules,
            vec![
                "PROCESS-NAME,chrome.exe,DIRECT",
                "PROCESS-NAME,game.exe,自动选择",
                "RULE-SET,ai,自动选择",
                "RULE-SET,chinamax,DIRECT",
                "RULE-SET,global,自动选择",
                "MATCH,节点选择",
            ]
        );
        assert!(out["rule-providers"]["ai"]["url"]
            .as_str()
            .unwrap()
            .ends_with("rule/Clash/AI/AI.yaml"));
        assert_eq!(out["find-process-mode"].as_str(), Some("always"));
    }

    #[test]
    fn renames_existing_include_all_url_test() {
        let config = parse(
            "proxy-groups:\n  - name: ♻️ 自动选择\n    type: url-test\n    include-all: true\n  - name: 节点选择\n    type: select\n    proxies: [♻️ 自动选择]\nrules:\n  - MATCH,♻️ 自动选择\n",
        );
        let out = use_features(config, true, false, &[]);
        let groups = out["proxy-groups"].as_sequence().unwrap();
        assert_eq!(group_name(&groups[0]), Some(AUTO_GROUP));
        let members = groups[1]["proxies"].as_sequence().unwrap();
        assert_eq!(members.len(), 1);
        assert_eq!(members[0].as_str(), Some(AUTO_GROUP));
        assert_eq!(out["rules"][0].as_str(), Some("MATCH,自动选择"));
    }

    #[test]
    fn disabled_features_leave_config_alone() {
        let config = parse("proxy-groups:\n  - name: A\n    type: select\n    proxies: [DIRECT]\n");
        let out = use_features(config.clone(), false, false, &[]);
        assert_eq!(out, config);
    }
}
