use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use okami_core::atomic::write_atomic_str;
use okami_core::lua_config::load_theme_registry;
use okami_theme::AppId;

use crate::theme::ToolReport;

// =============================================================================
// DISPLAYS (Hyprland monitors + safe apply + persistent save + DRM report)
// =============================================================================

#[derive(Clone, Debug)]
pub struct MonitorInfo {
    pub name: String,
    pub description: String,
    pub width: u32,
    pub height: u32,
    pub x: i32,
    pub y: i32,
    pub refresh: f32,
    pub scale: f32,
    pub transform: u8, // 0=0°, 1=90°, 2=180°, 3=270°
    pub available_modes: Vec<String>,
}

impl MonitorInfo {
    pub fn current_mode_str(&self) -> String {
        format!("{}x{}@{:.2}", self.width, self.height, self.refresh)
    }

    pub fn position_str(&self) -> String {
        format!("{}x{}", self.x, self.y)
    }

    pub fn current_spec(&self) -> String {
        build_monitor_spec(
            &self.name,
            &self.current_mode_str(),
            &self.position_str(),
            self.scale,
            self.transform,
        )
    }
}

pub fn read_hypr_monitors() -> Vec<MonitorInfo> {
    let Ok(raw) = okami_core::wm::default_backend().query_json("monitors") else {
        return Vec::new();
    };
    let mut monitors = Vec::new();

    for chunk in split_top_level_json_objects(&raw) {
        let name = extract_json_str(chunk, "name").unwrap_or_default();
        if name.is_empty() {
            continue;
        }
        let description = extract_json_str(chunk, "description").unwrap_or_default();
        let width = extract_json_num(chunk, "width").unwrap_or(1920.0) as u32;
        let height = extract_json_num(chunk, "height").unwrap_or(1080.0) as u32;
        let x = extract_json_num(chunk, "x").unwrap_or(0.0) as i32;
        let y = extract_json_num(chunk, "y").unwrap_or(0.0) as i32;
        let refresh = extract_json_num(chunk, "refreshRate").unwrap_or(60.0) as f32;
        let scale = extract_json_num(chunk, "scale").unwrap_or(1.0) as f32;
        let transform = extract_json_num(chunk, "transform").unwrap_or(0.0) as u8;

        let mut modes = Vec::new();
        if let Some(m_idx) = chunk.find("\"availableModes\"") {
            if let Some(a_start) = chunk[m_idx..].find('[') {
                if let Some(a_end) = chunk[m_idx + a_start..].find(']') {
                    let arr = &chunk[m_idx + a_start + 1..m_idx + a_start + a_end];
                    for part in arr.split(',') {
                        let s = part.trim().trim_matches('"').trim();
                        if !s.is_empty() && !modes.iter().any(|x| x == s) {
                            modes.push(s.to_string());
                        }
                    }
                }
            }
        }
        modes.truncate(12);

        monitors.push(MonitorInfo {
            name,
            description,
            width,
            height,
            x,
            y,
            refresh,
            scale,
            transform,
            available_modes: modes,
        });
    }
    monitors
}

fn split_top_level_json_objects(raw: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut depth = 0usize;
    let mut in_str = false;
    let mut esc = false;
    let mut start: Option<usize> = None;

    for (i, b) in raw.bytes().enumerate() {
        if in_str {
            if esc {
                esc = false;
            } else if b == b'\\' {
                esc = true;
            } else if b == b'"' {
                in_str = false;
            }
            continue;
        }
        match b {
            b'"' => in_str = true,
            b'{' => {
                if depth == 0 {
                    start = Some(i);
                }
                depth += 1;
            }
            b'}' => {
                if depth > 0 {
                    depth -= 1;
                    if depth == 0 {
                        if let Some(s) = start.take() {
                            out.push(&raw[s..=i]);
                        }
                    }
                }
            }
            _ => {}
        }
    }
    out
}

/// Apply a Hyprland 0.57+ Lua `hl.monitor(...)` spec via `WmBackend`.
pub fn apply_monitor_spec(lua_spec: &str) -> Result<(), String> {
    okami_core::wm::default_backend().eval_config(lua_spec)
}

