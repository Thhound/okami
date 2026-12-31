use std::process::Command;

pub fn installed() -> Vec<(String, String, String)> {
    let Ok(out) = Command::new("pacman")
        .env("LC_ALL", "C")
        .arg("-Qi")
        .output()
    else {
        return vec![];
    };
    String::from_utf8_lossy(&out.stdout)
        .split("\n\n")
        .filter_map(|block| {
            let field = |key: &str| {
                block
                    .lines()
                    .filter_map(|l| l.split_once(':'))
                    .find(|(k, _)| k.trim() == key)
                    .map(|(_, v)| v.trim().to_owned())
            };
            Some((field("Name")?, field("Description")?,format!("Versão  {}    ·    {}\nInstalação  {}\nUsado por  {}",field("Version")?,field("Installed Size")?,field("Install Date")?,field("Required By")?)))
        })
        .collect()
}

pub fn terminal() -> Option<&'static str> {
    let path = std::env::var_os("PATH")?;
    let configured = std::env::var("TERMINAL").unwrap_or_default();
    let available = |bin: &&str| std::env::split_paths(&path).any(|dir| dir.join(bin).is_file());
    let bins = ["kitty", "alacritty", "foot", "wezterm", "xterm"];
    bins.iter()
        .copied()
        .find(|b| **b == configured && available(b))
        .or_else(|| bins.into_iter().find(available))
}
pub fn confirm_remove(package: &str) -> Result<(), String> {
    if package.is_empty()
        || package.starts_with('-')
        || !package
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"@._+-".contains(&b))
    {
        return Err("Pacote inválido".into());
    }
    let term = terminal().ok_or("Terminal não encontrado")?;
    let mut cmd = Command::new(term);
    match term {
        "wezterm" => {
            cmd.args(["start", "--"]);
        }
        "kitty" | "foot" => {}
        _ => {
            cmd.arg("-e");
        }
    }
    cmd.args(["sh","-c",r#"printf 'sudo pacman -R -- %s\nEnter para consultar a transação ou Ctrl+C para cancelar.\n' "$1"; read -r answer && sudo pacman -R -- "$1"; printf '\nEnter para fechar'; read -r answer"#,"okami",package]).spawn().map(|_|()).map_err(|e|e.to_string())
}
#[test]
fn unsafe_names_rejected() {
    for s in ["", "--help", "bad;cmd", "a/b"] {
        assert!(confirm_remove(s).is_err())
    }
}

pub fn edit_config(term:&str)->Result<(),String>{
    let config=std::env::var_os("XDG_CONFIG_HOME").map(std::path::PathBuf::from)
        .unwrap_or_else(||std::path::PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config"));
    let file=match term{
        "okami-shortcuts"=>"hypr/okami_shortcuts.lua",
        "kitty"=>"kitty/kitty.conf",
        "foot"=>"foot/foot.ini",
        "alacritty"=>"alacritty/alacritty.toml",
        "wezterm"=>"wezterm/wezterm.lua",
        _=>return Err("Sem suporte para este terminal".into())
    };
    let path=config.join(file);
    std::fs::create_dir_all(path.parent().unwrap()).map_err(|e|e.to_string())?;
    if !path.exists(){std::fs::OpenOptions::new().create_new(true).write(true).open(&path).map_err(|e|e.to_string())?;}
    let editor=Command::new("xdg-mime").args(["query","default","text/plain"]).output().map_err(|e|e.to_string())?;
    let desktop=String::from_utf8_lossy(&editor.stdout);
    let desktop=desktop.trim();
    if desktop.is_empty(){return Err("Selecione um editor de texto em Apps Padrão".into())}
    Command::new("gtk-launch").arg(desktop).arg(path).spawn().map(|_|()).map_err(|e|e.to_string())
}
