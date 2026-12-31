//! Nonblocking Linux directory notifications, scoped to a visible pane.
use std::{
    ffi::CString,
    fs::File,
    io::Read,
    os::{
        fd::{AsRawFd, FromRawFd},
        unix::ffi::OsStrExt,
    },
    path::Path,
};
pub struct Watch(File);
impl Watch {
    pub fn new(root: &Path, expanded: impl Iterator<Item = impl AsRef<Path>>) -> Option<Self> {
        let fd = unsafe { libc::inotify_init1(libc::IN_NONBLOCK | libc::IN_CLOEXEC) };
        if fd < 0 {
            return None;
        }
        let f = unsafe { File::from_raw_fd(fd) };
        let add = |p: &Path| {
            let Ok(c) = CString::new(p.as_os_str().as_bytes()) else {
                return false;
            };
            let mask = libc::IN_CLOSE_WRITE
                | libc::IN_CREATE
                | libc::IN_DELETE
                | libc::IN_MOVED_FROM
                | libc::IN_MOVED_TO
                | libc::IN_DELETE_SELF
                | libc::IN_MOVE_SELF
                | libc::IN_ATTRIB;
            unsafe { libc::inotify_add_watch(f.as_raw_fd(), c.as_ptr(), mask) >= 0 }
        };
        if !add(root) {
            return None;
        }
        for p in expanded {
            add(p.as_ref());
        }
        Some(Self(f))
    }
    pub fn changed(&mut self) -> bool {
        let mut buf = [0; 16384];
        let mut dirty = false;
        for _ in 0..16 {
            match self.0.read(&mut buf) {
                Ok(n) if n > 0 => dirty = true,
                _ => break,
            }
        }
        dirty
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn external_changes() {
        let d = std::env::temp_dir().join(format!("tana-watch-{}", std::process::id()));
        std::fs::create_dir(&d).unwrap();
        let child = d.join("sub");
        std::fs::create_dir(&child).unwrap();
        let mut w = Watch::new(&d, [&child].into_iter()).unwrap();
        assert!(!w.changed());
        std::fs::write(child.join("a"), "ok").unwrap();
        assert!(w.changed());
        std::fs::rename(child.join("a"), d.join("b")).unwrap();
        assert!(w.changed());
        std::fs::remove_file(d.join("b")).unwrap();
        assert!(w.changed());
        std::fs::remove_dir_all(d).unwrap();
    }
}
