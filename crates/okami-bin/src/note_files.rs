use std::{fs, path::Path, process::Command};
pub(super) fn filename(name: &str) -> String {
    if name.trim().is_empty() {
        return "nota.md".into();
    }
    let mut key = String::new();
    for b in name.bytes().take(76) {
        if b.is_ascii_alphanumeric() || b == b'-' {
            key.push(b as char)
        } else {
            key.push_str(&format!("_{b:02x}"))
        }
    }
    if name.len() > 76 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        name.hash(&mut h);
        key.push_str(&format!("-{:016x}", h.finish()));
    }
    format!("{key}.md")
}

pub(super) fn trash(path: &Path) -> bool {
    let moved = Command::new("gio")
        .arg("trash")
        .arg(path)
        .status()
        .is_ok_and(|s| s.success());
    if !moved && local_trash(path).is_err() {
        return false;
    }
    for ext in ["name", "pin", "cursor"] {
        let _ = fs::remove_file(path.with_extension(ext));
    }
    true
}
// Some mounts do not support the desktop trash. Keep a recoverable copy
// on the same filesystem in a unique, private directory.
fn local_trash(path: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    use std::sync::atomic::{AtomicU64, Ordering};
    static TRASH_SEQ: AtomicU64 = AtomicU64::new(0);
    let parent = path.parent().ok_or(std::io::ErrorKind::InvalidInput)?;
    let name = path.file_name().ok_or(std::io::ErrorKind::InvalidInput)?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let seq = TRASH_SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = parent.join(format!(".lixeira-{stamp}-{seq}"));
    fs::DirBuilder::new().mode(0o700).create(&dir)?;
    fs::rename(path, dir.join(name))
}
pub(super) fn list(dir: &Path, current: &str) -> Vec<String> {
    let mut extra = Vec::new();
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("name") {
            continue;
        }
        if let Ok(label) = fs::read_to_string(&path) {
            if path.with_extension("md").is_file()
                && dir.join(filename(&label)).with_extension("name") == path
            {
                extra.push((!path.with_extension("pin").exists(), label));
            }
        }
    }
    extra.sort_by_key(|(regular, label)| (label != current, *regular, label.clone()));
    extra.into_iter().map(|(_, n)| n).collect()
}
#[test]
fn deleted_context_and_orphan_metadata_stay_out_of_list() {
    let dir = std::env::temp_dir().join(format!("okami-fumi-test-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    for name in ["Geral", "Projeto"] {
        let path = dir.join(filename(name));
        fs::write(&path, "rascunho de teste").unwrap();
        fs::write(path.with_extension("name"), name).unwrap();
    }
    assert_eq!(list(&dir, "Geral"), ["Geral", "Projeto"]);
    let path = dir.join(filename("Geral"));
    local_trash(&path).unwrap();
    assert_eq!(list(&dir, "Geral"), ["Projeto"]);
    fs::write(path.with_extension("name"), "Geral").unwrap();
    local_trash(&dir.join(filename("Projeto"))).unwrap();
    assert!(list(&dir, "Geral").is_empty());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn filename_blocks_traversal_and_empty() {
    for bad in ["", "   ", "../segredo", "/etc/passwd", "a\0b", ".."] {
        let out = filename(bad);
        assert!(out.ends_with(".md"));
        assert!(!out.starts_with('.'));
        assert!(!out.contains('/'));
        assert!(!out.contains(".."));
        assert!(!out.contains('\0'));
    }
}

#[test]
fn local_trash_preserves_uniqueness_for_homonymous_notes() {
    let dir = std::env::temp_dir().join(format!("okami-fumi-trash-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let note = dir.join(filename("Duplicada"));
    fs::write(&note, "primeira").unwrap();
    local_trash(&note).unwrap();
    fs::write(&note, "segunda").unwrap();
    local_trash(&note).unwrap();

    let mut bodies = Vec::new();
    for entry in fs::read_dir(&dir).unwrap().flatten() {
        let p = entry.path().join(filename("Duplicada"));
        if p.is_file() {
            bodies.push(fs::read_to_string(p).unwrap());
        }
    }
    bodies.sort();
    assert_eq!(bodies, vec!["primeira", "segunda"]);
    fs::remove_dir_all(dir).unwrap();
}
