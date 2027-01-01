use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use okami_core::atomic::write_atomic_str;
use serde::{Deserialize, Serialize};

use crate::canvas_ops::{copy_png_to_clipboard, encode_image};

pub const DEFAULT_SAVE_DIR: &str = "~/Imagens/Screenshots";
pub const SAVE_DIR_PRESETS: [&str; 4] = [
    "~/Imagens/Screenshots",
    "~/Imagens",
    "~/Downloads",
    "~/Desktop",
];
pub const FORMAT_OPTIONS: [&str; 3] = ["png", "jpg", "webp"];
pub const DELAY_OPTIONS: [u8; 3] = [0, 3, 5];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaptureMode {
    Full,
    Region,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MiruSettings {
    pub save_dir: String,
    pub format: String,
    pub auto_copy: bool,
    pub delay_secs: u8,
    pub include_cursor: bool,
}

impl Default for MiruSettings {
    fn default() -> Self {
        Self {
            save_dir: DEFAULT_SAVE_DIR.to_string(),
            format: "png".to_string(),
            auto_copy: true,
            delay_secs: 0,
            include_cursor: false,
        }
    }
}

impl MiruSettings {
    pub fn config_path() -> PathBuf {
        let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
        PathBuf::from(home).join(".config/okami/miru.json")
    }

    pub fn load() -> Self {
        Self::load_from(&Self::config_path())
    }

    pub fn load_from(path: &Path) -> Self {
        let Ok(raw) = fs::read_to_string(path) else {
            return Self::default();
        };
        let mut s: Self = serde_json::from_str(&raw).unwrap_or_default();
        s.normalize();
        s
    }

    pub fn save(&self) -> io::Result<()> {
        self.save_to(&Self::config_path())
    }

    pub fn save_to(&self, path: &Path) -> io::Result<()> {
        let mut normalized = self.clone();
        normalized.normalize();
        let json = serde_json::to_string_pretty(&normalized)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        write_atomic_str(path, &(json + "\n"))
    }

    pub fn normalize(&mut self) {
        if self.save_dir.trim().is_empty() {
            self.save_dir = DEFAULT_SAVE_DIR.to_string();
        }
        self.format = match self.format.trim().to_ascii_lowercase().as_str() {
            "jpg" | "jpeg" => "jpg".to_string(),
            "webp" => "webp".to_string(),
            _ => "png".to_string(),
        };
        self.delay_secs = match self.delay_secs {
            0 | 3 | 5 => self.delay_secs,
            d if d < 2 => 0,
            d if d < 4 => 3,
            _ => 5,
        };
    }

    pub fn normalized_format(&self) -> &'static str {
        match self.format.trim().to_ascii_lowercase().as_str() {
            "jpg" | "jpeg" => "jpg",
            "webp" => "webp",
            _ => "png",
        }
    }

    pub fn resolved_save_dir(&self) -> PathBuf {
        expand_tilde(&self.save_dir)
    }
}

pub fn expand_tilde(path: &str) -> PathBuf {
    let trimmed = path.trim();
    if let Some(rest) = trimmed.strip_prefix("~/") {
        if let Ok(home) = std::env::var("HOME") {
            return PathBuf::from(home).join(rest);
        }
    } else if trimmed == "~" {
        if let Ok(home) = std::env::var("HOME") {
            return PathBuf::from(home);
        }
    }
    PathBuf::from(trimmed)
}

fn timestamp_slug() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as libc::time_t)
        .unwrap_or(0);
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    let ok = unsafe { !libc::localtime_r(&secs, &mut tm).is_null() };
    if ok {
        format!(
            "{:04}{:02}{:02}_{:02}{:02}{:02}",
            tm.tm_year + 1900,
            tm.tm_mon + 1,
            tm.tm_mday,
            tm.tm_hour,
            tm.tm_min,
            tm.tm_sec
        )
    } else {
        format!("{secs}")
    }
}

fn unique_screenshot_path(dir: &Path, ext: &str) -> PathBuf {
    let stem = format!("screenshot_{}", timestamp_slug());
    let mut candidate = dir.join(format!("{stem}.{ext}"));
    let mut idx = 2u32;
    while candidate.exists() {
        candidate = dir.join(format!("{stem}_{idx}.{ext}"));
        idx += 1;
    }
    candidate
}

