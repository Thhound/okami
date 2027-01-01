use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{Read, Write};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering as AtomicOrdering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortColumn {
    Name,
    Size,
    Kind,
    Modified,
    Permissions,
    Owner,
    Extension,
    Created,
}

#[derive(Clone, Debug)]
pub struct FileEntry {
    pub path: PathBuf,
    pub name: String,
    pub is_dir: bool,
    pub is_symlink: bool,
    pub is_hidden: bool,
    pub size: u64,
    pub dir_items: Option<usize>,
    pub kind_label: String,
    pub icon: &'static str,
    pub extension: String,
    pub modified_secs: i64,
    pub created_secs: Option<i64>,
    pub mode: u32,
    pub owner_str: String,
}

#[derive(Clone, Debug)]
pub struct VisibleRow {
    pub entry: FileEntry,
    pub depth: usize,
    pub is_expanded: bool,
    pub parent_dir: PathBuf,
}

#[derive(Clone, Debug)]
pub struct TrashEntry {
    pub trash_name: String,
    pub display_name: String,
    pub original_path: PathBuf,
    pub deleted_at: String,
    pub deleted_sort_key: String,
    pub size: u64,
    pub is_dir: bool,
    pub icon: &'static str,
}

#[derive(Clone, Debug)]
pub struct RecentEntry {
    pub path: PathBuf,
    pub name: String,
    pub parent_display: String,
    pub size: u64,
    pub is_dir: bool,
    pub icon: &'static str,
    pub visited_secs: i64,
    pub visited_display: String,
}

fn user_group_tables() -> &'static (HashMap<u32, String>, HashMap<u32, String>) {
    static TABLES: OnceLock<(HashMap<u32, String>, HashMap<u32, String>)> = OnceLock::new();
    TABLES.get_or_init(|| {
        let mut users = HashMap::new();
        if let Ok(raw) = fs::read_to_string("/etc/passwd") {
            for line in raw.lines() {
                let mut parts = line.split(':');
                let Some(name) = parts.next() else { continue };
                let _ = parts.next();
                if let Some(uid_s) = parts.next() {
                    if let Ok(uid) = uid_s.parse::<u32>() {
                        users.insert(uid, name.to_string());
                    }
                }
            }
        }
        let mut groups = HashMap::new();
        if let Ok(raw) = fs::read_to_string("/etc/group") {
            for line in raw.lines() {
                let mut parts = line.split(':');
                let Some(name) = parts.next() else { continue };
                let _ = parts.next();
                if let Some(gid_s) = parts.next() {
                    if let Ok(gid) = gid_s.parse::<u32>() {
                        groups.insert(gid, name.to_string());
                    }
                }
            }
        }
        (users, groups)
    })
}

fn format_owner(uid: u32, gid: u32) -> String {
    let (users, groups) = user_group_tables();
    match (users.get(&uid), groups.get(&gid)) {
        (Some(u), Some(g)) if u == g => u.clone(),
        (Some(u), Some(g)) => format!("{u}:{g}"),
        (Some(u), None) => format!("{u}:{gid}"),
        (None, Some(g)) => format!("{uid}:{g}"),
        (None, None) if uid == gid => uid.to_string(),
        (None, None) => format!("{uid}:{gid}"),
    }
}

/// Zero-allocation case-insensitive comparison for ASCII strings, with Unicode fallback.
#[inline]
pub fn cmp_ci(a: &str, b: &str) -> Ordering {
    if a.is_ascii() && b.is_ascii() {
        let ab = a.as_bytes();
        let bb = b.as_bytes();
        let len = ab.len().min(bb.len());
        for i in 0..len {
            let ca = ab[i].to_ascii_lowercase();
            let cb = bb[i].to_ascii_lowercase();
            if ca != cb {
                return ca.cmp(&cb);
            }
        }
        ab.len().cmp(&bb.len())
    } else {
        a.to_lowercase().cmp(&b.to_lowercase())
    }
}

/// Zero-allocation case-insensitive substring check for ASCII haystack + pre-lowercased needle.
#[inline]
pub fn contains_ci(haystack: &str, needle_lower: &str, needle_is_ascii: bool) -> bool {
    if needle_lower.is_empty() {
        return true;
    }
    if needle_is_ascii && haystack.is_ascii() {
        let hb = haystack.as_bytes();
        let nb = needle_lower.as_bytes();
        if nb.len() > hb.len() {
            return false;
        }
        let first = nb[0];
        let limit = hb.len() - nb.len();
        for i in 0..=limit {
            if hb[i].to_ascii_lowercase() == first
                && hb[i + 1..i + nb.len()]
                    .iter()
                    .zip(&nb[1..])
                    .all(|(h, n)| h.to_ascii_lowercase() == *n)
            {
                return true;
            }
        }
        false
    } else {
        haystack.to_lowercase().contains(needle_lower)
    }
}

pub fn format_permissions(mode: u32, is_dir: bool, is_symlink: bool) -> String {
    let mut s = String::with_capacity(10);
    s.push(if is_symlink {
        'l'
    } else if is_dir {
        'd'
    } else {
        '-'
    });
    let bits = [
        (0o400, 'r'),
        (0o200, 'w'),
        (0o100, 'x'),
        (0o040, 'r'),
        (0o020, 'w'),
        (0o010, 'x'),
        (0o004, 'r'),
        (0o002, 'w'),
        (0o001, 'x'),
    ];
    for (mask, ch) in bits {
        s.push(if mode & mask != 0 { ch } else { '-' });
    }
    s
}

