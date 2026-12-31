use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

use okami_core::atomic::write_atomic_str;

use crate::apps::AppEntry;

pub const MAX_GRID_FAVORITES: usize = 9;
pub const MAX_RAIL_FAVORITES: usize = 8;

/// Built-in quiet sidebar shortcut tokens (can be mixed with user-pinned `.desktop` IDs).
pub const RAIL_BUILTIN_CHO: &str = "@cho";
pub const RAIL_BUILTIN_TANA: &str = "@tana";
pub const RAIL_BUILTIN_CLIP: &str = "@clip";
pub const RAIL_BUILTIN_POWER: &str = "@power";

#[derive(Clone, Debug, Default)]
pub struct MadoConfig {
    /// Favoritos principais (atalhos 1..=9 na grade).
    pub favorites: Vec<String>,
    /// Segundo conjunto de favoritos: barra lateral esquerda ("quietinhos"),
    /// incluindo Cho, Tana, apps fixados pelo usuário, Clipboard e Energia.
    pub rail_favorites: Vec<String>,
    /// Custom user category overrides: desktop_id -> category key ("jogos", "codigo", ...).
    pub category_overrides: HashMap<String, String>,
    /// Launch count per desktop_id so search ranks most-used apps first.
    pub usage_counts: HashMap<String, u32>,
}

pub fn config_path() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/".into());
    PathBuf::from(home).join(".config/mado/config.json")
}

impl MadoConfig {
    pub fn load(installed_apps: &[AppEntry]) -> Self {
        let path = config_path();
        if let Ok(raw) = fs::read_to_string(&path) {
            let (mut cfg, had_rail) = Self::parse(&raw);
            let mut dirty = false;
            if cfg.favorites.is_empty() {
                cfg.seed_default_favorites(installed_apps);
                dirty = true;
            }
            if !had_rail {
                cfg.seed_default_rail_favorites();
                dirty = true;
            }
            if dirty {
                cfg.save();
            }
            return cfg;
        }
        let mut cfg = Self::default();
        cfg.seed_default_favorites(installed_apps);
        cfg.seed_default_rail_favorites();
        cfg.save();
        cfg
    }

    fn seed_default_favorites(&mut self, apps: &[AppEntry]) {
        let preferred = [
            "helium.desktop",
            "discord.desktop",
            "steam.desktop",
            "kitty.desktop",
            "tana.desktop",
            "dev.zed.Zed.desktop",
            "antigravity-app.desktop",
            "obsidian.desktop",
            "blender.desktop",
            "myaku.desktop",
            "mpv.desktop",
            "firefox.desktop",
        ];
        for id in preferred {
            if self.favorites.len() >= MAX_GRID_FAVORITES {
                break;
            }
            if apps.iter().any(|a| a.id == id) && !self.favorites.iter().any(|f| f == id) {
                self.favorites.push(id.to_string());
            }
        }
        for app in apps {
            if self.favorites.len() >= MAX_GRID_FAVORITES {
                break;
            }
            if !self.favorites.contains(&app.id) {
                self.favorites.push(app.id.clone());
            }
        }
    }

    pub fn seed_default_rail_favorites(&mut self) {
        self.rail_favorites = vec![
            RAIL_BUILTIN_CHO.to_string(),
            RAIL_BUILTIN_TANA.to_string(),
            RAIL_BUILTIN_CLIP.to_string(),
            RAIL_BUILTIN_POWER.to_string(),
        ];
    }

    pub fn save(&self) {
        let path = config_path();
        let out = self.serialize();
        let _ = write_atomic_str(&path, &out);
    }

