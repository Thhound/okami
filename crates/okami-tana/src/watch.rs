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
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    Limit,
    Remote,
    Denied,
    Other(i32),
}
impl Problem {
    pub fn label(self) -> &'static str {
        match self {
            Self::Limit => "Limite de monitores inotify · F5",
            Self::Remote => "Pasta remota · F5 ou retornar à janela",
            Self::Denied => "Monitoramento sem permissão · F5",
            Self::Other(_) => "Monitoramento indisponível · F5",
        }
    }
    fn from_io(e: std::io::Error) -> Self {
        let code = e.raw_os_error();
        okami_core::diagnostics::record(okami_core::diagnostics::Event::Watch, code);
        match code {
            Some(libc::ENOSPC) => Self::Limit,
            Some(libc::EACCES | libc::EPERM) => Self::Denied,
            _ => Self::Other(code.unwrap_or(0)),
        }
    }
}
fn remote(path: &Path, mounts: &str) -> bool {
    mounts
        .lines()
        .filter_map(|line| {
            let (left, right) = line.split_once(" - ")?;
            let mount = left
                .split_whitespace()
                .nth(4)?
                .replace(r"\040", " ")
                .replace(r"\011", "\t")
                .replace(r"\012", "\n")
                .replace(r"\134", "\\");
            if !path.starts_with(&mount) {
                return None;
            }
            let kind = right.split_whitespace().next()?;
            Some((
                mount.len(),
                matches!(
                    kind,
                    "nfs"
                        | "nfs4"
                        | "cifs"
                        | "smb3"
                        | "smbfs"
                        | "fuse.sshfs"
                        | "fuse.gvfsd-fuse"
                        | "fuse.sftp"
                ),
            ))
        })
        .max_by_key(|(len, _)| *len)
        .is_some_and(|(_, r)| r)
}
pub struct Watch(File, pub Option<Problem>);
impl Watch {
    pub fn new(
        root: &Path,
        expanded: impl Iterator<Item = impl AsRef<Path>>,
    ) -> Result<Self, Problem> {
        let mounts = std::fs::read_to_string("/proc/self/mountinfo").unwrap_or_default();
        if crate::devices::is_gvfs_path(root) || remote(root, &mounts) {
            return Err(Problem::Remote);
        }
        let fd = unsafe { libc::inotify_init1(libc::IN_NONBLOCK | libc::IN_CLOEXEC) };
        if fd < 0 {
            return Err(Problem::from_io(std::io::Error::last_os_error()));
        }
        let f = unsafe { File::from_raw_fd(fd) };
        let add = |p: &Path| {
            let c =
                CString::new(p.as_os_str().as_bytes()).map_err(|_| Problem::Other(libc::EINVAL))?;
            let mask = libc::IN_CLOSE_WRITE
                | libc::IN_CREATE
                | libc::IN_DELETE
                | libc::IN_MOVED_FROM
                | libc::IN_MOVED_TO
                | libc::IN_DELETE_SELF
                | libc::IN_MOVE_SELF
                | libc::IN_ATTRIB;
            if unsafe { libc::inotify_add_watch(f.as_raw_fd(), c.as_ptr(), mask) } < 0 {
                return Err(Problem::from_io(std::io::Error::last_os_error()));
            }
            Ok(())
        };
        add(root)?;
        let mut partial = None;
        for p in expanded {
            let path = p.as_ref();
            if remote(path, &mounts) {
                partial.get_or_insert(Problem::Remote);
                continue;
            }
            if let Err(e) = add(path) {
                partial = Some(e);
                if e == Problem::Limit {
                    break;
                }
            }
        }
        Ok(Self(f, partial))
    }
    pub fn changed(&mut self) -> bool {
        let mut buf = [0; 16384];
        let mut dirty = false;
        for _ in 0..16 {
            match self.0.read(&mut buf) {
                Ok(n) if n > 0 => dirty = true,
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(e) if e.kind() != std::io::ErrorKind::WouldBlock => {
                    self.1 = Some(Problem::from_io(e));
                    break;
                }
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
        let partial = Watch::new(&d, [d.join("missing")].into_iter()).unwrap();
        assert_eq!(partial.1, Some(Problem::Other(libc::ENOENT)));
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

#[test]
fn limit_and_mounts() {
    assert_eq!(
        Problem::from_io(std::io::Error::from_raw_os_error(libc::ENOSPC)),
        Problem::Limit
    );
    assert_eq!(
        Problem::from_io(std::io::Error::from_raw_os_error(libc::EACCES)),
        Problem::Denied
    );
    let mounts = "1 0 8:1 / / rw - ext4 disk rw\n2 1 0:1 / /net\\040share rw - nfs4 server rw\n3 2 8:1 / /net\\040share/local rw - ext4 disk rw";
    assert!(remote(Path::new("/net share/a"), mounts));
    assert!(!remote(Path::new("/net share/local"), mounts));
    assert!(!remote(Path::new("/net shared"), mounts));
}
