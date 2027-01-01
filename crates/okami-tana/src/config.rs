use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ColumnKind {
    Name,
    Size,
    Kind,
    Modified,
    Extension,
    Created,
    Permissions,
    Owner,
}

impl ColumnKind {
    pub const ALL: [ColumnKind; 8] = [
        ColumnKind::Name,
        ColumnKind::Size,
        ColumnKind::Kind,
        ColumnKind::Modified,
        ColumnKind::Extension,
        ColumnKind::Created,
        ColumnKind::Permissions,
        ColumnKind::Owner,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Self::Name => "name",
            Self::Size => "size",
            Self::Kind => "kind",
            Self::Modified => "modified",
            Self::Extension => "extension",
            Self::Created => "created",
            Self::Permissions => "permissions",
            Self::Owner => "owner",
        }
    }

    pub fn from_key(s: &str) -> Option<Self> {
        match s.trim() {
            "name" => Some(Self::Name),
            "size" => Some(Self::Size),
            "kind" => Some(Self::Kind),
            "modified" => Some(Self::Modified),
            "extension" => Some(Self::Extension),
            "created" => Some(Self::Created),
            "permissions" => Some(Self::Permissions),
            "owner" => Some(Self::Owner),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Name => "Nome",
            Self::Size => "Tamanho",
            Self::Kind => "Tipo",
            Self::Modified => "Modificação",
            Self::Extension => "Extensão",
            Self::Created => "Criação",
            Self::Permissions => "Permissões",
            Self::Owner => "Dono",
        }
    }

    pub fn header_label(self) -> &'static str {
        match self {
            Self::Name => "NOME",
            Self::Size => "TAMANHO",
            Self::Kind => "TIPO",
            Self::Modified => "MODIFICAÇÃO",
            Self::Extension => "EXT",
            Self::Created => "CRIAÇÃO",
            Self::Permissions => "PERMISSÕES",
            Self::Owner => "DONO",
        }
    }

    pub fn width(self) -> Option<f32> {
        match self {
            Self::Name => None,
            Self::Size => Some(142.0),
            Self::Kind => Some(124.0),
            Self::Extension => Some(64.0),
            Self::Modified => Some(128.0),
            Self::Created => Some(128.0),
            Self::Permissions => Some(94.0),
            Self::Owner => Some(96.0),
        }
    }

    pub fn align_right(self) -> bool {
        matches!(self, Self::Size | Self::Modified | Self::Created)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ColumnVisibility {
    pub size: bool,
    pub kind: bool,
    pub modified: bool,
    pub permissions: bool,
    pub owner: bool,
    pub extension: bool,
    pub created: bool,
}

impl Default for ColumnVisibility {
    fn default() -> Self {
        Self {
            size: true,
            kind: true,
            modified: true,
            permissions: false,
            owner: false,
            extension: false,
            created: false,
        }
    }
}

impl ColumnVisibility {
    pub fn is_visible(&self, col: ColumnKind) -> bool {
        match col {
            ColumnKind::Name => true,
            ColumnKind::Size => self.size,
            ColumnKind::Kind => self.kind,
            ColumnKind::Modified => self.modified,
            ColumnKind::Extension => self.extension,
            ColumnKind::Created => self.created,
            ColumnKind::Permissions => self.permissions,
            ColumnKind::Owner => self.owner,
        }
    }

    pub fn toggle(&mut self, col: ColumnKind) {
        match col {
            ColumnKind::Name => {}
            ColumnKind::Size => self.size = !self.size,
            ColumnKind::Kind => self.kind = !self.kind,
            ColumnKind::Modified => self.modified = !self.modified,
            ColumnKind::Extension => self.extension = !self.extension,
            ColumnKind::Created => self.created = !self.created,
            ColumnKind::Permissions => self.permissions = !self.permissions,
            ColumnKind::Owner => self.owner = !self.owner,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SshBookmark {
    pub name: String,
    pub user: String,
    pub host: String,
    pub port: u16,
    pub remote_path: String,
}

impl SshBookmark {
    pub fn sftp_uri(&self) -> String {
        let path = if self.remote_path.is_empty() {
            "/"
        } else if self.remote_path.starts_with('/') {
            self.remote_path.as_str()
        } else {
            "/"
        };
        if self.port == 22 || self.port == 0 {
            format!("sftp://{}@{}{}", self.user, self.host, path)
        } else {
            format!("sftp://{}@{}:{}{}", self.user, self.host, self.port, path)
        }
    }

    pub fn sftp_mount_uri(&self) -> String {
        if self.port == 22 || self.port == 0 {
            format!("sftp://{}@{}/", self.user, self.host)
        } else {
            format!("sftp://{}@{}:{}/", self.user, self.host, self.port)
        }
    }

    pub fn display_target(&self) -> String {
        if self.port == 22 || self.port == 0 {
            format!("{}@{}", self.user, self.host)
        } else {
            format!("{}@{}:{}", self.user, self.host, self.port)
        }
    }

    pub fn is_tailscale(&self) -> bool {
        let h = self.host.trim().to_ascii_lowercase();
        if h.ends_with(".ts.net") {
            return true;
        }
        let mut parts = h.split('.');
        if let (Some("100"), Some(second), Some(_), Some(_), None) = (
            parts.next(),
            parts.next(),
            parts.next(),
            parts.next(),
            parts.next(),
        ) {
            if let Ok(oct) = second.parse::<u8>() {
                return (64..=127).contains(&oct);
            }
        }
        false
    }

    pub fn is_lan(&self) -> bool {
        let h = self.host.trim();
        h.starts_with("192.168.") || h.starts_with("10.") || h.starts_with("172.")
    }

    pub fn ssh_command(&self) -> String {
        let target = if self.user.is_empty() {
            self.host.clone()
        } else {
            format!("{}@{}", self.user, self.host)
        };
        if self.port == 22 || self.port == 0 {
            format!("ssh {target}")
        } else {
            format!("ssh -p {} {target}", self.port)
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SidebarFavorite {
    pub name: String,
    pub path: PathBuf,
    pub icon: String,
}

#[derive(Clone, Debug)]
pub struct AppConfig {
    pub sidebar_width: f32,
    pub split_ratio: f32,
    pub show_hidden: bool,
    pub split_view: bool,
    pub folders_first: bool,
    pub columns: ColumnVisibility,
    pub column_order: Vec<ColumnKind>,
    pub column_widths: std::collections::HashMap<ColumnKind, f32>,
    pub ssh_bookmarks: Vec<SshBookmark>,
    pub sidebar_favorites: Vec<SidebarFavorite>,
}

impl Default for AppConfig {
    fn default() -> Self {
        let mut ssh_bookmarks = Vec::new();
        if let Some(bm) = read_koma_server_bookmark() {
            ssh_bookmarks.push(bm);
        }
        Self {
            sidebar_width: 244.0,
            split_ratio: 0.5,
            show_hidden: false,
            split_view: false,
            folders_first: true,
            columns: ColumnVisibility::default(),
            column_order: ColumnKind::ALL.to_vec(),
            column_widths: std::collections::HashMap::new(),
            ssh_bookmarks,
            sidebar_favorites: default_sidebar_favorites(),
        }
    }
}

pub fn config_path() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/".into());
    PathBuf::from(home).join(".config/tana/config.json")
}

use std::sync::{
    Mutex, OnceLock,
    atomic::{AtomicBool, Ordering},
    mpsc,
};
static FAILED: AtomicBool = AtomicBool::new(false);
static SAVER: OnceLock<mpsc::SyncSender<bool>> = OnceLock::new();
static LATEST: Mutex<Option<AppConfig>> = Mutex::new(None);
pub(crate) fn save_failed() -> bool {
    FAILED.swap(false, Ordering::Relaxed)
}
fn report(error: std::io::Error) {
    okami_core::diagnostics::record(
        okami_core::diagnostics::Event::SaveConfig,
        error.raw_os_error(),
    );
    FAILED.store(true, Ordering::Relaxed);
}
pub(crate) struct Writer(std::thread::JoinHandle<()>);
pub(crate) fn start_writer() -> Option<Writer> {
    let (tx, rx) = mpsc::sync_channel(1);
    let worker = std::thread::Builder::new()
        .name("tana-config".into())
        .spawn(move || {
            while let Ok(stop) = rx.recv() {
                let pending = LATEST.lock().unwrap_or_else(|e| e.into_inner()).take();
                if let Some(config) = pending
                    && let Err(error) = config.save_to(&config_path())
                {
                    report(error);
                }
                if stop {
                    break;
                }
            }
        })
        .ok()?;
    SAVER.set(tx).ok()?;
    Some(Writer(worker))
}
impl Writer {
    pub(crate) fn finish(self) {
        if let Some(tx) = SAVER.get() {
            let _ = tx.send(true);
        }
        if self.0.join().is_err() {
            report(std::io::Error::other("config"));
        }
    }
}

impl AppConfig {
    pub fn load() -> Self {
        let path = config_path();
        match fs::read_to_string(&path) {
            Ok(raw) => Self::parse(&raw),
            Err(e) => {
                let cfg = Self::default();
                if e.kind() == std::io::ErrorKind::NotFound {
                    cfg.save()
                } else {
                    report(e)
                }
                cfg
            }
        }
    }

    pub fn reorder_column(&mut self, from: ColumnKind, to: ColumnKind) -> bool {
        if from == to {
            return false;
        }
        let Some(from_idx) = self.column_order.iter().position(|&c| c == from) else {
            return false;
        };
        let Some(to_idx) = self.column_order.iter().position(|&c| c == to) else {
            return false;
        };
        let item = self.column_order.remove(from_idx);
        self.column_order.insert(to_idx, item);
        true
    }

    pub fn move_column(&mut self, from: ColumnKind, to: ColumnKind) {
        if self.reorder_column(from, to) {
            self.save();
        }
    }

    pub fn shift_column(&mut self, col: ColumnKind, delta: isize) {
        let Some(idx) = self.column_order.iter().position(|&c| c == col) else {
            return;
        };
        let next = (idx as isize + delta).clamp(0, self.column_order.len() as isize - 1) as usize;
        if next != idx {
            self.column_order.swap(idx, next);
            self.save();
        }
    }

    pub fn visible_columns(&self) -> Vec<ColumnKind> {
        self.column_order
            .iter()
            .copied()
            .filter(|&c| self.columns.is_visible(c))
            .collect()
    }

    pub fn shift_visible_column_in_memory(&mut self, col: ColumnKind, delta: isize) -> bool {
        let visible = self.visible_columns();
        let Some(vis_idx) = visible.iter().position(|&c| c == col) else {
            return false;
        };
        let next_vis = vis_idx as isize + delta;
        if next_vis < 0 || next_vis >= visible.len() as isize {
            return false;
        }
        let target_col = visible[next_vis as usize];
        self.reorder_column(col, target_col)
    }

    pub fn shift_visible_column(&mut self, col: ColumnKind, delta: isize) {
        if self.shift_visible_column_in_memory(col, delta) {
            self.save();
        }
    }

    pub fn column_width(&self, col: ColumnKind) -> Option<f32> {
        if col == ColumnKind::Name {
            return None;
        }
        self.column_widths
            .get(&col)
            .copied()
            .or_else(|| col.width())
            .map(|w| w.clamp(56.0, 520.0))
    }

    pub fn set_column_width(&mut self, col: ColumnKind, width: f32) {
        if col == ColumnKind::Name || !width.is_finite() {
            return;
        }
        self.column_widths.insert(col, width.clamp(56.0, 520.0));
    }

    pub fn reset_column_width(&mut self, col: ColumnKind) {
        self.column_widths.remove(&col);
    }

    pub fn reset_all_column_widths(&mut self) {
        self.column_widths.clear();
    }

    pub fn to_json_string(&self) -> String {
        let col_order_str: Vec<&str> = self.column_order.iter().map(|c| c.key()).collect();
        let mut col_widths_str: Vec<String> = ColumnKind::ALL
            .iter()
            .filter_map(|&c| {
                self.column_widths
                    .get(&c)
                    .map(|w| format!("{}={:.1}", c.key(), w.clamp(56.0, 520.0)))
            })
            .collect();
        col_widths_str.sort();
        let mut out = String::new();
        out.push_str("{\n");
        out.push_str(&format!(
            "  \"sidebar_width\": {:.1},\n",
            self.sidebar_width
        ));
        out.push_str(&format!("  \"split_ratio\": {:.5},\n", self.split_ratio));
        out.push_str(&format!("  \"show_hidden\": {},\n", self.show_hidden));
        out.push_str(&format!("  \"split_view\": {},\n", self.split_view));
        out.push_str(&format!("  \"folders_first\": {},\n", self.folders_first));
        out.push_str(&format!("  \"col_size\": {},\n", self.columns.size));
        out.push_str(&format!("  \"col_kind\": {},\n", self.columns.kind));
        out.push_str(&format!("  \"col_modified\": {},\n", self.columns.modified));
        out.push_str(&format!(
            "  \"col_permissions\": {},\n",
            self.columns.permissions
        ));
        out.push_str(&format!("  \"col_owner\": {},\n", self.columns.owner));
        out.push_str(&format!(
            "  \"col_extension\": {},\n",
            self.columns.extension
        ));
        out.push_str(&format!("  \"col_created\": {},\n", self.columns.created));
        out.push_str(&format!(
            "  \"column_order\": \"{}\",\n",
            col_order_str.join(",")
        ));
        if !col_widths_str.is_empty() {
            out.push_str(&format!(
                "  \"column_widths\": \"{}\",\n",
                col_widths_str.join(",")
            ));
        }

        out.push_str("  \"ssh_bookmarks\": [\n");
        for (i, bm) in self.ssh_bookmarks.iter().enumerate() {
            let comma = if i + 1 < self.ssh_bookmarks.len() {
                ","
            } else {
                ""
            };
            out.push_str(&format!(
                "    {{\"name\": \"{}\", \"user\": \"{}\", \"host\": \"{}\", \"port\": {}, \"remote_path\": \"{}\"}}{}\n",
                esc(&bm.name),
                esc(&bm.user),
                esc(&bm.host),
                bm.port,
                esc(&bm.remote_path),
                comma
            ));
        }
        out.push_str("  ],\n");

        out.push_str("  \"sidebar_favorites\": [\n");
        for (i, fav) in self.sidebar_favorites.iter().enumerate() {
            let comma = if i + 1 < self.sidebar_favorites.len() {
                ","
            } else {
                ""
            };
            out.push_str(&format!(
                "    {{\"name\": \"{}\", \"path\": \"{}\", \"icon\": \"{}\"}}{}\n",
                esc(&fav.name),
                esc(&fav.path.to_string_lossy()),
                esc(&fav.icon),
                comma
            ));
        }
        out.push_str("  ]\n");
        out.push_str("}\n");
        out
    }

    pub fn save_to(&self, path: &Path) -> std::io::Result<()> {
        let out = self.to_json_string();
        okami_core::atomic::write_atomic_str(path, &out)
    }

    pub fn save(&self) {
        if let Some(tx) = SAVER.get() {
            *LATEST.lock().unwrap_or_else(|e| e.into_inner()) = Some(self.clone());
            // A full queue already has a wakeup for the latest snapshot.
            if let Err(mpsc::TrySendError::Disconnected(_)) = tx.try_send(false) {
                report(std::io::Error::other("config"));
            }
        } else if let Err(error) = self.save_to(&config_path()) {
            report(error);
        }
    }

    pub fn parse(raw: &str) -> Self {
        let mut cfg = Self {
            ssh_bookmarks: Vec::new(),
            sidebar_favorites: Vec::new(),
            ..Self::default()
        };
        let mut has_ssh_section = false;
        let mut has_favorites_section = false;
        let mut legacy_pinned: Vec<SidebarFavorite> = Vec::new();
        let mut section = "";

        for line in raw.lines() {
            let t = line.trim();
            if t.starts_with("\"ssh_bookmarks\"") {
                section = "ssh";
                has_ssh_section = true;
                continue;
            }
            if t.starts_with("\"sidebar_favorites\"") {
                section = "favorites";
                has_favorites_section = true;
                continue;
            }
            if t.starts_with("\"pinned_folders\"") {
                section = "pinned";
                continue;
            }
            if t.starts_with(']') {
                section = "";
                continue;
            }

            if section == "ssh" && t.starts_with('{') {
                let name = extract_json_str(t, "name").unwrap_or_default();
                let user = extract_json_str(t, "user").unwrap_or_default();
                let host = extract_json_str(t, "host").unwrap_or_default();
                let port = extract_json_u16(t, "port").unwrap_or(22);
                let remote_path = extract_json_str(t, "remote_path").unwrap_or_else(|| "/".into());
                if !host.is_empty() {
                    cfg.ssh_bookmarks.push(SshBookmark {
                        name: if name.is_empty() { host.clone() } else { name },
                        user,
                        host,
                        port,
                        remote_path,
                    });
                }
                continue;
            }
            if (section == "favorites" || section == "pinned") && t.starts_with('{') {
                let name = extract_json_str(t, "name").unwrap_or_default();
                let path = extract_json_str(t, "path").unwrap_or_default();
                let icon = extract_json_str(t, "icon")
                    .unwrap_or_else(|| icon_for_favorite_path(Path::new(&path)).into());
                if !path.is_empty() {
                    let pb = PathBuf::from(&path);
                    let label = if name.is_empty() {
                        pb.file_name()
                            .map(|s| s.to_string_lossy().into_owned())
                            .unwrap_or(path)
                    } else {
                        name
                    };
                    let item = SidebarFavorite {
                        name: label,
                        path: pb,
                        icon,
                    };
                    if section == "favorites" {
                        cfg.sidebar_favorites.push(item);
                    } else {
                        legacy_pinned.push(item);
                    }
                }
                continue;
            }

            if let Some(v) = parse_f32_field(t, "split_ratio").filter(|v| v.is_finite()) {
                cfg.split_ratio = v.clamp(0.01, 0.99);
            }
            if let Some(v) = parse_f32_field(t, "sidebar_width") {
                cfg.sidebar_width = v.clamp(180.0, 420.0);
            } else if let Some(v) = parse_bool_field(t, "show_hidden") {
                cfg.show_hidden = v;
            } else if let Some(v) = parse_bool_field(t, "split_view") {
                cfg.split_view = v;
            } else if let Some(v) = parse_bool_field(t, "folders_first") {
                cfg.folders_first = v;
            } else if let Some(v) = parse_bool_field(t, "col_size") {
                cfg.columns.size = v;
            } else if let Some(v) = parse_bool_field(t, "col_kind") {
                cfg.columns.kind = v;
            } else if let Some(v) = parse_bool_field(t, "col_modified") {
                cfg.columns.modified = v;
            } else if let Some(v) = parse_bool_field(t, "col_permissions") {
                cfg.columns.permissions = v;
            } else if let Some(v) = parse_bool_field(t, "col_owner") {
                cfg.columns.owner = v;
            } else if let Some(v) = parse_bool_field(t, "col_extension") {
                cfg.columns.extension = v;
            } else if let Some(v) = parse_bool_field(t, "col_created") {
                cfg.columns.created = v;
            } else if let Some(v) = parse_str_field(t, "column_order") {
                let mut order = Vec::new();
                for part in v.split(',') {
                    if let Some(c) = ColumnKind::from_key(part) {
                        if !order.contains(&c) {
                            order.push(c);
                        }
                    }
                }
                for c in ColumnKind::ALL {
                    if !order.contains(&c) {
                        order.push(c);
                    }
                }
                cfg.column_order = order;
            } else if let Some(v) = parse_str_field(t, "column_widths") {
                for pair in v.split(',') {
                    if let Some((k, val)) = pair.split_once('=') {
                        if let (Some(col), Ok(w)) = (ColumnKind::from_key(k.trim()), val.trim().parse::<f32>()) {
                            cfg.set_column_width(col, w);
                        }
                    }
                }
            }
        }

        if !has_ssh_section {
            if let Some(bm) = read_koma_server_bookmark() {
                cfg.ssh_bookmarks.push(bm);
            }
        }
        // First-time migration from legacy `pinned_folders` into customizable `sidebar_favorites`
        if !has_favorites_section {
            let mut favs = default_sidebar_favorites();
            for lp in legacy_pinned {
                if !favs.iter().any(|f| f.path == lp.path) {
                    favs.push(lp);
                }
            }
            cfg.sidebar_favorites = favs;
        }
        cfg
    }
}

pub fn icon_for_favorite_path(path: &Path) -> &'static str {
    let low = path
        .file_name()
        .map(|s| s.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    match low.as_str() {
        "documents" | "documentos" => "󰈙",
        "downloads" => "󰇚",
        "pictures" | "imagens" => "󰉏",
        "screenshots" | "capturas" => "󰹑",
        "videos" | "vídeos" => "󰕧",
        "music" | "músicas" => "󰝚",
        "projects" | "projetos" => "󰲋",
        "livros" | "books" => "󰂺",
        _ => "󰉋",
    }
}

/// Default customizable favorites seeded on first launch (omits Home since Home is the only fixed shortcut,
/// and explicitly omits Desktop).
pub fn default_sidebar_favorites() -> Vec<SidebarFavorite> {
    let home = PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| "/".into()));
    let mut list: Vec<SidebarFavorite> = Vec::new();

    let candidates: &[(&str, &str, &[&str])] = &[
        ("󰈙", "Documentos", &["Documents", "Documentos"]),
        ("󰇚", "Downloads", &["Downloads"]),
        ("󰉏", "Imagens", &["Pictures", "Imagens"]),
        ("󰕧", "Vídeos", &["Videos", "Vídeos"]),
        ("󰝚", "Músicas", &["Music", "Músicas"]),
        ("󰲋", "Projetos", &["Projects", "Projetos"]),
    ];

    for (icon, label, names) in candidates {
        for name in *names {
            let p = home.join(name);
            if p.is_dir() {
                list.push(SidebarFavorite {
                    name: (*label).into(),
                    path: p,
                    icon: (*icon).into(),
                });
                break;
            }
        }
    }
    let pt_imagens = home.join("Imagens");
    let en_pics = home.join("Pictures");
    if pt_imagens.is_dir()
        && en_pics.is_dir()
        && Path::new(&pt_imagens).join("Screenshots").is_dir()
    {
        list.push(SidebarFavorite {
            name: "Capturas".into(),
            path: pt_imagens.join("Screenshots"),
            icon: "󰹑".into(),
        });
    }
    list
}

fn read_koma_server_bookmark() -> Option<SshBookmark> {
    let home = std::env::var("HOME").ok()?;
    let path = PathBuf::from(home).join(".config/koma/config.json");
    let raw = fs::read_to_string(path).ok()?;
    let mut in_server = false;
    let mut name = String::new();
    let mut host = String::new();
    let mut ts_host = String::new();
    let mut user = String::new();
    let mut remote_path = "/".to_string();

    for line in raw.lines() {
        let t = line.trim();
        if t.starts_with("\"server\"") {
            in_server = true;
            continue;
        }
        if in_server && t.starts_with('}') {
            break;
        }
        if !in_server {
            continue;
        }
        if let Some(v) = parse_str_field(t, "name") {
            name = v;
        } else if let Some(v) = parse_str_field(t, "tailscale_ip") {
            ts_host = v;
        } else if let Some(v) = parse_str_field(t, "ip") {
            host = v;
        } else if let Some(v) = parse_str_field(t, "ssh_user") {
            user = v;
        } else if let Some(v) = parse_str_field(t, "sftp_path") {
            if !v.is_empty() {
                remote_path = v;
            }
        }
    }

    if !ts_host.is_empty() {
        host = ts_host;
    }

    if host.is_empty() {
        return None;
    }
    if user.is_empty() {
        user = std::env::var("USER").unwrap_or_else(|_| "root".into());
    }
    if name.is_empty() {
        name = host.clone();
    }
    Some(SshBookmark {
        name,
        user,
        host,
        port: 22,
        remote_path,
    })
}

fn esc(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

fn unesc(s: &str) -> String {
    s.replace("\\\"", "\"").replace("\\\\", "\\")
}

fn parse_bool_field(line: &str, key: &str) -> Option<bool> {
    let prefix = format!("\"{key}\"");
    if !line.starts_with(&prefix) {
        return None;
    }
    let (_, rhs) = line.split_once(':')?;
    let v = rhs.trim().trim_end_matches(',');
    match v {
        "true" => Some(true),
        "false" => Some(false),
        _ => None,
    }
}

fn parse_f32_field(line: &str, key: &str) -> Option<f32> {
    let prefix = format!("\"{key}\"");
    if !line.starts_with(&prefix) {
        return None;
    }
    let (_, rhs) = line.split_once(':')?;
    rhs.trim().trim_end_matches(',').parse::<f32>().ok()
}

fn parse_str_field(line: &str, key: &str) -> Option<String> {
    let prefix = format!("\"{key}\"");
    if !line.starts_with(&prefix) {
        return None;
    }
    let (_, rhs) = line.split_once(':')?;
    let v = rhs.trim().trim_end_matches(',');
    if v.starts_with('"') && v.ends_with('"') && v.len() >= 2 {
        Some(unesc(&v[1..v.len() - 1]))
    } else {
        None
    }
}

fn extract_json_str(obj: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\"");
    let idx = obj.find(&needle)?;
    let rest = &obj[idx + needle.len()..];
    let colon = rest.find(':')?;
    let after = rest[colon + 1..].trim_start();
    if !after.starts_with('"') {
        return None;
    }
    let mut chars = after[1..].chars();
    let mut out = String::new();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            if let Some(esc_ch) = chars.next() {
                out.push(esc_ch);
            }
            continue;
        }
        if ch == '"' {
            return Some(out);
        }
        out.push(ch);
    }
    None
}

fn extract_json_u16(obj: &str, key: &str) -> Option<u16> {
    let needle = format!("\"{key}\"");
    let idx = obj.find(&needle)?;
    let rest = &obj[idx + needle.len()..];
    let colon = rest.find(':')?;
    let after = rest[colon + 1..].trim_start();
    let digits: String = after.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse::<u16>().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn column_order_move_and_shift_keep_all_columns() {
        let mut cfg = AppConfig::default();
        let orig_len = cfg.column_order.len();
        assert!(cfg.reorder_column(ColumnKind::Kind, ColumnKind::Name));
        assert_eq!(cfg.column_order.len(), orig_len);
        assert_eq!(cfg.column_order[0], ColumnKind::Kind);
        assert!(cfg.shift_visible_column_in_memory(ColumnKind::Kind, 1));
        assert_eq!(cfg.column_order[1], ColumnKind::Kind);
    }

    #[test]
    fn column_order_reorder_and_atomic_serialize_deserialize_roundtrip() {
        let mut cfg = AppConfig::default();
        // Default visible columns: Name, Size, Kind, Modified
        assert_eq!(
            cfg.visible_columns(),
            vec![
                ColumnKind::Name,
                ColumnKind::Size,
                ColumnKind::Kind,
                ColumnKind::Modified,
            ]
        );

        // Drag Modified before Size, then shift Kind left
        assert!(cfg.reorder_column(ColumnKind::Modified, ColumnKind::Size));
        assert_eq!(
            cfg.visible_columns(),
            vec![
                ColumnKind::Name,
                ColumnKind::Modified,
                ColumnKind::Size,
                ColumnKind::Kind,
            ]
        );
        assert!(cfg.shift_visible_column_in_memory(ColumnKind::Kind, -1));
        assert_eq!(
            cfg.visible_columns(),
            vec![
                ColumnKind::Name,
                ColumnKind::Modified,
                ColumnKind::Kind,
                ColumnKind::Size,
            ]
        );

        // Serialize -> atomic write to temp file -> read -> parse
        let tmp_dir =
            std::env::temp_dir().join(format!("okami-tana-config-test-{}", std::process::id()));
        let tmp_path = tmp_dir.join("config.json");
        let _ = fs::remove_dir_all(&tmp_dir);
        cfg.save_to(&tmp_path).expect("atomic save should succeed");
        let raw = fs::read_to_string(&tmp_path).expect("read saved config");
        let parsed = AppConfig::parse(&raw);
        assert_eq!(parsed.column_order, cfg.column_order);
        assert_eq!(parsed.visible_columns(), cfg.visible_columns());
        let _ = fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn column_kind_key_roundtrip() {
        for c in ColumnKind::ALL {
            assert_eq!(ColumnKind::from_key(c.key()), Some(c));
        }
        assert_eq!(ColumnKind::from_key("unknown"), None);
    }

    #[test]
    fn icon_for_favorite_path_matches_pt_and_en() {
        assert_eq!(icon_for_favorite_path(Path::new("/home/u/Documentos")), "󰈙");
        assert_eq!(icon_for_favorite_path(Path::new("/home/u/Downloads")), "󰇚");
        assert_eq!(icon_for_favorite_path(Path::new("/home/u/Capturas")), "󰹑");
    }

    #[test]
    fn extract_json_str_preserves_multibyte_utf8_and_nerd_icons() {
        let obj = r#"{"name": "Vídeos & Músicas", "icon": "󰈙", "path": "/home/u/Vídeos"}"#;
        assert_eq!(
            extract_json_str(obj, "name").as_deref(),
            Some("Vídeos & Músicas")
        );
        assert_eq!(extract_json_str(obj, "icon").as_deref(), Some("󰈙"));
        assert_eq!(
            extract_json_str(obj, "path").as_deref(),
            Some("/home/u/Vídeos")
        );
    }

    #[test]
    fn ssh_bookmark_detects_tailscale_lan_and_command() {
        let ts = SshBookmark {
            name: "servidor".into(),
            user: "servidor".into(),
            host: "100.64.0.2".into(),
            port: 22,
            remote_path: "/".into(),
        };
        assert!(ts.is_tailscale());
        assert!(!ts.is_lan());
        assert_eq!(ts.ssh_command(), "ssh servidor@100.64.0.2");

        let lan = SshBookmark {
            name: "servidor · LAN".into(),
            user: "servidor".into(),
            host: "192.168.1.20".into(),
            port: 2222,
            remote_path: "/".into(),
        };
        assert!(!lan.is_tailscale());
        assert!(lan.is_lan());
        assert_eq!(lan.ssh_command(), "ssh -p 2222 servidor@192.168.1.20");
    }
}

#[test]
fn flushes_latest_config_on_shutdown() {
    if std::env::var_os("TANA_WRITER_CHILD").is_some() {
        let writer = start_writer().unwrap();
        let mut config = AppConfig::default();
        for i in 0..100 {
            config.show_hidden = i % 2 == 1;
            config.save();
        }
        writer.finish();
        assert!(!save_failed());
        assert!(AppConfig::load().show_hidden);
        return;
    }
    let root = std::env::temp_dir().join(format!("tana-test-writer-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let status = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "config::flushes_latest_config_on_shutdown"])
        .env("HOME", &root)
        .env("TANA_WRITER_CHILD", "1")
        .status()
        .unwrap();
    assert!(status.success());
    assert!(root.join(".config/tana/config.json").is_file());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn split_ratio_roundtrip() {
    let mut cfg=AppConfig::parse("{}");
    assert_eq!(cfg.split_ratio,0.5);
    cfg.split_ratio=0.372;
    assert_eq!(AppConfig::parse(&cfg.to_json_string()).split_ratio,0.372);
}

#[test]
fn column_widths_persist_clamp_and_reset() {
    let mut cfg = AppConfig::parse("{}");
    assert_eq!(cfg.column_width(ColumnKind::Name), None);
    assert_eq!(cfg.column_width(ColumnKind::Size), Some(142.0));

    cfg.set_column_width(ColumnKind::Size, 260.0);
    cfg.set_column_width(ColumnKind::Kind, 10.0);
    cfg.set_column_width(ColumnKind::Modified, 9999.0);
    cfg.set_column_width(ColumnKind::Name, 300.0);

    let parsed = AppConfig::parse(&cfg.to_json_string());
    assert_eq!(parsed.column_width(ColumnKind::Size), Some(260.0));
    assert_eq!(parsed.column_width(ColumnKind::Kind), Some(56.0));
    assert_eq!(parsed.column_width(ColumnKind::Modified), Some(520.0));
    assert_eq!(parsed.column_width(ColumnKind::Name), None);

    cfg.reset_column_width(ColumnKind::Size);
    assert_eq!(cfg.column_width(ColumnKind::Size), Some(142.0));
    cfg.reset_all_column_widths();
    assert!(cfg.column_widths.is_empty());
}
