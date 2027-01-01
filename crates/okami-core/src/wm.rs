//! Abstração de compositor (`WmBackend`) para desacoplar os aplicativos Okami do Hyprland.

use std::path::{Path, PathBuf};
use std::process::Command;

pub trait WmBackend: Send + Sync {
    fn name(&self) -> &'static str;
    fn event_socket_path(&self) -> Option<PathBuf>;
    fn eval_config(&self, lua_body: &str) -> Result<(), String>;
    fn reload_config(&self) -> Result<(), String>;
    fn exit_session(&self) -> Result<(), String>;
    fn set_wallpaper(&self, path: &Path) -> Result<(), String>;
    fn dispatch(&self, dispatcher: &str, arg: &str) -> Result<(), String>;
    fn query_json(&self, command: &str) -> Result<String, String>;
}

#[derive(Debug, Default, Clone, Copy)]
pub struct HyprlandBackend;

impl HyprlandBackend {
    pub fn socket_from_env(
        custom_socket: Option<&str>,
        runtime_dir: Option<&str>,
        sig: Option<&str>,
    ) -> Option<PathBuf> {
        if let Some(custom) = custom_socket.filter(|s| !s.trim().is_empty()) {
            return Some(PathBuf::from(custom));
        }
        let rt = runtime_dir.filter(|s| !s.trim().is_empty())?;
        let sig = sig.filter(|s| !s.trim().is_empty())?;
        Some(PathBuf::from(rt).join("hypr").join(sig).join(".socket2.sock"))
    }
}

impl WmBackend for HyprlandBackend {
    fn name(&self) -> &'static str {
        "hyprland"
    }

    fn event_socket_path(&self) -> Option<PathBuf> {
        let custom = std::env::var("OKAMI_WM_SOCKET").ok();
        let rt = std::env::var("XDG_RUNTIME_DIR").ok();
        let sig = std::env::var("HYPRLAND_INSTANCE_SIGNATURE").ok();
        Self::socket_from_env(custom.as_deref(), rt.as_deref(), sig.as_deref())
    }

    fn eval_config(&self, lua_body: &str) -> Result<(), String> {
        crate::hypr::hypr_eval(lua_body)
    }

    fn reload_config(&self) -> Result<(), String> {
        let out = Command::new("hyprctl")
            .args(["reload", "config-only"])
            .output()
            .map_err(|e| format!("Falha ao recarregar configuração: {e}"))?;
        if out.status.success() {
            Ok(())
        } else {
            Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
        }
    }

    fn exit_session(&self) -> Result<(), String> {
        self.eval_config("hl.dispatch(hl.dsp.exit())")
            .or_else(|_| self.dispatch("exit", ""))
    }

    fn set_wallpaper(&self, path: &Path) -> Result<(), String> {
        let p_str = path.to_string_lossy();
        let out = Command::new("hyprctl")
            .args(["hyprpaper", "wallpaper", &format!(",{p_str},cover")])
            .output()
            .map_err(|e| format!("Falha ao aplicar wallpaper: {e}"))?;
        if out.status.success() {
            Ok(())
        } else {
            Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
        }
    }

    fn dispatch(&self, dispatcher: &str, arg: &str) -> Result<(), String> {
        let out = Command::new("hyprctl")
            .args(["dispatch", dispatcher, arg])
            .output()
            .map_err(|e| format!("Falha ao executar hyprctl dispatch: {e}"))?;
        if out.status.success() {
            Ok(())
        } else {
            Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
        }
    }

    fn query_json(&self, command: &str) -> Result<String, String> {
        let out = Command::new("hyprctl")
            .args(["-j", command])
            .output()
            .map_err(|e| format!("Falha ao consultar hyprctl -j {command}: {e}"))?;
        if out.status.success() {
            Ok(String::from_utf8_lossy(&out.stdout).into_owned())
        } else {
            Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
        }
    }
}

pub fn default_backend() -> Box<dyn WmBackend> {
    Box::new(HyprlandBackend)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn socket_path_prefers_okami_wm_override_and_handles_missing_env() {
        assert_eq!(
            HyprlandBackend::socket_from_env(
                Some("/run/user/1000/okami-wm.sock"),
                Some("/run/user/1000"),
                Some("sig123")
            ),
            Some(PathBuf::from("/run/user/1000/okami-wm.sock"))
        );
        assert_eq!(
            HyprlandBackend::socket_from_env(None, Some("/run/user/1000"), Some("sig123")),
            Some(PathBuf::from("/run/user/1000/hypr/sig123/.socket2.sock"))
        );
        assert_eq!(
            HyprlandBackend::socket_from_env(None, Some("/run/user/1000"), None),
            None
        );
        assert_eq!(default_backend().name(), "hyprland");
    }
}
