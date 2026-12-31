//! Celular configurado pelo usuário em ~/.config/okami/phone.
use std::process::{Command, Stdio};

pub fn open_celular() -> Result<(), String> {
    let script = r#"
export ADB=/usr/bin/adb
if hyprctl clients | grep -Fq 'title: Celular'; then
    hyprctl eval "hl.dispatch(hl.dsp.focus({ window = 'title:^(Celular)$' }))" && exit 0
fi
config="$HOME/.config/okami/phone"
usb=""
remote=""
helper=""
if [ -r "$config" ]; then
    { read -r usb; read -r remote; read -r helper; } < "$config"
fi
SCRCPY="$HOME/.local/opt/scrcpy-linux-x86_64-v5.2/scrcpy"
if [ ! -x "$SCRCPY" ]; then
    SCRCPY="$(command -v scrcpy || true)"
fi
if [ -z "$SCRCPY" ]; then
    notify-send Celular 'scrcpy não encontrado neste PC.'
    exit 1
fi
adb start-server >/dev/null 2>&1
TARGET="$(adb devices | awk -v serial="$usb" '$2=="device" && ($1==serial || (serial=="" && $1 !~ /:/)){print $1;exit}')"
if [ -n "$TARGET" ] && [ -x "$helper" ]; then exec "$helper"; fi
if [ -z "$TARGET" ] && [ -n "$remote" ]; then
    adb connect "$remote" >/dev/null 2>&1 || true
    TARGET="$(adb devices | awk -v addr="$remote" '$1==addr && $2=="device"{print $1;exit}')"
fi
if [ -z "$TARGET" ]; then
    notify-send Celular 'Nenhum aparelho autorizado disponível.'
    exit 1
fi
exec systemd-run --user --collect --unit=okami-celular --setenv=ADB=/usr/bin/adb "$SCRCPY" --serial "$TARGET" --no-audio --window-title=Celular
"#;
    Command::new("sh")
        .args(["-c", script])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Falha ao abrir Celular: {e}"))
}
