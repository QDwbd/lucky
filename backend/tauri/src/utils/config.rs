use anyhow::Result;
use sysproxy::Sysproxy;

use crate::config::Config;

pub fn get_self_proxy() -> Result<String> {
    let port = Config::verge()
        .latest()
        .verge_mixed_port
        .unwrap_or(Config::lucky().data().get_mixed_port());

    let proxy_scheme = format!("http://127.0.0.1:{port}");
    Ok(proxy_scheme)
}

pub fn get_system_proxy() -> Result<Option<String>> {
    let p = Sysproxy::get_system_proxy()?;
    if p.enable {
        let proxy_scheme = format!("http://{}:{}", p.host, p.port);
        return Ok(Some(proxy_scheme));
    }

    Ok(None)
}

pub fn get_current_lucky_mode() -> String {
    Config::lucky()
        .latest()
        .0
        .get("mode")
        .map(|val| val.as_str().unwrap_or("rule"))
        .unwrap_or("rule")
        .to_owned()
}

pub trait LuckyReqwestProxyExt {
    fn swift_set_proxy(self, url: &str) -> Self;

    fn swift_set_lucky_proxy(self) -> Self;
}

impl LuckyReqwestProxyExt for reqwest::ClientBuilder {
    fn swift_set_proxy(self, url: &str) -> Self {
        let mut builder = self;
        if let Ok(proxy) = reqwest::Proxy::http(url) {
            builder = builder.proxy(proxy);
        }
        if let Ok(proxy) = reqwest::Proxy::https(url) {
            builder = builder.proxy(proxy);
        }
        if let Ok(proxy) = reqwest::Proxy::all(url) {
            builder = builder.proxy(proxy);
        }
        builder
    }

    // 只加一个代理：优先自己的，没有再用系统的。
    // 加两个的话 reqwest 到底走哪个不确定
    fn swift_set_lucky_proxy(self) -> Self {
        let proxy = get_self_proxy()
            .ok()
            .or_else(|| get_system_proxy().ok().flatten());
        match proxy {
            Some(proxy) => self.swift_set_proxy(&proxy),
            None => self,
        }
    }
}
