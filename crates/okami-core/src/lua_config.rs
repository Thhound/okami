//! Motor Lua 5.4 embutido (`mlua`) para configuração e temas da suíte Okami.
//!
//! Arquivos em `~/.config/okami/`:
//! - `init.lua`      — script opcional do usuário (regras dinâmicas, temas customizados, macros).
//! - `overrides.lua` — gravado atomicamente pelo `cho` (tema global + overrides por app).

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use mlua::{HookTriggers, Lua, LuaOptions, StdLib, Table, Value, VmState};
use okami_theme::{AppId, ThemePolarity, ThemeRegistry, ThemeSpec, builtin_themes};

use crate::atomic::write_atomic_str;
use crate::diagnostics::{Event, record};

const LUA_MEMORY_LIMIT: usize = 8 * 1024 * 1024;
const LUA_INSTRUCTION_STEP: u32 = 10_000;
const LUA_INSTRUCTION_LIMIT: u64 = 200_000;

static LAST_LUA_ERROR: Mutex<Option<String>> = Mutex::new(None);
static LAST_VALID_REGISTRIES: Mutex<BTreeMap<PathBuf, ThemeRegistry>> = Mutex::new(BTreeMap::new());

/// Retorna o último erro de avaliação Lua (`init.lua` / `overrides.lua`), se houver.
pub fn last_lua_error() -> Option<String> {
    LAST_LUA_ERROR.lock().ok().and_then(|g| g.clone())
}

fn set_last_lua_error(err: Option<String>) {
    if let Ok(mut guard) = LAST_LUA_ERROR.lock() {
        *guard = err;
    }
}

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

