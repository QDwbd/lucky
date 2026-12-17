use std::{
    io::{BufReader, Read, Result, Write},
    path::Path,
};

use interprocess::local_socket::{LocalSocketListener, LocalSocketStream};
use windows_sys::Win32::UI::{
    Input::KeyboardAndMouse::{SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT},
    WindowsAndMessaging::{AllowSetForegroundWindow, ASFW_ANY},
};
use winreg::{enums::HKEY_CURRENT_USER, RegKey};

use crate::ID;

pub fn register<F: FnMut(String) + Send + 'static>(scheme: &str, handler: F) -> Result<()> {
    listen(scheme, handler)?;

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let base = Path::new("Software").join("Classes").join(scheme);

    let exe = tauri_utils::platform::current_exe()?
        .display()
        .to_string()
        .replace("\\\\?\\", "");

    let (key, _) = hkcu.create_subkey(&base)?;
    key.set_value(
        "",
        &format!(
            "URL:{}",
            ID.get().expect("register() called before prepare()")
        ),
    )?;
    key.set_value("URL Protocol", &"")?;

    let (icon, _) = hkcu.create_subkey(base.join("DefaultIcon"))?;
    icon.set_value("", &format!("\"{}\",0", &exe))?;

    let (cmd, _) = hkcu.create_subkey(base.join("shell").join("open").join("command"))?;

    cmd.set_value("", &format!("\"{}\" \"%1\"", &exe))?;

    Ok(())
}

pub fn listen<F: FnMut(String) + Send + 'static>(scheme: &str, mut handler: F) -> Result<()> {
    let scheme = scheme.to_string();
    std::thread::spawn(move || {
        // 管道名被别的进程抢占时 bind 失败：只记日志，应用照常启动，
        // 只是本次运行收不到二次启动转发（prepare 端也会校验对端，不会把
        // 参数发给抢占者后退出）。
        let listener = match LocalSocketListener::bind(
            ID.get().expect("listen() called before prepare()").as_str(),
        ) {
            Ok(listener) => listener,
            Err(err) => {
                log::error!("Can't create listener: {}", err);
                return;
            }
        };
        let own_exe = own_exe_path();

        for conn in listener.incoming().filter_map(|c| {
            c.map_err(|error| log::error!("Incoming connection failed: {}", error))
                .ok()
        }) {
            // 先验对端再读：只认自己这个 exe 的二次启动进程，
            // 其他本地进程一律忽略（也不给它占着连接阻塞后续转发的机会）。
            if !peer_is_own_exe(&conn, own_exe.as_deref()) {
                log::warn!("Ignoring deep-link connection from another process.");
                continue;
            }
            // Listen for the launch arguments，长度给个上限
            let mut conn = BufReader::new(conn).take(8192);
            let mut buffer = String::new();
            if let Err(io_err) = conn.read_to_string(&mut buffer) {
                log::error!("Error reading incoming connection: {}", io_err.to_string());
                continue;
            };
            // 只去掉结尾换行，别把 URL 末字符截掉
            let buffer = buffer.trim_end_matches(['\n', '\r']).to_string();

            // 内容只认空参数（二次启动唤起窗口）或本 scheme 的 URL，
            // 其他一律丢弃；scheme 大小写不敏感，统一改小写前缀，
            // 免得 Lucky:// 这种写法被上层精确匹配丢掉。
            let prefix = format!("{}://", scheme);
            let buffer = if buffer.is_empty() {
                buffer
            } else if let Some(head) = buffer.get(..prefix.len()) {
                if head.eq_ignore_ascii_case(&prefix) {
                    format!("{}{}", prefix, &buffer[prefix.len()..])
                } else {
                    log::warn!("Ignoring deep-link payload with unexpected scheme.");
                    continue;
                }
            } else {
                log::warn!("Ignoring deep-link payload with unexpected scheme.");
                continue;
            };

            handler(buffer);
        }
    });

    Ok(())
}

