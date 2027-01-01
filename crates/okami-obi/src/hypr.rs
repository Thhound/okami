use std::collections::HashMap;
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use serde::Deserialize;

#[derive(Clone, Debug)]
#[allow(dead_code)]
pub struct WinItem {
    pub address: String,
    pub class: String,
    pub title: String,
    pub icon_path: Option<String>,
    pub glyph: &'static str,
    pub is_active: bool,
}

#[derive(Clone, Debug)]
pub struct WorkspaceEntry {
    pub id: i32,
    pub name: String,
    pub active: bool,
    pub windows: Vec<WinItem>,
}

#[derive(Clone, Debug, Default)]
pub struct HyprSnapshot {
    pub workspaces: Vec<WorkspaceEntry>,
    pub special_count: usize,
    pub special_open: bool,
}

#[derive(Deserialize)]
struct RawWorkspace {
    #[serde(default)]
    id: Option<i32>,
    #[serde(default)]
    name: String,
    #[serde(rename = "type", default)]
    ws_type: String,
    #[serde(default)]
    windows: usize,
}

#[derive(Deserialize)]
struct RawActiveWorkspace {
    #[serde(default)]
    id: Option<i32>,
}

#[derive(Deserialize)]
struct RawClientWs {
    #[serde(default)]
    id: Option<i32>,
    #[serde(default)]
    name: String,
    #[serde(rename = "type", default)]
    ws_type: String,
}

#[derive(Deserialize)]
struct RawClient {
    #[serde(default)]
    address: String,
    #[serde(default)]
    class: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    mapped: bool,
    #[serde(default)]
    hidden: bool,
    #[serde(default)]
    workspace: Option<RawClientWs>,
    #[serde(rename = "focusHistoryID", default)]
    focus_history_id: i32,
}

#[derive(Deserialize)]
struct RawActiveWindow {
    #[serde(default)]
    address: String,
}

#[derive(Deserialize)]
struct RawMonitor {
    #[serde(default)]
    width: i32,
    #[serde(default)]
    scale: f32,
    #[serde(default)]
    focused: bool,
    #[serde(rename = "specialWorkspace", default)]
    special_workspace: Option<RawClientWs>,
}

pub fn hypr_socket_dir() -> Option<PathBuf> {
    let rt = std::env::var("XDG_RUNTIME_DIR").ok()?;
    let sig = std::env::var("HYPRLAND_INSTANCE_SIGNATURE")
        .ok()
        .filter(|s| !s.is_empty())
        .or_else(|| {
            fs::read_dir(Path::new(&rt).join("hypr"))
                .ok()?
                .flatten()
                .find(|e| e.path().join(".socket.sock").exists())
                .map(|e| e.file_name().to_string_lossy().into_owned())
        })?;
    Some(PathBuf::from(rt).join("hypr").join(sig))
}

pub fn hypr_request(cmd: &str) -> Option<String> {
    let sock = hypr_socket_dir()?.join(".socket.sock");
    let mut stream = UnixStream::connect(sock).ok()?;
    let _ = stream.set_read_timeout(Some(Duration::from_millis(600)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(400)));
    stream.write_all(cmd.as_bytes()).ok()?;
    let _ = stream.shutdown(std::net::Shutdown::Write);
    let mut buf = String::new();
    stream.read_to_string(&mut buf).ok()?;
    Some(buf)
}

pub fn hypr_eval(lua_expr: &str) {
    static QUEUE: OnceLock<std::sync::mpsc::Sender<String>> = OnceLock::new();
    let tx = QUEUE.get_or_init(|| {
        let (tx, rx) = std::sync::mpsc::channel::<String>();
        std::thread::spawn(move || {
            for cmd in rx {
                let _ = hypr_request(&cmd);
            }
        });
        tx
    });
    let _ = tx.send(format!("eval {lua_expr}"));
}

pub fn focus_workspace(id: i32) {
    hypr_eval(&format!(
        "hl.dispatch(hl.dsp.focus({{ workspace = {id} }}))"
    ));
}

pub fn focus_workspace_rel(step: &str) {
    hypr_eval(&format!(
        "hl.dispatch(hl.dsp.focus({{ workspace = '{step}' }}))"
    ));
}

pub fn focus_window(addr: &str) {
    let clean = if addr.starts_with("0x") {
        addr.to_string()
    } else {
        format!("0x{addr}")
    };
    hypr_eval(&format!(
        "hl.dispatch(hl.dsp.focus({{ window = 'address:{clean}' }}))"
    ));
}

pub fn toggle_special_magic() {
    hypr_eval("hl.dispatch(hl.dsp.workspace.toggle_special('magic'))");
}