pub fn validate_monitor_params(
    width: u32,
    height: u32,
    refresh: f32,
    scale: f32,
) -> Result<(), String> {
    if width < 320 || height < 200 || width > 16384 || height > 16384 {
        return Err(format!("Resolução inválida: {width}x{height}"));
    }
    if !refresh.is_finite() || refresh <= 0.0 || refresh > 1000.0 {
        return Err(format!("Taxa de atualização inválida: {refresh}"));
    }
    if !scale.is_finite() || scale <= 0.0 || !(0.5..=4.0).contains(&scale) {
        return Err(format!("Escala inválida: {scale}"));
    }
    Ok(())
}

pub fn build_monitor_spec(
    name: &str,
    mode: &str,
    position: &str,
    scale: f32,
    transform: u8,
) -> String {
    let clean_mode = mode.trim_end_matches("Hz");
    let safe_scale = if scale.is_finite() && scale > 0.0 {
        scale.clamp(0.75, 2.5)
    } else {
        1.0
    };
    let safe_tr = transform.min(3);
    format!(
        "hl.monitor({{ output = \"{}\", mode = \"{}\", position = \"{}\", scale = {:.2}, transform = {} }})",
        name.replace('"', ""),
        clean_mode.replace('"', ""),
        position.replace('"', ""),
        safe_scale,
        safe_tr
    )
}

pub fn monitor_override_path() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/".into());
    PathBuf::from(home).join(".config/hypr/monitor_overrides.lua")
}

pub fn has_monitor_override() -> bool {
    monitor_override_path().is_file()
}

pub fn save_monitors_for_boot(monitors: &[MonitorInfo]) -> Result<String, String> {
    if monitors.is_empty() {
        return Err("Nenhum monitor ativo para salvar".into());
    }
    let mut out = String::from("-- Gerado pelo Okami cho (Tela · override de boot)\n\n");
    for m in monitors {
        out.push_str(&m.current_spec());
        out.push('\n');
    }
    write_atomic_str(&monitor_override_path(), &out)
        .map_err(|e| format!("Erro ao salvar monitor_overrides.lua: {e}"))?;
    Ok("✓ Configuração atual salva para os próximos boots".into())
}

pub fn clear_monitor_override() -> Result<String, String> {
    let p = monitor_override_path();
    if p.exists() {
        fs::remove_file(&p).map_err(|e| format!("Erro ao remover override: {e}"))?;
    }
    let _ = Command::new("hyprctl").arg("reload").output();
    Ok("✓ Override de boot removido (padrão do hyprland.lua restaurado)".into())
}

pub fn run_display_diagnostics() -> ToolReport {
    let mons = Command::new("hyprctl")
        .arg("monitors")
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default();

    let mut drm_lines = Vec::new();
    if let Ok(rd) = fs::read_dir("/sys/class/drm") {
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().into_owned();
            if n.contains('-') {
                let st = fs::read_to_string(e.path().join("status"))
                    .unwrap_or_default()
                    .trim()
                    .to_string();
                if st == "connected" {
                    drm_lines.push(format!("{n}: {st}"));
                }
            }
        }
    }
    let aq = std::env::var("AQ_DRM_DEVICES").unwrap_or_else(|_| "(automático)".into());
    ToolReport {
        title: "Diagnóstico de Tela & DRM".into(),
        subtitle: "hyprctl monitors + /sys/class/drm".into(),
        ok: !mons.is_empty(),
        summary_pills: vec![
            ("CONECTORES".into(), drm_lines.join(", ")),
            ("AQ_DRM".into(), aq),
        ],
        output: mons.trim().to_string(),
    }
}

// =============================================================================
// VISUAL & WALLPAPERS (replaces Python/GTK4 hyprset cleanly!)
// =============================================================================

#[derive(Clone, Debug)]
pub struct VisualSettings {
    pub layout: String, // "dwindle" | "master" | "scrolling"
    pub gaps_in: u32,
    pub gaps_out: u32,
    pub border_size: u32,
    pub rounding: u32,
    pub animations: bool,
    pub blur: bool,
    pub shadow: bool,
    pub wallpaper: String,
}

impl Default for VisualSettings {
    fn default() -> Self {
        let home = std::env::var("HOME").unwrap_or_else(|_| "/".into());
        Self {
            layout: "dwindle".into(),
            gaps_in: 6,
            gaps_out: 10,
            border_size: 2,
            rounding: 0,
            animations: true,
            blur: false,
            shadow: false,
            wallpaper: format!("{home}/.config/hypr/wallpaper.png"),
        }
    }
}

