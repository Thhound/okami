use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

fn trash_root() -> PathBuf {
    if let Ok(xdg) = std::env::var("XDG_DATA_HOME") {
        if !xdg.is_empty() {
            return PathBuf::from(xdg).join("Trash");
        }
    }
    let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".into());
    PathBuf::from(home).join(".local/share/Trash")
}

fn encode_trash_path(p: &Path) -> String {
    let mut out = String::new();
    for b in p.as_os_str().as_encoded_bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' => {
                out.push(*b as char);
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

#[cfg(test)]
fn decode_trash_path(s: &str) -> PathBuf {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(val) = u8::from_str_radix(hex, 16) {
                    out.push(val);
                    i += 3;
                    continue;
                }
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    PathBuf::from(String::from_utf8_lossy(&out).into_owned())
}

pub fn move_to_trash(src: &Path) -> io::Result<String> {
    let abs = std::path::absolute(src)?;
    let _ = fs::symlink_metadata(&abs)?;
    let root = trash_root();
    let files_dir = root.join("files");
    let info_dir = root.join("info");
    fs::create_dir_all(&files_dir)?;
    fs::create_dir_all(&info_dir)?;

    let base = abs
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "Caminho sem nome"))?
        .to_string_lossy()
        .into_owned();

    let mut candidate = base.clone();
    let mut n = 1usize;
    while files_dir.join(&candidate).symlink_metadata().is_ok()
        || info_dir
            .join(format!("{candidate}.trashinfo"))
            .symlink_metadata()
            .is_ok()
    {
        n += 1;
        candidate = format!("{base}.{n}");
    }

    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let info_body = format!(
        "[Trash Info]\nPath={}\nDeletionDate=1970-01-01T00:00:00\n# ts={ts}\n",
        encode_trash_path(&abs)
    );
    let info_path = info_dir.join(format!("{candidate}.trashinfo"));
    okami_core::atomic::write_atomic_str(&info_path, &info_body)?;

    let dst = files_dir.join(&candidate);
    if let Err(e) = fs::rename(&abs, &dst) {
        let _ = fs::remove_file(&info_path);
        return Err(e);
    }
    Ok(candidate)
}

#[cfg(test)]
pub fn restore_from_trash(names: &[String]) -> io::Result<()> {
    let root = trash_root();
    let files_dir = root.join("files");
    let info_dir = root.join("info");
    for name in names {
        let info_path = info_dir.join(format!("{name}.trashinfo"));
        let raw = fs::read_to_string(&info_path)?;
        let orig = raw
            .lines()
            .find_map(|l| l.strip_prefix("Path="))
            .map(decode_trash_path)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "trashinfo sem Path"))?;
        if let Some(parent) = orig.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::rename(files_dir.join(name), &orig)?;
        let _ = fs::remove_file(&info_path);
    }
    Ok(())
}