pub fn primary_monitor_logical_width() -> f32 {
    let Some(raw) = hypr_request("j/monitors") else {
        return 1920.0;
    };
    let Ok(mons) = serde_json::from_str::<Vec<RawMonitor>>(&raw) else {
        return 1920.0;
    };
    let chosen = mons.iter().find(|m| m.focused).or_else(|| mons.first());
    if let Some(m) = chosen {
        let scale = if m.scale > 0.1 { m.scale } else { 1.0 };
        let w = (m.width as f32) / scale;
        if w >= 400.0 {
            return w;
        }
    }
    1920.0
}

pub fn query_snapshot() -> Option<HyprSnapshot> {
    let workspaces_raw: Vec<RawWorkspace> =
        serde_json::from_str(&hypr_request("j/workspaces")?).ok()?;
    let active_ws_id =
        serde_json::from_str::<RawActiveWorkspace>(&hypr_request("j/activeworkspace")?)
            .ok()?
            .id?;
    let mut clients: Vec<RawClient> = serde_json::from_str(&hypr_request("j/clients")?).ok()?;
    let raw_awin = hypr_request("j/activewindow")?;
    let raw_mons = hypr_request("j/monitors")?;
    let active_addr = serde_json::from_str::<RawActiveWindow>(&raw_awin)
        .map(|w| w.address)
        .unwrap_or_default();
    let mons: Vec<RawMonitor> = serde_json::from_str(&raw_mons).ok()?;

    let special_open = mons.iter().any(|m| {
        m.special_workspace
            .as_ref()
            .is_some_and(|sw| !sw.name.is_empty())
    });

    // Sort clients consistently by address/focus so taskbar order stays stable
    clients.sort_by(|a, b| a.address.cmp(&b.address));

    let mut special_count: usize = 0;
    let mut by_ws: HashMap<i32, Vec<WinItem>> = HashMap::new();

    for c in clients {
        if !c.mapped || c.hidden {
            continue;
        }
        let Some(ws) = c.workspace else {
            continue;
        };
        if ws.ws_type == "special" || ws.name.starts_with("special:") {
            special_count += 1;
            continue;
        }
        let Some(ws_id) = ws.id else {
            continue;
        };
        let is_active = !active_addr.is_empty() && c.address == active_addr;
        let _ = c.focus_history_id;
        let icon_path = resolve_class_icon(&c.class);
        let glyph = class_fallback_glyph(&c.class);
        by_ws.entry(ws_id).or_default().push(WinItem {
            address: c.address,
            class: c.class,
            title: c.title,
            icon_path,
            glyph,
            is_active,
        });
    }

    let mut normal_ws: Vec<WorkspaceEntry> = workspaces_raw
        .into_iter()
        .filter(|w| w.ws_type != "special" && !w.name.starts_with("special:"))
        .filter_map(|w| {
            let id = w.id?;
            let windows = by_ws.remove(&id).unwrap_or_default();
            if w.windows == 0 && windows.is_empty() && id != active_ws_id {
                return None;
            }
            Some(WorkspaceEntry {
                id,
                name: if w.name.is_empty() {
                    id.to_string()
                } else {
                    w.name
                },
                active: id == active_ws_id,
                windows,
            })
        })
        .collect();

    if !normal_ws.iter().any(|w| w.id == active_ws_id) {
        let windows = by_ws.remove(&active_ws_id).unwrap_or_default();
        normal_ws.push(WorkspaceEntry {
            id: active_ws_id,
            name: active_ws_id.to_string(),
            active: true,
            windows,
        });
    }

    normal_ws.sort_by_key(|w| w.id);

    Some(HyprSnapshot {
        workspaces: normal_ws,
        special_count,
        special_open,
    })
}

fn is_relevant_wm_event(line: &str) -> bool {
    let ev = line.split(">>").next().unwrap_or("");
    matches!(
        ev,
        "workspace"
            | "workspacev2"
            | "focusedmon"
            | "focusedmonv2"
            | "activewindow"
            | "activewindowv2"
            | "openwindow"
            | "closewindow"
            | "movewindow"
            | "movewindowv2"
            | "createworkspace"
            | "createworkspacev2"
            | "destroyworkspace"
            | "destroyworkspacev2"
            | "activespecial"
            | "activespecialv2"
            | "monitoradded"
            | "monitorremoved"
            | "renameworkspace"
    )
}