pub fn format_size(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    const TB: f64 = 1024.0 * 1024.0 * 1024.0 * 1024.0;
    let b = bytes as f64;
    if b >= TB {
        format!("{:.2} TB", b / TB)
    } else if b >= GB {
        format!("{:.1} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.0} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

pub fn format_timestamp(secs: i64) -> String {
    if secs <= 0 {
        return "—".into();
    }
    let t = secs as libc::time_t;
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    let res = unsafe { libc::localtime_r(&t, &mut tm) };
    if res.is_null() {
        return "—".into();
    }
    format!(
        "{:02}/{:02}/{:04} {:02}:{:02}",
        tm.tm_mday,
        tm.tm_mon + 1,
        tm.tm_year + 1900,
        tm.tm_hour,
        tm.tm_min
    )
}

pub fn classify_file(
    name: &str,
    is_dir: bool,
    is_symlink: bool,
    mode: u32,
) -> (&'static str, String) {
    if is_dir {
        if is_symlink {
            return ("󰉋", "Link de Pasta".into());
        }
        return ("󰉋", "Pasta".into());
    }
    let mut ext_buf = [0u8; 16];
    let ext_owned: String;
    let ext: &str = match Path::new(name).extension().and_then(|e| e.to_str()) {
        Some(raw) if raw.is_ascii() && raw.len() <= ext_buf.len() => {
            for (dst, b) in ext_buf.iter_mut().zip(raw.as_bytes()) {
                *dst = b.to_ascii_lowercase();
            }
            std::str::from_utf8(&ext_buf[..raw.len()]).unwrap_or("")
        }
        Some(raw) => {
            ext_owned = raw.to_lowercase();
            &ext_owned
        }
        None => match Path::new(name).extension() {
            Some(os) => {
                ext_owned = os.to_string_lossy().to_lowercase();
                &ext_owned
            }
            None => "",
        },
    };

    let pair: (&'static str, &str) = match ext {
        "png" => ("󰈟", "Imagem PNG"),
        "jpg" | "jpeg" => ("󰈟", "Imagem JPEG"),
        "webp" => ("󰈟", "Imagem WebP"),
        "gif" => ("󰈟", "Imagem GIF"),
        "svg" => ("󰜡", "Vetor SVG"),
        "bmp" | "ico" | "avif" | "tiff" => ("󰈟", "Imagem"),
        "mp4" => ("󰈫", "Vídeo MP4"),
        "mkv" => ("󰈫", "Vídeo MKV"),
        "webm" => ("󰈫", "Vídeo WebM"),
        "mov" | "avi" | "flv" => ("󰈫", "Vídeo"),
        "mp3" => ("󰈣", "Áudio MP3"),
        "flac" => ("󰈣", "Áudio FLAC"),
        "ogg" | "opus" | "wav" | "m4a" => ("󰈣", "Áudio"),
        "pdf" => ("󰈦", "Documento PDF"),
        "doc" | "docx" | "odt" => ("󰈬", "Documento Texto"),
        "xls" | "xlsx" | "ods" | "csv" => ("󰈛", "Planilha"),
        "ppt" | "pptx" | "odp" => ("󰈧", "Apresentação"),
        "md" | "markdown" => ("󰍔", "Markdown"),
        "txt" | "log" => ("󰈙", "Texto"),
        "rs" => ("󱘗", "Código Rust"),
        "py" => ("󰌠", "Script Python"),
        "lua" => ("󰢱", "Script Lua"),
        "js" | "mjs" | "cjs" => ("󰌞", "JavaScript"),
        "ts" | "tsx" => ("󰛦", "TypeScript"),
        "c" | "h" => ("󰙱", "Código C"),
        "cpp" | "cc" | "hpp" => ("󰙲", "Código C++"),
        "go" => ("󰟓", "Código Go"),
        "sh" | "bash" | "zsh" | "fish" => ("󰆍", "Script Shell"),
        "html" | "htm" => ("󰌝", "Página HTML"),
        "css" | "scss" => ("󰌜", "Folha CSS"),
        "json" | "jsonc" => ("󰘦", "JSON"),
        "toml" | "yaml" | "yml" | "ini" | "conf" | "cfg" => ("󰒓", "Configuração"),
        "xml" | "xbel" => ("󰗀", "XML"),
        "zip" | "tar" | "gz" | "xz" | "zst" | "bz2" | "7z" | "rar" => ("󰀼", "Compactado"),
        "iso" | "img" => ("󰗮", "Imagem de Disco"),
        "deb" | "rpm" | "pkg" | "appimage" | "flatpak" => ("󰏗", "Pacote"),
        "ttf" | "otf" | "woff" | "woff2" => ("󰛖", "Fonte"),
        "blend" => ("󰂫", "Projeto Blender"),
        "exe" | "msi" => ("󰨡", "Executável Win"),
        _ => {
            if mode & 0o111 != 0 {
                ("󰆍", "Executável")
            } else if is_symlink {
                ("󰌷", "Atalho Simbólico")
            } else if ext.is_empty() {
                ("󰈔", "Arquivo")
            } else {
                ("󰈔", "")
            }
        }
    };

    if pair.1.is_empty() {
        (pair.0, format!("Arquivo {}", ext.to_uppercase()))
    } else {
        (pair.0, pair.1.to_string())
    }
}

pub fn stat_entry(path: &Path) -> Option<FileEntry> {
    let lmeta = fs::symlink_metadata(path).ok()?;
    let is_symlink = lmeta.file_type().is_symlink();
    let meta = if is_symlink {
        fs::metadata(path).unwrap_or(lmeta.clone())
    } else {
        lmeta
    };
    let name = path
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string_lossy().into_owned());
    let is_dir = meta.is_dir();
    let is_hidden = name.starts_with('.');
    let size = if is_dir { 0 } else { meta.len() };

    let dir_items = if is_dir {
        // Fast non-recursive item count (capped for instant UI on huge folders)
        fs::read_dir(path).ok().map(|rd| rd.take(1001).count())
    } else {
        None
    };

    let mode = meta.permissions().mode();
    let (icon, kind_label) = classify_file(&name, is_dir, is_symlink, mode);
    let extension = if is_dir {
        String::new()
    } else {
        path.extension()
            .map(|e| format!(".{}", e.to_string_lossy()))
            .unwrap_or_default()
    };

    let modified_secs = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let created_secs = meta
        .created()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64);

    let owner_str = format_owner(meta.uid(), meta.gid());

    Some(FileEntry {
        path: path.to_path_buf(),
        name,
        is_dir,
        is_symlink,
        is_hidden,
        size,
        dir_items,
        kind_label,
        icon,
        extension,
        modified_secs,
        created_secs,
        mode,
        owner_str,
    })
}

pub fn read_dir_entries(
    dir: &Path,
    show_hidden: bool,
    sort_col: SortColumn,
    sort_desc: bool,
    folders_first: bool,
    dir_sizes: &HashMap<PathBuf, u64>,
) -> Result<Vec<FileEntry>, String> {
    let rd =
        fs::read_dir(dir).map_err(|e| format!("Não foi possível abrir {}: {e}", dir.display()))?;
    let mut entries = Vec::with_capacity(64);
    for item in rd {
        let item = item.map_err(|e| e.to_string())?;
        if !show_hidden && item.file_name().as_encoded_bytes().starts_with(b".") {
            continue;
        }
        let p = item.path();
        if let Some(entry) = stat_entry(&p) {
            if !show_hidden && entry.is_hidden {
                continue;
            }
            entries.push(entry);
        }
    }
    sort_entries(&mut entries, sort_col, sort_desc, folders_first, dir_sizes);
    Ok(entries)
}

pub fn sort_entries(
    entries: &mut [FileEntry],
    col: SortColumn,
    desc: bool,
    folders_first: bool,
    dir_sizes: &HashMap<PathBuf, u64>,
) {
    entries.sort_by(|a, b| {
        if folders_first && a.is_dir != b.is_dir {
            return if a.is_dir {
                Ordering::Less
            } else {
                Ordering::Greater
            };
        }
        let ord = match col {
            SortColumn::Name => cmp_ci(&a.name, &b.name),
            SortColumn::Size => {
                let sa = if a.is_dir {
                    dir_sizes
                        .get(&a.path)
                        .copied()
                        .unwrap_or_else(|| a.dir_items.unwrap_or(0) as u64)
                } else {
                    a.size
                };
                let sb = if b.is_dir {
                    dir_sizes
                        .get(&b.path)
                        .copied()
                        .unwrap_or_else(|| b.dir_items.unwrap_or(0) as u64)
                } else {
                    b.size
                };
                sa.cmp(&sb)
            }
            SortColumn::Kind => cmp_ci(&a.kind_label, &b.kind_label),
            SortColumn::Modified => a.modified_secs.cmp(&b.modified_secs),
            SortColumn::Permissions => (a.mode & 0o777).cmp(&(b.mode & 0o777)),
            SortColumn::Owner => a.owner_str.cmp(&b.owner_str),
            SortColumn::Extension => cmp_ci(&a.extension, &b.extension),
            SortColumn::Created => a
                .created_secs
                .unwrap_or(0)
                .cmp(&b.created_secs.unwrap_or(0)),
        };
        let ord = if desc { ord.reverse() } else { ord };
        ord.then_with(|| cmp_ci(&a.name, &b.name))
    });
}

/// Builds a flattened list of rows including inline-expanded subdirectories!
#[allow(clippy::too_many_arguments)]
pub fn build_tree_rows(
    root: &Path,
    expanded: &HashSet<PathBuf>,
    show_hidden: bool,
    sort_col: SortColumn,
    sort_desc: bool,
    folders_first: bool,
    filter: &str,
    dir_sizes: &HashMap<PathBuf, u64>,
) -> Result<Vec<VisibleRow>, String> {
    let mut out = Vec::new();
    let mut visited = HashSet::new();
    if let Ok(canon) = fs::canonicalize(root) {
        visited.insert(canon);
    }
    let query = filter.trim().to_lowercase();
    collect_recursive(
        root,
        0,
        expanded,
        &mut visited,
        show_hidden,
        sort_col,
        sort_desc,
        folders_first,
        &query,
        dir_sizes,
        &mut out,
    )?;
    Ok(out)
}

#[allow(clippy::too_many_arguments)]
fn collect_recursive(
    dir: &Path,
    depth: usize,
    expanded: &HashSet<PathBuf>,
    visited: &mut HashSet<PathBuf>,
    show_hidden: bool,
    sort_col: SortColumn,
    sort_desc: bool,
    folders_first: bool,
    query: &str,
    dir_sizes: &HashMap<PathBuf, u64>,
    out: &mut Vec<VisibleRow>,
) -> Result<(), String> {
    if depth > 14 {
        return Ok(());
    }
    let entries = read_dir_entries(
        dir,
        show_hidden,
        sort_col,
        sort_desc,
        folders_first,
        dir_sizes,
    )?;
    let query_ascii = query.is_ascii();
    for entry in entries {
        let is_exp = entry.is_dir && expanded.contains(&entry.path);
        let name_matches = contains_ci(&entry.name, query, query_ascii);

        if is_exp {
            let mut sub_rows = Vec::new();
            let can_descend = match fs::canonicalize(&entry.path) {
                Ok(c) => visited.insert(c),
                Err(_) => true,
            };
            if can_descend {
                let _ = collect_recursive(
                    &entry.path,
                    depth + 1,
                    expanded,
                    visited,
                    show_hidden,
                    sort_col,
                    sort_desc,
                    folders_first,
                    query,
                    dir_sizes,
                    &mut sub_rows,
                );
            }
            if name_matches || !sub_rows.is_empty() {
                out.push(VisibleRow {
                    entry,
                    depth,
                    is_expanded: true,
                    parent_dir: dir.to_path_buf(),
                });
                out.extend(sub_rows);
            }
        } else if name_matches {
            out.push(VisibleRow {
                entry,
                depth,
                is_expanded: false,
                parent_dir: dir.to_path_buf(),
            });
        }
    }
    Ok(())
}

/// Fast recursive directory size calculator (same-filesystem only, skips virtual/remote mounts).
pub fn compute_dir_size_fast(dir: &Path, max_entries: usize) -> Option<u64> {
    let s = dir.to_string_lossy();
    if s == "/proc"
        || s.starts_with("/proc/")
        || s == "/sys"
        || s.starts_with("/sys/")
        || s == "/dev"
        || s.starts_with("/dev/")
        || s.contains("/gvfs/")
    {
        return None;
    }
    let root_dev = fs::symlink_metadata(dir).ok()?.dev();
    let mut stack = vec![dir.to_path_buf()];
    let mut total: u64 = 0;
    let mut seen: usize = 0;

    while let Some(cur) = stack.pop() {
        let rd = fs::read_dir(&cur).ok()?;
        for item in rd {
            let item = item.ok()?;
            seen += 1;
            if seen > max_entries {
                return None;
            }
            let p = item.path();
            let meta = fs::symlink_metadata(&p).ok()?;
            if meta.dev() != root_dev {
                continue;
            }
            if meta.file_type().is_symlink() {
                continue;
            }
            if meta.is_dir() {
                stack.push(p);
            } else {
                total = total.saturating_add(meta.len());
            }
        }
    }
    Some(total)
}

pub fn is_previewable_image(path: &Path) -> bool {
    let Some(ext) = path.extension().map(|e| e.to_string_lossy().to_lowercase()) else {
        return false;
    };
    matches!(
        ext.as_str(),
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp" | "ico" | "avif" | "tif" | "tiff" | "svg"
    )
}

/// Instant header-only image dimension parser (PNG / GIF / JPEG / WebP) without full decode.
pub fn read_image_dimensions(path: &Path) -> Option<(u32, u32)> {
    use std::io::Read;
    let mut f = fs::File::open(path).ok()?;
    let mut buf = [0u8; 32768];
    let n = f.read(&mut buf).ok()?;
    let b = &buf[..n];

    // PNG: 8-byte sig + IHDR width/height at offsets 16..24
    if b.len() >= 24 && &b[0..8] == b"\x89PNG\r\n\x1a\n" {
        let w = u32::from_be_bytes([b[16], b[17], b[18], b[19]]);
        let h = u32::from_be_bytes([b[20], b[21], b[22], b[23]]);
        return Some((w, h));
    }
    // GIF: GIF87a / GIF89a width/height LE at 6..10
    if b.len() >= 10 && (&b[0..6] == b"GIF87a" || &b[0..6] == b"GIF89a") {
        let w = u16::from_le_bytes([b[6], b[7]]) as u32;
        let h = u16::from_le_bytes([b[8], b[9]]) as u32;
        return Some((w, h));
    }
    // WebP (VP8X / VP8 / VP8L)
    if b.len() >= 30 && &b[0..4] == b"RIFF" && &b[8..12] == b"WEBP" {
        if &b[12..16] == b"VP8X" {
            let w = 1 + (b[24] as u32 | ((b[25] as u32) << 8) | ((b[26] as u32) << 16));
            let h = 1 + (b[27] as u32 | ((b[28] as u32) << 8) | ((b[29] as u32) << 16));
            return Some((w, h));
        }
        if &b[12..16] == b"VP8 " && b[23..26] == [0x9d, 0x01, 0x2a] {
            let w = (u16::from_le_bytes([b[26], b[27]]) & 0x3fff) as u32;
            let h = (u16::from_le_bytes([b[28], b[29]]) & 0x3fff) as u32;
            return Some((w, h));
        }
        if &b[12..16] == b"VP8L" && b.len() >= 25 {
            let bits = u32::from_le_bytes([b[21], b[22], b[23], b[24]]);
            let w = (bits & 0x3fff) + 1;
            let h = ((bits >> 14) & 0x3fff) + 1;
            return Some((w, h));
        }
    }
    // JPEG: scan SOF0/SOF2 markers
    if b.len() >= 4 && b[0] == 0xff && b[1] == 0xd8 {
        let mut i = 2;
        while i + 9 < b.len() {
            if b[i] != 0xff {
                i += 1;
                continue;
            }
            let marker = b[i + 1];
            if matches!(marker, 0xc0 | 0xc1 | 0xc2 | 0xc3) {
                let h = u16::from_be_bytes([b[i + 5], b[i + 6]]) as u32;
                let w = u16::from_be_bytes([b[i + 7], b[i + 8]]) as u32;
                return Some((w, h));
            }
            if marker == 0xd9 || marker == 0xda {
                break;
            }
            let seg_len = u16::from_be_bytes([b[i + 2], b[i + 3]]) as usize;
            if seg_len < 2 {
                break;
            }
            i += 2 + seg_len;
        }
    }
    None
}

/// Immediately creates "Nova pasta" (or "Nova pasta 2", ...) and returns its PathBuf.
pub fn create_folder_immediate(dir: &Path) -> Result<PathBuf, String> {
    let mut name = "Nova pasta".to_string();
    let mut idx = 2u32;
    while dir.join(&name).exists() || fs::symlink_metadata(dir.join(&name)).is_ok() {
        name = format!("Nova pasta {idx}");
        idx += 1;
    }
    let target = dir.join(&name);
    fs::create_dir(&target).map_err(|e| format!("Erro ao criar pasta: {e}"))?;
    Ok(target)
}

// =============================================================================
// FILE OPERATIONS (Copy / Move / Trash / Delete / Create / Rename)
// =============================================================================

pub fn same_filesystem(src: &Path, dest_dir: &Path) -> bool {
    let Ok(ms) = fs::symlink_metadata(src) else {
        return false;
    };
    let Ok(md) = fs::metadata(dest_dir) else {
        return false;
    };
    ms.dev() == md.dev()
}

fn unique_dest_path(dest_dir: &Path, file_name: &str, suffix_label: &str) -> PathBuf {
    let candidate = dest_dir.join(file_name);
    if !candidate.exists() && fs::symlink_metadata(&candidate).is_err() {
        return candidate;
    }
    let p = Path::new(file_name);
    let stem = p
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| file_name.to_string());
    let ext = p
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();

    for n in 1..=999 {
        let name = if n == 1 {
            format!("{stem} ({suffix_label}){ext}")
        } else {
            format!("{stem} ({suffix_label} {n}){ext}")
        };
        let next = dest_dir.join(&name);
        if !next.exists() && fs::symlink_metadata(&next).is_err() {
            return next;
        }
    }
    dest_dir.join(format!("{stem}_copy{ext}"))
}

fn copy_recursive(src: &Path, dst: &Path) -> Result<(), String> {
    copy_recursive_streaming(src, dst, &TransferProgress::new("Cópia", true))
}

fn rename_new(src: &Path, dst: &Path) -> std::io::Result<()> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    let from = CString::new(src.as_os_str().as_bytes())?;
    let to = CString::new(dst.as_os_str().as_bytes())?;
    // Both strings remain live and NUL-terminated for the syscall.
    let rc = unsafe {
        libc::renameat2(
            libc::AT_FDCWD,
            from.as_ptr(),
            libc::AT_FDCWD,
            to.as_ptr(),
            libc::RENAME_NOREPLACE,
        )
    };
    if rc == 0 {
        Ok(())
    } else {
        Err(rename_failure(std::io::Error::last_os_error(), dst))
    }
}

fn rename_failure(error: std::io::Error, dst: &Path) -> std::io::Error {
    use std::io::{Error, ErrorKind};
    if !matches!(
        error.raw_os_error(),
        Some(libc::ENOSYS | libc::EOPNOTSUPP | libc::EINVAL)
    ) {
        return error;
    }
    // A lookup can clarify a conflict, never authorize a replacing rename.
    match fs::symlink_metadata(dst) {
        Ok(_) => Error::new(ErrorKind::AlreadyExists, "Destino ocupado"),
        Err(e) if e.kind() != ErrorKind::NotFound => e,
        Err(_) if error.raw_os_error() == Some(libc::EINVAL) => error,
        Err(_) => Error::new(
            ErrorKind::Unsupported,
            format!("Sistema de arquivos sem renomeação exclusiva segura: {error}"),
        ),
    }
}

fn next_stage_dir(dst: &Path) -> Result<PathBuf, String> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let pid = std::process::id();
    for _ in 0..1024 {
        let seq = NEXT.fetch_add(1, AtomicOrdering::Relaxed);
        let stage = dst.with_file_name(format!(".tana-{pid}-{seq}"));
        match fs::DirBuilder::new().mode(0o700).create(&stage) {
            Ok(()) => return Ok(stage),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => {
                return Err(format!(
                    "Erro ao preparar staging para {}: {e}",
                    dst.display()
                ));
            }
        }
    }
    Err(format!(
        "Não foi possível criar pasta de staging para {}",
        dst.display()
    ))
}

fn cleanup_stage(stage: &Path) -> std::io::Result<()> {
    if fs::remove_dir_all(stage).is_ok() {
        return Ok(());
    }
    let mut stack = vec![stage.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let handle = fs::File::options()
            .read(true)
            .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW)
            .open(&dir)?;
        handle.set_permissions(fs::Permissions::from_mode(0o700))?;
        for entry in fs::read_dir(&dir)? {
            let entry = entry?;
            if entry.file_type()?.is_dir() {
                stack.push(entry.path());
            }
        }
    }
    fs::remove_dir_all(stage)
}

fn finish_stage(stage: &Path, result: Result<(), String>) -> Result<(), String> {
    match (result, cleanup_stage(stage)) {
        (result, Ok(())) => result,
        (result, Err(e)) => Err(format!(
            "{}; falha ao limpar {}: {e}",
            result.err().unwrap_or_else(|| "Destino publicado".into()),
            stage.display()
        )),
    }
}