/// Captura tela inteira (`grim`) ou região selecionada (`slurp` + `grim -g`),
/// respeitando `delay_secs`, `include_cursor`, `save_dir`, `format` e `auto_copy`.
pub fn capture_screenshot(mode: CaptureMode, settings: &MiruSettings) -> Result<PathBuf, String> {
    let result=capture_inner(mode,settings);
    okami_core::diagnostics::record(okami_core::diagnostics::Event::Capture,result.is_err().then_some(-1));
    result
}
fn capture_inner(mode: CaptureMode, settings:&MiruSettings)->Result<PathBuf,String>{
    let region_geom = if mode == CaptureMode::Region {
        let out = Command::new("slurp")
            .output()
            .map_err(|e| format!("Falha ao executar slurp: {e}"))?;
        if !out.status.success() {
            return Err("Captura de região cancelada".into());
        }
        let geom = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if geom.is_empty() {
            return Err("Captura de região cancelada".into());
        }
        Some(geom)
    } else {
        None
    };

    if settings.delay_secs > 0 {
        thread::sleep(Duration::from_secs(settings.delay_secs as u64));
    }

    let save_dir = settings.resolved_save_dir();
    fs::create_dir_all(&save_dir)
        .map_err(|e| format!("Falha ao criar pasta {}: {e}", save_dir.display()))?;

    let mut grim = Command::new("grim");
    if settings.include_cursor {
        grim.arg("-c");
    }
    if let Some(ref geom) = region_geom {
        grim.args(["-g", geom]);
    }
    // Captura em PNG via stdout para permitir auto_copy sem re-encode e conversão opcional para jpg/webp
    grim.args(["-t", "png", "-"]);

    let out = grim
        .output()
        .map_err(|e| format!("Falha ao executar grim: {e}"))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(if stderr.is_empty() {
            "grim falhou ao capturar tela".into()
        } else {
            format!("grim erro: {stderr}")
        });
    }

    let png_bytes = out.stdout;
    if png_bytes.is_empty() {
        return Err("grim retornou imagem vazia".into());
    }

    let ext = settings.normalized_format();
    let target = unique_screenshot_path(&save_dir, ext);

    let file_bytes = if ext == "png" {
        png_bytes.clone()
    } else {
        let dyn_img = image::load_from_memory(&png_bytes)
            .map_err(|e| format!("Falha ao decodificar captura: {e}"))?;
        encode_image(&dyn_img.into_rgba8(), ext)?
    };

    fs::write(&target, &file_bytes)
        .map_err(|e| format!("Falha ao salvar print em {}: {e}", target.display()))?;

    if settings.auto_copy {
        let _ = copy_png_to_clipboard(&png_bytes);
    }

    Ok(target)
}

/// Abre a pasta de capturas no Okami Tana (com fallback para `okami tana` e `xdg-open`).
pub fn open_dir_in_tana(dir: &Path) -> Result<(), String> {
    let _ = fs::create_dir_all(dir);
    let dir_str = dir.to_string_lossy().into_owned();

    let spawned = Command::new("tana")
        .arg(&dir_str)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .or_else(|_| {
            Command::new("okami")
                .args(["tana", &dir_str])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
        })
        .or_else(|_| {
            Command::new("xdg-open")
                .arg(&dir_str)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
        });

    spawned
        .map(|_| ())
        .map_err(|e| format!("Falha ao abrir pasta no Tana: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn miru_settings_save_load_roundtrip() {
        let dir = std::env::temp_dir().join(format!("okami-miru-settings-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let cfg = dir.join("miru.json");

        // Missing file returns defaults
        let def = MiruSettings::load_from(&cfg);
        assert_eq!(def, MiruSettings::default());
        assert_eq!(def.save_dir, "~/Imagens/Screenshots");
        assert_eq!(def.format, "png");
        assert!(def.auto_copy);
        assert_eq!(def.delay_secs, 0);
        assert!(!def.include_cursor);

        // Custom values roundtrip atomically
        let custom = MiruSettings {
            save_dir: "~/Imagens/Capturas".into(),
            format: "webp".into(),
            auto_copy: false,
            delay_secs: 5,
            include_cursor: true,
        };
        custom.save_to(&cfg).expect("save_to");
        let loaded = MiruSettings::load_from(&cfg);
        assert_eq!(loaded, custom);

        // Normalization of invalid values
        fs::write(
            &cfg,
            r#"{"save_dir":"","format":"JPEG","auto_copy":true,"delay_secs":99,"include_cursor":false}"#,
        )
        .unwrap();
        let norm = MiruSettings::load_from(&cfg);
        assert_eq!(norm.save_dir, DEFAULT_SAVE_DIR);
        assert_eq!(norm.format, "jpg");
        assert_eq!(norm.delay_secs, 5);

        let _ = fs::remove_dir_all(&dir);
    }
}
