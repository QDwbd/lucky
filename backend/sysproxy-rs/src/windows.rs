use crate::{Error, Result, Sysproxy};
use iptools::{iprange::IpRange, ipv4::validate_cidr};
use std::{
    ffi::c_void,
    mem::{size_of, ManuallyDrop},
};
use windows::{
    core::PWSTR,
    Win32::NetworkManagement::Rras::{RasEnumEntriesW, ERROR_BUFFER_TOO_SMALL, RASENTRYNAMEW},
};

use windows::Win32::Networking::WinInet::{
    InternetSetOptionW, INTERNET_OPTION_PER_CONNECTION_OPTION,
    INTERNET_OPTION_PROXY_SETTINGS_CHANGED, INTERNET_OPTION_REFRESH,
    INTERNET_PER_CONN_AUTOCONFIG_URL, INTERNET_PER_CONN_FLAGS, INTERNET_PER_CONN_OPTIONW,
    INTERNET_PER_CONN_OPTIONW_0, INTERNET_PER_CONN_OPTION_LISTW, INTERNET_PER_CONN_PROXY_BYPASS,
    INTERNET_PER_CONN_PROXY_SERVER, PROXY_TYPE_AUTO_DETECT, PROXY_TYPE_AUTO_PROXY_URL,
    PROXY_TYPE_DIRECT, PROXY_TYPE_PROXY,
};
use winreg::{enums, RegKey};

pub use windows::core::Error as Win32Error;