fn sync_directory(dir: &Path) -> std::io::Result<()> {
    fs::File::options()
        .read(true)
        .custom_flags(libc::O_DIRECTORY)
        .open(dir)?
        .sync_all()
}

const FNV1A_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
const FNV1A_PRIME: u64 = 0x0000_0100_0000_01b3;

#[inline]
fn fnv1a_update(mut hash: u64, bytes: &[u8]) -> u64 {
    for &b in bytes {
        hash ^= b as u64;
        hash = hash.wrapping_mul(FNV1A_PRIME);
    }
    hash
}

/// Preserva atime/mtime (sem seguir symlinks), adotado do núcleo do HoundFM.
fn preserve_times(path: &Path, meta: &fs::Metadata) {
    use std::os::unix::ffi::OsStrExt;
    let Ok(c_path) = std::ffi::CString::new(path.as_os_str().as_bytes()) else {
        return;
    };
    let times = [
        libc::timespec {
            tv_sec: meta.atime(),
            tv_nsec: meta.atime_nsec(),
        },
        libc::timespec {
            tv_sec: meta.mtime(),
            tv_nsec: meta.mtime_nsec(),
        },
    ];
    unsafe {
        libc::utimensat(
            libc::AT_FDCWD,
            c_path.as_ptr(),
            times.as_ptr(),
            libc::AT_SYMLINK_NOFOLLOW,
        );
    }
}

/// Calcula hash FNV-1a de 64 bits de um arquivo em streaming (cancelável).
pub fn hash_file_fnv1a(path: &Path, prog: &TransferProgress) -> Result<u64, String> {
    let mut file =
        fs::File::open(path).map_err(|e| format!("Erro ao verificar {}: {e}", path.display()))?;
    let mut hash = FNV1A_OFFSET_BASIS;
    let mut buf = [0u8; 64 * 1024];
    loop {
        if prog.is_cancelled() {
            return Err("Operação cancelada".into());
        }
        let n = file
            .read(&mut buf)
            .map_err(|e| format!("Erro ao ler {} na verificação: {e}", path.display()))?;
        if n == 0 {
            break;
        }
        hash = fnv1a_update(hash, &buf[..n]);
    }
    Ok(hash)
}

/// Verifica integridade bit-a-bit (tamanho + hash FNV-1a) do arquivo copiado no destino.
pub fn verify_file_integrity(
    dst: &Path,
    expected_bytes: u64,
    expected_hash: u64,
    prog: &TransferProgress,
) -> Result<(), String> {
    let meta = fs::symlink_metadata(dst)
        .map_err(|e| format!("Erro ao validar destino {}: {e}", dst.display()))?;
    if !meta.is_file() || meta.len() != expected_bytes {
        return Err(format!(
            "Falha na verificação de integridade (tamanho divergente) em {}",
            dst.display()
        ));
    }
    let actual_hash = hash_file_fnv1a(dst, prog)?;
    if actual_hash != expected_hash {
        return Err(format!(
            "Falha na verificação de integridade (hash divergente) em {}",
            dst.display()
        ));
    }
    Ok(())
}

struct CopiedRecord {
    src: PathBuf,
    dst: PathBuf,
    stamp: SourceStamp,
    content_hash: Option<u64>,
    symlink_target: Option<PathBuf>,
}

pub fn move_new(src: &Path, dst: &Path, progress: &TransferProgress) -> Result<(), String> {
    match rename_new(src, dst) {
        Ok(()) => return Ok(()),
        Err(e) if e.raw_os_error() == Some(libc::EXDEV) => {}
        Err(e) => return Err(format!("Erro ao mover {}: {e}", src.display())),
    }
    move_across_volumes(src, dst, progress, sync_directory)
}

fn move_across_volumes(
    src: &Path,
    dst: &Path,
    progress: &TransferProgress,
    sync_parent: impl FnOnce(&Path) -> std::io::Result<()>,
) -> Result<(), String> {
    // Publish only a complete, hash-verified copy. A failed transfer never deletes its source.
    let stage = next_stage_dir(dst)?;
    let tmp = stage.join("item");
    let mut copied: Vec<CopiedRecord> = Vec::new();
    let mut published = Vec::new();
    let result = copy_recorded(src, &tmp, progress, &mut Some(&mut copied)).and_then(|_| {
        for rec in &copied {
            if progress.is_cancelled() {
                return Err("Movimentação cancelada".into());
            }
            if !rec.stamp.matches(&rec.src) {
                return Err(format!(
                    "Origem alterada durante a cópia: {}",
                    rec.src.display()
                ));
            }
            let path = if rec.dst == tmp {
                dst.to_owned()
            } else {
                dst.join(rec.dst.strip_prefix(&tmp).map_err(|e| e.to_string())?)
            };
            published.push((
                path,
                SourceStamp::from(&fs::symlink_metadata(&rec.dst).map_err(|e| e.to_string())?),
            ));
            if rec.stamp.dir {
                sync_directory(&rec.dst)
                    .map_err(|e| format!("Falha ao sincronizar pasta temporária: {e}"))?;
            }
            if let Some(expected_hash) = rec.content_hash {
                verify_file_integrity(&rec.dst, rec.stamp.bytes, expected_hash, progress)?;
            } else if let Some(ref expected_target) = rec.symlink_target {
                let actual = fs::read_link(&rec.dst).map_err(|e| {
                    format!("Falha ao verificar symlink {}: {e}", rec.dst.display())
                })?;
                if &actual != expected_target {
                    return Err(format!(
                        "Falha na verificação de integridade (symlink divergente) em {}",
                        rec.dst.display()
                    ));
                }
            }
        }
        if progress.is_cancelled() {
            return Err("Movimentação cancelada".into());
        }
        rename_new(&tmp, dst).map_err(|e| e.to_string())
    });
    finish_stage(&stage, result)?;
    let parent = dst
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    sync_parent(parent).map_err(|e| {
        format!(
            "Destino publicado em {}, sincronização falhou. Origem preservada: {e}",
            dst.display()
        )
    })?;
    for (path, stamp) in published {
        if !stamp.matches(&path) {
            return Err(format!(
                "Destino publicado e depois alterado em {}. Origem preservada",
                path.display()
            ));
        }
    }
    remove_copied_sources(copied).map_err(|e| {
        format!(
            "Destino publicado em {}. Limpeza da origem incompleta: {e}",
            dst.display()
        )
    })
}

fn remove_copied_sources(copied: Vec<CopiedRecord>) -> Result<(), String> {
    // Never recursively erase a tree that may have gained new files during transfer.
    for rec in copied {
        let removal = if rec.stamp.dir {
            // Removing children changes directory size and timestamps.
            if !fs::symlink_metadata(&rec.src)
                .is_ok_and(|m| m.is_dir() && m.dev() == rec.stamp.dev && m.ino() == rec.stamp.ino)
            {
                return Err(format!("Pasta substituída: {}", rec.src.display()));
            }
            fs::remove_dir(&rec.src)
        } else if rec.stamp.matches(&rec.src) {
            fs::remove_file(&rec.src)
        } else {
            return Err(format!(
                "Cópia concluída, origem alterada: {}",
                rec.src.display()
            ));
        };
        removal.map_err(|e| {
            format!(
                "Cópia concluída, mas não foi possível remover {}: {e}",
                rec.src.display()
            )
        })?;
    }
    Ok(())
}

#[derive(PartialEq)]
struct SourceStamp {
    dev: u64,
    ino: u64,
    dir: bool,
    bytes: u64,
    change: (i64, i64),
}
impl SourceStamp {
    fn from(m: &fs::Metadata) -> Self {
        Self {
            dev: m.dev(),
            ino: m.ino(),
            dir: m.is_dir(),
            bytes: m.len(),
            change: (m.mtime(), m.mtime_nsec()),
        }
    }
    fn matches(&self, p: &Path) -> bool {
        fs::symlink_metadata(p).is_ok_and(|m| Self::from(&m) == *self)
    }
}

fn remove_item(path: &Path) -> std::io::Result<()> {
    if fs::symlink_metadata(path)?.is_dir() {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    }
}

// =============================================================================
// STREAMING TRANSFER PROGRESS + ARCHIVE EXTRACT / COMPRESS
// =============================================================================

#[derive(Debug)]
pub struct TransferProgress {
    pub title: Mutex<String>,
    pub current_item: Mutex<String>,
    pub bytes_done: AtomicU64,
    pub bytes_total: AtomicU64,
    pub files_done: AtomicU64,
    pub files_total: AtomicU64,
    pub indeterminate: AtomicBool,
    pub cancelled: AtomicBool,
    pub started_at: Instant,
}

impl TransferProgress {
    pub fn new(title: impl Into<String>, indeterminate: bool) -> Arc<Self> {
        Arc::new(Self {
            title: Mutex::new(title.into()),
            current_item: Mutex::new(String::new()),
            bytes_done: AtomicU64::new(0),
            bytes_total: AtomicU64::new(0),
            files_done: AtomicU64::new(0),
            files_total: AtomicU64::new(0),
            indeterminate: AtomicBool::new(indeterminate),
            cancelled: AtomicBool::new(false),
            started_at: Instant::now(),
        })
    }

    pub fn set_current(&self, name: &str) {
        if let Ok(mut g) = self.current_item.lock() {
            *g = name.to_string();
        }
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(AtomicOrdering::Relaxed)
    }

    pub fn cancel(&self) {
        self.cancelled.store(true, AtomicOrdering::Relaxed);
    }

