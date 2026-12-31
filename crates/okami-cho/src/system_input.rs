use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use okami_core::atomic::write_atomic_str;

#[derive(Clone, Debug)]
pub struct ServiceStatus {
    pub id: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    pub running: bool,
}

pub fn scan_session_services() -> Vec<ServiceStatus> {
    vec![
        ServiceStatus {
            id: "obi",
            label: "obi (Barra Superior)",
            description: "Barra superior Okami de workspaces, relógio, tray e áudio",
            running: is_proc_running("obi"),
        },
        ServiceStatus {
            id: "hyprpaper",
            label: "Hyprpaper",
            description: "Daemon de wallpapers Wayland",
            running: is_proc_running("hyprpaper"),
        },
        ServiceStatus {
            id: "suzu",
            label: "suzu (Notificações)",
            description: "Daemon D-Bus de notificações Okami",
            running: is_user_service_active("suzu.service") || is_proc_running("suzu"),
        },
        ServiceStatus {
            id: "pipewire",
            label: "PipeWire & WirePlumber",
            description: "Servidor de áudio e roteamento",
            running: is_user_service_active("pipewire.service"),
        },
        ServiceStatus {
            id: "cliphist",
            label: "Cliphist Watchers",
            description: "Captura automática do histórico de clipboard",
            running: is_cmd_matching("cliphist store"),
        },
        ServiceStatus {
            id: "polkit",
            label: "Hyprpolkitagent",
            description: "Diálogo de autenticação administrativa (pkexec)",
            running: is_proc_running("hyprpolkitagent"),
        },
    ]
}

pub fn restart_session_service(id: &str) -> Result<String, String> {
    match id {
        "obi" => {
            let _ = Command::new("pkill").args(["-x", "obi"]).output();
            std::thread::sleep(std::time::Duration::from_millis(180));
            spawn_bg("obi", &[])?;
            Ok("✓ obi reiniciada".into())
        }
        "hyprpaper" => {
            let _ = Command::new("pkill").args(["-x", "hyprpaper"]).output();
            std::thread::sleep(std::time::Duration::from_millis(180));
            spawn_bg("hyprpaper", &[])?;
            Ok("✓ Hyprpaper reiniciado".into())
        }
        "suzu" => {
            let out = Command::new("systemctl")
                .args(["--user", "restart", "suzu.service"])
                .output()
                .map_err(|e| format!("Falha ao reiniciar suzu: {e}"))?;
            if !out.status.success() {
                return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
            }
            Ok("✓ suzu reiniciado".into())
        }
        "pipewire" => {
            let out = Command::new("systemctl")
                .args(["--user", "restart", "pipewire", "pipewire-pulse", "wireplumber"])
                .output()
                .map_err(|e| format!("Falha ao reiniciar PipeWire: {e}"))?;
            if !out.status.success() {
                return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
            }
            Ok("✓ PipeWire & WirePlumber reiniciados".into())
        }
        "cliphist" => {
            let _ = Command::new("pkill").args(["-f", "cliphist store"]).output();
            std::thread::sleep(std::time::Duration::from_millis(150));
            spawn_bg("wl-paste", &["--type", "text", "--watch", "cliphist", "store"])?;
            spawn_bg("wl-paste", &["--type", "image", "--watch", "cliphist", "store"])?;
            Ok("✓ Watchers do Cliphist reiniciados".into())
        }
        "polkit" => {
            let _ = Command::new("pkill").args(["-x", "hyprpolkitagent"]).output();
            std::thread::sleep(std::time::Duration::from_millis(150));
            spawn_bg("/usr/lib/hyprpolkitagent/hyprpolkitagent", &[])?;
            Ok("✓ Hyprpolkitagent reiniciado".into())
        }
        _ => Err("Serviço desconhecido".into()),
    }
}

#[derive(Clone, Debug)]
pub struct InputSettings {
    pub sensitivity_tenths: i32, // -10..=10 (-1.0..=1.0)
    pub accel_profile: String,   // "adaptive" | "flat"
    pub follow_mouse: bool,      // true = 1, false = 0
    pub repeat_delay: u32,       // 200..=600
    pub repeat_rate: u32,        // 15..=60
    pub kb_layout: String,       // "br" | "br-abnt" | "us"
}

impl Default for InputSettings {
    fn default() -> Self {
        Self {
            sensitivity_tenths: 0,
            accel_profile: "adaptive".into(),
            follow_mouse: true,
            repeat_delay: 350,
            repeat_rate: 30,
            kb_layout: "br".into(),
        }
    }
}

impl InputSettings {
    pub fn load_from(path: &Path) -> Self {
        let Ok(raw) = fs::read_to_string(path) else {
            return Self::default();
        };
        let mut s = Self::default();
        if let Some(v) = extract_num(&raw, "sensitivity_tenths") {
            s.sensitivity_tenths = (v as i32).clamp(-10, 10);
        }
        if let Some(v) = extract_str(&raw, "accel_profile") {
            if matches!(v.as_str(), "adaptive" | "flat") {
                s.accel_profile = v;
            }
        }
        if let Some(v) = extract_bool(&raw, "follow_mouse") {
            s.follow_mouse = v;
        }
        if let Some(v) = extract_num(&raw, "repeat_delay") {
            s.repeat_delay = (v as u32).clamp(200, 600);
        }
        if let Some(v) = extract_num(&raw, "repeat_rate") {
            s.repeat_rate = (v as u32).clamp(15, 60);
        }
        if let Some(v) = extract_str(&raw, "kb_layout") {
            if matches!(v.as_str(), "br" | "br-abnt" | "us") {
                s.kb_layout = v;
            }
        }
        s
    }

