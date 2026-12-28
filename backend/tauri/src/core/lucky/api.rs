use crate::config::Config;
use anyhow::{bail, Result};
use indexmap::IndexMap;
use reqwest::header::HeaderMap;
use serde::{Deserialize, Serialize};
use serde_yaml::Mapping;
use std::{
    collections::HashMap,
    fmt::{self, Display, Formatter},
};
use tracing_attributes::instrument;

const PATH_SEGMENT_ENCODE_SET: &percent_encoding::AsciiSet = &percent_encoding::NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'_')
    .remove(b'.')
    .remove(b'~');

fn encode_path_segment(value: &str) -> String {
    percent_encoding::utf8_percent_encode(value, PATH_SEGMENT_ENCODE_SET).to_string()
}


fn client() -> Result<reqwest::Client> {
    Ok(reqwest::ClientBuilder::new()
        .no_proxy()
        .timeout(std::time::Duration::from_secs(10))
        .build()?)
}


#[instrument]
pub async fn put_configs(path: &str) -> Result<()> {
    let (url, headers) = lucky_client_info()?;
    let url = format!("{url}/configs");

    let mut data = HashMap::new();
    data.insert("path", path);

    let client = client()?;
    let builder = client.put(&url).headers(headers).json(&data);
    let response = builder.send().await?;

    match response.status().as_u16() {
        204 => Ok(()),
        status => {
            bail!("failed to put configs with status \"{status}\"")
        }
    }
}