    pub fn snapshot(&self) -> (String, String, u64, u64, u64, u64, bool, f64) {
        let title = self.title.lock().map(|g| g.clone()).unwrap_or_default();
        let cur = self
            .current_item
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default();
        let bd = self.bytes_done.load(AtomicOrdering::Relaxed);
        let bt = self.bytes_total.load(AtomicOrdering::Relaxed);
        let fd = self.files_done.load(AtomicOrdering::Relaxed);
        let ft = self.files_total.load(AtomicOrdering::Relaxed);
        let ind = self.indeterminate.load(AtomicOrdering::Relaxed);
        let elapsed = self.started_at.elapsed().as_secs_f64().max(0.05);
        (title, cur, bd, bt, fd, ft, ind, elapsed)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PartialError<T> {
    pub completed: Vec<T>,
    pub message: String,
}

impl<T> PartialError<T> {
    pub fn new(completed: Vec<T>, message: impl Into<String>) -> Self {
        Self {
            completed,
            message: message.into(),
        }
    }
}

impl<T> std::fmt::Display for PartialError<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UndoOp {
    Rename { from: PathBuf, to: PathBuf },
    Move(Vec<(PathBuf, PathBuf)>),
    Trash(Vec<String>),
    Created(Vec<PathBuf>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UndoOutcome {
    pub undone: usize,
    pub remaining: Option<UndoOp>,
    pub error: Option<String>,
}

pub fn execute_undo_op(op: UndoOp) -> UndoOutcome {
    let progress = TransferProgress::new("Desfazer", true);
    match op {
        UndoOp::Rename { from, to } => match move_new(&to, &from, &progress) {
            Ok(()) => UndoOutcome {
                undone: 1,
                remaining: None,
                error: None,
            },
            Err(e) => UndoOutcome {
                undone: 0,
                remaining: Some(UndoOp::Rename { from, to }),
                error: Some(e),
            },
        },
        UndoOp::Move(mut pairs) => {
            let mut undone = 0usize;
            while let Some((src, dst)) = pairs.pop() {
                if let Some(parent) = src.parent() {
                    if let Err(e) = fs::create_dir_all(parent) {
                        pairs.push((src, dst));
                        return UndoOutcome {
                            undone,
                            remaining: Some(UndoOp::Move(pairs)),
                            error: Some(e.to_string()),
                        };
                    }
                }
                if let Err(e) = move_new(&dst, &src, &progress) {
                    pairs.push((src, dst));
                    return UndoOutcome {
                        undone,
                        remaining: Some(UndoOp::Move(pairs)),
                        error: Some(e),
                    };
                }
                undone += 1;
            }
            UndoOutcome {
                undone,
                remaining: None,
                error: None,
            }
        }
        UndoOp::Trash(names) => {
            let mut undone = 0usize;
            for (idx, name) in names.iter().enumerate() {
                if let Err(e) = restore_one_from_trash(name, true) {
                    return UndoOutcome {
                        undone,
                        remaining: Some(UndoOp::Trash(names[idx..].to_vec())),
                        error: Some(e),
                    };
                }
                undone += 1;
            }
            UndoOutcome {
                undone,
                remaining: None,
                error: None,
            }
        }
        UndoOp::Created(paths) => match move_to_trash_tracked(&paths) {
            Ok(trashed) => UndoOutcome {
                undone: trashed.len(),
                remaining: None,
                error: None,
            },
            Err(err) => {
                let undone = err.completed.len();
                let remaining = if undone < paths.len() {
                    Some(UndoOp::Created(paths[undone..].to_vec()))
                } else {
                    None
                };
                UndoOutcome {
                    undone,
                    remaining,
                    error: Some(err.message),
                }
            }
        },
    }
}

pub fn measure_tree(paths: &[PathBuf], prog: &TransferProgress) -> Option<(u64, u64)> {
    let mut bytes = 0u64;
    let mut files = 0u64;
    let mut stack: Vec<PathBuf> = paths.to_vec();
    while let Some(p) = stack.pop() {
        if prog.is_cancelled() {
            return None;
        }
        let Ok(meta) = fs::symlink_metadata(&p) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            files += 1;
        } else if meta.is_dir() {
            if let Ok(rd) = fs::read_dir(&p) {
                for it in rd.flatten() {
                    if prog.is_cancelled() {
                        return None;
                    }
                    stack.push(it.path());
                }
            }
        } else {
            bytes = bytes.saturating_add(meta.len());
            files += 1;
        }
    }
    Some((bytes, files))
}

fn copy_file_streaming(src: &Path, dst: &Path, prog: &TransferProgress) -> Result<u64, String> {
    if prog.is_cancelled() {
        return Err("Operação cancelada".into());
    }
    let fname = src
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    prog.set_current(&fname);

    let mut reader = fs::File::options()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(src)
        .map_err(|e| format!("Erro ao abrir {}: {e}", src.display()))?;
    if !reader.metadata().map_err(|e| e.to_string())?.is_file() {
        return Err("Origem deixou de ser um arquivo regular".into());
    }
    let mut writer =
        fs::File::create_new(dst).map_err(|e| format!("Erro ao criar {}: {e}", dst.display()))?;

    let mut buf = vec![
        0u8;
        reader
            .metadata()
            .map_err(|e| e.to_string())?
            .len()
            .clamp(4096, 1024 * 1024) as usize
    ];
    let mut hash = FNV1A_OFFSET_BASIS;
    loop {
        if prog.is_cancelled() {
            // The caller owns the entire staging tree and reports cleanup errors.
            return Err("Operação cancelada".into());
        }
        let n = reader
            .read(&mut buf)
            .map_err(|e| format!("Erro ao ler {}: {e}", src.display()))?;
        if n == 0 {
            break;
        }
        hash = fnv1a_update(hash, &buf[..n]);
        writer
            .write_all(&buf[..n])
            .map_err(|e| format!("Erro ao gravar {}: {e}", dst.display()))?;
        prog.bytes_done.fetch_add(n as u64, AtomicOrdering::Relaxed);
    }
    writer
        .sync_all()
        .map_err(|e| format!("Falha ao gravar {}: {e}", dst.display()))?;
    let meta = reader.metadata().map_err(|e| e.to_string())?;
    if writer.metadata().map_err(|e| e.to_string())?.len() != meta.len() {
        return Err("Tamanho da cópia divergente".into());
    }
    drop(writer);
    fs::set_permissions(dst, meta.permissions()).map_err(|e| e.to_string())?;
    preserve_times(dst, &meta);
    prog.files_done.fetch_add(1, AtomicOrdering::Relaxed);
    Ok(hash)
}

fn copy_recursive_streaming(src: &Path, dst: &Path, prog: &TransferProgress) -> Result<(), String> {
    if prog.is_cancelled() {
        return Err("Operação cancelada".into());
    }
    let stage = next_stage_dir(dst)?;
    let tmp = stage.join("item");
    let result = copy_recorded(src, &tmp, prog, &mut None).and_then(|_| {
        if prog.is_cancelled() {
            return Err("Operação cancelada".into());
        }
        rename_new(&tmp, dst).map_err(|e| format!("Erro ao finalizar {}: {e}", dst.display()))
    });
    finish_stage(&stage, result)
}
fn copy_recorded(
    src: &Path,
    dst: &Path,
    prog: &TransferProgress,
    record: &mut Option<&mut Vec<CopiedRecord>>,
) -> Result<(), String> {
    if prog.is_cancelled() {
        return Err("Operação cancelada".into());
    }
    let lmeta =
        fs::symlink_metadata(src).map_err(|e| format!("Erro ao ler {}: {e}", src.display()))?;
    if lmeta.file_type().is_symlink() {
        let target = fs::read_link(src)
            .map_err(|e| format!("Erro ao ler symlink {}: {e}", src.display()))?;
        std::os::unix::fs::symlink(&target, dst)
            .map_err(|e| format!("Erro ao criar symlink {}: {e}", dst.display()))?;
        preserve_times(dst, &lmeta);
        prog.files_done.fetch_add(1, AtomicOrdering::Relaxed);
        if let Some(list) = record {
            list.push(CopiedRecord {
                src: src.to_owned(),
                dst: dst.to_owned(),
                stamp: SourceStamp::from(&lmeta),
                content_hash: None,
                symlink_target: Some(target),
            });
        }
        return Ok(());
    }
    if lmeta.is_dir() {
        fs::create_dir(dst).map_err(|e| format!("Erro ao criar pasta {}: {e}", dst.display()))?;
        let rd = fs::read_dir(src).map_err(|e| format!("Erro ao listar {}: {e}", src.display()))?;
        for item in rd {
            if prog.is_cancelled() {
                return Err("Operação cancelada".into());
            }
            let item = item.map_err(|e| format!("Erro ao listar {}: {e}", src.display()))?;
            let child_src = item.path();
            let child_dst = dst.join(item.file_name());
            copy_recorded(&child_src, &child_dst, prog, record)?;
        }
        fs::set_permissions(dst, lmeta.permissions()).map_err(|e| e.to_string())?;
        preserve_times(dst, &lmeta);
        if let Some(list) = record {
            list.push(CopiedRecord {
                src: src.to_owned(),
                dst: dst.to_owned(),
                stamp: SourceStamp::from(&lmeta),
                content_hash: None,
                symlink_target: None,
            });
        }
        return Ok(());
    }
    if !lmeta.is_file() {
        return Err(format!("Arquivo especial não suportado: {}", src.display()));
    }
    let content_hash = copy_file_streaming(src, dst, prog)?;
    if let Some(list) = record {
        list.push(CopiedRecord {
            src: src.to_owned(),
            dst: dst.to_owned(),
            stamp: SourceStamp::from(&lmeta),
            content_hash: Some(content_hash),
            symlink_target: None,
        });
    }
    Ok(())
}

pub fn copy_paths_tracked(
    sources: &[PathBuf],
    dest_dir: &Path,
    prog: &TransferProgress,
) -> Result<Vec<PathBuf>, PartialError<PathBuf>> {
    if !dest_dir.is_dir() {
        return Err(PartialError::new(
            Vec::new(),
            "Destino não é uma pasta válida",
        ));
    }
    let Some((total_bytes, total_files)) = measure_tree(sources, prog) else {
        return Err(PartialError::new(Vec::new(), "Cópia cancelada"));
    };
    prog.bytes_total.store(total_bytes, AtomicOrdering::Relaxed);
    prog.files_total.store(total_files, AtomicOrdering::Relaxed);
    prog.indeterminate.store(false, AtomicOrdering::Relaxed);

    let mut created = Vec::new();
    for src in sources {
        if prog.is_cancelled() {
            return Err(PartialError::new(created, "Cópia cancelada"));
        }
        if let (Ok(cs), Ok(cd)) = (fs::canonicalize(src), fs::canonicalize(dest_dir)) {
            if src.is_dir() && (cd == cs || cd.starts_with(&cs)) {
                return Err(PartialError::new(
                    created,
                    format!(
                        "Não é possível copiar {} dentro dela mesma",
                        src.file_name().unwrap_or_default().to_string_lossy()
                    ),
                ));
            }
        }
        let Some(fname) = src.file_name().map(|s| s.to_string_lossy().into_owned()) else {
            return Err(PartialError::new(created, "Nome de arquivo inválido"));
        };
        let dst = unique_dest_path(dest_dir, &fname, "cópia");
        if let Err(e) = copy_recursive_streaming(src, &dst, prog) {
            return Err(PartialError::new(created, e));
        }
        created.push(dst);
    }
    Ok(created)
}

pub fn move_paths_tracked(
    sources: &[PathBuf],
    dest_dir: &Path,
    prog: &TransferProgress,
) -> Result<Vec<(PathBuf, PathBuf)>, PartialError<(PathBuf, PathBuf)>> {
    if !dest_dir.is_dir() {
        return Err(PartialError::new(
            Vec::new(),
            "Destino não é uma pasta válida",
        ));
    }
    let cross_fs = sources.iter().any(|s| !same_filesystem(s, dest_dir));
    if cross_fs {
        let Some((total_bytes, total_files)) = measure_tree(sources, prog) else {
            return Err(PartialError::new(Vec::new(), "Movimentação cancelada"));
        };
        prog.bytes_total.store(total_bytes, AtomicOrdering::Relaxed);
        prog.files_total.store(total_files, AtomicOrdering::Relaxed);
        prog.indeterminate.store(false, AtomicOrdering::Relaxed);
    }

    let mut moved_pairs = Vec::new();
    for src in sources {
        if prog.is_cancelled() {
            return Err(PartialError::new(moved_pairs, "Movimentação cancelada"));
        }
        if src.parent() == Some(dest_dir) {
            continue;
        }
        if let (Ok(cs), Ok(cd)) = (fs::canonicalize(src), fs::canonicalize(dest_dir)) {
            if src.is_dir() && (cd == cs || cd.starts_with(&cs)) {
                return Err(PartialError::new(
                    moved_pairs,
                    format!(
                        "Não é possível mover {} para dentro dela mesma",
                        src.file_name().unwrap_or_default().to_string_lossy()
                    ),
                ));
            }
        }
        let Some(fname) = src.file_name().map(|s| s.to_string_lossy().into_owned()) else {
            return Err(PartialError::new(moved_pairs, "Nome de arquivo inválido"));
        };
        let dst = unique_dest_path(dest_dir, &fname, "movido");

        if let Err(e) = move_new(src, &dst, prog) {
            return Err(PartialError::new(moved_pairs, e));
        }
        moved_pairs.push((src.clone(), dst));
    }
    Ok(moved_pairs)
}

pub fn is_archive_file(path: &Path) -> bool {
    let low = path
        .file_name()
        .map(|s| s.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    for suffix in [
        ".tar.gz", ".tar.xz", ".tar.zst", ".tar.bz2", ".tgz", ".txz", ".tzst", ".tbz2", ".tar",
        ".zip", ".7z", ".rar",
    ] {
        if low.ends_with(suffix) {
            return true;
        }
    }
    false
}

pub fn archive_stem(path: &Path) -> String {
    let name = path
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "extraido".into());
    let low = name.to_lowercase();
    for suffix in [
        ".tar.gz", ".tar.xz", ".tar.zst", ".tar.bz2", ".tgz", ".txz", ".tzst", ".tbz2", ".tar",
        ".zip", ".7z", ".rar",
    ] {
        if low.ends_with(suffix) && name.len() > suffix.len() {
            return name[..name.len() - suffix.len()].to_string();
        }
    }
    name
}

pub fn extract_archive(
    archive: &Path,
    dest_dir: &Path,
    into_subfolder: bool,
) -> Result<PathBuf, String> {
    let target_dir = if into_subfolder {
        let stem = archive_stem(archive);
        let dir = unique_dest_path(dest_dir, &stem, "extraído");
        fs::create_dir_all(&dir).map_err(|e| format!("Erro ao criar pasta destino: {e}"))?;
        dir
    } else {
        dest_dir.to_path_buf()
    };

    let low = archive
        .file_name()
        .map(|s| s.to_string_lossy().to_lowercase())
        .unwrap_or_default();

    let out = if low.ends_with(".7z") {
        Command::new("7z")
            .args([
                "x",
                "-y",
                &format!("-o{}", target_dir.to_string_lossy()),
                &archive.to_string_lossy(),
            ])
            .output()
            .map_err(|e| format!("Falha ao executar 7z: {e}"))?
    } else if low.ends_with(".rar") {
        Command::new("unrar")
            .args([
                "x",
                "-o+",
                &archive.to_string_lossy(),
                &format!("{}/", target_dir.to_string_lossy()),
            ])
            .output()
            .map_err(|e| format!("Falha ao executar unrar: {e}"))?
    } else {
        // bsdtar handles .zip, .tar, .tar.gz, .tar.xz, .tar.zst, .tar.bz2 cleanly!
        Command::new("bsdtar")
            .args([
                "-xf",
                &archive.to_string_lossy(),
                "-C",
                &target_dir.to_string_lossy(),
            ])
            .output()
            .map_err(|e| format!("Falha ao executar bsdtar: {e}"))?
    };

    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(if err.is_empty() {
            "Falha ao extrair arquivo compactado".into()
        } else {
            err
        });
    }
    Ok(target_dir)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArchiveFormat {
    Zip,
    TarZst,
}

pub fn compress_paths(
    sources: &[PathBuf],
    dest_dir: &Path,
    format: ArchiveFormat,
) -> Result<PathBuf, String> {
    if sources.is_empty() {
        return Err("Nenhum item selecionado para compactar".into());
    }
    let ext = match format {
        ArchiveFormat::Zip => ".zip",
        ArchiveFormat::TarZst => ".tar.zst",
    };
    let base_name = if sources.len() == 1 {
        let s = sources[0]
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "arquivo".into());
        format!("{s}{ext}")
    } else {
        format!("compactado{ext}")
    };
    let out_path = unique_dest_path(dest_dir, &base_name, "novo");

    let mut base_dir = sources[0].parent().ok_or("Seleção inválida")?;
    while !sources
        .iter()
        .all(|p| p.starts_with(base_dir) && p != base_dir)
    {
        base_dir = base_dir.parent().ok_or("Seleção sem pasta comum")?;
    }
    let rel_names = sources
        .iter()
        .map(|p| p.strip_prefix(base_dir).map_err(|e| e.to_string()))
        .collect::<Result<Vec<_>, _>>()?;
    let out = match format {
        ArchiveFormat::Zip => {
            let mut cmd = Command::new("bsdtar");
            cmd.args([
                "-a",
                "-cf",
                &out_path.to_string_lossy(),
                "-C",
                &base_dir.to_string_lossy(),
            ]);
            cmd.arg("--");
            for r in &rel_names {
                cmd.arg(r);
            }
            cmd.output()
                .map_err(|e| format!("Falha ao compactar .zip: {e}"))?
        }
        ArchiveFormat::TarZst => {
            let mut cmd = Command::new("tar");
            cmd.args([
                "--zstd",
                "-cf",
                &out_path.to_string_lossy(),
                "-C",
                &base_dir.to_string_lossy(),
            ]);
            cmd.arg("--");
            for r in &rel_names {
                cmd.arg(r);
            }
            cmd.output()
                .map_err(|e| format!("Falha ao compactar .tar.zst: {e}"))?
        }
    };

    if !out.status.success() {
        let _ = fs::remove_file(&out_path);
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(if err.is_empty() {
            "Erro ao compactar arquivos".into()
        } else {
            err
        });
    }
    Ok(out_path)
}

pub fn format_eta(secs: f64) -> String {
    let s = secs.round().max(0.0) as u64;
    if s >= 3600 {
        format!("{}h {:02}m", s / 3600, (s % 3600) / 60)
    } else if s >= 60 {
        format!("{}m {:02}s", s / 60, s % 60)
    } else {
        format!("{s}s")
    }
}

pub fn delete_permanently(paths: &[PathBuf]) -> Result<usize, String> {
    let mut count = 0;
    for p in paths {
        let lmeta =
            fs::symlink_metadata(p).map_err(|e| format!("Erro ao acessar {}: {e}", p.display()))?;
        if lmeta.is_dir() && !lmeta.file_type().is_symlink() {
            fs::remove_dir_all(p)
                .map_err(|e| format!("Erro ao excluir pasta {}: {e}", p.display()))?;
        } else {
            fs::remove_file(p).map_err(|e| format!("Erro ao excluir {}: {e}", p.display()))?;
        }
        count += 1;
    }
    Ok(count)
}

pub fn create_empty_file(dir: &Path, name: &str) -> Result<PathBuf, String> {
    let clean = name.trim();
    if clean.is_empty() || clean.contains('/') || clean == "." || clean == ".." {
        return Err("Nome de arquivo inválido".into());
    }
    let target = dir.join(clean);
    if fs::symlink_metadata(&target).is_ok() {
        return Err(format!("'{clean}' já existe"));
    }
    fs::File::create_new(&target).map_err(|e| {
        if e.kind() == std::io::ErrorKind::AlreadyExists {
            format!("'{clean}' já existe")
        } else {
            format!("Erro ao criar arquivo: {e}")
        }
    })?;
    Ok(target)
}

pub fn rename_item(src: &Path, new_name: &str) -> Result<PathBuf, String> {
    let clean = new_name.trim();
    if clean.is_empty() || clean.contains('/') {
        return Err("Novo nome inválido".into());
    }
    let Some(parent) = src.parent() else {
        return Err("Não é possível renomear a raiz".into());
    };
    let dst = parent.join(clean);
    if dst == src {
        return Ok(dst);
    }
    if dst.exists() || fs::symlink_metadata(&dst).is_ok() {
        return Err(format!("Já existe um item chamado '{clean}'"));
    }
    rename_new(src, &dst).map_err(|e| format!("Erro ao renomear: {e}"))?;
    Ok(dst)
}

// =============================================================================
// FREEDESKTOP TRASH (~/.local/share/Trash)
// =============================================================================

pub fn trash_root() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/".into());
    PathBuf::from(home).join(".local/share/Trash")
}

pub fn trash_count() -> usize {
    fs::read_dir(trash_root().join("files"))
        .map(|rd| rd.flatten().count())
        .unwrap_or(0)
}

pub fn move_to_trash_tracked(paths: &[PathBuf]) -> Result<Vec<String>, PartialError<String>> {
    let files_dir = trash_root().join("files");
    let info_dir = trash_root().join("info");
    if let Err(e) = fs::create_dir_all(&files_dir) {
        return Err(PartialError::new(
            Vec::new(),
            format!("Erro ao acessar Lixeira: {e}"),
        ));
    }
    if let Err(e) = fs::create_dir_all(&info_dir) {
        return Err(PartialError::new(
            Vec::new(),
            format!("Erro ao acessar Lixeira: {e}"),
        ));
    }

    let now_iso = current_iso_datetime();
    let mut trashed = Vec::new();

    for src in paths {
        let Some(base_name) = src.file_name().map(|s| s.to_string_lossy().into_owned()) else {
            return Err(PartialError::new(trashed, "Item inválido para lixeira"));
        };

        let mut trash_name = base_name.clone();
        let mut idx = 2u32;
        while fs::symlink_metadata(files_dir.join(&trash_name)).is_ok()
            || fs::symlink_metadata(info_dir.join(format!("{trash_name}.trashinfo"))).is_ok()
        {
            let p = Path::new(&base_name);
            let stem = p
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| base_name.clone());
            let ext = p
                .extension()
                .map(|e| format!(".{}", e.to_string_lossy()))
                .unwrap_or_default();
            trash_name = format!("{stem}.{idx}{ext}");
            idx += 1;
        }

        let info_path = info_dir.join(format!("{trash_name}.trashinfo"));
        let dst_file = files_dir.join(&trash_name);
        let absolute = std::path::absolute(src)
            .map_err(|e| PartialError::new(trashed.clone(), e.to_string()))?;
        let encoded = encode_path_bytes(absolute.as_os_str().as_bytes());
        let info_body = format!("[Trash Info]\nPath={encoded}\nDeletionDate={now_iso}\n");
        let mut info = match fs::File::create_new(&info_path) {
            Ok(file) => file,
            Err(e) => {
                return Err(PartialError::new(
                    trashed,
                    format!("Erro ao criar metadado da lixeira: {e}"),
                ));
            }
        };
        if let Err(e) = info
            .write_all(info_body.as_bytes())
            .and_then(|_| info.sync_all())
            .and_then(|_| sync_directory(&info_dir))
        {
            let mut message = format!("Erro ao gravar metadado da lixeira: {e}");
            if let Err(cleanup) = fs::remove_file(&info_path) {
                message.push_str(&format!("; erro ao limpar metadados: {cleanup}"));
            }
            return Err(PartialError::new(trashed, message));
        }

        let progress = TransferProgress::new("Lixeira", true);
        if let Err(e) = move_new(src, &dst_file, &progress) {
            if fs::symlink_metadata(&dst_file)
                .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
            {
                if let Err(cleanup) = fs::remove_file(&info_path) {
                    return Err(PartialError::new(
                        trashed,
                        format!("{e}. Falha ao limpar metadados: {cleanup}"),
                    ));
                }
            }
            return Err(PartialError::new(trashed, e));
        }
        trashed.push(trash_name);
    }
    Ok(trashed)
}