impl VisualSettings {
    pub fn load_from(path: &Path) -> Self {
        let Ok(raw) = fs::read_to_string(path) else {
            return Self::default();
        };
        let mut s = Self::default();
        if let Some(v) = extract_json_str(&raw, "layout") {
            if matches!(v.as_str(), "dwindle" | "master" | "scrolling") {
                s.layout = v;
            }
        }
        if let Some(v) = extract_json_num(&raw, "gaps_in") {
            s.gaps_in = (v as u32).min(24);
        }
        if let Some(v) = extract_json_num(&raw, "gaps_out") {
            s.gaps_out = (v as u32).min(32);
        }
        if let Some(v) = extract_json_num(&raw, "border_size") {
            s.border_size = (v as u32).min(5);
        }
        if let Some(v) = extract_json_num(&raw, "rounding") {
            s.rounding = (v as u32).min(16);
        }
        if let Some(v) = extract_json_bool(&raw, "animations_enabled") {
            s.animations = v;
        }
        if let Some(v) = extract_json_bool(&raw, "blur_enabled") {
            s.blur = v;
        }
        if let Some(v) = extract_json_bool(&raw, "shadow_enabled") {
            s.shadow = v;
        }
        if let Some(v) = extract_json_str(&raw, "wallpaper") {
            if !v.is_empty() {
                s.wallpaper = v;
            }
        }
        s
    }

    pub fn load() -> Self {
        let home = std::env::var("HOME").unwrap_or_else(|_| "/".into());
        let path = PathBuf::from(&home).join(".config/hypr/visual-settings.json");
        Self::load_from(&path)
    }

    /// Persiste atomicamente `visual-settings.json` e `visual_overrides.lua` com as cores do tema ativo.
    pub fn write_files_to(
        &self,
        hypr_dir: &Path,
        theme_id: &str,
        active_border: &str,
        inactive_border: &str,
    ) -> Result<String, String> {
        let _ = fs::create_dir_all(hypr_dir);

        let json = format!(
            "{{\n  \"theme\": \"{}\",\n  \"layout\": \"{}\",\n  \"gaps_in\": {},\n  \"gaps_out\": {},\n  \"border_size\": {},\n  \"rounding\": {},\n  \"active_opacity\": 1.0,\n  \"inactive_opacity\": 1.0,\n  \"blur_enabled\": {},\n  \"blur_size\": 3,\n  \"blur_passes\": 1,\n  \"shadow_enabled\": {},\n  \"animations_enabled\": {},\n  \"wallpaper\": \"{}\"\n}}\n",
            theme_id.replace('\\', "\\\\").replace('"', "\\\""),
            self.layout,
            self.gaps_in,
            self.gaps_out,
            self.border_size,
            self.rounding,
            self.blur,
            self.shadow,
            self.animations,
            self.wallpaper.replace('\\', "\\\\").replace('"', "\\\"")
        );
        write_atomic_str(&hypr_dir.join("visual-settings.json"), &json)
            .map_err(|e| format!("Falha ao salvar visual-settings.json: {e}"))?;

        let lua_body = format!(
            "hl.config({{\n\
            \x20   general = {{\n\
            \x20       layout      = \"{}\",\n\
            \x20       gaps_in     = {},\n\
            \x20       gaps_out    = {},\n\
            \x20       border_size = {},\n\
            \x20       col = {{\n\
            \x20           active_border   = \"{active_border}\",\n\
            \x20           inactive_border = \"{inactive_border}\",\n\
            \x20       }},\n\
            \x20   }},\n\
            \x20   decoration = {{\n\
            \x20       rounding         = {},\n\
            \x20       active_opacity   = 1.00,\n\
            \x20       inactive_opacity = 1.00,\n\
            \x20       blur = {{\n\
            \x20           enabled  = {},\n\
            \x20           size     = 3,\n\
            \x20           passes   = 1,\n\
            \x20           vibrancy = 0.00,\n\
            \x20       }},\n\
            \x20       shadow = {{\n\
            \x20           enabled = {},\n\
            \x20           range   = 6,\n\
            \x20           color   = 0x22000000,\n\
            \x20       }},\n\
            \x20   }},\n\
            \x20   animations = {{\n\
            \x20       enabled = {},\n\
            \x20   }},\n\
            }})\n",
            self.layout,
            self.gaps_in,
            self.gaps_out,
            self.border_size,
            self.rounding,
            self.blur,
            self.shadow,
            self.animations
        );
        let lua_file = format!("-- Gerado pelo Okami cho (Visual & Hyprland)\n\n{lua_body}");
        write_atomic_str(&hypr_dir.join("visual_overrides.lua"), &lua_file)
            .map_err(|e| format!("Falha ao salvar visual_overrides.lua: {e}"))?;

        Ok(lua_body)
    }