#[derive(thiserror::Error, Debug)]
pub enum SystemCallFailed {
    #[error("operation failed: {0}")]
    Raw(String),
    #[error("operation failed")]
    Win32Error(#[from] Win32Error),
}

const SUB_KEY: &str = "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Internet Settings";

/// unset proxy，原来有 PAC 的话把 PAC 恢复回去
fn unset_proxy(auto_config_url: Option<&str>) -> Result<()> {
    let pac = auto_config_url.filter(|url| !url.is_empty());
    let mut p_opts = ManuallyDrop::new(Vec::<INTERNET_PER_CONN_OPTIONW>::with_capacity(2));
    p_opts.push(INTERNET_PER_CONN_OPTIONW {
        dwOption: INTERNET_PER_CONN_FLAGS,
        Value: {
            let mut v = INTERNET_PER_CONN_OPTIONW_0::default();
            v.dwValue = match pac {
                Some(_) => PROXY_TYPE_AUTO_PROXY_URL | PROXY_TYPE_DIRECT,
                None => PROXY_TYPE_AUTO_DETECT | PROXY_TYPE_DIRECT,
            };
            v
        },
    });
    let mut pac_str = ManuallyDrop::new(
        pac.unwrap_or_default()
            .encode_utf16()
            .chain([0u16])
            .collect::<Vec<u16>>(),
    );
    if pac.is_some() {
        p_opts.push(INTERNET_PER_CONN_OPTIONW {
            dwOption: INTERNET_PER_CONN_AUTOCONFIG_URL,
            Value: INTERNET_PER_CONN_OPTIONW_0 {
                pszValue: PWSTR::from_raw(pac_str.as_ptr() as *mut u16),
            },
        });
    }
    let opts = INTERNET_PER_CONN_OPTION_LISTW {
        dwSize: size_of::<INTERNET_PER_CONN_OPTION_LISTW>() as u32,
        dwOptionCount: p_opts.len() as u32,
        dwOptionError: 0,
        pOptions: p_opts.as_mut_ptr(),
        pszConnection: PWSTR::null(),
    };
    let res = apply(&opts);
    unsafe {
        ManuallyDrop::drop(&mut pac_str);
        ManuallyDrop::drop(&mut p_opts);
    }
    res
}

/// set global proxy
fn set_global_proxy(server: String, bypass: String) -> Result<()> {
    let mut p_opts = ManuallyDrop::new(Vec::<INTERNET_PER_CONN_OPTIONW>::with_capacity(3));
    p_opts.push(INTERNET_PER_CONN_OPTIONW {
        dwOption: INTERNET_PER_CONN_FLAGS,
        Value: INTERNET_PER_CONN_OPTIONW_0 {
            dwValue: PROXY_TYPE_PROXY | PROXY_TYPE_DIRECT,
        },
    });

    let mut s = ManuallyDrop::new(server.encode_utf16().chain([0u16]).collect::<Vec<u16>>());
    p_opts.push(INTERNET_PER_CONN_OPTIONW {
        dwOption: INTERNET_PER_CONN_PROXY_SERVER,
        Value: INTERNET_PER_CONN_OPTIONW_0 {
            pszValue: PWSTR::from_raw(s.as_ptr() as *mut u16),
        },
    });

    let mut b = ManuallyDrop::new(if bypass.is_empty() {
        "<local>".encode_utf16().chain([0u16]).collect::<Vec<u16>>()
    } else {
        bypass
            .clone()
            .encode_utf16()
            .chain([0u16])
            .collect::<Vec<u16>>()
    });
    p_opts.push(INTERNET_PER_CONN_OPTIONW {
        dwOption: INTERNET_PER_CONN_PROXY_BYPASS,
        Value: INTERNET_PER_CONN_OPTIONW_0 {
            pszValue: PWSTR::from_raw(b.as_ptr() as *mut u16),
        },
    });

    let opts = INTERNET_PER_CONN_OPTION_LISTW {
        dwSize: size_of::<INTERNET_PER_CONN_OPTION_LISTW>() as u32,
        dwOptionCount: 3,
        dwOptionError: 0,
        pOptions: p_opts.as_mut_ptr(),
        pszConnection: PWSTR::null(),
    };

    let res = apply(&opts);
    unsafe {
        ManuallyDrop::drop(&mut s);
        ManuallyDrop::drop(&mut b);
        ManuallyDrop::drop(&mut p_opts);
    }
    res
}

fn apply(options: &INTERNET_PER_CONN_OPTION_LISTW) -> Result<()> {
    let mut dw_cb = 0;
    let mut dw_entries = 0;
    let mut ret;
    unsafe {
        ret = RasEnumEntriesW(None, None, None, &mut dw_cb, &mut dw_entries);
    }
    if ret == ERROR_BUFFER_TOO_SMALL {
        // dw_cb 是字节数，要换算成条目个数
        let count = ((dw_cb as usize) + size_of::<RASENTRYNAMEW>() - 1)
            / size_of::<RASENTRYNAMEW>();
        let count = count.max(1);
        let mut entries = Vec::<RASENTRYNAMEW>::with_capacity(count);
        for _ in 0..count {
            entries.push(RASENTRYNAMEW {
                dwSize: size_of::<RASENTRYNAMEW>() as u32,
                ..Default::default()
            });
        }
        unsafe {
            ret = RasEnumEntriesW(
                None,
                None,
                Some(entries.as_mut_ptr()),
                &mut dw_cb,
                &mut dw_entries,
            );
        }
        match ret {
            0 => {
                apply_connect(options, PWSTR::null())?;
                // 只遍历实际返回的条目，某个拨号条目失败别影响整体
                for entry in entries.iter().take(dw_entries as usize) {
                    let _ = apply_connect(
                        options,
                        PWSTR::from_raw(entry.szEntryName.as_ptr() as *mut u16),
                    );
                }
                return Ok(());
            }
            _ => return Err(SystemCallFailed::Raw(format!("RasEnumEntriesW: {}", ret)).into()),
        }
    }
    if dw_entries > 1 {
        return Err(SystemCallFailed::Raw("acquire buffer size".into()).into());
    }

    // No ras entry, set default only.
    match apply_connect(options, PWSTR::null()) {
        Ok(_) => Ok(()),
        Err(e) => Err(e.into()),
    }
}

fn apply_connect(
    options: &INTERNET_PER_CONN_OPTION_LISTW,
    conn: PWSTR,
) -> std::result::Result<(), SystemCallFailed> {
    let opts = &mut options.clone();
    opts.pszConnection = conn;
    unsafe {
        // setting options
        let opts = opts as *const INTERNET_PER_CONN_OPTION_LISTW as *const c_void;
        InternetSetOptionW(
            None,
            INTERNET_OPTION_PER_CONNECTION_OPTION,
            Some(opts),
            size_of::<INTERNET_PER_CONN_OPTION_LISTW>() as u32,
        )?;
        // propagating changes
        InternetSetOptionW(None, INTERNET_OPTION_PROXY_SETTINGS_CHANGED, None, 0)?;
        // refreshing
        InternetSetOptionW(None, INTERNET_OPTION_REFRESH, None, 0)?;
    }
    Ok(())
}

/// translate_passby is intended to translate common input used by sysproxy to windows supported format
/// exmaple input:
/// <local>,127.0.0.1/8
/// will be translated to:
/// <local>; 127.*
fn translate_passby(input: String) -> Result<String> {
    if input.is_empty() {
        return Ok("<local>".to_string());
    }
    let mut buff = Vec::<String>::new();
    let list = input.split([',', ';']).collect::<Vec<&str>>();
    'item: for item in list.iter() {
        let item = item.trim();
        // TODO: process ipv6 cidr, but it requires ipv6 local proxy was widely used.
        if !validate_cidr(item) {
            buff.push(item.to_string());
            continue;
        }
        // manual analysis the ip range
        let ip = IpRange::new(item, "").or(Err(Error::ParseStr(item.to_string())))?;
        let (start, end) = ip
            .get_range()
            .ok_or_else(|| Error::ParseStr(item.to_string()))?;
        let start = start.split('.').collect::<Vec<&str>>();
        let end = end.split('.').collect::<Vec<&str>>();
        if start.len() != 4 || end.len() != 4 {
            buff.push(item.to_string());
            continue;
        }
        let mut builder = String::new();
        for i in 0..4 {
            if start[i] == end[i] {
                builder.push_str(start[i]);
                if i != 3 {
                    builder.push('.');
                }
                continue;
            }
            if start[i] == "0" && end[i] == "255" {
                builder.push('*');
                buff.push(builder);
                continue 'item;
            }
            // Note that this logic is only for ipv4, and not support ipv6.
            // if start pointer is not 0, or end pointer is not 255, it means the range is not a full range.
            // So we should iterate the range and push all the ip into the buffer.
            let start_num = start[i].parse::<u16>().unwrap_or(0);
            let end_num = end[i].parse::<u16>().unwrap_or(255);
            for j in start_num..=end_num {
                let mut builder = builder.clone();
                builder.push_str(&j.to_string());
                if i != 3 {
                    builder.push('.');
                    builder.push('*');
                }
                buff.push(builder);
            }
            continue 'item;
        }
        buff.push(builder.to_string()); // It must be a cidr with no range, so push it directly.
    }
    Ok(buff.join(";"))
}