pub fn list_trash_entries() -> Vec<TrashEntry> {
    let files_dir = trash_root().join("files");
    let info_dir = trash_root().join("info");
    let Ok(rd) = fs::read_dir(&files_dir) else {
        return Vec::new();
    };
    let mut entries = Vec::new();

    for item in rd.flatten() {
        let trash_name = item.file_name().to_string_lossy().into_owned();
        let file_path = item.path();
        let info_path = info_dir.join(format!("{trash_name}.trashinfo"));

        let mut original_path = PathBuf::from(&trash_name);
        let mut deleted_raw = String::new();
        if let Ok(raw) = fs::read_to_string(&info_path) {
            for line in raw.lines() {
                if let Some(p) = line.strip_prefix("Path=") {
                    original_path = decode_path(p.trim());
                } else if let Some(d) = line.strip_prefix("DeletionDate=") {
                    deleted_raw = d.trim().to_string();
                }
            }
        }

        let display_name = original_path
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| trash_name.clone());

        let meta = fs::symlink_metadata(&file_path).ok();
        let is_dir = meta.as_ref().is_some_and(|m| m.is_dir());
        let is_symlink = meta.as_ref().is_some_and(|m| m.file_type().is_symlink());
        let mode = meta.as_ref().map(|m| m.permissions().mode()).unwrap_or(0);
        let size = if is_dir {
            0
        } else {
            meta.as_ref().map(|m| m.len()).unwrap_or(0)
        };
        let (icon, _kind_label) = classify_file(&display_name, is_dir, is_symlink, mode);
        let deleted_at = format_iso_date_br(&deleted_raw);

        entries.push(TrashEntry {
            trash_name,
            display_name,
            original_path,
            deleted_at,
            deleted_sort_key: deleted_raw,
            size,
            is_dir,
            icon,
        });
    }

    entries.sort_by(|a, b| b.deleted_sort_key.cmp(&a.deleted_sort_key));
    entries
}

fn restore_one_from_trash(name: &str, exact: bool) -> Result<(), String> {
    let files_dir = trash_root().join("files");
    let info_dir = trash_root().join("info");
    let src = files_dir.join(name);
    let info = info_dir.join(format!("{name}.trashinfo"));
    let mut orig = PathBuf::new();
    if let Ok(raw) = fs::read_to_string(&info) {
        for line in raw.lines() {
            if let Some(p) = line.strip_prefix("Path=") {
                let dec = decode_path(p.trim());
                if dec.is_absolute() {
                    orig = dec;
                }
            }
        }
    }
    if !orig.is_absolute() || orig.file_name().is_none() {
        return Err(format!("Local original indisponível: {name}"));
    }
    if let Some(parent) = orig.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Erro ao criar pasta destino: {e}"))?;
        let fname = orig
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| name.to_string());
        let dst = if exact
            || fs::symlink_metadata(&orig).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
        {
            orig.clone()
        } else {
            unique_dest_path(parent, &fname, "restaurado")
        };
        move_new(&src, &dst, &TransferProgress::new("Restaurar", true))?;
        fs::remove_file(&info)
            .map_err(|e| format!("Restaurado, mas falhou ao limpar metadados: {e}"))?;
        Ok(())
    } else {
        Err(format!("Local original indisponível: {name}"))
    }
}

pub fn restore_from_trash(trash_names: &[String]) -> Result<usize, String> {
    let mut count = 0;
    for name in trash_names {
        restore_one_from_trash(name, false)?;
        count += 1;
    }
    Ok(count)
}

pub fn delete_from_trash(trash_names: &[String]) -> Result<usize, String> {
    let files_dir = trash_root().join("files");
    let info_dir = trash_root().join("info");
    let mut count = 0;
    for name in trash_names {
        let f = files_dir.join(name);
        let i = info_dir.join(format!("{name}.trashinfo"));
        remove_item(&f).map_err(|e| format!("Erro ao excluir {}: {e}", f.display()))?;
        if let Err(e) = fs::remove_file(&i) {
            if e.kind() != std::io::ErrorKind::NotFound {
                return Err(e.to_string());
            }
        }
        count += 1;
    }
    Ok(count)
}

pub fn empty_trash() -> Result<usize, String> {
    let files = trash_root().join("files");
    let rd = match fs::read_dir(files) {
        Ok(rd) => rd,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(0),
        Err(e) => return Err(e.to_string()),
    };
    let names = rd
        .map(|item| {
            item.map_err(|e| e.to_string())?
                .file_name()
                .into_string()
                .map_err(|_| "Nome inválido na Lixeira".to_string())
        })
        .collect::<Result<Vec<_>, _>>()?;
    delete_from_trash(&names)
}

// =============================================================================
// FREEDESKTOP RECENTLY USED (~/.local/share/recently-used.xbel)
// =============================================================================

pub fn list_recent_entries(extra_recent: &[(PathBuf, i64)]) -> Vec<RecentEntry> {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/".into());
    let xbel_path = PathBuf::from(&home).join(".local/share/recently-used.xbel");
    let mut by_path: HashMap<PathBuf, i64> = HashMap::new();

    for (p, ts) in extra_recent {
        if p.exists() {
            by_path.insert(p.clone(), *ts);
        }
    }

    if let Ok(raw) = fs::read_to_string(&xbel_path) {
        for chunk in raw.split("<bookmark ").skip(1) {
            let header = chunk.split('>').next().unwrap_or("");
            let Some(href) = extract_xml_attr(header, "href") else {
                continue;
            };
            let Some(file_part) = href.strip_prefix("file://") else {
                continue;
            };
            let decoded = url_decode(file_part);
            let pb = PathBuf::from(&decoded);
            if !pb.exists() {
                continue;
            }
            let ts_str = extract_xml_attr(header, "visited")
                .or_else(|| extract_xml_attr(header, "modified"))
                .or_else(|| extract_xml_attr(header, "added"))
                .unwrap_or_default();
            let secs = parse_iso_utc_approx(&ts_str);
            by_path
                .entry(pb)
                .and_modify(|e| {
                    if secs > *e {
                        *e = secs;
                    }
                })
                .or_insert(secs);
        }
    }

    let mut out = Vec::new();
    for (path, visited_secs) in by_path {
        let Some(entry) = stat_entry(&path) else {
            continue;
        };
        let parent_display = path
            .parent()
            .map(|p| shorten_home(p, &home))
            .unwrap_or_else(|| "/".into());
        let visited_display = if visited_secs > 0 {
            format_timestamp(visited_secs)
        } else {
            format_timestamp(entry.modified_secs)
        };
        let sort_secs = if visited_secs > 0 {
            visited_secs
        } else {
            entry.modified_secs
        };
        out.push(RecentEntry {
            path,
            name: entry.name,
            parent_display,
            size: entry.size,
            is_dir: entry.is_dir,
            icon: entry.icon,
            visited_secs: sort_secs,
            visited_display,
        });
    }

    out.sort_by(|a, b| b.visited_secs.cmp(&a.visited_secs));
    out.truncate(200);
    out
}