    pub fn save_and_apply(&self) -> Result<String, String> {
        let home = std::env::var("HOME").unwrap_or_else(|_| "/".into());
        let hypr_dir = PathBuf::from(&home).join(".config/hypr");
        let reg = load_theme_registry();
        let spec = reg
            .find(&reg.global)
            .unwrap_or_else(|| reg.resolve_for(AppId::Cho));

        let lua_body = self.write_files_to(
            &hypr_dir,
            &spec.id,
            &spec.hypr_active_border(),
            &spec.hypr_inactive_border(),
        )?;

        let eval_ok = Command::new("hyprctl")
            .args(["eval", &lua_body])
            .output()
            .ok()
            .map(|o| {
                o.status.success()
                    && String::from_utf8_lossy(&o.stdout).trim().eq_ignore_ascii_case("ok")
            })
            .unwrap_or(false);
        if !eval_ok {
            let _ = Command::new("hyprctl")
                .args(["reload", "config-only"])
                .output();
        }
        Ok("✓ Ajustes visuais salvos e aplicados".into())
    }
}

pub fn primary_wallpaper_dir() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/".into());
    let custom = PathBuf::from(&home).join("Pictures/00 - Papéis de parede");
    if custom.is_dir() {
        custom
    } else {
        PathBuf::from(&home).join(".config/hypr")
    }
}

pub fn apply_wallpaper(path: &Path) -> Result<String, String> {
    if !path.is_file() {
        return Err("Arquivo de wallpaper não encontrado".into());
    }
    let home = std::env::var("HOME").unwrap_or_else(|_| "/".into());
    if crate::helpers::animated(path){return crate::helpers::play(path);}
    crate::helpers::stop_wall()?;
    let hp_conf = PathBuf::from(&home).join(".config/hypr/hyprpaper.conf");
    let p_str = path.to_string_lossy();
    let conf = format!(
        "ipc = true\nsplash = false\n\nwallpaper {{\n    monitor =\n    path = {p_str}\n    fit_mode = cover\n}}\n"
    );
    write_atomic_str(&hp_conf, &conf)
        .map_err(|e| format!("Erro ao gravar hyprpaper.conf: {e}"))?;

    // Hyprpaper 0.8.5 exige nome explícito do monitor no IPC (ex.: "HDMI-A-1,/caminho,cover").
    let monitors = read_hypr_monitors();
    if monitors.is_empty() {
        let _ = Command::new("hyprctl")
            .args(["hyprpaper", "wallpaper", &format!(",{p_str},cover")])
            .output();
    } else {
        for m in &monitors {
            let _ = Command::new("hyprctl")
                .args(["hyprpaper", "wallpaper", &format!("{},{p_str},cover", m.name)])
                .output();
        }
    }

    // Confirma via listactive se o wallpaper realmente mudou; caso contrário reinicia o hyprpaper pelo compositor.
    let active_out = Command::new("hyprctl")
        .args(["hyprpaper", "listactive"])
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default();
    if !active_out.contains(p_str.as_ref()) {
        let _ = Command::new("pkill").args(["-x", "hyprpaper"]).output();
        std::thread::sleep(std::time::Duration::from_millis(160));
        let _ = Command::new("hyprctl")
            .args(["eval", "hl.dispatch(hl.dsp.exec_cmd(\"hyprpaper\"))"])
            .output();
    }

    let name = path
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    Ok(format!("✓ Wallpaper aplicado: {name}"))
}

