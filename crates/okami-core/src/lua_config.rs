//! Motor Lua 5.4 embutido (`mlua`) para configuração e temas da suíte Okami.
//!
//! Arquivos em `~/.config/okami/`:
//! - `init.lua`      — script opcional do usuário (regras dinâmicas, temas customizados, macros).
//! - `overrides.lua` — gravado atomicamente pelo `cho` (tema global + overrides por app).

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use mlua::{Lua, Table, Value};
use okami_theme::{AppId, ThemePolarity, ThemeRegistry, ThemeSpec, builtin_themes};

use crate::atomic::write_atomic_str;

pub fn config_dir() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/".into());
    PathBuf::from(home).join(".config/okami")
}

pub fn init_lua_path() -> PathBuf {
    config_dir().join("init.lua")
}

pub fn overrides_lua_path() -> PathBuf {
    config_dir().join("overrides.lua")
}

pub fn legacy_manga_theme_path() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/".into());
    PathBuf::from(home).join(".config/manga/theme")
}

/// Assinatura barata (mtime+tamanho) para detectar mudanças ao vivo nos arquivos Lua/tema.
pub fn theme_signature() -> u64 {
    let mut acc = 1469598103934665603u64;
    for p in [
        init_lua_path(),
        overrides_lua_path(),
        legacy_manga_theme_path(),
    ] {
        if let Ok(md) = fs::metadata(&p) {
            let mtime = md
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_nanos() as u64)
                .unwrap_or(0);
            let len = md.len();
            acc = acc.wrapping_mul(1099511628211) ^ mtime ^ len;
        }
    }
    acc
}

fn parse_color_value(val: &Value) -> Option<u32> {
    match val {
        Value::Integer(n) if *n >= 0 => Some((*n as u64 & 0x00ff_ffff) as u32),
        Value::String(s) => {
            let txt = s.to_str().ok()?;
            let hex = txt.trim().trim_start_matches('#').trim_start_matches("0x");
            if hex.len() == 6 {
                u32::from_str_radix(hex, 16).ok()
            } else {
                None
            }
        }
        _ => None,
    }
}

fn parse_custom_theme_table(tbl: &Table) -> Option<ThemeSpec> {
    let id: String = tbl.get("id").ok()?;
    if id.trim().is_empty() {
        return None;
    }
    let polarity = match tbl.get::<String>("polarity").ok().as_deref() {
        Some("light") => ThemePolarity::Light,
        _ => ThemePolarity::Dark,
    };
    let mut base = builtin_themes()
        .into_iter()
        .find(|t| t.polarity == polarity)
        .unwrap_or_else(|| builtin_themes().remove(0));

    base.id = id;
    if let Ok(n) = tbl.get::<String>("name") {
        base.name = n;
    }
    if let Ok(s) = tbl.get::<String>("subtitle") {
        base.subtitle = s;
    }
    base.polarity = polarity;

    let color_field = |k: &str| tbl.get::<Value>(k).ok().and_then(|v| parse_color_value(&v));
    if let Some(c) = color_field("rail") {
        base.rail = c;
    }
    if let Some(c) = color_field("bg") {
        base.bg = c;
    }
    if let Some(c) = color_field("surface") {
        base.surface = c;
    }
    if let Some(c) = color_field("surface_alt") {
        base.surface_alt = c;
    }
    if let Some(c) = color_field("selected") {
        base.selected = c;
    }
    if let Some(c) = color_field("hover") {
        base.hover = c;
    }
    if let Some(c) = color_field("border") {
        base.border = c;
    }
    if let Some(c) = color_field("border_subtle") {
        base.border_subtle = c;
    }
    if let Some(c) = color_field("text") {
        base.text = c;
    }
    if let Some(c) = color_field("text_muted") {
        base.text_muted = c;
    }
    if let Some(c) = color_field("accent") {
        base.accent = c;
        base.bar_fill = c;
    }
    if let Some(c) = color_field("accent_fg") {
        base.accent_fg = c;
    }
    if let Some(c) = color_field("bar_track") {
        base.bar_track = c;
    }
    if let Some(c) = color_field("bar_fill") {
        base.bar_fill = c;
    }
    if let Some(c) = color_field("danger") {
        base.danger = c;
    }
    if let Some(c) = color_field("danger_bg") {
        base.danger_bg = c;
    }
    if let Some(c) = color_field("ok") {
        base.ok = c;
    }
    if let Some(c) = color_field("warn") {
        base.warn = c;
    }
    if let Ok(r) = tbl.get::<f32>("radius") {
        base.radius = r.clamp(0.0, 20.0);
    }
    if let Ok(r) = tbl.get::<f32>("card_radius") {
        base.card_radius = r.clamp(0.0, 24.0);
    }
    Some(base)
}