pub fn shorten_home(path: &Path, home: &str) -> String {
    let s = path.to_string_lossy();
    if s == home {
        "~".into()
    } else if let Some(rest) = s.strip_prefix(home) {
        if rest.starts_with('/') {
            format!("~{rest}")
        } else {
            s.into_owned()
        }
    } else {
        s.into_owned()
    }
}

pub fn now_unix_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

// =============================================================================
// DESKTOP INTEGRATION (xdg-open, auto-detected terminal, Wayland/X11 clipboard)
// =============================================================================

pub fn open_with_default_app(path: &Path) -> Result<(), String> {
    Command::new("xdg-open")
        .arg(path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("Falha ao abrir arquivo: {e}"))?;
    Ok(())
}

pub fn open_terminal_in(dir: &Path) -> Result<(), String> {
    let dir_str = dir.to_string_lossy().into_owned();

    // 1. Respect $TERMINAL if set
    if let Ok(term) = std::env::var("TERMINAL") {
        let t = term.trim();
        if !t.is_empty() {
            if Command::new(t)
                .current_dir(dir)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .is_ok()
            {
                return Ok(());
            }
        }
    }

    // 2. Try common Linux terminals in order
    let candidates: &[(&str, &[&str])] = &[
        ("kitty", &["--directory", &dir_str]),
        ("alacritty", &["--working-directory", &dir_str]),
        ("foot", &["-D", &dir_str]),
        ("ghostty", &["--working-directory", &dir_str]),
        ("wezterm", &["start", "--cwd", &dir_str]),
        ("konsole", &["--workdir", &dir_str]),
        ("gnome-terminal", &["--working-directory", &dir_str]),
        ("xfce4-terminal", &["--working-directory", &dir_str]),
        ("tilix", &["--working-directory", &dir_str]),
        ("xterm", &[]),
    ];

    for (bin, args) in candidates {
        let mut cmd = Command::new(bin);
        cmd.args(*args)
            .current_dir(dir)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        if cmd.spawn().is_ok() {
            return Ok(());
        }
    }
    Err("Nenhum emulador de terminal encontrado ($TERMINAL, kitty, alacritty, foot, etc.)".into())
}

pub fn open_ssh_in_terminal(user: &str, host: &str, port: u16) -> Result<(), String> {
    let target = if user.trim().is_empty() {
        host.trim().to_string()
    } else {
        format!("{}@{}", user.trim(), host.trim())
    };
    let port_str = port.to_string();
    let mut ssh_args: Vec<&str> = vec!["ssh"];
    if port != 0 && port != 22 {
        ssh_args.push("-p");
        ssh_args.push(&port_str);
    }
    ssh_args.push(&target);

    if let Ok(term) = std::env::var("TERMINAL") {
        let t = term.trim();
        if !t.is_empty() {
            let mut cmd = Command::new(t);
            cmd.arg("-e")
                .args(&ssh_args)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            if cmd.spawn().is_ok() {
                return Ok(());
            }
        }
    }

    let candidates: &[(&str, &[&str])] = &[
        ("kitty", &["-e"]),
        ("alacritty", &["-e"]),
        ("foot", &[]),
        ("ghostty", &["-e"]),
        ("wezterm", &["start", "--"]),
        ("konsole", &["-e"]),
        ("gnome-terminal", &["--"]),
        ("xterm", &["-e"]),
    ];

    for (bin, prefix) in candidates {
        let mut cmd = Command::new(bin);
        cmd.args(*prefix)
            .args(&ssh_args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        if cmd.spawn().is_ok() {
            return Ok(());
        }
    }
    Err("Nenhum emulador de terminal encontrado para abrir SSH".into())
}

fn pipe_to_cmd(bin: &str, args: &[&str], data: &[u8]) -> bool {
    let Ok(mut child) = Command::new(bin)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        return false;
    };
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(data);
    }
    child.wait().is_ok_and(|s| s.success())
}

pub fn copy_text_to_clipboard(text: &str) {
    let bytes = text.as_bytes();
    if std::env::var_os("WAYLAND_DISPLAY").is_some() && pipe_to_cmd("wl-copy", &[], bytes) {
        return;
    }
    if pipe_to_cmd("xclip", &["-selection", "clipboard"], bytes) {
        return;
    }
    let _ = pipe_to_cmd("xsel", &["--clipboard", "--input"], bytes);
}

pub fn copy_uris_to_clipboard(paths: &[PathBuf]) {
    let mut body = String::new();
    for p in paths {
        body.push_str("file://");
        body.push_str(&url_encode_path(&p.to_string_lossy()));
        body.push_str("\r\n");
    }
    let bytes = body.as_bytes();
    if std::env::var_os("WAYLAND_DISPLAY").is_some()
        && pipe_to_cmd("wl-copy", &["-t", "text/uri-list"], bytes)
    {
        return;
    }
    let _ = pipe_to_cmd(
        "xclip",
        &["-selection", "clipboard", "-t", "text/uri-list"],
        bytes,
    );
}

// =============================================================================
// RECURSIVE SEARCH & SPACEBAR QUICK LOOK PREVIEW
// =============================================================================

#[path = "search.rs"]
mod search;
pub use search::search_recursive_dir;

#[derive(Clone, Debug)]
pub enum QuickLookKind {
    Image {
        dims: Option<(u32, u32)>,
    },
    Text {
        content: String,
        line_count: usize,
        truncated: bool,
    },
    Directory {
        item_count: usize,
        size_bytes: Option<u64>,
        sample_items: Vec<String>,
    },
    Info {
        summary: String,
    },
}

#[derive(Clone, Debug)]
pub struct QuickLookPreview {
    pub path: PathBuf,
    pub name: String,
    pub kind_label: String,
    pub size_str: String,
    pub modified_str: String,
    pub perms_str: String,
    pub body: QuickLookKind,
}

pub fn build_quick_look(path: &Path) -> Option<QuickLookPreview> {
    let entry = stat_entry(path)?;
    let size_str = if entry.is_dir {
        entry
            .dir_items
            .map(|n| format!("{n} itens"))
            .unwrap_or_else(|| "Pasta".into())
    } else {
        format_size(entry.size)
    };
    let modified_str = format_timestamp(entry.modified_secs);
    let perms_str = format_permissions(entry.mode, entry.is_dir, entry.is_symlink);

    let body = if entry.is_dir {
        let mut sample = Vec::new();
        let mut total = 0usize;
        if let Ok(rd) = fs::read_dir(path) {
            for e in rd.flatten() {
                total += 1;
                if sample.len() < 40 {
                    let prefix = if e.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                        "󰉋 "
                    } else {
                        "󰈔 "
                    };
                    sample.push(format!("{prefix}{}", e.file_name().to_string_lossy()));
                }
            }
        }
        sample.sort();
        let sz = compute_dir_size_fast(path, 15_000);
        QuickLookKind::Directory {
            item_count: total,
            size_bytes: sz,
            sample_items: sample,
        }
    } else if is_previewable_image(path) {
        QuickLookKind::Image {
            dims: read_image_dimensions(path),
        }
    } else {
        let ext = path
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        let is_media = matches!(
            ext.as_str(),
            "mp4" | "mkv" | "webm" | "avi" | "mov" | "mp3" | "flac" | "ogg" | "wav" | "m4a"
        );
        if is_media {
            let probe = Command::new("ffprobe")
                .args([
                    "-v",
                    "error",
                    "-show_entries",
                    "format=duration,bit_rate,format_long_name:stream=codec_type,codec_name,width,height,r_frame_rate,sample_rate",
                    "-of",
                    "default=noprint_wrappers=1",
                ])
                .arg(path)
                .output()
                .ok()
                .filter(|o| o.status.success())
                .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
                .unwrap_or_default();
            let summary = if probe.is_empty() {
                format!("Mídia ({}) · {}", entry.kind_label, size_str)
            } else {
                probe
            };
            QuickLookKind::Info { summary }
        } else {
            // Try reading up to 32 KiB as UTF-8 text
            let maybe_text = fs::File::open(path).ok().and_then(|mut f| {
                use std::io::Read;
                let mut buf = vec![0u8; 32 * 1024];
                let n = f.read(&mut buf).ok()?;
                buf.truncate(n);
                if buf.contains(&0) {
                    return None;
                }
                let s = String::from_utf8(buf).ok()?;
                let truncated_bytes = entry.size > 32 * 1024;
                let lines: Vec<&str> = s.lines().collect();
                let line_count = lines.len();
                let truncated_lines = line_count > 120;
                let shown = lines.into_iter().take(120).collect::<Vec<_>>().join("\n");
                Some((shown, line_count, truncated_bytes || truncated_lines))
            });

            if let Some((content, line_count, truncated)) = maybe_text {
                QuickLookKind::Text {
                    content,
                    line_count,
                    truncated,
                }
            } else {
                let file_desc = Command::new("file")
                    .args(["-b"])
                    .arg(path)
                    .output()
                    .ok()
                    .filter(|o| o.status.success())
                    .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
                    .unwrap_or_else(|| entry.kind_label.clone());
                QuickLookKind::Info { summary: file_desc }
            }
        }
    };

    Some(QuickLookPreview {
        path: path.to_path_buf(),
        name: entry.name,
        kind_label: entry.kind_label,
        size_str,
        modified_str,
        perms_str,
        body,
    })
}

// =============================================================================
// HELPERS (URL encoding, XML attrs, ISO timestamps)
// =============================================================================

