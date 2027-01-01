use std::{
    path::{Path, PathBuf},
    process::Command,
};

const WALL: &str = "okami-wallpaper.service";
const KEYS: &str = "okami-keyboard.service";

fn tool(name: &str) -> Result<PathBuf, String> {
    let local = std::env::var_os("HOME")
        .map(PathBuf::from)
        .map(|h| h.join(".local/bin"));
    let path = std::env::var_os("PATH").unwrap_or_default();
    local
        .into_iter()
        .chain(std::env::split_paths(&path))
        .map(|d| d.join(name))
        .find(|p| p.is_absolute() && p.is_file())
        .ok_or_else(|| format!("Instale {name} para usar esta opção"))
}
fn active(unit: &str) -> bool {
    Command::new("systemctl")
        .args(["--user", "is-active", "--quiet", unit])
        .status()
        .is_ok_and(|s| s.success())
}
fn stop(unit: &str) -> Result<(), String> {
    if active(unit)
        && !Command::new("systemctl")
            .args(["--user", "stop", unit])
            .status()
            .is_ok_and(|s| s.success())
    {
        return Err(format!("Falha ao parar {unit}"));
    }
    Ok(())
}
fn start(unit: &str, bin: PathBuf, args: &[&str], file: Option<&Path>) -> Result<(), String> {
    let mut cmd = Command::new("systemd-run");
    cmd.args([
        "--user",
        "--collect",
        "--quiet",
        "--property=Type=exec",
        "--setenv=WAYLAND_DISPLAY",
        "--unit",
        unit,
    ])
    .arg(bin)
    .args(args);
    if let Some(path) = file {
        cmd.arg(path);
    }
    let out = cmd.output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().into());
    }
    std::thread::sleep(std::time::Duration::from_millis(350));
    if !active(unit) {
        return Err(format!("Falha ao iniciar {unit}"));
    }
    Ok(())
}
pub fn keyboard() -> Result<String, String> {
    if active(KEYS) {
        stop(KEYS)?;
        return Ok("Teclado fechado".into());
    }
    start(KEYS,std::env::current_exe().map_err(|e|e.to_string())?, &["cho","--keyboard-popup"],None)?;
    Ok("Teclado virtual aberto".into())
}
pub fn animated(path: &Path) -> bool {
    matches!(
        path.extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase()
            .as_str(),
        "mp4" | "webm" | "gif" | "mkv" | "mov"
    )
}
pub fn stop_wall() -> Result<(), String> {
    stop(WALL)?;
    match std::fs::remove_file(saved_wall()) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
        _ => Ok(()),
    }
}
fn saved_wall() -> PathBuf {
    okami_core::lua_config::config_dir().join("animated-wallpaper")
}
pub fn restore() {
    if active(WALL) {
        return;
    }
    if let Ok(name) = std::fs::read_to_string(saved_wall()) {
        let path = Path::new(&name);
        if path.is_file() && animated(path) {
            let _ = play(path);
        }
    }
}
pub fn play(path: &Path) -> Result<String, String> {
    let bin = tool("mpvpaper")?;
    let path = path.canonicalize().map_err(|e| e.to_string())?;
    stop(WALL)?;
    start(
        WALL,
        bin,
        &["-p", "-o", "no-audio loop-file=inf no-config", "ALL"],
        Some(&path),
    )?;
    okami_core::atomic::write_atomic_str(&saved_wall(), &path.to_string_lossy())
        .map_err(|e| e.to_string())?;
    Ok("Papel animado salvo".into())
}
#[test]
fn media_types() {
    for name in ["vídeo.MP4", "a.webm", "a.Gif", "file.mov", "file.mkv"] {
        assert!(animated(Path::new(name)))
    }
    for name in ["file.gif.png", "image", "x.jpg"] {
        assert!(!animated(Path::new(name)))
    }
}

pub fn playing() -> Option<PathBuf> {
    if !active(WALL) {
        return None;
    }
    let pid = Command::new("systemctl")
        .args(["--user", "show", "--property=MainPID", "--value", WALL])
        .output()
        .ok()?;
    let pid = std::str::from_utf8(&pid.stdout)
        .ok()?
        .trim()
        .parse::<u32>()
        .ok()?;
    let args = std::fs::read(format!("/proc/{pid}/cmdline")).ok()?;
    use std::os::unix::ffi::OsStrExt;
    let path = args.split(|v| *v == 0).rfind(|s| !s.is_empty())?;
    Some(PathBuf::from(std::ffi::OsStr::from_bytes(path)))
}