/// ProxyServer 可能是 "host:port"、"http=host:port;https=host:port" 等格式
fn parse_proxy_server(server: &str) -> Result<(String, u16)> {
    let server = server.trim();
    if server.is_empty() {
        return Ok(("".into(), 0));
    }
    // 分协议格式取 http 那段，没有就取第一段
    let mut part = server.split(';').next().unwrap_or_default().trim();
    for segment in server.split(';') {
        let segment = segment.trim();
        if let Some(rest) = segment.strip_prefix("http=") {
            part = rest.trim();
            break;
        }
    }
    if let Some((_, rest)) = part.split_once('=') {
        part = rest.trim();
    }
    let part = part
        .strip_prefix("http://")
        .or_else(|| part.strip_prefix("https://"))
        .unwrap_or(part);
    let (host, port) = part
        .rsplit_once(':')
        .ok_or_else(|| Error::ParseStr(server.to_string()))?;
    let host = host.trim().trim_start_matches('[').trim_end_matches(']');
    let port = port
        .trim()
        .parse::<u16>()
        .map_err(|_| Error::ParseStr(server.to_string()))?;
    if host.is_empty() {
        return Err(Error::ParseStr(server.to_string()));
    }
    Ok((host.to_string(), port))
}

/// get_system_proxy_with_registry is intended to get system proxy from registry.
fn get_system_proxy_with_registry() -> Result<Sysproxy> {
    let hkcu = RegKey::predef(enums::HKEY_CURRENT_USER);
    let cur_var = hkcu.open_subkey_with_flags(SUB_KEY, enums::KEY_READ)?;

    let enable = cur_var.get_value::<u32, _>("ProxyEnable").unwrap_or(0u32) == 1u32;
    let server = cur_var
        .get_value::<String, _>("ProxyServer")
        .unwrap_or("".into());
    let (host, port) = parse_proxy_server(&server)?;

    let bypass = cur_var.get_value("ProxyOverride").unwrap_or("".into());
    let auto_config_url = cur_var
        .get_value::<String, _>("AutoConfigURL")
        .ok()
        .filter(|url| !url.is_empty());

    Ok(Sysproxy {
        enable,
        host,
        port,
        bypass,
        auto_config_url,
    })
}

impl Sysproxy {
    // TODO: try to translate ip range to cidr
    pub fn get_system_proxy() -> Result<Sysproxy> {
        get_system_proxy_with_registry()
    }

    pub fn set_system_proxy(&self) -> Result<()> {
        match self.enable {
            true => set_global_proxy(
                if self.host.contains(':') && !self.host.starts_with('[') {
                    format!("[{}]:{}", self.host, self.port)
                } else {
                    format!("{}:{}", self.host, self.port)
                },
                translate_passby(self.bypass.clone())?,
            ),
            false => unset_proxy(self.auto_config_url.as_deref()),
        }
    }
}