fn url_encode_path(s: &str) -> String {
    encode_path_bytes(s.as_bytes())
}
fn encode_path_bytes(s: &[u8]) -> String {
    let mut out = String::with_capacity(s.len());
    for &b in s {
        let safe = b.is_ascii_alphanumeric() || matches!(b, b'/' | b'-' | b'_' | b'.' | b'~');
        if safe {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

fn url_decode(s: &str) -> String {
    String::from_utf8_lossy(&decode_bytes(s)).into_owned()
}
fn decode_path(s: &str) -> PathBuf {
    std::ffi::OsString::from_vec(decode_bytes(s)).into()
}
fn decode_bytes(s: &str) -> Vec<u8> {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(h), Some(l)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                out.push((h << 4) | l);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    out
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn extract_xml_attr(header: &str, name: &str) -> Option<String> {
    let needle = format!("{name}=\"");
    let start = header.find(&needle)? + needle.len();
    let rest = &header[start..];
    let end = rest.find('"')?;
    Some(
        rest[..end]
            .replace("&amp;", "&")
            .replace("&apos;", "'")
            .replace("&quot;", "\""),
    )
}

fn current_iso_datetime() -> String {
    let t = now_unix_secs() as libc::time_t;
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    unsafe { libc::localtime_r(&t, &mut tm) };
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}",
        tm.tm_year + 1900,
        tm.tm_mon + 1,
        tm.tm_mday,
        tm.tm_hour,
        tm.tm_min,
        tm.tm_sec
    )
}

fn format_iso_date_br(raw: &str) -> String {
    if raw.len() >= 16 {
        let y = &raw[0..4];
        let m = &raw[5..7];
        let d = &raw[8..10];
        let hm = &raw[11..16];
        format!("{d}/{m}/{y} {hm}")
    } else if raw.is_empty() {
        "—".into()
    } else {
        raw.to_string()
    }
}

fn parse_iso_utc_approx(raw: &str) -> i64 {
    // Parse YYYY-MM-DDTHH:MM:SS into unix timestamp (UTC) using libc::timegm
    if raw.len() < 19 {
        return 0;
    }
    let y: i32 = raw[0..4].parse().unwrap_or(1970);
    let mo: i32 = raw[5..7].parse().unwrap_or(1);
    let d: i32 = raw[8..10].parse().unwrap_or(1);
    let h: i32 = raw[11..13].parse().unwrap_or(0);
    let mi: i32 = raw[14..16].parse().unwrap_or(0);
    let s: i32 = raw[17..19].parse().unwrap_or(0);
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    tm.tm_year = y - 1900;
    tm.tm_mon = mo - 1;
    tm.tm_mday = d;
    tm.tm_hour = h;
    tm.tm_min = mi;
    tm.tm_sec = s;
    unsafe { libc::timegm(&mut tm) as i64 }
}

// =============================================================================
// POWER ACTIONS (WINE, DEB/RPM, ARCH PKG, ISO, CHMOD +X, OPEN WITH, PROPS)
// =============================================================================

pub fn cmd_exists(bin: &str) -> bool {
    let Some(path_var) = std::env::var_os("PATH") else {
        return false;
    };
    std::env::split_paths(&path_var).any(|dir| {
        let full = dir.join(bin);
        full.is_file()
            && fs::metadata(&full)
                .map(|m| m.permissions().mode() & 0o111 != 0)
                .unwrap_or(false)
    })
}

pub fn file_ext_lower(path: &Path) -> String {
    path.extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

pub fn is_windows_exec(path: &Path) -> bool {
    matches!(file_ext_lower(path).as_str(), "exe" | "msi")
}

pub fn is_deb_or_rpm(path: &Path) -> bool {
    matches!(file_ext_lower(path).as_str(), "deb" | "rpm")
}

pub fn is_arch_pkg(path: &Path) -> bool {
    let n = path
        .file_name()
        .map(|s| s.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    n.ends_with(".pkg.tar.zst") || n.ends_with(".pkg.tar.xz") || n.ends_with(".pkg.tar.gz")
}

pub fn is_disk_image(path: &Path) -> bool {
    matches!(file_ext_lower(path).as_str(), "iso" | "img")
}

pub fn is_script_or_appimage(path: &Path) -> bool {
    matches!(
        file_ext_lower(path).as_str(),
        "appimage" | "sh" | "bash" | "zsh" | "run" | "bin"
    )
}

pub fn is_executable_file(path: &Path) -> bool {
    fs::metadata(path)
        .map(|m| m.is_file() && (m.permissions().mode() & 0o111 != 0))
        .unwrap_or(false)
}

pub fn set_executable_bit(path: &Path, executable: bool) -> Result<u32, String> {
    let meta = fs::metadata(path).map_err(|e| format!("Falha ao ler permissões: {e}"))?;
    let mut mode = meta.permissions().mode();
    if executable {
        mode |= 0o111;
    } else {
        mode &= !0o111;
    }
    fs::set_permissions(path, fs::Permissions::from_mode(mode))
        .map_err(|e| format!("Falha ao alterar permissões: {e}"))?;
    Ok(mode)
}

pub fn run_with_wine(path: &Path) -> Result<(), String> {
    let parent = path.parent().unwrap_or_else(|| Path::new("/"));
    let is_msi = file_ext_lower(path) == "msi";
    let mut cmd = Command::new("wine");
    if is_msi {
        cmd.args(["msiexec", "/i"]).arg(path);
    } else {
        cmd.arg(path);
    }
    cmd.current_dir(parent)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("Falha ao iniciar Wine: {e}"))?;
    Ok(())
}

pub fn run_executable_direct(path: &Path) -> Result<(), String> {
    let parent = path.parent().unwrap_or_else(|| Path::new("/"));
    Command::new(path)
        .current_dir(parent)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("Falha ao executar: {e}"))?;
    Ok(())
}

fn spawn_terminal_shell_cmd(dir: &Path, shell_cmd: &str) -> Result<(), String> {
    let dir_str = dir.to_string_lossy().into_owned();
    let candidates: &[(&str, Vec<&str>)] = &[
        (
            "kitty",
            vec!["--directory", &dir_str, "-e", "sh", "-c", shell_cmd],
        ),
        (
            "alacritty",
            vec!["--working-directory", &dir_str, "-e", "sh", "-c", shell_cmd],
        ),
        ("foot", vec!["-D", &dir_str, "sh", "-c", shell_cmd]),
        ("ghostty", vec!["-e", "sh", "-c", shell_cmd]),
        ("xterm", vec!["-e", "sh", "-c", shell_cmd]),
    ];
    for (bin, args) in candidates {
        if Command::new(bin)
            .args(args)
            .current_dir(dir)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .is_ok()
        {
            return Ok(());
        }
    }
    Err("Nenhum emulador de terminal encontrado para executar o comando".into())
}

fn sh_single_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

pub fn run_executable_in_terminal(path: &Path) -> Result<(), String> {
    let parent = path.parent().unwrap_or_else(|| Path::new("/"));
    let q = sh_single_quote(&path.to_string_lossy());
    let script = format!(
        "{q}; st=$?; printf '\\n--- Finalizado (código %s). Pressione Enter para fechar ---\\n' \"$st\"; read _"
    );
    spawn_terminal_shell_cmd(parent, &script)
}

pub fn install_arch_pkg_in_terminal(path: &Path) -> Result<(), String> {
    let parent = path.parent().unwrap_or_else(|| Path::new("/"));
    let q = sh_single_quote(&path.to_string_lossy());
    let script = format!(
        "sudo pacman -U {q}; st=$?; printf '\\n--- Concluído (código %s). Pressione Enter para fechar ---\\n' \"$st\"; read _"
    );
    spawn_terminal_shell_cmd(parent, &script)
}

/// Extracts `.deb` (unpacking inner `data.tar.*` automatically) or `.rpm` via `bsdtar` into a clean folder.
pub fn extract_deb_or_rpm(archive: &Path, dest_dir: &Path) -> Result<PathBuf, String> {
    let stem = archive
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "pacote".into());
    let out_dir = unique_dest_path(dest_dir, &stem, "extraído");
    fs::create_dir_all(&out_dir).map_err(|e| format!("Falha ao criar pasta destino: {e}"))?;

    let is_deb = file_ext_lower(archive) == "deb";
    if is_deb {
        let tmp_stage = out_dir.join(".deb_stage");
        fs::create_dir_all(&tmp_stage).map_err(|e| e.to_string())?;
        let st = Command::new("bsdtar")
            .args(["-xf"])
            .arg(archive)
            .args(["-C"])
            .arg(&tmp_stage)
            .output()
            .map_err(|e| format!("Falha ao executar bsdtar: {e}"))?;
        if !st.status.success() {
            let _ = fs::remove_dir_all(&tmp_stage);
            return Err(format!(
                "Erro ao extrair .deb: {}",
                String::from_utf8_lossy(&st.stderr).trim()
            ));
        }
        // Find data.tar.* inside stage and unpack it cleanly into out_dir
        let mut unpacked_data = false;
        if let Ok(rd) = fs::read_dir(&tmp_stage) {
            for ent in rd.flatten() {
                let p = ent.path();
                let fname = ent.file_name().to_string_lossy().to_lowercase();
                if fname.starts_with("data.tar") {
                    let st2 = Command::new("bsdtar")
                        .args(["-xf"])
                        .arg(&p)
                        .args(["-C"])
                        .arg(&out_dir)
                        .output()
                        .map_err(|e| format!("Falha ao extrair data.tar: {e}"))?;
                    if st2.status.success() {
                        unpacked_data = true;
                    }
                }
            }
        }
        if unpacked_data {
            let _ = fs::remove_dir_all(&tmp_stage);
        }
        Ok(out_dir)
    } else {
        let st = Command::new("bsdtar")
            .args(["-xf"])
            .arg(archive)
            .args(["-C"])
            .arg(&out_dir)
            .output()
            .map_err(|e| format!("Falha ao executar bsdtar: {e}"))?;
        if !st.status.success() {
            return Err(format!(
                "Erro ao extrair .rpm: {}",
                String::from_utf8_lossy(&st.stderr).trim()
            ));
        }
        Ok(out_dir)
    }
}

pub fn mount_disk_image_loop(path: &Path) -> Result<String, String> {
    let out = Command::new("udisksctl")
        .args(["loop-setup", "-r", "-f"])
        .arg(path)
        .output()
        .map_err(|e| format!("Falha ao executar udisksctl: {e}"))?;
    let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
    if !out.status.success() {
        return Err(if stderr.is_empty() {
            "Falha ao montar imagem ISO/IMG".into()
        } else {
            stderr
        });
    }
    // Extract /dev/loopX and mount it if udisksctl reported it
    if let Some(dev) = stdout
        .split_whitespace()
        .find(|tok| tok.starts_with("/dev/loop"))
    {
        let clean_dev = dev.trim_end_matches('.');
        let _ = Command::new("udisksctl")
            .args(["mount", "-b", clean_dev])
            .output();
    }
    Ok(if stdout.is_empty() {
        "Imagem montada em Dispositivos".into()
    } else {
        stdout
    })
}

pub fn open_in_miru_annotate(path: &Path) -> Result<(), String> {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/".into());
    let local_bin = PathBuf::from(&home).join(".local/bin/miru");
    let bin = if local_bin.is_file() {
        local_bin.to_string_lossy().into_owned()
    } else {
        "miru".into()
    };
    Command::new(bin)
        .args(["--annotate"])
        .arg(path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("Falha ao abrir miru: {e}"))?;
    Ok(())
}

pub fn set_desktop_wallpaper(path: &Path) -> Result<String, String> {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/".into());
    let p_str = path.to_string_lossy();
    let hp_conf = PathBuf::from(&home).join(".config/hypr/hyprpaper.conf");
    let conf = format!(
        "splash = false\n\nwallpaper {{\n    monitor =\n    path = {p_str}\n    fit_mode = cover\n}}\n"
    );
    fs::write(&hp_conf, conf).map_err(|e| format!("Erro ao gravar hyprpaper.conf: {e}"))?;

    let ipc = Command::new("hyprctl")
        .args(["hyprpaper", "wallpaper", &format!(",{p_str},cover")])
        .output();
    let ok = ipc
        .as_ref()
        .map(|o| o.status.success() && !String::from_utf8_lossy(&o.stdout).contains("error"))
        .unwrap_or(false);
    if !ok {
        let _ = Command::new("pkill").args(["-x", "hyprpaper"]).output();
        let _ = Command::new("hyprpaper")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    }

    let vis_path = PathBuf::from(&home).join(".config/hypr/visual-settings.json");
    if let Ok(raw) = fs::read_to_string(&vis_path) {
        let escaped = p_str.replace('\\', "\\\\").replace('"', "\\\"");
        let updated: Vec<String> = raw
            .lines()
            .map(|l| {
                if l.trim_start().starts_with("\"wallpaper\"") {
                    let comma = if l.trim_end().ends_with(',') { "," } else { "" };
                    format!("  \"wallpaper\": \"{escaped}\"{comma}")
                } else {
                    l.to_string()
                }
            })
            .collect();
        let _ = fs::write(&vis_path, updated.join("\n") + "\n");
    }
    Ok("✓ Papel de parede aplicado".into())
}

pub fn duplicate_paths(sources: &[PathBuf]) -> Result<Vec<PathBuf>, PartialError<PathBuf>> {
    let mut created = Vec::new();
    for src in sources {
        let Some(parent) = src.parent() else {
            return Err(PartialError::new(created, "Pasta pai inválida"));
        };
        let Some(fname) = src.file_name().map(|s| s.to_string_lossy().into_owned()) else {
            return Err(PartialError::new(created, "Nome inválido"));
        };
        let dst = unique_dest_path(parent, &fname, "cópia");
        if let Err(e) = copy_recursive(src, &dst) {
            return Err(PartialError::new(created, e));
        }
        created.push(dst);
    }
    Ok(created)
}

pub fn create_symlink_for(target: &Path) -> Result<PathBuf, String> {
    let parent = target
        .parent()
        .ok_or_else(|| "Pasta pai inválida".to_string())?;
    let fname = target
        .file_name()
        .ok_or_else(|| "Nome inválido".to_string())?
        .to_string_lossy()
        .into_owned();
    let dst = unique_dest_path(parent, &fname, "link");
    std::os::unix::fs::symlink(target, &dst)
        .map_err(|e| format!("Falha ao criar link simbólico: {e}"))?;
    Ok(dst)
}

pub fn clear_recent_xbel() -> Result<(), String> {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/".into());
    let xbel = PathBuf::from(home).join(".local/share/recently-used.xbel");
    if xbel.exists() {
        let empty = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<xbel version=\"1.0\">\n</xbel>\n";
        fs::write(xbel, empty).map_err(|e| format!("Falha ao limpar recentes: {e}"))?;
    }
    Ok(())
}

// =============================================================================
// OPEN WITH... (.desktop discovery & xdg-mime default)
// =============================================================================

#[derive(Clone, Debug)]
pub struct DesktopAppChoice {
    pub desktop_id: String,
    pub name: String,
    pub exec: String,
    pub terminal: bool,
    pub is_recommended: bool,
}

pub fn query_file_mime(path: &Path) -> String {
    if path.is_dir() {
        return "inode/directory".into();
    }
    Command::new("xdg-mime")
        .args(["query", "filetype"])
        .arg(path)
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "application/octet-stream".into())
}

pub fn find_apps_for_file(path: &Path) -> (String, Vec<DesktopAppChoice>) {
    let mime = query_file_mime(path);
    let mime_prefix = mime.split('/').next().unwrap_or("");
    let home = std::env::var("HOME").unwrap_or_else(|_| "/".into());
    let dirs = [
        PathBuf::from(&home).join(".local/share/applications"),
        PathBuf::from("/usr/local/share/applications"),
        PathBuf::from("/usr/share/applications"),
    ];

    let mut seen: HashSet<String> = HashSet::new();
    let mut recommended: Vec<DesktopAppChoice> = Vec::new();
    let mut others: Vec<DesktopAppChoice> = Vec::new();

    for dir in dirs {
        let Ok(rd) = fs::read_dir(&dir) else {
            continue;
        };
        for ent in rd.flatten() {
            let p = ent.path();
            if p.extension().and_then(|e| e.to_str()) != Some("desktop") {
                continue;
            }
            let desktop_id = ent.file_name().to_string_lossy().into_owned();
            if !seen.insert(desktop_id.clone()) {
                continue;
            }
            let Ok(raw) = fs::read_to_string(&p) else {
                continue;
            };
            let mut in_entry = false;
            let mut name = String::new();
            let mut exec = String::new();
            let mut mime_types = String::new();
            let mut hidden = false;
            let mut terminal = false;

            for line in raw.lines() {
                let t = line.trim();
                if t.starts_with('[') {
                    in_entry = t == "[Desktop Entry]";
                    continue;
                }
                if !in_entry || t.starts_with('#') {
                    continue;
                }
                if let Some(v) = t.strip_prefix("Name=") {
                    if name.is_empty() {
                        name = v.trim().to_string();
                    }
                } else if let Some(v) = t.strip_prefix("Exec=") {
                    exec = v.trim().to_string();
                } else if let Some(v) = t.strip_prefix("MimeType=") {
                    mime_types = v.trim().to_string();
                } else if t == "NoDisplay=true" || t == "Hidden=true" {
                    hidden = true;
                } else if t == "Terminal=true" {
                    terminal = true;
                }
            }

            if hidden || name.is_empty() || exec.is_empty() {
                continue;
            }

            let mimes: Vec<&str> = mime_types.split(';').filter(|s| !s.is_empty()).collect();
            let exact = mimes.iter().any(|&m| m == mime);
            let family = !mime_prefix.is_empty()
                && mimes
                    .iter()
                    .any(|&m| m.starts_with(&format!("{mime_prefix}/")));

            let choice = DesktopAppChoice {
                desktop_id,
                name,
                exec,
                terminal,
                is_recommended: exact || family,
            };
            if exact || family {
                recommended.push(choice);
            } else if !mimes.is_empty() {
                others.push(choice);
            }
        }
    }

    recommended.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    others.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    recommended.extend(others.into_iter().take(40));
    (mime, recommended)
}