    pub fn load() -> Self {
        let home = std::env::var("HOME").unwrap_or_else(|_| "/".into());
        let path = PathBuf::from(&home).join(".config/hypr/input-settings.json");
        Self::load_from(&path)
    }

    pub fn write_files_to(&self, hypr_dir: &Path) -> Result<String, String> {
        let _ = fs::create_dir_all(hypr_dir);

        let sens = (self.sensitivity_tenths.clamp(-10, 10) as f32) / 10.0;
        let fm = if self.follow_mouse { 1 } else { 0 };
        let delay = self.repeat_delay.clamp(200, 600);
        let rate = self.repeat_rate.clamp(15, 60);
        let accel = if self.accel_profile == "flat" {
            "flat"
        } else {
            "adaptive"
        };
        let (layout,model,choice)=match self.kb_layout.as_str(){
            "us"=>("us","pc105","us"),
            "br-abnt"=>("br","pc105","br-abnt"),
            _=>("br","abnt2","br"),
        };

        let json = format!(
            "{{\n  \"sensitivity_tenths\": {},\n  \"accel_profile\": \"{}\",\n  \"follow_mouse\": {},\n  \"repeat_delay\": {},\n  \"repeat_rate\": {},\n  \"kb_layout\": \"{}\"\n}}\n",
            self.sensitivity_tenths.clamp(-10, 10),
            accel,
            self.follow_mouse,
            delay,
            rate,
            choice
        );
        write_atomic_str(&hypr_dir.join("input-settings.json"), &json)
            .map_err(|e| format!("Falha ao salvar input-settings.json: {e}"))?;

        let lua_body = format!(
            "hl.config({{\n\
            \x20   input = {{\n\
            \x20       kb_layout     = \"{layout}\",\n\
            \x20       kb_model      = \"{model}\",\n\
            \x20       follow_mouse  = {fm},\n\
            \x20       sensitivity   = {sens:.1},\n\
            \x20       accel_profile = \"{accel}\",\n\
            \x20       repeat_delay  = {delay},\n\
            \x20       repeat_rate   = {rate},\n\
            \x20   }},\n\
            }})\n"
        );
        let lua_file = format!("-- Gerado pelo Okami cho (Mouse & Teclado)\n\n{lua_body}");
        write_atomic_str(&hypr_dir.join("input_overrides.lua"), &lua_file)
            .map_err(|e| format!("Falha ao salvar input_overrides.lua: {e}"))?;

        Ok(lua_body)
    }

    pub fn save_and_apply(&self) -> Result<String, String> {
        let home = std::env::var("HOME").unwrap_or_else(|_| "/".into());
        let hypr_dir = PathBuf::from(&home).join(".config/hypr");
        let lua_body = self.write_files_to(&hypr_dir)?;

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
        Ok("✓ Configurações de mouse e teclado salvas".into())
    }
}

fn is_proc_running(name: &str) -> bool {
    Command::new("pgrep")
        .args(["-x", name])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn is_cmd_matching(pattern: &str) -> bool {
    Command::new("pgrep")
        .args(["-f", pattern])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn is_user_service_active(unit: &str) -> bool {
    Command::new("systemctl")
        .args(["--user", "is-active", "--quiet", unit])
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn spawn_bg(bin: &str, args: &[&str]) -> Result<(), String> {
    Command::new(bin)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Falha ao iniciar {bin}: {e}"))
}

fn extract_str(block: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\"");
    let idx = block.find(&needle)?;
    let rest = &block[idx + needle.len()..];
    let colon = rest.find(':')?;
    let after = rest[colon + 1..].trim_start();
    if !after.starts_with('"') {
        return None;
    }
    let end = after[1..].find('"')?;
    Some(after[1..1 + end].to_string())
}

fn extract_num(block: &str, key: &str) -> Option<f64> {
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

fn extract_bool(block: &str, key: &str) -> Option<bool> {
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
    fn input_settings_persist_atomically_and_reload() {
        let dir = std::env::temp_dir().join(format!("okami-cho-inp-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let inp = InputSettings {
            sensitivity_tenths: -3,
            accel_profile: "flat".into(),
            follow_mouse: false,
            repeat_delay: 250,
            repeat_rate: 45,
            kb_layout: "us".into(),
        };
        let lua = inp.write_files_to(&dir).unwrap();
        assert!(lua.contains("accel_profile = \"flat\""));
        assert!(lua.contains("kb_layout     = \"us\""));

        let reloaded = InputSettings::load_from(&dir.join("input-settings.json"));
        assert_eq!(reloaded.sensitivity_tenths, -3);
        assert_eq!(reloaded.accel_profile, "flat");
        assert!(!reloaded.follow_mouse);
        assert_eq!(reloaded.repeat_delay, 250);
        assert_eq!(reloaded.repeat_rate, 45);
        assert_eq!(reloaded.kb_layout, "us");

        let _ = fs::remove_dir_all(&dir);
    }
}
