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


            if !peer_is_own_exe(&conn, own_exe.as_deref()) {
                log::warn!("Ignoring deep-link connection from another process.");
                continue;
            }

            let mut conn = BufReader::new(conn).take(8192);
            let mut buffer = String::new();
            if let Err(io_err) = conn.read_to_string(&mut buffer) {
                log::error!("Error reading incoming connection: {}", io_err.to_string());
                continue;
            };

            let buffer = buffer.trim_end_matches(['\n', '\r']).to_string();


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


        if peer_is_own_exe(&conn, own_exe_path().as_deref()) {


            dummy_keypress();

            let primary_instance_pid = conn.peer_pid().unwrap_or(ASFW_ANY);
            unsafe {
                let success = AllowSetForegroundWindow(primary_instance_pid) != 0;
                if !success {
                    log::warn!("AllowSetForegroundWindow failed.");
                }
            }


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


fn dummy_keypress() {
    let keyboard_input_down = KEYBDINPUT {
        wVk: 0,
        dwExtraInfo: 0,
        wScan: 0,
        time: 0,
        dwFlags: 0,
    };

    let mut keyboard_input_up = keyboard_input_down;
    keyboard_input_up.dwFlags = 0x0002;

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


fn process_exe_path(pid: u32) -> Option<String> {

    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return None;
        }

        let mut buffer = vec![0u16; 32768];
        let mut size = buffer.len() as u32;
        let ok = QueryFullProcessImageNameW(handle, 0, buffer.as_mut_ptr(), &mut size) != 0;
        let _ = CloseHandle(handle);
        if !ok || size == 0 || size as usize > buffer.len() {
            return None;
        }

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


fn peer_is_own_exe(conn: &LocalSocketStream, own_exe: Option<&str>) -> bool {
    match (own_exe, conn.peer_pid()) {
        (Some(own_exe), Ok(pid)) => process_exe_path(pid).as_deref() == Some(own_exe),
        _ => false,
    }
}
