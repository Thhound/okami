//! Proteção contra reutilização de PID compatível com binário único multicall (`okami`).
//! Fixa o processo via `pidfd_open` antes de validar `/proc/<pid>/exe` e `/proc/<pid>/cmdline`.

use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::path::{Path, PathBuf};

fn cmdline_matches_app(pid: i32, app_name: &str) -> bool {
    let Ok(raw) = std::fs::read(format!("/proc/{pid}/cmdline")) else {
        return false;
    };
    let mut parts = raw
        .split(|&b| b == 0)
        .filter(|s| !s.is_empty())
        .map(|s| String::from_utf8_lossy(s));
    let Some(argv0) = parts.next() else {
        return false;
    };
    let base0 = Path::new(argv0.as_ref())
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    if base0 == app_name {
        return true;
    }
    if base0 == "okami" {
        if let Some(arg1) = parts.next() {
            if arg1 == app_name {
                return true;
            }
            if arg1 == "--app" {
                if let Some(arg2) = parts.next() {
                    return arg2 == app_name;
                }
            }
        }
    }
    false
}

/// Encerra com segurança a instância anterior do aplicativo `app_name` (mesmo sob binário multicall).
pub fn stop_previous_for(pid: i32, app_name: &str) -> bool {
    if pid <= 1 || pid == std::process::id() as i32 {
        return false;
    }
    let raw = unsafe { libc::syscall(libc::SYS_pidfd_open, pid, 0u32) };
    if raw < 0 {
        return false;
    }
    let fd = unsafe { OwnedFd::from_raw_fd(raw as i32) };
    let Ok(me) = std::env::current_exe() else {
        return false;
    };
    let Ok(other) = std::fs::read_link(format!("/proc/{pid}/exe")) else {
        return false;
    };
    if other != me
        && other.as_os_str().as_encoded_bytes()
            != [me.as_os_str().as_encoded_bytes(), b" (deleted)"].concat()
    {
        return false;
    }
    if !app_name.is_empty() && !cmdline_matches_app(pid, app_name) {
        return false;
    }
    unsafe {
        libc::syscall(
            libc::SYS_pidfd_send_signal,
            fd.as_raw_fd(),
            libc::SIGTERM,
            std::ptr::null::<libc::siginfo_t>(),
            0u32,
        ) == 0
    }
}

/// Compatibilidade com chamadas existentes que só passam o PID (usa o nome de `argv[0]`).
pub fn stop_previous(pid: i32) -> bool {
    let my_name = std::env::args()
        .next()
        .and_then(|a| {
            Path::new(&a)
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
        })
        .unwrap_or_default();
    if my_name == "okami" {
        let sub = std::env::args().nth(1).unwrap_or_default();
        stop_previous_for(pid, &sub)
    } else {
        stop_previous_for(pid, &my_name)
    }
}

pub fn runtime_pid_file(app_name: &str) -> PathBuf {
    let rt = std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| {
        let uid = unsafe { libc::geteuid() };
        format!("/run/user/{uid}")
    });
    PathBuf::from(rt).join(format!("{app_name}.pid"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuses_init_and_self_pid() {
        assert!(!stop_previous_for(1, "koma"));
        assert!(!stop_previous_for(std::process::id() as i32, "koma"));
    }
}
