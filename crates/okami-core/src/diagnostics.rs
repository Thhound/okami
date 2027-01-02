//! Process-wide technical events. Never enqueue paths, user input or panic payloads.
use crate::AppId;
use std::{
    fs::{self, DirBuilder, OpenOptions},
    io::{self, Write},
    os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    sync::{
        OnceLock,
        mpsc::{self, SyncSender},
    },
    time::{SystemTime, UNIX_EPOCH},
};
const LIMIT: u64 = 2 * 1024 * 1024;
static QUEUE: OnceLock<SyncSender<Message>> = OnceLock::new();
#[derive(Clone, Copy, Debug)]
pub enum Event {
    Start,
    Stop,
    Panic,
    SaveConfig,
    LuaConfig,
    AtomicWrite,
    Watch,
    DirectoryRead,
    AudioRoute,
    NetworkProfile,
    NoteTrash,
    Capture,
    VolumeChange,
    Launch,
    DeviceChange,
    Connectivity,
    TrayMenu,
    ProcessActionConfirmed,
    SplitView,
}
enum Message {
    Record(Event, i32),
    Stop,
}
pub struct Guard(Option<std::thread::JoinHandle<()>>);
impl Drop for Guard {
    fn drop(&mut self) {
        if let Some(worker) = self.0.take() {
            if let Some(q) = QUEUE.get() {
                let _ = q.send(Message::Stop);
            }
            let _ = worker.join();
        }
    }
}
fn state_dir() -> Option<PathBuf> {
    std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| {
            std::env::var_os("HOME")
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
                .map(|p| p.join(".local/state"))
        })
        .map(|p| p.join("okami"))
}
pub fn record(event: Event, errno: Option<i32>) {
    if let Some(q) = QUEUE.get() {
        let _ = q.try_send(Message::Record(event, errno.unwrap_or(0)));
    }
}
pub fn start(app: AppId) -> Guard {
    let Some(dir) = state_dir() else {
        return Guard(None);
    };
    let (tx, rx) = mpsc::sync_channel(256);
    if QUEUE.set(tx).is_err() {
        return Guard(None);
    }
    let Ok(worker) = std::thread::Builder::new()
        .name("okami-log".into())
        .spawn(move || {
            while let Ok(msg) = rx.recv() {
                let (event, code) = match msg {
                    Message::Record(e, c) => (e, c),
                    Message::Stop => (Event::Stop, 0),
                };
                let _ = append(&dir, app, event, code, LIMIT);
                if matches!(event, Event::Stop) {
                    break;
                }
            }
        })
    else {
        return Guard(None);
    };
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        record(Event::Panic, None);
        previous(info);
    }));
    record(Event::Start, None);
    Guard(Some(worker))
}
fn append(dir: &Path, app: AppId, event: Event, errno: i32, limit: u64) -> io::Result<()> {
    DirBuilder::new().recursive(true).mode(0o700).create(dir)?;
    let meta = fs::symlink_metadata(dir)?;
    if !meta.is_dir() || meta.uid() != unsafe { libc::geteuid() } {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    if meta.mode() & 0o077 != 0 {
        fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
    }
    let name = app.key();
    let path = dir.join(format!("{name}.log"));
    let open = |path: &Path| -> io::Result<fs::File> {
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(path)?;
        let m = file.metadata()?;
        if !m.is_file() || m.nlink() != 1 || m.uid() != unsafe { libc::geteuid() } {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        if m.mode() & 0o077 != 0 {
            file.set_permissions(fs::Permissions::from_mode(0o600))?;
        }
        Ok(file)
    };
    // The stable lock survives rotation. Closing its descriptor releases flock.
    let lock = open(&dir.join(format!(".{name}.lock")))?;
    use std::os::fd::AsRawFd;
    for attempt in 0..=10 {
        if unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0 {
            break;
        }
        let e = io::Error::last_os_error();
        if e.kind() != io::ErrorKind::WouldBlock || attempt == 10 {
            return Err(e);
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    let line = format!(
        "{ts} v={} app={name} pid={} event={event:?} errno={errno}\n",
        env!("CARGO_PKG_VERSION"),
        std::process::id()
    );
    let mut file = open(&path)?;
    if file.metadata()?.len() + line.len() as u64 > limit {
        fs::rename(&path, path.with_extension("log.1"))?;
        file = open(&path)?;
    }
    write_line(&mut file, &line)
}
fn write_line(file: &mut impl Write, line: &str) -> io::Result<()> {
    file.write_all(line.as_bytes())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rotation_private_and_symlink_safe() {
        let dir = std::env::temp_dir().join(format!("log-test-{}", std::process::id()));
        for i in 0..20 {
            append(&dir, AppId::Tana, Event::Watch, i, 180).unwrap();
        }
        for p in ["tana.log", "tana.log.1"] {
            let m = fs::metadata(dir.join(p)).unwrap();
            assert!(m.len() <= 180);
            assert_eq!(m.mode() & 0o777, 0o600);
        }
        assert!(
            fs::read_to_string(dir.join("tana.log"))
                .unwrap()
                .contains("errno=19")
        );
        std::os::unix::fs::symlink("tana.log", dir.join("cho.log")).unwrap();
        assert!(append(&dir, AppId::Cho, Event::Start, 0, LIMIT).is_err());
        fs::remove_dir_all(dir).unwrap();
    }
}

#[test]
fn isolated_panic_and_rotation() {
    use std::process::Command;
    if std::env::var_os("OKAMI_LOG_CHILD").is_some() {
        let _guard = start(AppId::Tana);
        let _ = std::panic::catch_unwind(|| panic!("secret-payload"));
        record(Event::Watch, Some(libc::ENOSPC));
        return;
    }
    let root = std::env::temp_dir().join(format!("okami-log-child-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let dir = root.join("okami");
    fs::create_dir(&dir).unwrap();
    fs::File::create(dir.join("tana.log"))
        .unwrap()
        .set_len(LIMIT)
        .unwrap();
    let child = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "diagnostics::isolated_panic_and_rotation"])
        .env("XDG_STATE_HOME", &root)
        .env("OKAMI_LOG_CHILD", "1")
        .output()
        .unwrap();
    assert!(child.status.success());
    let log = fs::read_to_string(dir.join("tana.log")).unwrap();
    for event in ["Start", "Panic", "Watch", "Stop"] {
        assert!(log.contains(event));
    }
    assert!(!log.contains("secret-payload"));
    assert_eq!(fs::metadata(dir.join("tana.log.1")).unwrap().len(), LIMIT);
    fs::remove_dir_all(root).unwrap();
}

#[cfg(target_os = "linux")]
#[test]
fn full_device_returns_enospc() {
    let mut file = OpenOptions::new().write(true).open("/dev/full").unwrap();
    assert_eq!(
        write_line(&mut file, "event").unwrap_err().raw_os_error(),
        Some(libc::ENOSPC)
    );
}
#[test]
fn concurrent_shutdown() {
    if std::env::var_os("OKAMI_CONCURRENT_CHILD").is_some() {
        let _guard = start(AppId::Cho);
        return;
    }
    let root = std::env::temp_dir().join(format!("concurrent-log-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let children: Vec<_> = (0..5)
        .map(|_| {
            std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "diagnostics::concurrent_shutdown"])
                .env("XDG_STATE_HOME", &root)
                .env("OKAMI_CONCURRENT_CHILD", "1")
                .stdout(std::process::Stdio::null())
                .spawn()
                .unwrap()
        })
        .collect();
    for mut child in children {
        assert!(child.wait().unwrap().success());
    }
    let log = fs::read_to_string(root.join("okami/cho.log")).unwrap();
    fs::remove_dir_all(root).unwrap();
    for event in ["event=Start", "event=Stop"] {
        assert_eq!(log.matches(event).count(), 5);
    }
}
