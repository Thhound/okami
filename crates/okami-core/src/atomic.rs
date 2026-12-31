use std::fs;
use std::io::{self, Write};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

/// Escrita atômica (cria pasta pai, grava em `.tmp`, sincroniza e faz `rename`).
pub fn write_atomic(path: &Path, data: &[u8]) -> io::Result<()> {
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
    let mut f = fs::File::create(&tmp)?;
    f.write_all(data)?;
    f.sync_all()?;
    drop(f);
    fs::rename(&tmp, path).inspect_err(|_| {
        let _ = fs::remove_file(&tmp);
    })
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