    pub fn serialize(&self) -> String {
        let mut out = String::new();
        out.push_str("{\n");

        out.push_str("  \"favorites\": [\n");
        let fav_len = self.favorites.len().min(MAX_GRID_FAVORITES);
        for (i, fav) in self.favorites.iter().take(MAX_GRID_FAVORITES).enumerate() {
            let comma = if i + 1 < fav_len { "," } else { "" };
            out.push_str(&format!("    \"{}\"{}\n", esc(fav), comma));
        }
        out.push_str("  ],\n");

        out.push_str("  \"rail_favorites\": [\n");
        let rail_len = self.rail_favorites.len().min(MAX_RAIL_FAVORITES);
        for (i, fav) in self.rail_favorites.iter().take(MAX_RAIL_FAVORITES).enumerate() {
            let comma = if i + 1 < rail_len { "," } else { "" };
            out.push_str(&format!("    \"{}\"{}\n", esc(fav), comma));
        }
        out.push_str("  ],\n");

        out.push_str("  \"category_overrides\": {\n");
        let mut ov: Vec<(&String, &String)> = self.category_overrides.iter().collect();
        ov.sort_by(|a, b| a.0.cmp(b.0));
        for (i, (k, v)) in ov.iter().enumerate() {
            let comma = if i + 1 < ov.len() { "," } else { "" };
            out.push_str(&format!("    \"{}\": \"{}\"{}\n", esc(k), esc(v), comma));
        }
        out.push_str("  },\n");

        out.push_str("  \"usage_counts\": {\n");
        let mut us: Vec<(&String, &u32)> = self.usage_counts.iter().collect();
        us.sort_by(|a, b| a.0.cmp(b.0));
        for (i, (k, v)) in us.iter().enumerate() {
            let comma = if i + 1 < us.len() { "," } else { "" };
            out.push_str(&format!("    \"{}\": {}{}\n", esc(k), v, comma));
        }
        out.push_str("  }\n");
        out.push_str("}\n");
        out
    }

    pub fn record_launch(&mut self, id: &str) {
        *self.usage_counts.entry(id.to_string()).or_insert(0) += 1;
        self.save();
    }

    pub fn toggle_favorite(&mut self, id: &str) -> Result<bool, String> {
        if let Some(pos) = self.favorites.iter().position(|f| f == id) {
            self.favorites.remove(pos);
            self.save();
            return Ok(false);
        }
        if self.favorites.len() >= MAX_GRID_FAVORITES {
            return Err("Limite de 9 favoritos (1–9) atingido".into());
        }
        self.favorites.push(id.to_string());
        self.save();
        Ok(true)
    }

    /// Coloca ou move um app diretamente para um slot (0..9) dos favoritos 1–9 via Drag & Drop.
    pub fn drop_favorite_at(&mut self, id: &str, target_idx: usize) -> Result<usize, String> {
        if let Some(old_pos) = self.favorites.iter().position(|f| f == id) {
            self.favorites.remove(old_pos);
            let idx = target_idx.min(self.favorites.len());
            self.favorites.insert(idx, id.to_string());
            self.save();
            return Ok(idx + 1);
        }
        if self.favorites.len() >= MAX_GRID_FAVORITES {
            if target_idx < self.favorites.len() {
                self.favorites[target_idx] = id.to_string();
                self.save();
                return Ok(target_idx + 1);
            }
            return Err("Limite de 9 favoritos (1–9) atingido".into());
        }
        let idx = target_idx.min(self.favorites.len());
        self.favorites.insert(idx, id.to_string());
        self.save();
        Ok(idx + 1)
    }

    /// Garante que um app esteja fixado na barra lateral esquerda via Drag & Drop.
    pub fn pin_rail_favorite(&mut self, id: &str) -> Result<bool, String> {
        if self.is_rail_favorite(id) {
            return Ok(false);
        }
        if self.rail_favorites.len() >= MAX_RAIL_FAVORITES {
            return Err(format!(
                "Limite de {MAX_RAIL_FAVORITES} favoritos na barra lateral atingido"
            ));
        }
        if let Some(pwr_pos) = self
            .rail_favorites
            .iter()
            .position(|f| f == RAIL_BUILTIN_POWER)
        {
            self.rail_favorites.insert(pwr_pos, id.to_string());
        } else {
            self.rail_favorites.push(id.to_string());
        }
        self.save();
        Ok(true)
    }

    pub fn toggle_rail_favorite(&mut self, id: &str) -> Result<bool, String> {
        if let Some(pos) = self.rail_favorites.iter().position(|f| f == id) {
            self.rail_favorites.remove(pos);
            self.save();
            return Ok(false);
        }
        if self.rail_favorites.len() >= MAX_RAIL_FAVORITES {
            return Err(format!(
                "Limite de {MAX_RAIL_FAVORITES} favoritos na barra lateral atingido"
            ));
        }
        // Keep @power anchored at the very bottom when inserting custom apps
        if let Some(pwr_pos) = self
            .rail_favorites
            .iter()
            .position(|f| f == RAIL_BUILTIN_POWER)
        {
            self.rail_favorites.insert(pwr_pos, id.to_string());
        } else {
            self.rail_favorites.push(id.to_string());
        }
        self.save();
        Ok(true)
    }

