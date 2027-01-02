//! Aparência de superfície (opacidade, blur e som sutil de interface) da suíte Okami.
//!
//! Persistida atomicamente em `~/.config/okami/appearance.json`.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::atomic::write_atomic_str;
use crate::lua_config::config_dir;

/// Limite inferior de opacidade configurável (%).
pub const MIN_OPACITY_PCT: u8 = 80;
/// Limite superior de opacidade configurável (%).
pub const MAX_OPACITY_PCT: u8 = 100;
/// Piso mínimo de alpha para legibilidade em temas claros.
pub const LIGHT_MIN_ALPHA: f32 = 0.94;
/// Piso mínimo de alpha para legibilidade em temas escuros.
pub const DARK_MIN_ALPHA: f32 = 0.82;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SurfaceAppearance {
    pub opacity_pct: u8,
    pub blur: bool,
    pub app_sound: bool,
}

impl Default for SurfaceAppearance {
    fn default() -> Self {
        Self {
            opacity_pct: 96,
            blur: true,
            app_sound: false,
        }
    }
}

impl SurfaceAppearance {
    /// Retorna uma cópia com `opacity_pct` restringida a `80..=100`.
    pub fn clamped(self) -> Self {
        Self {
            opacity_pct: self.opacity_pct.clamp(MIN_OPACITY_PCT, MAX_OPACITY_PCT),
            ..self
        }
    }

    /// Calcula o alpha efetivo (`0.0..=1.0`) respeitando o piso mínimo de legibilidade
    /// (`0.94` em temas claros, `0.82` em temas escuros).
    pub fn effective_alpha(&self, is_dark: bool) -> f32 {
        let raw = f32::from(self.opacity_pct.clamp(MIN_OPACITY_PCT, MAX_OPACITY_PCT)) / 100.0;
        let floor = if is_dark {
            DARK_MIN_ALPHA
        } else {
            LIGHT_MIN_ALPHA
        };
        raw.clamp(floor, 1.0)
    }
}

/// Caminho padrão de `appearance.json` em `~/.config/okami/appearance.json`.
pub fn appearance_path() -> PathBuf {
    config_dir().join("appearance.json")
}

/// Carrega a configuração de aparência de `~/.config/okami/appearance.json`.
/// Retorna os padrões caso o arquivo não exista ou esteja inválido.
pub fn load_appearance() -> SurfaceAppearance {
    load_appearance_from(&appearance_path())
}

/// Salva atomicamente a configuração de aparência em `~/.config/okami/appearance.json`.
pub fn save_appearance(cfg: &SurfaceAppearance) -> io::Result<()> {
    save_appearance_to(&appearance_path(), cfg)
}

/// Retorna o alpha efetivo da configuração persistida, respeitando o piso mínimo de
/// legibilidade (`0.94` em temas claros, `0.82` em escuros).
pub fn effective_alpha(is_dark: bool) -> f32 {
    load_appearance().effective_alpha(is_dark)
}

/// Carrega a aparência de um caminho específico (útil para testes).
pub fn load_appearance_from(path: &Path) -> SurfaceAppearance {
    let Ok(raw) = fs::read_to_string(path) else {
        return SurfaceAppearance::default();
    };
    parse_appearance_json(&raw)
        .unwrap_or_default()
        .clamped()
}

/// Salva atomicamente a aparência em um caminho específico (útil para testes).
pub fn save_appearance_to(path: &Path, cfg: &SurfaceAppearance) -> io::Result<()> {
    let clamped = cfg.clamped();
    let json = format_appearance_json(&clamped);
    write_atomic_str(path, &json)
}

fn format_appearance_json(cfg: &SurfaceAppearance) -> String {
    format!(
        "{{\n  \"opacity_pct\": {},\n  \"blur\": {},\n  \"app_sound\": {}\n}}\n",
        cfg.opacity_pct, cfg.blur, cfg.app_sound
    )
}

