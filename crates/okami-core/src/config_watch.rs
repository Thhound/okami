//! Watcher leve baseado em `inotify` (Linux) para hot-reload de `init.lua` e `overrides.lua`.

use std::ffi::CString;
use std::fs::{self, File};
use std::io::{self, Read};
use std::os::fd::{AsRawFd, FromRawFd};
use std::os::unix::ffi::OsStrExt;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::diagnostics::{Event, record};
use crate::lua_config::config_dir;

const DEBOUNCE_WINDOW: Duration = Duration::from_millis(80);
const IDLE_POLL_MS: libc::c_int = 50;

/// Guard RAII que encerra a thread de monitoramento de configuração ao sair de escopo.
pub struct ConfigWatchGuard {
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl Drop for ConfigWatchGuard {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

/// Inicia o monitoramento do diretório padrão de configuração (`config_dir()`).
/// O callback `on_change` é disparado (com debounce de ~80ms) sempre que
/// `init.lua` ou `overrides.lua` for gravado, movido, criado ou removido.
pub fn watch_config<F>(on_change: F) -> io::Result<ConfigWatchGuard>
where
    F: FnMut() + Send + 'static,
{
    watch_dir(config_dir(), on_change)
}

/// Inicia o monitoramento de um diretório arbitrário (útil para testes isolados).
pub fn watch_dir<F>(dir: PathBuf, mut on_change: F) -> io::Result<ConfigWatchGuard>
where
    F: FnMut() + Send + 'static,
{
    fs::create_dir_all(&dir)?;

    let fd = unsafe { libc::inotify_init1(libc::IN_NONBLOCK | libc::IN_CLOEXEC) };
    if fd < 0 {
        let err = io::Error::last_os_error();
        record(Event::Watch, err.raw_os_error());
        return Err(err);
    }
    let mut file = unsafe { File::from_raw_fd(fd) };

    let c_path = CString::new(dir.as_os_str().as_bytes())
        .map_err(|_| io::Error::from_raw_os_error(libc::EINVAL))?;
    let mask = libc::IN_CLOSE_WRITE | libc::IN_MOVED_TO | libc::IN_CREATE | libc::IN_DELETE;
    let wd = unsafe { libc::inotify_add_watch(file.as_raw_fd(), c_path.as_ptr(), mask) };
    if wd < 0 {
        let err = io::Error::last_os_error();
        record(Event::Watch, err.raw_os_error());
        return Err(err);
    }

    let stop = Arc::new(AtomicBool::new(false));
    let stop_worker = Arc::clone(&stop);

    let handle = thread::Builder::new()
        .name("okami-config-watch".into())
        .spawn(move || {
            let mut buf = [0u8; 4096];
            let mut pending_since: Option<Instant> = None;

            while !stop_worker.load(Ordering::Acquire) {
                let timeout_ms = if let Some(since) = pending_since {
                    let elapsed = since.elapsed();
                    if elapsed >= DEBOUNCE_WINDOW {
                        pending_since = None;
                        on_change();
                        continue;
                    }
                    (DEBOUNCE_WINDOW - elapsed)
                        .as_millis()
                        .clamp(1, IDLE_POLL_MS as u128) as libc::c_int
                } else {
                    IDLE_POLL_MS
                };

                let mut pfd = libc::pollfd {
                    fd: file.as_raw_fd(),
                    events: libc::POLLIN,
                    revents: 0,
                };
                let rc = unsafe { libc::poll(&mut pfd, 1, timeout_ms) };
                if rc < 0 {
                    let err = io::Error::last_os_error();
                    if err.kind() == io::ErrorKind::Interrupted {
                        continue;
                    }
                    record(Event::Watch, err.raw_os_error());
                    break;
                }

                if rc > 0 && (pfd.revents & libc::POLLIN) != 0 {
                    if drain_matching_events(&mut file, &mut buf) {
                        pending_since = Some(Instant::now());
                    }
                }
            }
        })?;

    Ok(ConfigWatchGuard {
        stop,
        handle: Some(handle),
    })
}

fn drain_matching_events(file: &mut File, buf: &mut [u8]) -> bool {
    let mut matched = false;
    loop {
        match file.read(buf) {
            Ok(0) => break,
            Ok(n) => {
                if buffer_has_config_event(&buf[..n]) {
                    matched = true;
                }
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
            Err(e) => {
                record(Event::Watch, e.raw_os_error());
                break;
            }
        }
    }
    matched
}

fn buffer_has_config_event(buf: &[u8]) -> bool {
    let header_size = std::mem::size_of::<libc::inotify_event>();
    let mut offset = 0usize;
    let mut matched = false;
    while offset + header_size <= buf.len() {
        let ev = unsafe {
            std::ptr::read_unaligned(buf.as_ptr().add(offset) as *const libc::inotify_event)
        };
        let name_start = offset + header_size;
        let name_len = ev.len as usize;
        let next = match name_start.checked_add(name_len) {
            Some(n) if n <= buf.len() => n,
            _ => break,
        };
        if (ev.mask & libc::IN_Q_OVERFLOW) != 0 {
            matched = true;
        } else if name_len > 0 {
            let raw = &buf[name_start..next];
            let name_end = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
            let name = &raw[..name_end];
            if name == b"init.lua" || name == b"overrides.lua" {
                matched = true;
            }
        }
        offset = next;
    }
    matched
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::atomic::write_atomic_str;
    use std::sync::mpsc;

    #[test]
    fn atomic_overrides_replace_triggers_callback_quickly() {
        let dir = PathBuf::from(format!("/tmp/okami-config-watch-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let (tx, rx) = mpsc::channel();
        let guard = watch_dir(dir.clone(), move || {
            let _ = tx.send(Instant::now());
        })
        .unwrap();

        // Arquivo irrelevante não deve disparar callback.
        fs::write(dir.join("unrelated.txt"), "ignore").unwrap();
        assert!(
            rx.recv_timeout(Duration::from_millis(160)).is_err(),
            "arquivo não-Lua não deveria disparar callback"
        );

        // Substituição atômica de overrides.lua deve disparar rapidamente.
        let started = Instant::now();
        write_atomic_str(&dir.join("overrides.lua"), "return { theme = \"catppuccin\" }\n")
            .unwrap();

        let fired_at = rx
            .recv_timeout(Duration::from_secs(1))
            .expect("watcher deveria disparar após substituição atômica de overrides.lua");
        assert!(
            fired_at.duration_since(started) < Duration::from_millis(500),
            "callback demorou demais: {:?}",
            fired_at.duration_since(started)
        );

        // Segunda substituição atômica (sobre arquivo existente) também dispara.
        write_atomic_str(&dir.join("overrides.lua"), "return { theme = \"solarized\" }\n")
            .unwrap();
        rx.recv_timeout(Duration::from_secs(1))
            .expect("watcher deveria disparar na segunda substituição atômica");

        drop(guard);
        let _ = fs::remove_dir_all(&dir);
    }
}