pub fn scan_wallpapers() -> Vec<PathBuf> {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/".into());
    let dirs = [
        PathBuf::from(&home).join(".config/hypr"),
        PathBuf::from(&home).join("Pictures/00 - Papéis de parede"),
        PathBuf::from(&home).join("Pictures/01 - WallpaperBrowser"),
        PathBuf::from(&home).join("Pictures"),
    ];
    let mut out = Vec::new();
    for dir in dirs {
        let Ok(rd) = fs::read_dir(&dir) else {
            continue;
        };
        for item in rd.flatten() {
            let p = item.path();
            if !p.is_file() {
                continue;
            }
            let ext = p
                .extension()
                .map(|e| e.to_string_lossy().to_lowercase())
                .unwrap_or_default();
            if (crate::helpers::animated(&p) || matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp")) && !out.contains(&p) {
                out.push(p);
            }
        }
    }
    out.sort();

    out
}

// =============================================================================
// DEFAULT APPS (XDG MIME — stops random apps hijacking .mp4 / folders / web!)
// =============================================================================

#[derive(Clone, Debug)]
pub struct MimeCategoryRow {
    pub label: &'static str,
    pub icon: &'static str,
    pub primary_mime: &'static str,
    pub all_mimes: &'static [&'static str],
    pub current_desktop: String,
    pub current_label: String,
    pub candidates: Vec<(String, String)>, // (desktop_id, human_name)
}

pub fn scan_default_apps() -> Vec<MimeCategoryRow> {
    let specs: &[(&str, &str, &str, &[&str], &[&str])] = &[
        (
            "Vídeos",
            "󰕧",
            "video/mp4",
            &[
                "video/mp4",
                "video/x-matroska",
                "video/webm",
                "video/x-msvideo",
                "video/quicktime",
                "video/mpeg",
                "video/ogg",
                "video/x-flv",
            ],
            &["mpv.desktop", "vlc.desktop", "io.github.celluloid_player.Celluloid.desktop"],
        ),
        (
            "Arquivos / Pastas",
            "󰉋",
            "inode/directory",
            &["inode/directory"],
            &["tana.desktop", "thunar.desktop"],
        ),
        (
            "Navegador Web",
            "󰖟",
            "x-scheme-handler/https",
            &[
                "x-scheme-handler/http",
                "x-scheme-handler/https",
                "text/html",
                "application/xhtml+xml",
            ],
            &["helium.desktop", "firefox.desktop", "chromium.desktop"],
        ),
        (
            "Imagens",
            "󰈟",
            "image/png",
            &["image/png", "image/jpeg", "image/webp", "image/gif", "image/bmp"],
            &["miru.desktop", "imv.desktop", "org.gnome.Loupe.desktop", "gwenview.desktop", "helium.desktop"],
        ),
        (
            "Documentos PDF",
            "󰈦",
            "application/pdf",
            &["application/pdf"],
            &["helium.desktop", "org.pwmt.zathura.desktop", "okular.desktop", "firefox.desktop"],
        ),
        (
            "Texto & Código",
            "󰨞",
            "text/plain",
            &["text/plain", "text/markdown"],
            &["dev.zed.Zed.desktop", "antigravity-app.desktop", "obsidian.desktop"],
        ),
        (
            "Áudio",
            "󰝚",
            "audio/mpeg",
            &["audio/mpeg", "audio/flac", "audio/ogg", "audio/wav", "audio/x-wav"],
            &["mpv.desktop", "vlc.desktop"],
        ),
    ];

    let desktop_map = scan_desktop_mime_map();
    let mut rows = Vec::new();

    for (label, icon, primary, all_mimes, preferred) in specs {
        let cur = Command::new("xdg-mime")
            .args(["query", "default", primary])
            .output()
            .ok()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .unwrap_or_default();

        let mut candidates: Vec<(String, String)> = Vec::new();
        for &pref in *preferred {
            if let Some((human, _)) = desktop_map.get(pref) {
                candidates.push((pref.to_string(), human.clone()));
            }
        }
        // Also include any installed .desktop that declares primary_mime
        for (desk_id, (human, mimes)) in &desktop_map {
            if mimes.iter().any(|m| m == primary)
                && !candidates.iter().any(|(id, _)| id == desk_id)
            {
                candidates.push((desk_id.clone(), human.clone()));
            }
        }
        if !cur.is_empty() && !candidates.iter().any(|(id, _)| id == &cur) {
            let h = desktop_map
                .get(&cur)
                .map(|(n, _)| n.clone())
                .unwrap_or_else(|| cur.clone());
            candidates.insert(0, (cur.clone(), h));
        }

        let cur_label = desktop_map
            .get(&cur)
            .map(|(n, _)| n.clone())
            .unwrap_or_else(|| if cur.is_empty() { "Não definido".into() } else { cur.clone() });

        rows.push(MimeCategoryRow {
            label,
            icon,
            primary_mime: primary,
            all_mimes,
            current_desktop: cur,
            current_label: cur_label,
            candidates,
        });
    }
    rows
}