    pub fn is_rail_favorite(&self, id: &str) -> bool {
        self.rail_favorites.iter().any(|f| f == id)
    }

    pub fn move_favorite(&mut self, id: &str, delta: isize) {
        let Some(pos) = self.favorites.iter().position(|f| f == id) else {
            return;
        };
        let target = pos as isize + delta;
        if target < 0 || target >= self.favorites.len() as isize {
            return;
        }
        self.favorites.swap(pos, target as usize);
        self.save();
    }

    pub fn set_category_override(&mut self, id: &str, cat_key: &str) {
        self.category_overrides
            .insert(id.to_string(), cat_key.to_string());
        self.save();
    }

    pub fn parse(raw: &str) -> (Self, bool) {
        let mut cfg = Self::default();
        let mut section = "";
        let mut had_rail = false;

        for line in raw.lines() {
            let t = line.trim();
            if t.starts_with("\"favorites\"") {
                section = "fav";
                continue;
            }
            if t.starts_with("\"rail_favorites\"") {
                section = "rail";
                had_rail = true;
                continue;
            }
            if t.starts_with("\"category_overrides\"") {
                section = "cat";
                continue;
            }
            if t.starts_with("\"usage_counts\"") {
                section = "use";
                continue;
            }
            if t.starts_with(']') || t.starts_with('}') {
                section = "";
                continue;
            }

            match section {
                "fav" => {
                    let s = t.trim_end_matches(',').trim();
                    if s.starts_with('"') && s.ends_with('"') && s.len() >= 2 {
                        cfg.favorites.push(unesc(&s[1..s.len() - 1]));
                    }
                }
                "rail" => {
                    let s = t.trim_end_matches(',').trim();
                    if s.starts_with('"') && s.ends_with('"') && s.len() >= 2 {
                        cfg.rail_favorites.push(unesc(&s[1..s.len() - 1]));
                    }
                }
                "cat" => {
                    if let Some((k, v)) = parse_kv_str(t) {
                        cfg.category_overrides.insert(k, v);
                    }
                }
                "use" => {
                    if let Some((k, v)) = parse_kv_u32(t) {
                        cfg.usage_counts.insert(k, v);
                    }
                }
                _ => {}
            }
        }
        (cfg, had_rail)
    }
}

fn esc(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

fn unesc(s: &str) -> String {
    s.replace("\\\"", "\"").replace("\\\\", "\\")
}

fn parse_kv_str(line: &str) -> Option<(String, String)> {
    let (lhs, rhs) = line.split_once(':')?;
    let k = lhs.trim();
    let v = rhs.trim().trim_end_matches(',').trim();
    if k.starts_with('"') && k.ends_with('"') && v.starts_with('"') && v.ends_with('"') {
        Some((unesc(&k[1..k.len() - 1]), unesc(&v[1..v.len() - 1])))
    } else {
        None
    }
}

fn parse_kv_u32(line: &str) -> Option<(String, u32)> {
    let (lhs, rhs) = line.split_once(':')?;
    let k = lhs.trim();
    let v = rhs.trim().trim_end_matches(',').trim();
    if k.starts_with('"') && k.ends_with('"') {
        Some((unesc(&k[1..k.len() - 1]), v.parse::<u32>().ok()?))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dual_favorites_roundtrip_preserves_grid_and_rail() {
        let mut cfg = MadoConfig::default();
        cfg.favorites = vec!["helium.desktop".into(), "kitty.desktop".into()];
        cfg.seed_default_rail_favorites();
        cfg.rail_favorites.insert(2, "obsidian.desktop".into());

        let raw = cfg.serialize();
        let (parsed, had_rail) = MadoConfig::parse(&raw);
        assert!(had_rail);
        assert_eq!(parsed.favorites, cfg.favorites);
        assert_eq!(parsed.rail_favorites, cfg.rail_favorites);
    }
}