pub fn launch_desktop_app(app: &DesktopAppChoice, path: &Path) -> Result<(), String> {
    // Parse Exec tokens, strip %u/%U/%f/%F field codes and pass path cleanly
    let mut parts: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    for ch in app.exec.chars() {
        match ch {
            '"' => in_quotes = !in_quotes,
            ' ' | '\t' if !in_quotes => {
                if !cur.is_empty() {
                    parts.push(std::mem::take(&mut cur));
                }
            }
            _ => cur.push(ch),
        }
    }
    if !cur.is_empty() {
        parts.push(cur);
    }
    if parts.is_empty() {
        return Err("Comando Exec vazio".into());
    }

    let bin = parts.remove(0);
    let mut args: Vec<String> = Vec::new();
    let mut replaced = false;
    let path_str = path.to_string_lossy().into_owned();
    for tok in parts {
        if matches!(tok.as_str(), "%f" | "%F" | "%u" | "%U") {
            args.push(path_str.clone());
            replaced = true;
        } else if tok.starts_with('%') {
            continue;
        } else {
            args.push(tok);
        }
    }
    if !replaced {
        args.push(path_str);
    }

    if app.terminal {
        let mut full = sh_single_quote(&bin);
        for a in &args {
            full.push(' ');
            full.push_str(&sh_single_quote(a));
        }
        let dir = path.parent().unwrap_or_else(|| Path::new("/"));
        return spawn_terminal_shell_cmd(dir, &full);
    }

    Command::new(&bin)
        .args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("Falha ao abrir {}: {e}", app.name))?;
    Ok(())
}

pub fn set_default_desktop_app(mime: &str, desktop_id: &str) -> Result<(), String> {
    let out = Command::new("xdg-mime")
        .args(["default", desktop_id, mime])
        .output()
        .map_err(|e| format!("Falha ao executar xdg-mime: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "xdg-mime erro: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(())
}

// =============================================================================
// PROPERTIES MODAL DATA & FILE HASHES (SHA-256 / MD5)
// =============================================================================

#[derive(Clone, Debug)]
pub struct FileProperties {
    pub path: PathBuf,
    pub name: String,
    pub is_dir: bool,
    pub is_symlink: bool,
    pub symlink_target: Option<String>,
    pub mime: String,
    pub kind_label: String,
    pub size_bytes: u64,
    pub size_unknown: bool,
    pub dir_items: Option<usize>,
    pub mode: u32,
    pub owner_str: String,
    pub modified_str: String,
    pub created_str: String,
    pub sha256: Option<String>,
    pub md5: Option<String>,
    pub hashing: bool,
}

pub fn inspect_file_properties(path: &Path) -> Option<FileProperties> {
    let entry = stat_entry(path)?;
    let mime = query_file_mime(path);
    let symlink_target = if entry.is_symlink {
        fs::read_link(path)
            .ok()
            .map(|t| t.to_string_lossy().into_owned())
    } else {
        None
    };
    let size_bytes = if entry.is_dir {
        compute_dir_size_fast(path, 100_000)
    } else {
        Some(entry.size)
    };
    Some(FileProperties {
        path: entry.path,
        name: entry.name,
        is_dir: entry.is_dir,
        is_symlink: entry.is_symlink,
        symlink_target,
        mime,
        kind_label: entry.kind_label,
        size_unknown: size_bytes.is_none(),
        size_bytes: size_bytes.unwrap_or(0),
        dir_items: entry.dir_items,
        mode: entry.mode,
        owner_str: entry.owner_str,
        modified_str: format_timestamp(entry.modified_secs),
        created_str: entry
            .created_secs
            .map(format_timestamp)
            .unwrap_or_else(|| "—".into()),
        sha256: None,
        md5: None,
        hashing: false,
    })
}

pub fn compute_file_hashes(path: &Path) -> (Option<String>, Option<String>) {
    let run_hash = |bin: &str| -> Option<String> {
        let out = Command::new(bin).arg(path).output().ok()?;
        if !out.status.success() {
            return None;
        }
        String::from_utf8_lossy(&out.stdout)
            .split_whitespace()
            .next()
            .map(|s| s.to_string())
    };
    (run_hash("sha256sum"), run_hash("md5sum"))
}

pub fn partition_free_space_for(path: &Path) -> Option<(u64, u64)> {
    use std::ffi::CString;
    let cpath = CString::new(path.to_string_lossy().as_bytes()).ok()?;
    let mut stat: libc::statvfs = unsafe { std::mem::zeroed() };
    let rc = unsafe { libc::statvfs(cpath.as_ptr(), &mut stat) };
    if rc != 0 {
        return None;
    }
    let frsize = stat.f_frsize as u64;
    let avail = (stat.f_bavail as u64).saturating_mul(frsize);
    let total = (stat.f_blocks as u64).saturating_mul(frsize);
    Some((avail, total))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_permissions_renders_unix_mode_bits() {
        assert_eq!(format_permissions(0o755, true, false), "drwxr-xr-x");
        assert_eq!(format_permissions(0o644, false, false), "-rw-r--r--");
        assert_eq!(format_permissions(0o777, false, true), "lrwxrwxrwx");
    }

    #[test]
    fn format_size_scales_cleanly() {
        assert_eq!(format_size(512), "512 B");
        assert_eq!(format_size(2048), "2 KB");
        assert_eq!(format_size(1024 * 1024 * 5), "5.0 MB");
    }

    #[test]
    fn arch_and_package_detectors_match_extensions() {
        assert!(is_windows_exec(Path::new("setup.exe")));
        assert!(is_windows_exec(Path::new("installer.MSI")));
        assert!(!is_windows_exec(Path::new("readme.txt")));

        assert!(is_deb_or_rpm(Path::new("app_1.0.deb")));
        assert!(is_deb_or_rpm(Path::new("pkg.rpm")));
        assert!(is_arch_pkg(Path::new("tana-0.1.0-1-x86_64.pkg.tar.zst")));
        assert!(is_disk_image(Path::new("archlinux.iso")));
        assert!(is_script_or_appimage(Path::new("tool.AppImage")));
    }
}

#[cfg(test)]
mod transfer_regressions {
    use super::*;

    fn sandbox(tag: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!("tana-test-{tag}-{}", std::process::id()));
        fs::create_dir(&path).unwrap();
        path
    }

    #[test]
    fn unsupported_exclusive_rename_never_authorizes_overwrite() {
        let root = sandbox("unsupported");
        let dst = root.join("dst");
        for code in [libc::EINVAL, libc::ENOSYS, libc::EOPNOTSUPP] {
            let classify = || rename_failure(std::io::Error::from_raw_os_error(code), &dst);
            assert_ne!(classify().kind(), std::io::ErrorKind::AlreadyExists);
            std::os::unix::fs::symlink("missing", &dst).unwrap();
            assert_eq!(classify().kind(), std::io::ErrorKind::AlreadyExists);
            assert_eq!(fs::read_link(&dst).unwrap(), Path::new("missing"));
            fs::remove_file(&dst).unwrap();
        }
        fs::remove_dir(root).unwrap();
    }

    #[test]
    fn failed_destination_sync_keeps_both_copies() {
        let root = sandbox("sync");
        let src = root.join("src");
        let dst = root.join("dst");
        fs::write(&src, "dados").unwrap();
        let err = move_across_volumes(&src, &dst, &TransferProgress::new("test", true), |parent| {
            assert_eq!(parent, root);
            assert_eq!(fs::read(&dst).unwrap(), b"dados");
            Err(std::io::Error::from_raw_os_error(libc::EIO))
        })
        .unwrap_err();
        assert!(err.contains("Destino publicado"));
        assert_eq!(fs::read(&src).unwrap(), b"dados");
        assert_eq!(fs::read_dir(&root).unwrap().count(), 2);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn changed_destination_preserves_source() {
        let root = sandbox("changed-dst");
        let src = root.join("src");
        let dst = root.join("dst");
        fs::write(&src, "original").unwrap();
        let err = move_across_volumes(&src, &dst, &TransferProgress::new("test", true), |_| {
            fs::write(&dst, "outro")
        })
        .unwrap_err();
        assert!(err.contains("Origem preservada"));
        assert_eq!(fs::read(&src).unwrap(), b"original");
        assert_eq!(fs::read(&dst).unwrap(), b"outro");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn replacement_directory_survives_post_publish_cleanup() {
        let root = sandbox("changed");
        let src = root.join("src");
        let dst = root.join("dst");
        fs::create_dir(&src).unwrap();
        let err = move_across_volumes(&src, &dst, &TransferProgress::new("test", true), |_| {
            fs::rename(&src, root.join("old"))?;
            fs::create_dir(&src)
        })
        .unwrap_err();
        assert!(err.contains("Pasta substituída"));
        assert!(src.is_dir() && dst.is_dir());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn fifo_and_read_only_staging_are_cleaned() {
        let root = sandbox("fifo");
        let src = root.join("pipe");
        let dst = root.join("dst");
        assert!(Command::new("mkfifo").arg(&src).status().unwrap().success());
        let progress = TransferProgress::new("test", true);
        assert!(
            copy_recursive_streaming(&src, &dst, &progress)
                .unwrap_err()
                .contains("especial")
        );
        let stage = next_stage_dir(&dst).unwrap();
        let nested = stage.join("nested");
        fs::create_dir(&nested).unwrap();
        fs::write(nested.join("item"), "a").unwrap();
        fs::set_permissions(&nested, fs::Permissions::from_mode(0o555)).unwrap();
        let err = finish_stage(&stage, Err("cancelada".into())).unwrap_err();
        assert_eq!(err, "cancelada");
        assert_eq!(fs::read_dir(&root).unwrap().count(), 1);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn no_clobber_and_no_partial_sizes() {
        let root = std::env::temp_dir().join(format!("tana-guard-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let src = root.join("a");
        let dst = root.join("b");
        fs::write(&src, b"original").unwrap();
        fs::write(&dst, b"existing").unwrap();
        assert!(move_new(&src, &dst, &TransferProgress::new("test", true)).is_err());
        assert_eq!(fs::read(&src).unwrap(), b"original");
        assert_eq!(fs::read(&dst).unwrap(), b"existing");
        assert_eq!(compute_dir_size_fast(&root, 1), None);
        assert_eq!(compute_dir_size_fast(&root, 2), Some(16));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn cancelled_search_yields_no_rows() {
        let stop = AtomicBool::new(true);
        assert!(
            search_recursive_dir(Path::new("."), "src", true, |_| {}, &stop)
                .0
                .is_empty()
        );
    }

    #[test]
    fn zero_alloc_ci_compare_and_contains_handle_ascii_and_utf8() {
        assert_eq!(cmp_ci("Alpha.txt", "alpha.txt"), Ordering::Equal);
        assert_eq!(cmp_ci("a.txt", "B.txt"), Ordering::Less);
        assert_eq!(cmp_ci("Música", "música"), Ordering::Equal);
        assert!(contains_ci("Relatorio_2026.PDF", "relatorio", true));
        assert!(!contains_ci("foto.png", "relatorio", true));
        assert!(contains_ci("Árvore/Música.mp3", "música", false));
    }

    #[test]
    fn copy_preserves_timestamps_and_verify_integrity_detects_corruption() {
        let root = std::env::temp_dir().join(format!("tana-integrity-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir(&root).unwrap();
        let src = root.join("src.bin");
        let dst = root.join("dst.bin");
        fs::write(&src, b"dados importantes do ps2").unwrap();

        // Set a known historical mtime (2024-01-01 00:00:00 UTC)
        let fixed_sec: libc::time_t = 1_704_067_200;
        let c_src = std::ffi::CString::new(src.to_string_lossy().as_bytes()).unwrap();
        let times = [
            libc::timespec {
                tv_sec: fixed_sec,
                tv_nsec: 0,
            },
            libc::timespec {
                tv_sec: fixed_sec,
                tv_nsec: 0,
            },
        ];
        unsafe {
            libc::utimensat(libc::AT_FDCWD, c_src.as_ptr(), times.as_ptr(), 0);
        }

        let prog = TransferProgress::new("test", true);
        let hash = copy_file_streaming(&src, &dst, &prog).unwrap();
        assert_eq!(fs::symlink_metadata(&dst).unwrap().mtime(), fixed_sec);
        verify_file_integrity(&dst, 24, hash, &prog).unwrap();

        // Corrupt 1 byte at destination (same length!) and ensure hash catches it
        fs::write(&dst, b"dados importantes do ps3").unwrap();
        assert!(verify_file_integrity(&dst, 24, hash, &prog).is_err());

        fs::remove_dir_all(root).unwrap();
    }
}

#[test]
fn large_directory_sorted() {
    let root=std::env::temp_dir().join(format!("tana-large-{}",std::process::id()));
    std::fs::create_dir(&root).unwrap();
    for i in (0..10000).rev() { std::fs::File::create(root.join(format!("{i:05}"))).unwrap(); }
    let entries=read_dir_entries(&root,false,SortColumn::Name,false,true,&HashMap::new()).unwrap();
    std::fs::remove_dir_all(root).unwrap();
    assert_eq!(entries.len(),10000);
    assert!(entries.windows(2).all(|w| w[0].name<w[1].name));
}