/// Listen to compositor `.socket2.sock` / `okami-wm.sock` event stream (zero CPU when idle!).
pub fn listen_events(on_change: impl Fn() + Send + 'static) {
    let backend = okami_core::wm::default_backend();
    let mut delay = Duration::from_millis(250);
    loop {
        let sock = backend
            .event_socket_path()
            .or_else(|| hypr_socket_dir().map(|d| d.join(".socket2.sock")));
        if let Some(sock) = sock {
            if let Ok(stream) = UnixStream::connect(&sock) {
                on_change();
                let reader = BufReader::new(stream);
                for line in reader.lines().map_while(Result::ok) {
                    delay = Duration::from_millis(250);
                    if is_relevant_wm_event(&line) {
                        on_change();
                    }
                }
            }
        }
        std::thread::sleep(delay);
        delay = (delay * 2).min(Duration::from_secs(8));
    }
}

// =============================================================================
// DESKTOP ICON RESOLVER (cached in-memory for instant zero-I/O rendering)
// =============================================================================

static DESKTOP_ICON_INDEX: OnceLock<HashMap<String, String>> = OnceLock::new();
static RESOLVED_ICON_CACHE: OnceLock<Mutex<HashMap<String, Option<String>>>> = OnceLock::new();

fn build_desktop_index() -> HashMap<String, String> {
    let mut map = HashMap::new();
    let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".into());
    let dirs = [
        PathBuf::from(format!("{home}/.local/share/applications")),
        PathBuf::from("/usr/local/share/applications"),
        PathBuf::from("/usr/share/applications"),
    ];
    for dir in dirs {
        let Ok(rd) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in rd.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("desktop") {
                continue;
            }
            let Ok(txt) = fs::read_to_string(&path) else {
                continue;
            };
            let mut in_entry = false;
            let mut icon = None;
            let mut wm_class = None;
            let mut name = None;
            for line in txt.lines() {
                let l = line.trim();
                if l.starts_with('[') {
                    in_entry = l == "[Desktop Entry]";
                    continue;
                }
                if !in_entry {
                    continue;
                }
                if let Some(v) = l.strip_prefix("Icon=") {
                    icon = Some(v.trim().to_string());
                } else if let Some(v) = l.strip_prefix("StartupWMClass=") {
                    wm_class = Some(v.trim().to_lowercase());
                } else if let Some(v) = l.strip_prefix("Name=") {
                    name = Some(v.trim().to_lowercase());
                }
            }
            let Some(ic) = icon else {
                continue;
            };
            if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                map.entry(stem.to_lowercase()).or_insert_with(|| ic.clone());
            }
            if let Some(wc) = wm_class {
                map.insert(wc, ic.clone());
            }
            if let Some(nm) = name {
                map.entry(nm).or_insert_with(|| ic.clone());
            }
        }
    }
    map
}

fn find_raster_icon(icon_name: &str) -> Option<String> {
    let trimmed = icon_name.trim();
    if trimmed.is_empty() {
        return None;
    }
    let direct = Path::new(trimmed);
    if direct.is_absolute() && direct.is_file() {
        let ext = direct
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp" | "ico") {
            return Some(trimmed.to_string());
        }
    }

    let name = trimmed.trim_end_matches(".png").trim_end_matches(".svg");
    let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".into());
    let themes = [
        format!("{home}/.local/share/icons/hicolor"),
        "/usr/share/icons/hicolor".into(),
        "/usr/share/icons/Papirus".into(),
        "/usr/share/icons/Adwaita".into(),
        "/usr/share/icons/breeze".into(),
    ];
    let sizes = ["32x32", "48x48", "24x24", "64x64", "128x128", "256x256"];
    let cats = ["apps", "status", "places", "devices"];

    for t in &themes {
        let base = Path::new(t);
        if !base.exists() {
            continue;
        }
        for sz in &sizes {
            for cat in &cats {
                let p = base.join(sz).join(cat).join(format!("{name}.png"));
                if p.is_file() {
                    return Some(p.to_string_lossy().into_owned());
                }
            }
        }
    }
    for ext in ["png", "webp", "jpg"] {
        let p = PathBuf::from("/usr/share/pixmaps").join(format!("{name}.{ext}"));
        if p.is_file() {
            return Some(p.to_string_lossy().into_owned());
        }
    }
    None
}