fn apply_lua_table(tbl: &Table, reg: &mut ThemeRegistry) {
    if let Ok(theme) = tbl.get::<String>("theme") {
        let norm = theme.trim();
        if !norm.is_empty() {
            reg.global = norm.to_string();
        }
    }
    if let Ok(app_themes) = tbl.get::<Table>("app_themes") {
        for pair in app_themes.pairs::<String, Value>().flatten() {
            let (app_key, val) = pair;
            if AppId::from_key(&app_key).is_none() {
                continue;
            }
            match val {
                Value::String(s) => {
                    if let Ok(id) = s.to_str() {
                        let t = id.trim();
                        if t.is_empty() || t.eq_ignore_ascii_case("global") {
                            reg.overrides.remove(&app_key.to_ascii_lowercase());
                        } else {
                            reg.overrides
                                .insert(app_key.to_ascii_lowercase(), t.to_string());
                        }
                    }
                }
                Value::Nil | Value::Boolean(false) => {
                    reg.overrides.remove(&app_key.to_ascii_lowercase());
                }
                _ => {}
            }
        }
    }
    if let Ok(customs) = tbl.get::<Table>("custom_themes") {
        for pair in customs.pairs::<Value, Table>().flatten() {
            if let Some(spec) = parse_custom_theme_table(&pair.1) {
                reg.custom.push(spec);
            }
        }
    }
}

/// Avalia um trecho Lua de forma segura (std básica + math/string/table/os.date) e aplica sobre `reg`.
pub fn eval_lua_config_into(src: &str, reg: &mut ThemeRegistry) -> Result<(), String> {
    let lua = Lua::new();
    let okami_tbl = lua.create_table().map_err(|e| e.to_string())?;
    let app_themes = lua.create_table().map_err(|e| e.to_string())?;
    let custom_themes = lua.create_table().map_err(|e| e.to_string())?;
    okami_tbl
        .set("app_themes", app_themes)
        .map_err(|e| e.to_string())?;
    okami_tbl
        .set("custom_themes", custom_themes)
        .map_err(|e| e.to_string())?;
    lua.globals()
        .set("okami", okami_tbl)
        .map_err(|e| e.to_string())?;

    let ret: Value = lua
        .load(src)
        .eval()
        .map_err(|e| format!("Lua config: {e}"))?;
    if let Ok(tbl) = lua.globals().get::<Table>("okami") {
        apply_lua_table(&tbl, reg);
    }
    if let Value::Table(tbl) = ret {
        apply_lua_table(&tbl, reg);
    }
    Ok(())
}

/// Carrega a configuração de temas de um diretório específico (testável sem depender de `$HOME`).
pub fn load_registry_from_dir(dir: &Path, legacy_file: Option<&Path>) -> ThemeRegistry {
    let mut reg = ThemeRegistry::default();
    if let Some(legacy) = legacy_file {
        if let Ok(raw) = fs::read_to_string(legacy) {
            let t = raw.trim();
            if !t.is_empty() {
                reg.global = t.to_string();
            }
        }
    }
    let init = dir.join("init.lua");
    if let Ok(src) = fs::read_to_string(&init) {
        let _ = eval_lua_config_into(&src, &mut reg);
    }
    let overrides = dir.join("overrides.lua");
    if let Ok(src) = fs::read_to_string(&overrides) {
        let _ = eval_lua_config_into(&src, &mut reg);
    }
    reg.global = reg.canonical(&reg.global).to_owned();
    reg.overrides = reg
        .overrides
        .iter()
        .map(|(k, v)| (k.clone(), reg.canonical(v).to_owned()))
        .collect();
    reg
}

thread_local! {
    static CACHE: RefCell<Option<(Instant, u64, ThemeRegistry)>> = const { RefCell::new(None) };
}

pub fn invalidate_cache() {
    CACHE.with(|c| *c.borrow_mut() = None);
}

pub fn load_theme_registry() -> ThemeRegistry {
    CACHE.with(|cache| {
        let sig = theme_signature();
        if let Some((at, prev_sig, ref reg)) = *cache.borrow() {
            if prev_sig == sig && at.elapsed() < Duration::from_millis(250) {
                return reg.clone();
            }
        }
        let reg = load_registry_from_dir(&config_dir(), Some(&legacy_manga_theme_path()));
        *cache.borrow_mut() = Some((Instant::now(), sig, reg.clone()));
        reg
    })
}

pub fn resolve_theme_for(app: AppId) -> ThemeSpec {
    load_theme_registry().resolve_for(app)
}

