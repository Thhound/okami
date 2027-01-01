use std::process::Command;

pub trait PackageBackend {
    #[allow(dead_code)]
    fn name(&self) -> &'static str;
    fn list_installed(&self) -> Vec<Package>;
}

pub struct PacmanBackend;

impl PackageBackend for PacmanBackend {
    fn name(&self) -> &'static str {
        "pacman"
    }

    fn list_installed(&self) -> Vec<Package> {
        let Ok(out) = Command::new("pacman")
            .env("LC_ALL", "C")
            .env("COLUMNS", "100000")
            .arg("-Qi")
            .output()
        else {
            return vec![];
        };
        parse_pacman_qi(&String::from_utf8_lossy(&out.stdout))
    }
}

pub fn default_backend() -> Box<dyn PackageBackend> {
    Box::new(PacmanBackend)
}

pub fn installed() -> Vec<Package> {
    default_backend().list_installed()
}

fn parse_pacman_qi(raw: &str) -> Vec<Package> {
    raw
        .split("\n\n")
        .filter_map(|block| {
            let field = |key: &str| {
                block
                    .lines()
                    .filter_map(|l| l.split_once(':'))
                    .find(|(k, _)| k.trim() == key)
                    .map(|(_, v)| v.trim().to_owned())
            };
            let name = field("Name")?;
            let size = field("Installed Size")?;
            let mut words = size.split_whitespace();
            let mib = words.next()?.parse::<f64>().ok()?
                * match words.next()? {
                    "GiB" => 1024.,
                    "MiB" => 1.,
                    "KiB" => 1. / 1024.,
                    _ => 1. / 1048576.,
                };
            let req = field("Required By")?;
            let opt = field("Optional For")?;
            let explicit = field("Install Reason")?.starts_with("Explicit");
            let kind = if explicit {
                1
            } else if req == "None" && opt == "None" {
                3
            } else {
                2
            };
            let core = matches!(
                name.as_str(),
                "base"
                    | "base-devel"
                    | "systemd"
                    | "pacman"
                    | "glibc"
                    | "linux"
                    | "hyprland"
                    | "networkmanager"
                    | "grub"
                    | "sudo"
                    | "bash"
                    | "linux-firmware"
                    | "mkinitcpio"
            ) || name.starts_with("linux-");
            let risk = if core {
                "Sistema · preservar"
            } else if req != "None" {
                "Exigido por outros pacotes"
            } else if opt != "None" {
                "Pode desativar recursos"
            } else if kind == 3 {
                "Órfão · verificar uso manual"
            } else {
                "Sem dependentes obrigatórios · revisar uso"
            };
            Some(Package {
                name,
                desc: field("Description")?,
                size,
                mib,
                kind,
                risk,
                blocked: core || req != "None",
                meta: format!(
                    "Versão {} · {}\nDependentes  {}\nOpcional para  {}",
                    field("Version")?,
                    field("Install Date")?,
                    req,
                    opt
                ),
            })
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

pub fn edit_config(term: &str) -> Result<(), String> {
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            std::path::PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config")
        });
    let file = match term {
        "okami-shortcuts" => "hypr/okami_shortcuts.lua",
        "kitty" => "kitty/kitty.conf",
        "foot" => "foot/foot.ini",
        "alacritty" => "alacritty/alacritty.toml",
        "wezterm" => "wezterm/wezterm.lua",
        _ => return Err("Sem suporte para este terminal".into()),
    };
    let path = config.join(file);
    std::fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
    if !path.exists() {
        std::fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&path)
            .map_err(|e| e.to_string())?;
    }
    let editor = Command::new("xdg-mime")
        .args(["query", "default", "text/plain"])
        .output()
        .map_err(|e| e.to_string())?;
    let desktop = String::from_utf8_lossy(&editor.stdout);
    let desktop = desktop.trim();
    if desktop.is_empty() {
        return Err("Selecione um editor de texto em Apps Padrão".into());
    }
    Command::new("gtk-launch")
        .arg(desktop)
        .arg(path)
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}
pub struct Package {
    pub name: String,
    pub desc: String,
    pub meta: String,
    pub size: String,
    pub mib: f64,
    pub kind: usize,
    pub risk: &'static str,
    pub blocked: bool,
}
impl Package {
    pub fn matches(&self, q: &str) -> bool {
        self.name.contains(q) || self.desc.to_lowercase().contains(q)
    }
}