#[instrument]
pub async fn patch_configs(config: &Mapping) -> Result<()> {
    let (url, headers) = lucky_client_info()?;
    let url = format!("{url}/configs");

    let client = client()?;
    let builder = client.patch(&url).headers(headers.clone()).json(config);
    let response = builder.send().await?;
    match response.status().as_u16() {
        204 => Ok(()),
        status => bail!("failed to patch configs with status \"{status}\""),
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProxiesRes {
    #[serde(default)]
    pub proxies: IndexMap<String, ProxyItem>,
}

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ProxyItemHistory {
    pub time: String,
    pub delay: i64,
}

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ProxyItem {
    pub name: String,
    pub r#type: String,
    pub udp: bool,
    pub history: Vec<ProxyItemHistory>,
    pub all: Option<Vec<String>>,
    pub now: Option<String>,
    pub provider: Option<String>,
    pub alive: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub xudp: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tfo: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    #[serde(default)]
    pub hidden: bool,

}

impl From<ProxyProviderItem> for ProxyItem {
    fn from(item: ProxyProviderItem) -> Self {
        let ProxyProviderItem {
            name,
            r#type,
            proxies,
            vehicle_type: _,
            test_url: _,
            expected_status: _,
        } = item;

        let now = proxies
            .iter()
            .find(|p| p.now.is_some())
            .map(|p| p.name.clone())
            .unwrap_or_default();

        let all = proxies.iter().map(|p| p.name.clone()).collect();

        Self {
            name,
            r#type: r#type.to_string(),
            udp: false,
            history: vec![],
            all: Some(all),
            now: Some(now),
            provider: None,
            alive: None,
            xudp: None,
            tfo: None,
            icon: None,
            hidden: false,
        }
    }
}


#[instrument]
pub async fn get_proxies() -> Result<ProxiesRes> {
    let (url, headers) = lucky_client_info()?;
    let url = format!("{url}/proxies");

    let client = client()?;
    let builder = client.get(&url).headers(headers);
    let response = builder.send().await?;
    if !response.status().is_success() {
        bail!("failed to get proxies with status \"{}\"", response.status());
    }
    Ok(response.json::<ProxiesRes>().await?)
}


#[instrument]
pub async fn update_proxy(group: &str, name: &str) -> Result<()> {
    let (url, headers) = lucky_client_info()?;
    let group = encode_path_segment(group);
    let url = format!("{url}/proxies/{group}");

    let mut data = HashMap::new();
    data.insert("name", name);

    let client = client()?;
    let builder = client.put(&url).headers(headers).json(&data);
    let response = builder.send().await?;

    match response.status().as_u16() {
        204 => Ok(()),
        status => {
            bail!("failed to put proxy with status \"{status}\"")
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub enum VehicleType {
    File,
    #[serde(rename = "HTTP")]
    Http,
    Compatible,
    Unknown,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub enum ProviderType {
    Proxy,
    Rule,
    Unknown,
}

impl Display for ProviderType {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            ProviderType::Proxy => write!(f, "Proxy"),
            ProviderType::Rule => write!(f, "Rule"),
            ProviderType::Unknown => write!(f, "Unknown"),
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProxyProviderItem {
    pub name: String,
    pub r#type: ProviderType,
    pub proxies: Vec<ProxyItem>,
    pub vehicle_type: VehicleType,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub test_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expected_status: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProvidersProxiesRes {
    #[serde(default)]
    pub providers: IndexMap<String, ProxyProviderItem>,
}


#[instrument]
pub async fn get_providers_proxies() -> Result<ProvidersProxiesRes> {
    let (url, headers) = lucky_client_info()?;
    let url = format!("{url}/providers/proxies");

    let client = client()?;
    let builder = client.get(&url).headers(headers);
    let response = builder.send().await?;
    if !response.status().is_success() {
        bail!(
            "failed to get providers proxies with status \"{}\"",
            response.status()
        );
    }
    Ok(response.json::<ProvidersProxiesRes>().await?)
}


#[instrument]
pub async fn update_providers_proxies_group(name: &str) -> Result<()> {
    let (url, headers) = lucky_client_info()?;
    let name = encode_path_segment(name);
    let url = format!("{url}/providers/proxies/{name}");

    let client = client()?;
    let builder = client.put(&url).headers(headers);
    let response = builder.send().await?;

    match response.status().as_u16() {
        204 => Ok(()),
        status => {
            bail!("failed to put providers proxies name with status \"{status}\"")
        }
    }
}

#[derive(Default, Debug, Clone, Deserialize, Serialize)]
pub struct DelayRes {
    delay: u64,
}


#[instrument]
pub async fn get_proxy_delay(name: String, test_url: Option<String>) -> Result<DelayRes> {
    let (url, headers) = lucky_client_info()?;
    let name = encode_path_segment(&name);
    let url = format!("{url}/proxies/{name}/delay");
    let default_url = "http://www.gstatic.com/generate_204";
    let test_url = test_url
        .map(|s| if s.is_empty() { default_url.into() } else { s })
        .unwrap_or(default_url.into());


    let client = reqwest::ClientBuilder::new()
        .no_proxy()
        .timeout(std::time::Duration::from_secs(15))
        .build()?;
    let builder = client
        .get(&url)
        .headers(headers)
        .query(&[("timeout", "10000"), ("url", &test_url)]);
    let response = builder.send().await?;
    if !response.status().is_success() {
        bail!(
            "failed to get proxy delay with status \"{}\"",
            response.status()
        );
    }
    Ok(response.json::<DelayRes>().await?)
}


#[instrument]
fn lucky_client_info() -> Result<(String, HeaderMap)> {
    let client = { Config::lucky().data().get_client_info() };

    let server = format!("http://{}", client.server);

    let mut headers = HeaderMap::new();
    headers.insert("Content-Type", "application/json".parse()?);

    if let Some(secret) = client.secret {
        let secret = format!("Bearer {}", secret).parse()?;
        headers.insert("Authorization", secret);
    }

    Ok((server, headers))
}


#[instrument]
pub fn parse_log(log: String) -> String {

    if log.starts_with("time=") && log.len() > 33 {
        if let Some(rest) = log.get(33..) {
            return rest.to_owned();
        }
    }
    if log.len() > 9 {
        if let Some(rest) = log.get(9..) {
            return rest.to_owned();
        }
    }
    log
}


#[instrument]
pub fn parse_check_output(log: String) -> String {
    let t = log.find("time=");
    let m = log.find("msg=");
    let mr = log.rfind('"');

    if let (Some(_), Some(m), Some(mr)) = (t, m, mr) {
        let e = match log.find("level=error msg=") {
            Some(e) => e + 17,
            None => m + 5,
        };

        if mr > m {
            if let Some(msg) = log.get(e..mr) {
                return msg.to_owned();
            }
        }
    }

    let l = log.find("error=");
    let r = log.find("path=").or(Some(log.len()));

    if let (Some(l), Some(r)) = (l, r) {
        if let Some(msg) = log.get((l + 6)..r.saturating_sub(1)) {
            return msg.to_owned();
        }
    }

    log
}

#[test]
fn test_parse_check_output() {
    let str1 = r#"xxxx\n time="2025-06-06T20:20:20+08:00" level=error msg="proxy 0: 'alpn' expected type 'string', got unconvertible type '[]interface {}'""#;
    let str2 = r#"20:20:20 ERR [Config] configuration file test failed error=proxy 0: unsupport proxy type: hysteria path=xxx"#;
    let str3 = r#"
    "time="2025-06-06T20:20:20+08:00" level=info msg="Start initial configuration in progress"
    time="2025-06-06T20:20:20+08:00" level=error msg="proxy 0: 'alpn' expected type 'string', got unconvertible type '[]interface {}'"
    configuration file xxx\n
    "#;

    let res1 = parse_check_output(str1.into());
    let res2 = parse_check_output(str2.into());
    let res3 = parse_check_output(str3.into());

    println!("res1: {res1}");
    println!("res2: {res2}");
    println!("res3: {res3}");

    assert_eq!(res1, res3);
}

#[test]
fn test_encode_path_segment() {
    assert_eq!(
        encode_path_segment("日本1-Hy2"),
        "%E6%97%A5%E6%9C%AC1-Hy2"
    );
    assert_eq!(encode_path_segment("a_b.c~d"), "a_b.c~d");
    assert_eq!(encode_path_segment("a/b c"), "a%2Fb%20c");
}