fn parse_appearance_json(input: &str) -> Option<SurfaceAppearance> {
    let trimmed = input.trim();
    let body = trimmed.strip_prefix('{')?.strip_suffix('}')?.trim();
    let mut cfg = SurfaceAppearance::default();
    if body.is_empty() {
        return Some(cfg);
    }

    let mut rest = body;
    while !rest.is_empty() {
        rest = rest.trim_start();
        if rest.is_empty() {
            break;
        }
        let (key, after_key) = parse_json_string(rest)?;
        let after_colon = after_key.trim_start().strip_prefix(':')?.trim_start();
        let (val, after_val) = split_json_scalar(after_colon)?;

        match key {
            "opacity_pct" => {
                let parsed: i64 = val.parse().ok()?;
                cfg.opacity_pct = parsed.clamp(i64::from(MIN_OPACITY_PCT), i64::from(MAX_OPACITY_PCT)) as u8;
            }
            "blur" => {
                cfg.blur = parse_json_bool(val)?;
            }
            "app_sound" => {
                cfg.app_sound = parse_json_bool(val)?;
            }
            _ => {}
        }

        let after_val = after_val.trim_start();
        if after_val.is_empty() {
            break;
        }
        rest = after_val.strip_prefix(',')?;
    }

    Some(cfg.clamped())
}

fn parse_json_string(s: &str) -> Option<(&str, &str)> {
    let after_open = s.strip_prefix('"')?;
    let mut escaped = false;
    for (idx, ch) in after_open.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match ch {
            '\\' => escaped = true,
            '"' => return Some((&after_open[..idx], &after_open[idx + 1..])),
            _ => {}
        }
    }
    None
}

fn split_json_scalar(s: &str) -> Option<(&str, &str)> {
    if s.starts_with('"') {
        let (_, rest) = parse_json_string(s)?;
        let consumed = s.len() - rest.len();
        return Some((&s[..consumed], rest));
    }
    let end = s
        .find(|c: char| c == ',' || c.is_ascii_whitespace())
        .unwrap_or(s.len());
    if end == 0 {
        return None;
    }
    Some((&s[..end], &s[end..]))
}

fn parse_json_bool(s: &str) -> Option<bool> {
    match s {
        "true" => Some(true),
        "false" => Some(false),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn appearance_roundtrip_clamp_and_legibility_floors() {
        let dir = std::env::temp_dir().join(format!("okami-appearance-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("appearance.json");

        // Padrões quando ausente.
        let def = load_appearance_from(&path);
        assert_eq!(
            def,
            SurfaceAppearance {
                opacity_pct: 96,
                blur: true,
                app_sound: false,
            }
        );

        // Round-trip normal.
        let custom = SurfaceAppearance {
            opacity_pct: 88,
            blur: false,
            app_sound: true,
        };
        save_appearance_to(&path, &custom).unwrap();
        assert_eq!(load_appearance_from(&path), custom);

        // Clamp ao salvar valores fora de 80..=100.
        let too_low = SurfaceAppearance {
            opacity_pct: 40,
            blur: true,
            app_sound: false,
        };
        save_appearance_to(&path, &too_low).unwrap();
        assert_eq!(load_appearance_from(&path).opacity_pct, 80);

        let too_high = SurfaceAppearance {
            opacity_pct: 140,
            blur: false,
            app_sound: true,
        };
        save_appearance_to(&path, &too_high).unwrap();
        assert_eq!(load_appearance_from(&path).opacity_pct, 100);

        // Clamp ao carregar arquivo editado manualmente.
        write_atomic_str(
            &path,
            "{\n  \"opacity_pct\": 12,\n  \"blur\": true,\n  \"app_sound\": true\n}\n",
        )
        .unwrap();
        let loaded_low = load_appearance_from(&path);
        assert_eq!(loaded_low.opacity_pct, 80);
        assert!(loaded_low.blur);
        assert!(loaded_low.app_sound);

        // Pisos mínimos de legibilidade (claro >= 0.94, escuro >= 0.82).
        let low_cfg = SurfaceAppearance {
            opacity_pct: 80,
            blur: true,
            app_sound: false,
        };
        assert!((low_cfg.effective_alpha(false) - 0.94).abs() < 1e-6);
        assert!((low_cfg.effective_alpha(true) - 0.82).abs() < 1e-6);

        let mid_cfg = SurfaceAppearance {
            opacity_pct: 88,
            blur: true,
            app_sound: false,
        };
        assert!((mid_cfg.effective_alpha(false) - 0.94).abs() < 1e-6);
        assert!((mid_cfg.effective_alpha(true) - 0.88).abs() < 1e-6);

        let high_cfg = SurfaceAppearance {
            opacity_pct: 96,
            blur: true,
            app_sound: false,
        };
        assert!((high_cfg.effective_alpha(false) - 0.96).abs() < 1e-6);
        assert!((high_cfg.effective_alpha(true) - 0.96).abs() < 1e-6);

        let _ = fs::remove_dir_all(&dir);
    }
}