pub fn prepare(identifier: &str) {
    if let Ok(mut conn) = LocalSocketStream::connect(identifier) {
        // 管道名可能被别的进程抢先占用：对端不是自己这个 exe 就不认它
        // 是主实例，不发参数、不退出，照常往下启动（listen 那边 bind
        // 失败只记日志，不会崩）。
        if peer_is_own_exe(&conn, own_exe_path().as_deref()) {
            // We are the secondary instance.
            // Prep to activate primary instance by allowing another process to take focus.

            // A workaround to allow AllowSetForegroundWindow to succeed - press a key.
            // This was originally used by Chromium: https://bugs.chromium.org/p/chromium/issues/detail?id=837796
            dummy_keypress();

            let primary_instance_pid = conn.peer_pid().unwrap_or(ASFW_ANY);
            unsafe {
                let success = AllowSetForegroundWindow(primary_instance_pid) != 0;
                if !success {
                    log::warn!("AllowSetForegroundWindow failed.");
                }
            }

            // 参数和换行一次写完再 flush，免得进程立刻退出时尾巴没发出去
            let arg = std::env::args().nth(1).unwrap_or_default();
            if let Err(io_err) = conn.write_all(format!("{}\n", arg).as_bytes()) {
                log::error!(
                    "Error sending message to primary instance: {}",
                    io_err.to_string()
                );
            };
            let _ = conn.flush();
            std::process::exit(0);
        }
        log::warn!("Deep-link pipe is held by another process, starting normally.");
    };
    ID.set(identifier.to_string())
        .expect("prepare() called more than once with different identifiers.");
}

/// Send a dummy keypress event so AllowSetForegroundWindow can succeed
fn dummy_keypress() {
    let keyboard_input_down = KEYBDINPUT {
        wVk: 0, // This doesn't correspond to any actual keyboard key, but should still function for the workaround.
        dwExtraInfo: 0,
        wScan: 0,
        time: 0,
        dwFlags: 0,
    };

    let mut keyboard_input_up = keyboard_input_down;
    keyboard_input_up.dwFlags = 0x0002; // KEYUP flag

    let input_down_u = INPUT_0 {
        ki: keyboard_input_down,
    };
    let input_up_u = INPUT_0 {
        ki: keyboard_input_up,
    };

    let input_down = INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: input_down_u,
    };

    let input_up = INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: input_up_u,
    };

    let ipsize = std::mem::size_of::<INPUT>() as i32;
    unsafe {
        SendInput(2, [input_down, input_up].as_ptr(), ipsize);
    };
}

// 对端校验：windows-sys 现有 feature 里没有 Win32_System_Threading，
// OpenProcess/QueryFullProcessImageNameW/CloseHandle 不在里面；这三个
// 都是 kernel32 的稳定导出，直接声明免得为此改 Cargo.toml 加 feature。
#[link(name = "kernel32")]
extern "system" {
    fn OpenProcess(
        dw_desired_access: u32,
        b_inherit_handle: i32,
        dw_process_id: u32,
    ) -> *mut std::ffi::c_void;
    fn QueryFullProcessImageNameW(
        h_process: *mut std::ffi::c_void,
        dw_flags: u32,
        lp_exe_name: *mut u16,
        lpdw_size: *mut u32,
    ) -> i32;
    fn CloseHandle(h_object: *mut std::ffi::c_void) -> i32;
}

/// 路径归一化后比较：canonicalize 解掉 junction/符号链接（失败就用原路径），
/// 去掉 \\?\ 前缀，大小写不敏感（Windows 路径本身不分大小写）。
fn normalize_exe_path(path: &Path) -> String {
    let path = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let path = path.display().to_string();
    let path = path
        .strip_prefix(r"\\?\UNC\")
        .map(|rest| format!(r"\\{}", rest))
        .or_else(|| path.strip_prefix(r"\\?\").map(|rest| rest.to_string()))
        .unwrap_or(path);
    path.to_lowercase()
}

fn own_exe_path() -> Option<String> {
    std::env::current_exe()
        .ok()
        .map(|path| normalize_exe_path(&path))
}

/// 取指定进程的 exe 路径（归一化后）；取不到返回 None。
fn process_exe_path(pid: u32) -> Option<String> {
    // PROCESS_QUERY_LIMITED_INFORMATION：权限要求最低，提权进程也能查
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return None;
        }
        // Windows 路径上限 32767 字符，一次给够，不用重试扩容
        let mut buffer = vec![0u16; 32768];
        let mut size = buffer.len() as u32;
        let ok = QueryFullProcessImageNameW(handle, 0, buffer.as_mut_ptr(), &mut size) != 0;
        let _ = CloseHandle(handle);
        if !ok || size == 0 || size as usize > buffer.len() {
            return None;
        }
        // size 是否含结尾 NUL 各版本说法不一，截到第一个 NUL 为准
        let len = buffer[..size as usize]
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(size as usize);
        if len == 0 {
            return None;
        }
        Some(normalize_exe_path(Path::new(&String::from_utf16_lossy(
            &buffer[..len],
        ))))
    }
}

/// 对端是不是自己这个 exe；pid/exe 路径任一取不到都按不是处理（宁可丢弃）。
fn peer_is_own_exe(conn: &LocalSocketStream, own_exe: Option<&str>) -> bool {
    match (own_exe, conn.peer_pid()) {
        (Some(own_exe), Ok(pid)) => process_exe_path(pid).as_deref() == Some(own_exe),
        _ => false,
    }
}
