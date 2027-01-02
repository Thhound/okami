//! Okami Core — núcleo compartilhado (Rust + Lua 5.4 embutida via `mlua`) sem dependência de GPUI.

pub mod appearance;
pub mod atomic;
pub mod celular;
pub mod config_watch;
pub mod diagnostics;
pub mod hypr;
pub mod instance;
pub mod lua_config;
pub mod sound;
pub mod text_edit;
pub mod wm;

pub use okami_theme::{AppId, ThemePolarity, ThemeRegistry, ThemeSpec, builtin_themes};

pub fn volume_limit() -> &'static str {
    let p=instance::runtime_pid_file("okami-audio").with_extension("boost");
    if std::fs::read_to_string(p).as_deref().ok()==Some("1") {"2"} else {"1"}
}

pub fn auto_route() -> bool {
    std::fs::read_to_string(lua_config::config_dir().join("auto-route")).as_deref().ok()==Some("1")
}
