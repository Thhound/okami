use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use image::imageops::FilterType;
use image::{ImageBuffer, Rgba, RgbaImage};
use serde::{Deserialize, Serialize};

pub fn runtime_dir() -> PathBuf {
    std::env::var("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("/tmp"))
}

pub fn socket_path() -> PathBuf {
    runtime_dir().join("suzu.sock")
}

pub fn icons_dir() -> PathBuf {
    runtime_dir().join("suzu-icons")
}

pub fn config_path() -> PathBuf {
    let base = std::env::var("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| "/tmp".into())).join(".config")
        });
    base.join("suzu").join("config.json")
}

pub fn history_path() -> PathBuf {
    let base = std::env::var("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| "/tmp".into())).join(".cache")
        });
    base.join("suzu").join("history.json")
}

pub fn now_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Urgency {
    Low = 0,
    Normal = 1,
    Critical = 2,
}

impl Urgency {
    pub fn from_u8(v: u8) -> Self {
        match v {
            0 => Self::Low,
            2 => Self::Critical,
            _ => Self::Normal,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotifAction {
    pub key: String,
    pub label: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NotifItem {
    pub id: u32,
    pub app_name: String,
    pub summary: String,
    pub body: String,
    pub icon_path: Option<String>,
    pub urgency: Urgency,
    pub actions: Vec<NotifAction>,
    pub progress: Option<u8>,
    pub otp_code: Option<String>,
    pub created_unix_ms: u64,
    pub timeout_ms: u64,
    pub remaining_ms: u64,
    pub transient: bool,
    pub resident: bool,
    pub sync_tag: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct UiSnapshot {
    pub toasts: Vec<NotifItem>,
    pub history: Vec<NotifItem>,
    pub center_open: bool,
    pub dnd: bool,
    pub timers_paused: bool,
    pub timeout_normal_ms: u64,
    pub now_unix_ms: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SuzuConfig {
    pub dnd: bool,
    pub timeout_low_ms: u64,
    pub timeout_normal_ms: u64,
    pub max_visible_toasts: usize,
    pub max_history: usize,
}

impl Default for SuzuConfig {
    fn default() -> Self {
        Self {
            dnd: false,
            timeout_low_ms: 3000,
            timeout_normal_ms: 4000,
            max_visible_toasts: 4,
            max_history: 80,
        }
    }
}

impl SuzuConfig {
    pub fn load() -> Self {
        let p = config_path();
        fs::read_to_string(p)
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        let p = config_path();
        if let Some(parent) = p.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = fs::write(p, json);
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum ClientCommand {
    Subscribe,
    SubscribeStatus,
    ToggleCenter,
    OpenCenter,
    CloseCenter,
    ToggleDnd,
    SetDnd { enabled: bool },
    SetTimeout { normal_ms: u64 },
    DismissToast { id: u32 },
    DismissAllToasts,
    RemoveHistory { id: u32 },
    ClearHistory,
    InvokeAction { id: u32, key: String },
    PauseTimers { id: Option<u32> },
    Status,
    Count,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum DaemonMessage {
    Snapshot(UiSnapshot),
    ShutdownUi,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CliResponse {
    pub ok: bool,
    pub message: String,
    pub count: usize,
    pub active_toasts: usize,
    pub dnd: bool,
    pub center_open: bool,
    #[serde(default)]
    pub timeout_normal_ms: u64,
}

const MAX_MARKUP_BYTES: usize = 16 * 1024;

/// Remove HTML/Pango markup tags safely while decoding common entities.
pub fn strip_markup(input: &str) -> String {
    let bounded = if input.len() > MAX_MARKUP_BYTES {
        let mut cut = MAX_MARKUP_BYTES;
        while cut > 0 && !input.is_char_boundary(cut) {
            cut -= 1;
        }
        &input[..cut]
    } else {
        input
    };
    let mut out = String::with_capacity(bounded.len());
    let mut chars = bounded.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '<' {
            let mut tag = String::new();
            let mut closed = false;
            for tc in chars.by_ref() {
                if tc == '>' {
                    closed = true;
                    break;
                }
                tag.push(tc);
                if tag.len() > 160 {
                    break;
                }
            }
            if closed {
                let lower = tag.trim().to_ascii_lowercase();
                if lower == "br" || lower == "br/" || lower == "br /" || lower == "/p" {
                    out.push('\n');
                }
            } else {
                out.push('<');
                out.push_str(&tag);
            }
        } else {
            out.push(c);
        }
    }

    let decoded = out
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&nbsp;", " ");

    // Collapse excessive whitespace/blank lines cleanly
    let mut cleaned_lines: Vec<String> = Vec::new();
    for line in decoded.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            if cleaned_lines.last().is_some_and(|l| !l.is_empty()) {
                cleaned_lines.push(String::new());
            }
        } else {
            cleaned_lines.push(trimmed.to_string());
        }
    }
    while cleaned_lines.last().is_some_and(|l| l.is_empty()) {
        cleaned_lines.pop();
    }
    cleaned_lines.join("\n")
}

/// Detect likely 2FA / OTP verification code in summary or body.
pub fn extract_otp_code(summary: &str, body: &str) -> Option<String> {
    let combined = format!("{summary} {body}");
    let lower = combined.to_lowercase();
    let has_keyword = [
        "código", "codigo", "code", "otp", "2fa", "verific", "token", "autentic", "pin",
        "acesso", "confirm", "login", "passcode", "security",
    ]
    .iter()
    .any(|kw| lower.contains(kw));
    if !has_keyword {
        return None;
    }

    // Look for 6-8 digit numeric tokens (or 3+3 split like 123-456)
    for raw in combined.split(|c: char| c.is_whitespace() || matches!(c, ':' | ',' | '.' | ';' | '(' | ')' | '[' | ']' | '"' | '\'')) {
        if raw.is_empty() {
            continue;
        }
        let compact: String = raw.chars().filter(|c| c.is_ascii_digit()).collect();
        let non_sep = raw
            .chars()
            .all(|c| c.is_ascii_digit() || c == '-');
        if non_sep && (compact.len() == 6 || compact.len() == 8 || (compact.len() == 5 && raw.len() == 5)) {
            // Avoid matching obvious years like 2026 or timestamps
            if !(compact.len() == 4) {
                return Some(compact);
            }
        }
    }
    None
}

pub fn format_relative_time(created_ms: u64, now_ms: u64) -> String {
    let diff_s = now_ms.saturating_sub(created_ms) / 1000;
    if diff_s < 45 {
        "agora".into()
    } else if diff_s < 3600 {
        format!("{}m", diff_s / 60)
    } else if diff_s < 86_400 {
        format!("{}h", diff_s / 3600)
    } else {
        format!("{}d", diff_s / 86_400)
    }
}

pub fn truncate_chars(s: &str, max: usize) -> String {
    let mut it = s.chars();
    let taken: String = it.by_ref().take(max).collect();
    if it.next().is_some() {
        format!("{taken}…")
    } else {
        taken
    }
}

pub fn app_fallback_icon(app_name: &str) -> &'static str {
    let l = app_name.to_lowercase();
    if l.contains("discord") || l.contains("vesktop") {
        "󰙯"
    } else if l.contains("steam") {
        "󰓓"
    } else if l.contains("spotify") || l.contains("music") || l.contains("mpv") {
        "󰎆"
    } else if l.contains("helium") || l.contains("chrom") || l.contains("firefox") || l.contains("brave") {
        "󰖟"
    } else if l.contains("telegram") || l.contains("whatsapp") || l.contains("signal") {
        "󰍡"
    } else if l.contains("tana") || l.contains("arquiv") {
        "󰉋"
    } else if l.contains("miru") || l.contains("print") || l.contains("shot") || l.contains("grim") {
        "󰄀"
    } else if l.contains("network") || l.contains("wifi") || l.contains("nm-") {
        "󰤨"
    } else if l.contains("bluetooth") || l.contains("blueman") {
        "󰂯"
    } else if l.contains("battery") || l.contains("power") || l.contains("upower") {
        "󰁹"
    } else if l.contains("mail") || l.contains("thunderbird") {
        "󰇮"
    } else if l.contains("terminal") || l.contains("kitty") || l.contains("alacritty") || l.contains("ghostty") {
        "󰆍"
    } else {
        "󰂚"
    }
}

fn is_supported_raster(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "png" | "jpg" | "jpeg" | "webp" | "bmp" | "ico" | "gif"
    )
}

pub fn resolve_icon_path(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }

    let direct = if let Some(stripped) = trimmed.strip_prefix("file://") {
        PathBuf::from(stripped)
    } else {
        PathBuf::from(trimmed)
    };

    if direct.is_absolute() && direct.is_file() && is_supported_raster(&direct) {
        return Some(direct.to_string_lossy().into_owned());
    }

    // Lookup icon name in common Freedesktop icon themes (raster PNGs for clean GPUI rendering)
    let name = trimmed.trim_end_matches(".png").trim_end_matches(".svg");
    if name.contains('/') {
        return None;
    }

    let sizes = ["48x48", "32x32", "64x64", "128x128", "256x256"];
    let categories = ["apps", "status", "devices", "actions", "places", "emblems"];
    let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".into());
    let themes = [
        format!("{home}/.local/share/icons/hicolor"),
        "/usr/share/icons/hicolor".to_string(),
        "/usr/share/icons/Papirus".to_string(),
        "/usr/share/icons/Adwaita".to_string(),
        "/usr/share/icons/breeze".to_string(),
    ];

    for theme_dir in &themes {
        let base = Path::new(theme_dir);
        if !base.exists() {
            continue;
        }
        for sz in &sizes {
            for cat in &categories {
                let cand = base.join(sz).join(cat).join(format!("{name}.png"));
                if cand.is_file() {
                    return Some(cand.to_string_lossy().into_owned());
                }
            }
        }
    }

    for ext in ["png", "jpg", "webp"] {
        let pix = PathBuf::from("/usr/share/pixmaps").join(format!("{name}.{ext}"));
        if pix.is_file() {
            return Some(pix.to_string_lossy().into_owned());
        }
    }

    None
}

// Validate before copying the D-Bus array or allocating the RGBA surface.
pub(crate) fn valid_hint(w:i32,h:i32,stride:i32,alpha:bool,bits:i32,channels:i32,len:usize)->bool {
    if !(1..=4096).contains(&w) || !(1..=4096).contains(&h)
        || bits != 8 || channels != if alpha {4} else {3}
        || stride < w * channels || len > 16 * 1024 * 1024 {
        return false;
    }
    let last = i64::from(h-1) * i64::from(stride) + i64::from(w * channels);
    last <= len as i64 && len as i64 <= i64::from(h) * i64::from(stride)
}

#[test]
fn image_hint_bounds() {
    assert!(!valid_hint(0,2,8,false,8,3,14));
    assert!(valid_hint(2,2,8,false,8,3,14));
    assert!(valid_hint(2,2,8,true,8,4,16));
    assert!(!valid_hint(2,2,5,false,8,3,12));
    assert!(!valid_hint(2,2,8,true,8,4,15));
    assert!(!valid_hint(2,2,i32::MAX,true,8,4,16));
    assert!(!valid_hint(4096,4096,16384,true,8,4,67108864));
}

/// Convert Freedesktop D-Bus `image-data` / `icon_data` raw pixel buffer into a crisp 48px PNG.
pub fn save_raw_image_hint(
    notif_id: u32,
    width: i32,
    height: i32,
    rowstride: i32,
    has_alpha: bool,
    bits_per_sample: i32,
    channels: i32,
    data: &[u8],
) -> Option<String> {
    if !valid_hint(width,height,rowstride,has_alpha,bits_per_sample,channels,data.len()) {
        return None;
    }
    let (w,h,rs,ch) = (width as u32,height as u32,rowstride as usize,channels as usize);
    let mut rgba: RgbaImage = ImageBuffer::new(w, h);
    for y in 0..h {
        let row_off = (y as usize) * rs;
        for x in 0..w {
            let off = row_off + (x as usize) * ch;
            let r = data[off];
            let g = data[off + 1];
            let b = data[off + 2];
            let a = if has_alpha && ch == 4 { data[off + 3] } else { 255 };
            rgba.put_pixel(x, y, Rgba([r, g, b, a]));
        }
    }

    // Downscale nicely to 48px max dimension so UI loads fast with minimal memory
    let final_img = if w > 48 || h > 48 {
        image::imageops::resize(&rgba, 48, 48, FilterType::Triangle)
    } else {
        rgba
    };

    let dir = icons_dir();
    let _ = fs::create_dir_all(&dir);
    let out = dir.join(format!("notif_{notif_id}.png"));
    final_img.save(&out).ok()?;
    Some(out.to_string_lossy().into_owned())
}

pub fn cleanup_icon_file(icon_path: &Option<String>) {
    let Some(p) = icon_path else {
        return;
    };
    let dir = icons_dir();
    let pb = PathBuf::from(p);
    if pb.starts_with(&dir) {
        let _ = fs::remove_file(pb);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strip_markup_removes_tags_and_decodes_entities() {
        let raw = "<b>Alerta</b> &amp; <i>status</i><br/>Linha &lt;2&gt; &quot;ok&quot;";
        assert_eq!(strip_markup(raw), "Alerta & status\nLinha <2> \"ok\"");
    }

    #[test]
    fn strip_markup_handles_unclosed_tags_utf8_and_huge_payloads() {
        let unclosed = "<b>Aviso 🚀 sem fechar <a href=\"x\"";
        let res = strip_markup(unclosed);
        assert!(res.contains("Aviso 🚀 sem fechar"));

        let huge = "á🚀".repeat(20_000); // > 100 KB multibyte UTF-8
        assert!(huge.len() > 64 * 1024);
        let trimmed = strip_markup(&huge);
        assert!(!trimmed.is_empty());
        assert!(trimmed.len() <= MAX_MARKUP_BYTES);
    }

    #[test]
    fn extract_otp_detects_2fa_and_ignores_regular_numbers() {
        assert_eq!(
            extract_otp_code("Código de verificação", "Use 482910 para entrar."),
            Some("482910".into())
        );
        assert_eq!(
            extract_otp_code("2FA Login", "Token: 123-456"),
            Some("123456".into())
        );
        assert_eq!(
            extract_otp_code("Download concluído", "Arquivo 20261228 salvo."),
            None
        );
    }

    #[test]
    fn format_relative_time_scales_properly() {
        let base = 1_000_000_000u64;
        assert_eq!(format_relative_time(base, base + 20_000), "agora");
        assert_eq!(format_relative_time(base, base + 180_000), "3m");
        assert_eq!(format_relative_time(base, base + 7_200_000), "2h");
        assert_eq!(format_relative_time(base, base + 172_800_000), "2d");
    }

    #[test]
    fn truncate_chars_handles_multibyte_utf8() {
        assert_eq!(truncate_chars("Notificação", 6), "Notifi…");
        assert_eq!(truncate_chars("curto", 10), "curto");
    }

    #[test]
    fn config_serde_roundtrip() {
        let cfg = SuzuConfig {
            dnd: true,
            timeout_low_ms: 4500,
            timeout_normal_ms: 6000,
            max_visible_toasts: 3,
            max_history: 50,
        };
        let json = serde_json::to_string(&cfg).unwrap();
        let parsed: SuzuConfig = serde_json::from_str(&json).unwrap();
        assert!(parsed.dnd);
        assert_eq!(parsed.timeout_normal_ms, 6000);
        assert_eq!(app_fallback_icon("Discord"), "󰙯");
    }
}