pub fn resolve_class_icon(class: &str) -> Option<String> {
    let key = class.trim().to_lowercase();
    if key.is_empty() {
        return None;
    }
    // Use crisp monochrome Nerd Font glyphs for our Manga Suite apps so they look super cohesive
    if matches!(
        key.as_str(),
        "tana" | "myaku" | "cho" | "miru" | "koma" | "mado" | "hibiki" | "suzu"
    ) {
        return None;
    }

    let cache = RESOLVED_ICON_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(guard) = cache.lock() {
        if let Some(hit) = guard.get(&key) {
            return hit.clone();
        }
    }

    let idx = DESKTOP_ICON_INDEX.get_or_init(build_desktop_index);
    let icon_name = idx
        .get(&key)
        .cloned()
        .or_else(|| {
            // Try matching suffix (e.g. org.gnome.Nautilus -> nautilus)
            key.rsplit('.').next().and_then(|s| idx.get(s).cloned())
        })
        .unwrap_or_else(|| key.clone());

    let found = find_raster_icon(&icon_name).or_else(|| find_raster_icon(&key));
    if let Ok(mut guard) = cache.lock() {
        guard.insert(key, found.clone());
    }
    found
}

pub fn class_fallback_glyph(class: &str) -> &'static str {
    let l = class.to_lowercase();
    match l.as_str() {
        "tana" => "󰉋",
        "myaku" => "󰍛",
        "cho" => "󰒓",
        "miru" => "󰋩",
        "koma" => "󰕮",
        "mado" => "󰍉",
        "suzu" => "󰂚",
        _ if l.contains("kitty")
            || l.contains("alacritty")
            || l.contains("ghostty")
            || l.contains("foot")
            || l.contains("wezterm") =>
        {
            "󰆍"
        }
        _ if l.contains("helium")
            || l.contains("chrom")
            || l.contains("firefox")
            || l.contains("brave")
            || l.contains("zen") =>
        {
            "󰖟"
        }
        _ if l.contains("discord") || l.contains("vesktop") => "󰙯",
        _ if l.contains("steam") => "󰓓",
        _ if l.contains("spotify") => "󰓇",
        _ if l.contains("mpv") || l.contains("vlc") => "󰐊",
        _ if l.contains("obsidian") => "󰠮",
        _ if l.contains("antigravity") || l.contains("code") || l.contains("zed") => "󰨞",
        _ if l.contains("blender") => "󰂫",
        _ if l.contains("telegram") => "󰔁",
        _ if l.contains("whatsapp") => "󰖣",
        _ if l.contains("transmission") || l.contains("qbittorrent") => "󰇚",
        _ => "󰖯",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hyprland_057_special_workspace_without_id_deserializes() {
        let json = r#"[
            {"address":"1","id":1,"type":"normal","name":"1","windows":2},
            {"address":"special:magic","type":"special","name":"special:magic","windows":1}
        ]"#;
        let ws: Vec<RawWorkspace> = serde_json::from_str(json).unwrap();
        assert_eq!(ws.len(), 2);
        assert_eq!(ws[0].id, Some(1));
        assert_eq!(ws[1].id, None);
        assert_eq!(ws[1].ws_type, "special");
    }

    #[test]
    fn manga_suite_apps_use_cohesive_monochrome_glyphs() {
        assert_eq!(resolve_class_icon("tana"), None);
        assert_eq!(resolve_class_icon("myaku"), None);
        assert_eq!(resolve_class_icon("miru"), None);
        assert_eq!(class_fallback_glyph("tana"), "󰉋");
        assert_eq!(class_fallback_glyph("Discord"), "󰙯");
        assert_eq!(class_fallback_glyph("helium"), "󰖟");
    }

    #[test]
    fn clock_format_contains_time_and_pt_br_weekday() {
        let c = crate::services::format_clock_pt_br();
        assert!(c.starts_with("󰥔 "));
        assert!(c.contains(" · "));
        assert!(c.contains('/'));
    }

    #[test]
    fn tray_service_string_splits_bus_and_path() {
        let (b1, p1) = crate::tray::split_sni_service_pub(":1.42/org/ayatana/NotificationItem/app");
        assert_eq!(b1, ":1.42");
        assert_eq!(p1, "/org/ayatana/NotificationItem/app");
        let (b2, p2) = crate::tray::split_sni_service_pub("org.kde.StatusNotifierItem-123-1");
        assert_eq!(b2, "org.kde.StatusNotifierItem-123-1");
        assert_eq!(p2, "/StatusNotifierItem");
    }

    #[test]
    fn wm_event_filter_handles_truncated_or_malformed_lines_without_panic() {
        assert!(is_relevant_wm_event("activewindow>>kitty,terminal"));
        assert!(is_relevant_wm_event("workspacev2>>3,3"));
        assert!(!is_relevant_wm_event(""));
        assert!(!is_relevant_wm_event("truncated_no_sep"));
        assert!(!is_relevant_wm_event(">>missing_event"));
        assert!(!is_relevant_wm_event("unknown>>{\"broken\":"));
    }
}