pub fn set_default_for_mimes(desktop_id: &str, mimes: &[&str]) -> Result<String, String> {
    let mut cmd = Command::new("xdg-mime");
    cmd.arg("default").arg(desktop_id);
    for m in mimes {
        cmd.arg(m);
    }
    let out = cmd
        .output()
        .map_err(|e| format!("Falha ao executar xdg-mime: {e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    if mimes.contains(&"inode/directory"){
        let data=std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).unwrap_or_else(||PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".local/share"));
        let path=data.join("dbus-1/services/org.freedesktop.FileManager1.service");
        let marker="# Okami FileManager1";
        let owned=fs::read_to_string(&path).is_ok_and(|s|s.starts_with(marker));
        if desktop_id=="tana.desktop" && (owned || !path.exists()){
            let exe=std::env::current_exe().map_err(|e|e.to_string())?;
            let entry=format!("{marker}\n[D-BUS Service]\nName=org.freedesktop.FileManager1\nExec=\"{}\" tana --file-manager-service\n",exe.display());
            write_atomic_str(&path,&entry).map_err(|e|e.to_string())?;
        }else if desktop_id!="tana.desktop" && owned{
            fs::remove_file(path).map_err(|e|e.to_string())?;
        }
    }
    Ok(format!("✓ Definido como padrão: {desktop_id}"))
}

fn scan_desktop_mime_map() -> std::collections::HashMap<String, (String, Vec<String>)> {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/".into());
    let dirs = [
        PathBuf::from(&home).join(".local/share/applications"),
        PathBuf::from("/usr/share/applications"),
    ];
    let mut map = std::collections::HashMap::new();
    for dir in dirs {
        let Ok(rd) = fs::read_dir(&dir) else {
            continue;
        };
        for item in rd.flatten() {
            let p = item.path();
            if p.extension().and_then(|e| e.to_str()) != Some("desktop") {
                continue;
            }
            let Some(id) = p.file_name().map(|s| s.to_string_lossy().into_owned()) else {
                continue;
            };
            if map.contains_key(&id) {
                continue;
            }
            let Ok(raw) = fs::read_to_string(&p) else {
                continue;
            };
            let mut in_main = false;
            let mut name = String::new();
            let mut mimes = Vec::new();
            let mut no_disp = false;
            for line in raw.lines() {
                let t = line.trim();
                if t.starts_with('[') && t.ends_with(']') {
                    in_main = t == "[Desktop Entry]";
                    continue;
                }
                if !in_main {
                    continue;
                }
                if let Some((k, v)) = t.split_once('=') {
                    match k.trim() {
                        "Name" if name.is_empty() => name = v.trim().to_string(),
                        "Name[pt_BR]" => name = v.trim().to_string(),
                        "MimeType" => {
                            mimes = v
                                .split(';')
                                .map(|s| s.trim().to_string())
                                .filter(|s| !s.is_empty())
                                .collect();
                        }
                        "NoDisplay" => no_disp = v.trim().eq_ignore_ascii_case("true"),
                        _ => {}
                    }
                }
            }
            if !name.is_empty() && !no_disp {
                map.insert(id, (name, mimes));
            }
        }
    }
    map
}

fn extract_json_str(block: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\"");
    let idx = block.find(&needle)?;
    let rest = &block[idx + needle.len()..];
    let colon = rest.find(':')?;
    let after = rest[colon + 1..].trim_start();
    if !after.starts_with('"') {
        return None;
    }
    let bytes = after.as_bytes();
    let mut i = 1;
    let mut out = String::new();
    while i < bytes.len() {
        if bytes[i] == b'\\' && i + 1 < bytes.len() {
            out.push(bytes[i + 1] as char);
            i += 2;
            continue;
        }
        if bytes[i] == b'"' {
            return Some(out);
        }
        let ch = after[i..].chars().next()?;
        out.push(ch);
        i += ch.len_utf8();
    }
    None
}