fn mix_rgb(a: u32, b: u32, pct_b: u32) -> u32 {
    let pct = pct_b.min(100);
    [0u32, 8, 16]
        .into_iter()
        .map(|shift| {
            ((((a >> shift) & 255) * (100 - pct) + ((b >> shift) & 255) * pct) / 100) << shift
        })
        .sum()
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
    let color_field = |k: &str| tbl.get::<Value>(k).ok().and_then(|v| parse_color_value(&v));
    let canvas = color_field("canvas").or_else(|| color_field("bg"));
    let ink = color_field("ink").or_else(|| color_field("text"));
    let accent = color_field("accent");
    let editorial = tbl.get::<bool>("editorial").unwrap_or(false);

    let mut base = if let (Some(canvas), Some(ink), Some(accent)) = (canvas, ink, accent) {
        let name = tbl
            .get::<String>("name")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| id.clone());
        let subtitle = tbl
            .get::<String>("subtitle")
            .ok()
            .unwrap_or_else(|| "Tema customizado".into());
        let surface = color_field("surface").unwrap_or_else(|| {
            if polarity == ThemePolarity::Light {
                mix_rgb(canvas, 0xffffff, 55)
            } else {
                mix_rgb(canvas, ink, 5)
            }
        });
        ThemeSpec::from_anchors(
            id, name, subtitle, polarity, canvas, surface, ink, accent, editorial,
        )
    } else {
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
        if let Ok(ed) = tbl.get::<bool>("editorial") {
            base.is_editorial = ed;
        }
        base
    };

    if let Some(c) = color_field("rail") {
        base.rail = c;
    }
    if let Some(c) = canvas {
        base.bg = c;
    }
    if let Some(c) = color_field("surface") {
        base.surface = c;
    }
    if let Some(c) = color_field("surface_alt") {
        base.surface_alt = c;
    }
    if let Some(c) = color_field("surface_elevated") {
        base.surface_elevated = c;
    }
    if let Some(c) = color_field("surface_recessed") {
        base.surface_recessed = c;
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
    if let Some(c) = color_field("hairline") {
        base.hairline = c;
    }
    if let Some(c) = color_field("border_strong") {
        base.border_strong = c;
    }
    if let Some(c) = ink {
        base.text = c;
    }
    if let Some(c) = color_field("text_muted") {
        base.text_muted = c;
    }
    if let Some(c) = color_field("text_tertiary") {
        base.text_tertiary = c;
    }
    if let Some(c) = accent {
        base.accent = c;
        base.bar_fill = c;
    }
    if let Some(c) = color_field("accent_fg") {
        base.accent_fg = c;
    }
    if let Some(c) = color_field("accent_subtle") {
        base.accent_subtle = c;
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
    if let Some(c) = color_field("ok_bg") {
        base.ok_bg = c;
    }
    if let Some(c) = color_field("warn") {
        base.warn = c;
    }
    if let Some(c) = color_field("warn_bg") {
        base.warn_bg = c;
    }
    if let Some(c) = color_field("shadow_color") {
        base.shadow_color = c;
    }
    if let Ok(a) = tbl.get::<f32>("shadow_alpha") {
        base.shadow_alpha = a.clamp(0.0, 1.0);
    }
    if let Ok(r) = tbl.get::<f32>("radius") {
        base.radius = r.clamp(0.0, 20.0);
    }
    if let Ok(r) = tbl.get::<f32>("radius_sm") {
        base.radius_sm = r.clamp(0.0, 20.0);
    }
    if let Ok(r) = tbl.get::<f32>("card_radius") {
        base.card_radius = r.clamp(0.0, 24.0);
    }
    if let Ok(r) = tbl.get::<f32>("radius_lg") {
        base.radius_lg = r.clamp(0.0, 28.0);
    }
    Some(base)
}

fn apply_app_theme_overrides(app_themes: &Table, reg: &mut ThemeRegistry) {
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

fn apply_lua_table(tbl: &Table, reg: &mut ThemeRegistry) {
    if let Ok(theme) = tbl.get::<String>("theme") {
        let norm = theme.trim();
        if !norm.is_empty() {
            reg.global = norm.to_string();
        }
    }
    if let Ok(overrides) = tbl.get::<Table>("overrides") {
        apply_app_theme_overrides(&overrides, reg);
    }
    if let Ok(app_themes) = tbl.get::<Table>("app_themes") {
        apply_app_theme_overrides(&app_themes, reg);
    }
    if let Ok(customs) = tbl.get::<Table>("custom_themes") {
        for pair in customs.pairs::<Value, Table>().flatten() {
            if let Some(spec) = parse_custom_theme_table(&pair.1) {
                reg.custom.push(spec);
            }
        }
    }
}

fn eval_lua_chunk_into(src: &str, chunk_name: &str, reg: &mut ThemeRegistry) -> Result<(), String> {
    let result = (|| -> Result<ThemeRegistry, String> {
        let lua = Lua::new_with(
            StdLib::TABLE | StdLib::STRING | StdLib::MATH | StdLib::UTF8,
            LuaOptions::default(),
        )
        .map_err(|e| format!("Lua init: {e}"))?;

        lua.set_memory_limit(LUA_MEMORY_LIMIT)
            .map_err(|e| format!("Lua memory limit: {e}"))?;

        let executed = AtomicU64::new(0);
        lua.set_hook(
            HookTriggers::new().every_nth_instruction(LUA_INSTRUCTION_STEP),
            move |_lua, _debug| {
                let total = executed.fetch_add(u64::from(LUA_INSTRUCTION_STEP), Ordering::Relaxed)
                    + u64::from(LUA_INSTRUCTION_STEP);
                if total > LUA_INSTRUCTION_LIMIT {
                    Err(mlua::Error::RuntimeError(
                        "Lua instruction limit exceeded".into(),
                    ))
                } else {
                    Ok(VmState::Continue)
                }
            },
        );

        let globals = lua.globals();
        let _ = globals.set("dofile", Value::Nil);
        let _ = globals.set("loadfile", Value::Nil);

        let okami_tbl = lua.create_table().map_err(|e| e.to_string())?;
        let app_themes = lua.create_table().map_err(|e| e.to_string())?;
        let overrides = lua.create_table().map_err(|e| e.to_string())?;
        let custom_themes = lua.create_table().map_err(|e| e.to_string())?;
        okami_tbl
            .set("app_themes", app_themes)
            .map_err(|e| e.to_string())?;
        okami_tbl
            .set("overrides", overrides)
            .map_err(|e| e.to_string())?;
        okami_tbl
            .set("custom_themes", custom_themes)
            .map_err(|e| e.to_string())?;
        globals
            .set("okami", okami_tbl)
            .map_err(|e| e.to_string())?;

        let ret: Value = lua
            .load(src)
            .set_name(chunk_name)
            .eval()
            .map_err(|e| format!("Lua config: {e}"))?;

        let mut staged = reg.clone();
        if let Ok(tbl) = globals.get::<Table>("okami") {
            apply_lua_table(&tbl, &mut staged);
        }
        if let Value::Table(tbl) = ret {
            apply_lua_table(&tbl, &mut staged);
        }
        Ok(staged)
    })();

    match result {
        Ok(staged) => {
            *reg = staged;
            Ok(())
        }
        Err(err) => {
            set_last_lua_error(Some(err.clone()));
            record(Event::LuaConfig, Some(-1));
            Err(err)
        }
    }
}

/// Avalia um trecho Lua em sandbox restrito (`table`/`string`/`math`/`utf8`,
/// limite de memória e limite de instruções) e aplica sobre `reg`.
pub fn eval_lua_config_into(src: &str, reg: &mut ThemeRegistry) -> Result<(), String> {
    eval_lua_chunk_into(src, "config.lua", reg)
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

    let mut had_error = false;
    let init = dir.join("init.lua");
    if let Ok(src) = fs::read_to_string(&init) {
        if eval_lua_chunk_into(&src, "init.lua", &mut reg).is_err() {
            had_error = true;
        }
    }
    let overrides = dir.join("overrides.lua");
    if let Ok(src) = fs::read_to_string(&overrides) {
        if eval_lua_chunk_into(&src, "overrides.lua", &mut reg).is_err() {
            had_error = true;
        }
    }

    if had_error {
        if let Ok(guard) = LAST_VALID_REGISTRIES.lock() {
            if let Some(prev) = guard.get(dir) {
                return prev.clone();
            }
        }
    } else {
        set_last_lua_error(None);
    }

    reg.global = reg.canonical(&reg.global).to_owned();
    reg.overrides = reg
        .overrides
        .iter()
        .map(|(k, v)| (k.clone(), reg.canonical(v).to_owned()))
        .collect();

    if !had_error {
        if let Ok(mut guard) = LAST_VALID_REGISTRIES.lock() {
            guard.insert(dir.to_path_buf(), reg.clone());
        }
    }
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

    static TEST_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn lua_init_and_overrides_roundtrip_with_custom_theme() {
        let _lock = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("okami-lua-cfg-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let init = r##"
            okami.theme = "noctalia"
            okami.overrides.cho = "catppuccin"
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
        assert!(last_lua_error().is_none());
        assert_eq!(reg.global, "catppuccin");
        assert_eq!(reg.resolve_for(AppId::Cho).id, "catppuccin");
        assert_eq!(reg.resolve_for(AppId::Tana).id, "latte");
        assert_eq!(reg.resolve_for(AppId::Obi).id, "custom_gold");
        assert_eq!(reg.resolve_for(AppId::Obi).accent, 0xffd166);
        let prior = fs::read(dir.join("overrides.lua")).unwrap();
        save_theme_overrides_in(&dir, None, &reg.global, &reg.overrides).unwrap();
        save_theme_overrides_in(&dir, None, "riot", &reg.overrides).unwrap();
        assert_eq!(fs::read(dir.join("overrides.pre-15.lua")).unwrap(), prior);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn lua_sandbox_blocks_os_execute_and_io_popen() {
        let _lock = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let mut reg = ThemeRegistry::default();

        let os_err = eval_lua_config_into(r#"os.execute("echo pwned")"#, &mut reg);
        assert!(os_err.is_err(), "os.execute deveria ser bloqueado na sandbox");

        let io_err = eval_lua_config_into(r#"io.popen("echo pwned")"#, &mut reg);
        assert!(io_err.is_err(), "io.popen deveria ser bloqueado na sandbox");

        let dofile_err = eval_lua_config_into(r#"dofile("/etc/passwd")"#, &mut reg);
        assert!(dofile_err.is_err(), "dofile deveria ser bloqueado na sandbox");

        // Bibliotecas permitidas (table, string, math, utf8) continuam funcionando.
        let ok = eval_lua_config_into(
            r#"
            local parts = { "catp", "puccin" }
            local name = string.lower(table.concat(parts))
            local _ = math.max(1, utf8.len(name))
            okami.theme = name
            "#,
            &mut reg,
        );
        assert!(ok.is_ok(), "stdlibs seguras deveriam funcionar: {ok:?}");
        assert_eq!(reg.global, "catppuccin");
    }

    #[test]
    fn lua_sandbox_aborts_infinite_loop_without_hanging() {
        let _lock = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let mut reg = ThemeRegistry::default();
        let started = Instant::now();
        let res = eval_lua_config_into("while true do end", &mut reg);
        let elapsed = started.elapsed();

        assert!(res.is_err(), "loop infinito deveria falhar por limite de instruções");
        assert!(
            elapsed < Duration::from_secs(2),
            "loop infinito demorou demais para interromper: {elapsed:?}"
        );
        let err = res.unwrap_err();
        assert!(
            err.contains("instruction limit"),
            "erro deveria mencionar limite de instruções: {err}"
        );
    }

    #[test]
    fn lua_error_preserves_last_valid_registry_and_reports_error() {
        let _lock = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("okami-lua-fallback-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        // 1) Carrega configuração válida inicial.
        write_atomic_str(
            &dir.join("init.lua"),
            r#"
            okami.theme = "solarized"
            okami.overrides = { tana = "catppuccin" }
            "#,
        )
        .unwrap();
        let valid = load_registry_from_dir(&dir, None);
        assert_eq!(valid.global, "latte");
        assert_eq!(valid.resolve_for(AppId::Tana).id, "catppuccin");
        assert!(last_lua_error().is_none());

        // 2) Introduz erro de sintaxe em init.lua: deve preservar o último registro válido e registrar erro.
        write_atomic_str(&dir.join("init.lua"), "okami.theme = ((").unwrap();
        let fallback_syntax = load_registry_from_dir(&dir, None);
        assert_eq!(fallback_syntax.global, "latte");
        assert_eq!(fallback_syntax.resolve_for(AppId::Tana).id, "catppuccin");
        let syntax_err = last_lua_error().expect("deveria reportar erro de sintaxe");
        assert!(
            !syntax_err.contains(&dir.display().to_string()),
            "erro não deveria expor caminho completo do diretório: {syntax_err}"
        );

        // 3) Introduz erro de runtime em init.lua: continua preservando fallback válido.
        write_atomic_str(&dir.join("init.lua"), r#"error("falha proposital")"#).unwrap();
        let fallback_runtime = load_registry_from_dir(&dir, None);
        assert_eq!(fallback_runtime.global, "latte");
        assert!(
            last_lua_error()
                .as_deref()
                .is_some_and(|e| e.contains("falha proposital"))
        );

        // 4) Corrige init.lua: erro é limpo e novo tema é aplicado.
        write_atomic_str(&dir.join("init.lua"), r#"okami.theme = "catppuccin""#).unwrap();
        let recovered = load_registry_from_dir(&dir, None);
        assert_eq!(recovered.global, "catppuccin");
        assert!(last_lua_error().is_none());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn lua_custom_theme_from_anchors_derives_editorial_light_palette() {
        let _lock = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let mut reg = ThemeRegistry::default();
        let src = r##"
            okami.theme = "washi_lua"
            okami.custom_themes = {
                {
                    id = "washi_lua",
                    polarity = "light",
                    canvas = "#f4efe6",
                    surface = "#faf7f1",
                    ink = "#1c1a17",
                    accent = "#b53428",
                    editorial = true,
                }
            }
        "##;
        eval_lua_config_into(src, &mut reg).unwrap();

        let spec = reg
            .find("washi_lua")
            .expect("tema editorial por âncoras deveria ser registrado");
        assert_eq!(spec.polarity, ThemePolarity::Light);
        assert!(spec.is_editorial);
        assert_eq!(spec.bg, 0xf4efe6);
        assert_eq!(spec.surface, 0xfaf7f1);
        assert_eq!(spec.text, 0x1c1a17);
        assert_eq!(spec.accent, 0xb53428);
        assert_eq!(spec.bar_fill, 0xb53428);
        assert_eq!(spec.radius, 6.0);
        assert_eq!(spec.card_radius, 8.0);
        assert_ne!(spec.rail, spec.bg);
        assert_ne!(spec.border, spec.surface);
        assert!(okami_theme::contrast_ratio(spec.text_muted, spec.surface) >= 4.5);
        assert!(okami_theme::contrast_ratio(spec.accent_fg, spec.accent) >= 4.5);
    }
}
