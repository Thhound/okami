use std::fs;
use std::io::{self, Write};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

/// Escrita atômica (cria pasta pai, grava em `.tmp`, sincroniza e faz `rename`).
pub fn write_atomic(path: &Path, data: &[u8]) -> io::Result<()> {
    write_inner(path, data).inspect_err(|e| {
        crate::diagnostics::record(crate::diagnostics::Event::AtomicWrite, e.raw_os_error())
    })
}
fn write_inner(path: &Path, data: &[u8]) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    let fname = path
        .file_name()
        .map(|f| f.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file".into());
    let tmp = path.with_file_name(format!(".{fname}.okami-{pid}-{seq}.tmp"));
    let mut f = fs::File::create_new(&tmp)?;
    let result = f
        .write_all(data)
        .and_then(|_| f.sync_all())
        .and_then(|_| fs::rename(&tmp, path));
    if let Err(error) = result {
        if let Err(cleanup) = fs::remove_file(&tmp) {
            crate::diagnostics::record(
                crate::diagnostics::Event::AtomicWrite,
                cleanup.raw_os_error(),
            );
        }
        return Err(error);
    }
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::File::open(parent)?.sync_all()
}

pub fn write_atomic_str(path: &Path, content: &str) -> io::Result<()> {
    write_atomic(path, content.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn write_atomic_replaces_content_cleanly() {
        let dir = std::env::temp_dir().join(format!("okami-atomic-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let p = dir.join("sub/test.lua");
        write_atomic_str(&p, "return 1\n").unwrap();
        assert_eq!(fs::read_to_string(&p).unwrap(), "return 1\n");
        write_atomic_str(&p, "return 2\n").unwrap();
        assert_eq!(fs::read_to_string(&p).unwrap(), "return 2\n");
        let _ = fs::remove_dir_all(&dir);
    }
}

#[test]
fn failed_publish_cleans_temp() {
    let root = std::env::temp_dir().join(format!("atomic-failure-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let target = root.join("occupied");
    fs::create_dir(&target).unwrap();
    assert!(write_atomic(&target, b"x").is_err());
    assert_eq!(fs::read_dir(&root).unwrap().count(), 1);
    fs::remove_dir_all(root).unwrap();
}