fn lua_escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

/// Gera `overrides.lua` limpo e determinístico.
pub fn render_overrides_lua(global: &str, overrides: &BTreeMap<String, String>) -> String {
    let mut out = String::from(
        "-- Gerado automaticamente pelo Okami Cho (não editar à mão; use ~/.config/okami/init.lua para scripts)\n\
         return {\n",
    );
    out.push_str(&format!("  theme = \"{}\",\n", lua_escape(global)));
    out.push_str("  app_themes = {\n");
    for (app, theme_id) in overrides {
        out.push_str(&format!(
            "    {} = \"{}\",\n",
            app.to_ascii_lowercase(),
            lua_escape(theme_id)
        ));
    }
    out.push_str("  },\n}\n");
    out
}

pub fn save_theme_overrides_in(
    dir: &Path,
    legacy_file: Option<&Path>,
    global: &str,
    overrides: &BTreeMap<String, String>,
) -> Result<(), String> {
    let global_clean = global.trim();
    let lua_src = render_overrides_lua(global_clean, overrides);
    let original = dir.join("overrides.lua");
    let backup = dir.join("overrides.pre-15.lua");
    // A substituição atômica mantém o conteúdo anterior no primeiro link.
    if original.try_exists().map_err(|e| e.to_string())? {
        match fs::hard_link(&original, &backup) {
            Ok(()) => (),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => (),
            Err(e) => return Err(format!("Falha no backup dos temas: {e}")),
        }
    }
    write_atomic_str(&original, &lua_src)
        .map_err(|e| format!("Falha ao salvar overrides.lua: {e}"))?;

    // Garante um init.lua inicial documentado se o usuário ainda não criou o seu
    let init = dir.join("init.lua");
    if !init.exists() {
        let starter = "-- Configuração Lua da Suíte Okami (~/.config/okami/init.lua)\n\
                       -- Você pode definir temas customizados em `okami.custom_themes` ou lógica dinâmica.\n\
                       -- As escolhas feitas pela interface do Cho ficam salvas em overrides.lua.\n\
                       return {}\n";
        let _ = write_atomic_str(&init, starter);
    }

    // Mantém ~/.config/manga/theme sincronizado para compatibilidade com scripts legados
    if let Some(legacy) = legacy_file {
        let _ = write_atomic_str(legacy, global_clean);
    }
    invalidate_cache();
    Ok(())
}

pub fn save_theme_overrides(
    global: &str,
    overrides: &BTreeMap<String, String>,
) -> Result<(), String> {
    save_theme_overrides_in(
        &config_dir(),
        Some(&legacy_manga_theme_path()),
        global,
        overrides,
    )
}

/// Retorna a hora local (0..=23) para eventuais scripts/estatísticas.
pub fn current_local_hour() -> u32 {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as libc::time_t)
        .unwrap_or(0);
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    unsafe {
        libc::localtime_r(&secs, &mut tm);
    }
    tm.tm_hour.clamp(0, 23) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lua_init_and_overrides_roundtrip_with_custom_theme() {
        let dir = std::env::temp_dir().join(format!("okami-lua-cfg-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let init = r##"
            okami.theme = "noctalia"
            okami.custom_themes = {
                {
                    id = "custom_gold",
                    name = "Ouro",
                    subtitle = "Definido em Lua",
                    polarity = "dark",
                    accent = "#ffd166",
                    bg = "#141210",
                }
            }
        "##;
        write_atomic_str(&dir.join("init.lua"), init).unwrap();

        let mut ov = BTreeMap::new();
        ov.insert("tana".into(), "jornal".into());
        ov.insert("obi".into(), "custom_gold".into());
        save_theme_overrides_in(&dir, None, "memory", &ov).unwrap();

        let reg = load_registry_from_dir(&dir, None);
        assert_eq!(reg.global, "catppuccin");
        assert_eq!(reg.resolve_for(AppId::Cho).id, "catppuccin");
        assert_eq!(reg.resolve_for(AppId::Tana).id, "solarized");
        assert_eq!(reg.resolve_for(AppId::Obi).id, "custom_gold");
        assert_eq!(reg.resolve_for(AppId::Obi).accent, 0xffd166);
        let prior = fs::read(dir.join("overrides.lua")).unwrap();
        save_theme_overrides_in(&dir, None, &reg.global, &reg.overrides).unwrap();
        save_theme_overrides_in(&dir, None, "riot", &reg.overrides).unwrap();
        assert_eq!(fs::read(dir.join("overrides.pre-15.lua")).unwrap(), prior);

        let _ = fs::remove_dir_all(&dir);
    }
}
