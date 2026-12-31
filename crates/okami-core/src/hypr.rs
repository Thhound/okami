//! Integração com Hyprland 0.57+ via Lua IPC (`hyprctl eval`).

use std::process::Command;

use okami_theme::ThemeSpec;

pub fn hypr_eval(lua_body: &str) -> Result<(), String> {
    let trimmed = lua_body.trim_start();
    let out = Command::new("hyprctl")
        .args(["eval", trimmed])
        .output()
        .map_err(|e| format!("Falha ao executar hyprctl: {e}"))?;
    let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if out.status.success() && stdout.eq_ignore_ascii_case("ok") {
        Ok(())
    } else {
        Err(if stdout.is_empty() {
            String::from_utf8_lossy(&out.stderr).trim().to_string()
        } else {
            stdout
        })
    }
}

/// Atualiza bordas ativa/inativa do Hyprland ao vivo seguindo o tema global Okami.
pub fn sync_hypr_theme_borders(theme: &ThemeSpec) {
    let active = theme.hypr_active_border();
    let inactive = theme.hypr_inactive_border();
    let lua = format!(
        "hl.config({{ general = {{ col = {{ active_border = \"{active}\", inactive_border = \"{inactive}\" }} }} }})"
    );
    let _ = hypr_eval(&lua);
}