fn extract_json_num(block: &str, key: &str) -> Option<f64> {
    let needle = format!("\"{key}\"");
    let idx = block.find(&needle)?;
    let rest = &block[idx + needle.len()..];
    let colon = rest.find(':')?;
    let after = rest[colon + 1..].trim_start();
    let num: String = after
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.' || *c == '-')
        .collect();
    num.parse::<f64>().ok()
}

fn extract_json_bool(block: &str, key: &str) -> Option<bool> {
    let needle = format!("\"{key}\"");
    let idx = block.find(&needle)?;
    let rest = &block[idx + needle.len()..];
    let colon = rest.find(':')?;
    let after = rest[colon + 1..].trim_start();
    if after.starts_with("true") {
        Some(true)
    } else if after.starts_with("false") {
        Some(false)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validate_monitor_params_rejects_invalid_values() {
        assert!(validate_monitor_params(1920, 1080, 60.0, 1.0).is_ok());
        assert!(validate_monitor_params(2560, 1440, 144.0, 1.25).is_ok());
        assert!(validate_monitor_params(0, 1080, 60.0, 1.0).is_err());
        assert!(validate_monitor_params(1920, 0, 60.0, 1.0).is_err());
        assert!(validate_monitor_params(1920, 1080, 0.0, 1.0).is_err());
        assert!(validate_monitor_params(1920, 1080, -60.0, 1.0).is_err());
        assert!(validate_monitor_params(1920, 1080, 60.0, 0.0).is_err());
        assert!(validate_monitor_params(1920, 1080, 60.0, -1.0).is_err());
        assert!(validate_monitor_params(1920, 1080, f32::NAN, 1.0).is_err());
        assert!(validate_monitor_params(1920, 1080, 60.0, f32::INFINITY).is_err());
    }

    #[test]
    fn visual_settings_persist_atomically_with_real_theme_borders() {
        let dir = std::env::temp_dir().join(format!("okami-cho-vis-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let vis = VisualSettings {
            layout: "master".into(),
            gaps_in: 8,
            gaps_out: 14,
            border_size: 2,
            rounding: 10,
            animations: true,
            blur: true,
            shadow: false,
            wallpaper: "/tmp/okami-wall.png".into(),
        };
        let lua = vis
            .write_files_to(&dir, "jornal", "rgba(158, 42, 43, 1.00)", "rgba(210, 200, 184, 0.85)")
            .unwrap();
        assert!(lua.contains("rgba(158, 42, 43, 1.00)"));

        let reloaded = VisualSettings::load_from(&dir.join("visual-settings.json"));
        assert_eq!(reloaded.layout, "master");
        assert_eq!(reloaded.gaps_in, 8);
        assert_eq!(reloaded.gaps_out, 14);
        assert_eq!(reloaded.rounding, 10);
        assert!(reloaded.blur);

        let raw_json = fs::read_to_string(dir.join("visual-settings.json")).unwrap();
        assert!(raw_json.contains("\"theme\": \"jornal\""));
        let _ = fs::remove_dir_all(&dir);
    }
}

pub fn solid_wallpaper(hex:&str)->Result<PathBuf,String>{
    let digits=hex.trim().trim_start_matches('#');
    let value=u32::from_str_radix(digits,16).ok().filter(|_|digits.len()==6 && digits.bytes().all(|c|c.is_ascii_hexdigit())).ok_or("Use uma cor como #FF1838")?;
    let dir=okami_core::lua_config::config_dir().join("wallpapers");
    std::fs::create_dir_all(&dir).map_err(|e|e.to_string())?;
    let path=dir.join(format!("solid-{value:06x}.png"));
    image::RgbImage::from_pixel(32,32,image::Rgb([(value>>16) as u8,(value>>8) as u8,value as u8])).save(&path).map_err(|e|e.to_string())?;
    Ok(path)
}
#[test]
fn reject_invalid_hex(){assert!(solid_wallpaper("#12345z").is_err());assert!(solid_wallpaper("abcdefghi").is_err());}

/// A separate process restores the mode on timeout or EOF (Cho crashed).
pub fn guard_display(spec:&str)->Result<std::process::Child,String>{
    Command::new("bash").args(["-c",r#"if ! read -r -t 10 action || [[ "$action" != keep ]]; then exec hyprctl eval "$1"; fi"#,"okami-revert",spec])
        .stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::null()).spawn().map_err(|e|e.to_string())
}
