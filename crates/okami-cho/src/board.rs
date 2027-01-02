use super::*;
use std::collections::BTreeMap;
type Values = BTreeMap<&'static str, i32>;
const ICONS: [&str; 31] = [
    "󰏘", "󰛖", "󰋩", "󰀻", "󰕾", "󰍬", "󰓃", "󰝚", "󰖩", "󰂯", "󰖂", "󰍹", "󰍽", "󰌌", "󰐥", "󰍃", "󰒓", "󰌌", "󰀻",
    "󰆍", "󰏗", "󰕮", "󰒓", "󰂚", "󰀻", "󰉋", "󰎞", "󰄪", "󰀄", "󰍹", "󰋼",
];
const GROUPS: [&str; 8] = [
    "Personalização",
    "Áudio",
    "Conectividade",
    "Dispositivos",
    "Sistema",
    "Aplicativos",
    "Okami",
    "Informações",
];
// Each panel has a stable group, search terms, inline options and an optional direct entry.
const PANELS: &[(usize, &str, &str, &[&str], Option<ChoTab>)] = &[
    (
        0,
        "Aparência",
        "visual tema cores bordas cho miru hibiki",
        &[
            "Tema",
            "Densidade",
            "Ícones monocromáticos",
            "Organização de janelas",
            "Animações",
            "Desfoque",
            "Sombras",
            "Margem interna",
            "Margem externa",
            "Borda",
            "Arredondamento",
        ],
        Some(ChoTab::Themes),
    ),
    (
        0,
        "Tipografia",
        "letras",
        &["Fonte", "Tamanho", "Cor do texto"],
        None,
    ),
    (
        0,
        "Papéis de parede",
        "wallpaper fundo vídeo gif",
        &[],
        Some(ChoTab::Visual),
    ),
    (0, "Ícones", "símbolos gtk", &["Tema de ícones"], None),
    (
        1,
        "Saída",
        "audio fone headset som",
        &["Volume", "Amplificação", "Troca automática"],
        Some(ChoTab::Audio),
    ),
    (
        1,
        "Entrada",
        "gravação",
        &["Microfone"],
        Some(ChoTab::Audio),
    ),
    (
        1,
        "Mixer",
        "volume por aplicativo",
        &[],
        Some(ChoTab::Mixer),
    ),
    (1, "Visualizador", "espectro", &["Estilo"], None),
    (
        2,
        "Rede",
        "wifi internet ethernet dns ip",
        &["Wi-Fi"],
        Some(ChoTab::Network),
    ),
    (
        2,
        "Bluetooth",
        "pareamento",
        &["Bluetooth"],
        Some(ChoTab::Network),
    ),
    (2, "Tailscale", "vpn", &[], Some(ChoTab::Tail)),
    (
        3,
        "Monitores",
        "tela resolução escala brilho",
        &[],
        Some(ChoTab::Display),
    ),
    (
        3,
        "Mouse",
        "ponteiro",
        &["Sensibilidade", "Aceleração", "Seguir mouse"],
        None,
    ),
    (
        3,
        "Teclado",
        "abnt2 idioma virtual",
        &["Layout", "Repetição", "Atraso"],
        None,
    ),
    (
        4,
        "Energia",
        "suspender desligar",
        &[],
        Some(ChoTab::System),
    ),
    (4, "Sessão", "bloqueio", &[], Some(ChoTab::System)),
    (4, "Serviços", "processos", &[], Some(ChoTab::System)),
    (4, "Atalhos", "hyprland", &[], Some(ChoTab::System)),
    (5, "Padrões", "mime", &[], Some(ChoTab::Apps)),
    (5, "Terminal", "emulador", &[], None),
    (5, "Pacotes", "instalados", &[], Some(ChoTab::Packages)),
    (6, "Obi", "barra", &[], None),
    (6, "Koma", "painel", &[], None),
    (6, "Suzu", "notificações avisos", &["Duração"], None),
    (6, "Mado", "lançador", &[], None),
    (6, "Tana", "arquivos", &[], None),
    (6, "Fumi", "notas", &[], Some(ChoTab::Suite)),
    (6, "Myaku", "desempenho", &[], None),
    (7, "Usuário", "conta", &[], None),
    (7, "Sistema", "linux kernel", &[], Some(ChoTab::About)),
    (7, "Sobre", "versão", &[], Some(ChoTab::About)),
];
pub(super) struct SysInfoCache {
    hostname: String,
    kernel: String,
    cpu: String,
    mem_gib: String,
}

impl SysInfoCache {
    fn load() -> Self {
        let read = |path: &str| std::fs::read_to_string(path).unwrap_or_default();
        let cpu_raw = read("/proc/cpuinfo");
        let mem_raw = read("/proc/meminfo");
        let field = |text: &str, k: &str| {
            text.lines()
                .find(|l| l.starts_with(k))
                .and_then(|l| l.split_once(':'))
                .map(|(_, s)| s.trim().to_owned())
                .unwrap_or_default()
        };
        let mem_gib = format!(
            "{:.1} GiB",
            field(&mem_raw, "MemTotal")
                .split_whitespace()
                .next()
                .unwrap_or("0")
                .parse::<f64>()
                .unwrap_or_default()
                / 1048576.
        );
        let hostname = read("/etc/hostname")
            .trim()
            .to_owned();
        let hostname = if hostname.is_empty() {
            "okami".to_string()
        } else {
            hostname
        };
        Self {
            hostname,
            kernel: read("/proc/sys/kernel/osrelease").trim().to_owned(),
            cpu: field(&cpu_raw, "model name"),
            mem_gib,
        }
    }
}

pub(super) struct Board {
    pub(super) group: usize,
    query: String,
    base: Values,
    draft: Values,
    themes: Vec<ThemeSpec>,
    icons: Vec<String>,
    wallpaper: Option<PathBuf>,
    pub(super) routes: BTreeMap<u32, (String, String)>,
    pub(super) mixer: BTreeMap<u32, (String, u32)>,
    page: usize,
    pub(super) defaults: BTreeMap<&'static str, String>,
    system_name: String,
    sys_info: SysInfoCache,
    error: String,
}
// The two values are written together, only on Apply.
fn layout_path() -> PathBuf {
    okami_core::lua_config::config_dir().join("cho-layout.lua")
}
fn layout_values() -> (i32, i32) {
    let raw = std::fs::read_to_string(layout_path()).unwrap_or_default();
    let mut values = (1, 1);
    for line in raw.lines() {
        let Some((key, value)) = line.trim().trim_end_matches(',').split_once('=') else {
            continue;
        };
        match key.trim() {
            "density" => values.0 = value.trim().parse::<i32>().unwrap_or(1).clamp(0, 2),
            "monochrome" => values.1 = i32::from(value.trim() != "false"),
            _ => {}
        }
    }
    values
}
fn units(width: f32) -> usize {
    if width >= 980. {
        6
    } else if width >= 680. {
        4
    } else {
        2
    }
}
#[cfg(test)]
fn wide(title: &str) -> bool {
    matches!(
        title,
        "Aparência"
            | "Papéis de parede"
            | "Mixer"
            | "Visualizador"
            | "Monitores"
            | "Rede"
            | "Serviços"
            | "Atalhos"
            | "Pacotes"
    )
}
// Minimize the deviation from the preferred spans while filling each row.
#[cfg(test)]
fn fit_spans(wides: &[bool], units: usize) -> Vec<usize> {
    let mut dp = vec![vec![(usize::MAX, 0); units + 1]; wides.len() + 1];
    dp[wides.len()][0] = (0, 0);
    for i in (0..wides.len()).rev() {
        let wide = wides[i];
        let base = if wide { units.min(4) } else { 2 };
        let options: &[usize] = match (units, wide) {
            (6, true) => &[4, 3, 6],
            (6, false) => &[2, 3, 6],
            (4, true) => &[4, 2],
            (4, false) => &[2, 4],
            _ => &[2],
        };
        for used in 0..units {
            for &span in options {
                if used + span > units {
                    continue;
                }
                let penalty = span.abs_diff(base)
                    + if !wide && span == units && units > 2 {
                        5
                    } else if wide && units == 4 && span == 2 {
                        1
                    } else {
                        0
                    };
                let cost = dp[i + 1][(used + span) % units].0.saturating_add(penalty);
                if cost < dp[i][used].0 {
                    dp[i][used] = (cost, span);
                }
            }
        }
    }
    let mut used = 0;
    (0..wides.len())
        .map(|i| {
            let span = dp[i][used].1;
            used = (used + span) % units;
            span
        })
        .collect()
}
const DESCRIPTIONS: [&str; 8] = [
    "Tema, fontes, papéis de parede e ícones para o Okami inteiro.",
    "Dispositivos de som, volume por aplicativo e visualizador.",
    "Conexões de rede, dispositivos Bluetooth e acesso remoto.",
    "Telas, ponteiro e teclado da sessão.",
    "Energia, sessão, serviços e atalhos do Hyprland.",
    "Aplicativos padrão, terminal e pacotes instalados.",
    "Preferências individuais dos aplicativos da suíte.",
    "Conta, sistema operacional e versão do Okami.",
];
impl Board {
    pub(super) fn new() -> Self {
        Self {
            group: std::env::args()
                .find_map(|s| s.strip_prefix("--grupo=")?.parse::<usize>().ok())
                .and_then(|n| n.checked_sub(1))
                .filter(|n| *n < GROUPS.len())
                .unwrap_or(0),
            query: String::new(),
            base: Values::new(),
            draft: Values::new(),
            icons: vec![],
            wallpaper: None,
            routes: BTreeMap::new(),
            mixer: BTreeMap::new(),
            page: 0,
            defaults: BTreeMap::new(),
            system_name: std::fs::read_to_string("/etc/os-release")
                .unwrap_or_default()
                .lines()
                .find_map(|line| line.strip_prefix("PRETTY_NAME="))
                .unwrap_or("Linux")
                .trim_matches('"')
                .to_owned(),
            sys_info: SysInfoCache::load(),
            themes: load_theme_registry().all_themes(),
            error: String::new(),
        }
    }
    pub(super) fn update_volume(&mut self, key: &'static str, pct: u32) {
        self.base.insert(key, pct as i32);
        if self.draft.get(key) == Some(&(pct as i32)) {
            self.draft.remove(key);
        }
    }
    pub(super) fn get(&self, key: &str) -> Option<i32> {
        self.draft.get(key).or_else(|| self.base.get(key)).copied()
    }
    fn step(&mut self, key: &'static str, delta: i32) {
        let Some(old) = self.get(key) else { return };
        let (min, max, step) = match key {
            "Tema de ícones" => (0, self.icons.len() as i32 - 1, 1),
            "Tema" => (0, self.themes.len() as i32 - 1, 1),
            "Microfone" => (0, 100, 5),
            "Volume" => (
                0,
                if self.get("Amplificação") == Some(1) {
                    200
                } else {
                    100
                },
                5,
            ),
            "Margem interna" | "Margem externa" | "Arredondamento" => (0, 30, 1),
            "Borda" => (0, 8, 1),
            "Sensibilidade" => (-10, 10, 1),
            "Repetição" => (15, 60, 1),
            "Atraso" => (200, 600, 25),
            "Layout" | "Organização de janelas" => (0, 2, 1),
            "Fonte" | "Tamanho" | "Cor do texto" => (0, 3, 1),
            "Densidade" => (0, 2, 1),
            "Estilo" => (0, 5, 1),
            "Duração" => (0, 6, 1),
            _ => (0, 1, 1),
        };
        let next = if max == 1 && !matches!(key, "Tema" | "Tema de ícones") {
            1 - old
        } else {
            (old + delta * step).clamp(min, max)
        };
        if self.base.get(key) == Some(&next) {
            self.draft.remove(key);
        } else {
            self.draft.insert(key, next);
        }
    }
    fn label(&self, key: &str) -> String {
        let Some(n) = self.get(key) else {
            return "—".into();
        };
        match key {
            "Fonte" => ["Mono", "Sans", "Serifada", "Typewriter"][n as usize].into(),
            "Tamanho" => format!("{}%", 100 + n * 10),
            "Cor do texto" => ["Tema", "Branco", "Preto", "Creme"][n as usize].into(),
            "Densidade" => ["Compacta", "Normal", "Ampla"][n as usize].into(),
            "Estilo" => crate::meter::STYLES[n as usize].into(),
            "Tema de ícones" => self.icons[n as usize].clone(),
            "Tema" => self.themes[n as usize].name.clone(),
            "Organização de janelas" => ["Dwindle", "Master", "Scrolling"][n as usize].into(),
            "Layout" => ["ABNT2", "ABNT", "EUA"][n as usize].into(),
            "Duração" => ["∞", "2 s", "3 s", "4 s", "5 s", "6 s", "10 s"][n as usize].into(),
            "Volume" | "Microfone" => format!("{n}%"),
            "Ícones monocromáticos"
            | "Animações"
            | "Desfoque"
            | "Sombras"
            | "Aceleração"
            | "Seguir mouse"
            | "Amplificação"
            | "Troca automática"
            | "Wi-Fi"
            | "Bluetooth" => if n == 1 { "Sim" } else { "Não" }.into(),
            _ => n.to_string(),
        }
    }
}
impl ChoView {
    fn refresh_group(&mut self, cx: &mut Context<Self>) {
        match self.board.group {
            1 => self.refresh_data(ChoTab::Audio, cx),
            2 => {
                self.refresh_data(ChoTab::Network, cx);
                self.refresh_data(ChoTab::Tail, cx);
            }
            3 => self.refresh_data(ChoTab::Display, cx),
            4 => self.refresh_data(ChoTab::System, cx),
            5 => {
                self.refresh_data(ChoTab::Apps, cx);
                self.refresh_data(ChoTab::Packages, cx);
            }
            _ => {}
        }
    }
    pub(super) fn load_board(&mut self, cx: &mut Context<Self>) {
        if self.board.group != 1 {
            self.refresh_data(ChoTab::Audio, cx);
        }
        self.refresh_group(cx);
        cx.spawn(async move |this, cx| {
            let (walls, playing) = cx
                .background_executor()
                .spawn(async { (scan_wallpapers(), crate::helpers::playing()) })
                .await;
            let _ = this.update(cx, |v, cx| {
                v.wallpapers = walls;
                v.playing = playing;
                v.board.page = v.board.page.min(v.wallpapers.len().saturating_sub(1) / 6);
                cx.notify();
            });
        })
        .detach();
        let v = &self.visual;
        let i = &self.input_cfg;
        let typography = okami_ui::typeface::Typography::current();
        let (density, mono) = layout_values();
        self.board.base = Values::from([
            ("Densidade", density),
            ("Ícones monocromáticos", mono),
            ("Fonte", typography.font as i32),
            ("Tamanho", typography.size as i32),
            ("Cor do texto", typography.color as i32),
            ("Estilo", crate::meter::style() as i32),
            (
                "Tema",
                self.board
                    .themes
                    .iter()
                    .position(|t| t.id == self.theme_reg.global)
                    .unwrap_or(0) as i32,
            ),
            (
                "Organização de janelas",
                match v.layout.as_str() {
                    "master" => 1,
                    "scrolling" => 2,
                    _ => 0,
                },
            ),
            ("Animações", v.animations as i32),
            ("Desfoque", v.blur as i32),
            ("Sombras", v.shadow as i32),
            ("Margem interna", v.gaps_in as i32),
            ("Margem externa", v.gaps_out as i32),
            ("Borda", v.border_size as i32),
            ("Arredondamento", v.rounding as i32),
            ("Sensibilidade", i.sensitivity_tenths),
            ("Aceleração", (i.accel_profile == "adaptive") as i32),
            ("Seguir mouse", i.follow_mouse as i32),
            (
                "Layout",
                match i.kb_layout.as_str() {
                    "us" => 2,
                    "br-abnt" => 1,
                    _ => 0,
                },
            ),
            ("Repetição", i.repeat_rate as i32),
            ("Atraso", i.repeat_delay as i32),
            ("Amplificação", (okami_core::volume_limit() == "2") as i32),
            ("Troca automática", okami_core::auto_route() as i32),
        ]);
        for &(group, title, _, _, _) in PANELS {
            if group == 6
                && let Some(app) = AppId::from_key(&title.to_lowercase())
            {
                let index = self
                    .theme_reg
                    .overrides
                    .get(app.key())
                    .and_then(|id| self.board.themes.iter().position(|t| t.id == *id))
                    .map(|i| i as i32 + 1)
                    .unwrap_or(0);
                self.board.base.insert(title, index);
            }
        }
        for app in ["Cho", "Miru", "Hibiki"] {
            let index = self
                .theme_reg
                .overrides
                .get(&app.to_lowercase())
                .and_then(|id| self.board.themes.iter().position(|t| t.id == *id))
                .map_or(0, |i| i as i32 + 1);
            self.board.base.insert(app, index);
        }
        cx.spawn(async move |this, cx| {
            let icons = cx
                .background_executor()
                .spawn(async {
                    let out = Command::new("gsettings")
                        .args(["get", "org.gnome.desktop.interface", "icon-theme"])
                        .output()
                        .ok()?;
                    if !out.status.success() {
                        return None;
                    }
                    let current = String::from_utf8_lossy(&out.stdout)
                        .trim()
                        .trim_matches('\'')
                        .to_owned();
                    let mut names = vec![current.clone()];
                    let home = std::path::PathBuf::from(std::env::var_os("HOME")?);
                    for root in [
                        home.join(".icons"),
                        home.join(".local/share/icons"),
                        "/usr/local/share/icons".into(),
                        "/usr/share/icons".into(),
                    ] {
                        for item in std::fs::read_dir(root).into_iter().flatten().flatten() {
                            if item.path().join("index.theme").is_file()
                                && let Ok(name) = item.file_name().into_string()
                                && !matches!(name.as_str(), "default" | "hicolor" | "locolor")
                            {
                                names.push(name);
                            }
                        }
                    }
                    names.sort();
                    names.dedup();
                    Some((names.iter().position(|x| x == &current)? as i32, names))
                })
                .await;
            if let Some((index, names)) = icons {
                let _ = this.update(cx, |v, cx| {
                    if !v.board.draft.contains_key("Tema de ícones") {
                        v.board.icons = names;
                        v.board.base.insert("Tema de ícones", index);
                    }
                    cx.notify();
                });
            }
        })
        .detach();
        cx.spawn(async move |this, cx| {
            let values = cx
                .background_executor()
                .spawn(async {
                    let mut out = Values::new();
                    let read = |cmd: &str, args: &[&str]| {
                        Command::new(cmd)
                            .env("LC_ALL", "C")
                            .args(args)
                            .output()
                            .ok()
                            .filter(|o| o.status.success())
                            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
                    };
                    if let Some(s) = read("nmcli", &["radio", "wifi"]) {
                        out.insert("Wi-Fi", (s == "enabled") as i32);
                    }
                    if let Some(s) = read("bluetoothctl", &["show"]) {
                        out.insert("Bluetooth", s.contains("Powered: yes") as i32);
                    }
                    if let Some(ms) = read("suzu", &["--status"])
                        .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
                        .and_then(|s| s["timeout_normal_ms"].as_u64())
                    {
                        if let Some(n) = [0, 2, 3, 4, 5, 6, 10]
                            .iter()
                            .position(|s| s * 1000u64 == ms)
                        {
                            out.insert("Duração", n as i32);
                        }
                    }
                    out
                })
                .await;
            let _ = this.update(cx, |v, cx| {
                v.board.base.extend(values);
                cx.notify()
            });
        })
        .detach();
    }
    fn apply_option(&mut self, key: &str, n: i32) -> Result<(), String> {
        let run = |cmd: &str, args: &[&str]| {
            let o = Command::new(cmd)
                .args(args)
                .output()
                .map_err(|e| e.to_string())?;
            if o.status.success() {
                Ok(())
            } else {
                Err(String::from_utf8_lossy(&o.stderr).trim().to_owned())
            }
        };
        let on = if n == 1 { "on" } else { "off" };
        match key {
            "Tema de ícones" => run(
                "gsettings",
                &[
                    "set",
                    "org.gnome.desktop.interface",
                    "icon-theme",
                    &self.board.icons[n as usize],
                ],
            ),
            "Fonte" | "Tamanho" | "Cor do texto" => {
                let mut t = okami_ui::typeface::Typography::current();
                match key {
                    "Fonte" => t.font = n as usize,
                    "Tamanho" => t.size = n as usize,
                    _ => t.color = n as usize,
                }
                t.save().map_err(|e| e.to_string())
            }
            "Densidade" | "Ícones monocromáticos" => {
                let density = self.board.get("Densidade").unwrap_or(1);
                let mono = self.board.get("Ícones monocromáticos") != Some(0);
                write_atomic_str(
                    &layout_path(),
                    &format!("return {{\n  density = {density},\n  monochrome = {mono},\n}}\n"),
                )
                .map_err(|e| e.to_string())
            }
            "Estilo" => write_atomic_str(&crate::meter::path(), crate::meter::STYLES[n as usize])
                .map_err(|e| e.to_string()),
            "Volume" | "Microfone" => {
                if n > 100 && okami_core::volume_limit() != "2" {
                    return Err("Ative a amplificação".into());
                }
                if key == "Volume" {
                    set_sink_volume("@DEFAULT_SINK@", n as u32)
                } else {
                    set_source_volume("@DEFAULT_SOURCE@", n as u32)
                }
            }
            "Amplificação" | "Troca automática" => write_atomic_str(
                &if key == "Amplificação" {
                    runtime_pid_file("okami-audio").with_extension("boost")
                } else {
                    okami_core::lua_config::config_dir().join("auto-route")
                },
                &n.to_string(),
            )
            .map_err(|e| e.to_string()),
            "Duração" => run(
                "suzu",
                &[
                    "--timeout",
                    ["0", "2", "3", "4", "5", "6", "10"][n as usize],
                ],
            ),
            "Wi-Fi" => run("nmcli", &["radio", "wifi", on]),
            "Bluetooth" => run("bluetoothctl", &["power", on]),
            _ => {
                let mut v = self.visual.clone();
                let mut i = self.input_cfg.clone();
                match key {
                    "Organização de janelas" => {
                        v.layout = ["dwindle", "master", "scrolling"][n as usize].into()
                    }
                    "Animações" => v.animations = n == 1,
                    "Desfoque" => v.blur = n == 1,
                    "Sombras" => v.shadow = n == 1,
                    "Margem interna" => v.gaps_in = n as u32,
                    "Margem externa" => v.gaps_out = n as u32,
                    "Borda" => v.border_size = n as u32,
                    "Arredondamento" => v.rounding = n as u32,
                    "Sensibilidade" => i.sensitivity_tenths = n,
                    "Aceleração" => {
                        i.accel_profile = if n == 1 { "adaptive" } else { "flat" }.into()
                    }
                    "Seguir mouse" => i.follow_mouse = n == 1,
                    "Layout" => i.kb_layout = ["br", "br-abnt", "us"][n as usize].into(),
                    "Repetição" => i.repeat_rate = n as u32,
                    "Atraso" => i.repeat_delay = n as u32,
                    _ => return Err(key.into()),
                }
                if matches!(
                    key,
                    "Sensibilidade"
                        | "Aceleração"
                        | "Seguir mouse"
                        | "Layout"
                        | "Repetição"
                        | "Atraso"
                ) {
                    i.save_and_apply()?;
                    self.input_cfg = i;
                } else {
                    v.save_and_apply()?;
                    self.visual = v;
                }
                Ok(())
            }
        }
    }
    pub(super) fn apply_board(&mut self) {
        self.board.error.clear();
        if !self.board.routes.is_empty() {
            let snap = crate::audio::scan_mixer();
            for (id, (app, name)) in self.board.routes.clone() {
                if !snap.streams.iter().any(|s| s.id == id && s.app_name == app)
                    || !snap.sinks.iter().any(|d| d.name == name)
                {
                    self.board.error.push_str("Fluxo ou saída indisponível. ");
                    continue;
                }
                if let Err(e) = move_stream_to_sink(id, &name) {
                    self.board.error.push_str(&e);
                    continue;
                }
                let after = crate::audio::scan_mixer();
                if after.streams.iter().any(|s| {
                    s.id == id
                        && s.app_name == app
                        && after
                            .sinks
                            .iter()
                            .any(|d| d.name == name && d.id == s.sink_id)
                }) {
                    self.board.routes.remove(&id);
                } else {
                    self.board.error.push_str("Rota de áudio não confirmada. ");
                }
                self.audio.streams = after.streams;
                self.audio.sinks = after.sinks;
                self.audio.sources = after.sources;
            }
            okami_core::diagnostics::record(
                okami_core::diagnostics::Event::AudioRoute,
                (!self.board.routes.is_empty()).then_some(-1),
            );
        }
        if let Some(path) = self.board.wallpaper.clone() {
            let result = apply_wallpaper(&path).and_then(|_| {
                if crate::helpers::animated(&path) {
                    self.playing = Some(path.clone());
                } else {
                    let mut settings = self.visual.clone();
                    settings.wallpaper = path.to_string_lossy().into_owned();
                    settings.save_and_apply()?;
                    self.visual = settings;
                    self.playing = None;
                }
                Ok::<(), String>(())
            });
            match result {
                Ok(()) => self.board.wallpaper = None,
                Err(e) => self
                    .board
                    .error
                    .push_str(&format!("Papel de parede · {e} ")),
            }
        }
        if !self.board.mixer.is_empty() {
            self.audio = scan_audio();
            for (id, (name, value)) in self.board.mixer.clone() {
                if let Some(stream) = self
                    .audio
                    .streams
                    .iter_mut()
                    .find(|s| s.id == id && s.app_name == name)
                {
                    match set_stream_volume(id, value) {
                        Ok(()) => {
                            stream.volume_pct = value;
                            self.board.mixer.remove(&id);
                        }
                        Err(e) => self.board.error.push_str(&format!("{name} · {e} ")),
                    }
                } else {
                    self.board
                        .error
                        .push_str(&format!("{name} · fluxo encerrado. "));
                    self.board.mixer.remove(&id);
                }
            }
        }
        for (key, desktop) in self.board.defaults.clone() {
            if let Some(row) = self
                .mime_rows
                .iter_mut()
                .find(|row| row.primary_mime == key)
            {
                match set_default_for_mimes(&desktop, row.all_mimes) {
                    Ok(_) => {
                        row.current_desktop = desktop.clone();
                        row.current_label = row
                            .candidates
                            .iter()
                            .find(|(id, _)| id == &desktop)
                            .map(|(_, name)| name.clone())
                            .unwrap_or(desktop);
                        self.board.defaults.remove(key);
                    }
                    Err(e) => self.board.error.push_str(&format!("{} · {e} ", row.label)),
                }
            }
        }
        let mut reg = load_theme_registry();
        let mut changed = Vec::new();
        for (&key, &n) in &self.board.draft {
            if key == "Tema" {
                reg.global = self.board.themes[n as usize].id.clone();
            } else if let Some(app) = AppId::from_key(&key.to_lowercase()) {
                if n == 0 {
                    reg.overrides.remove(app.key());
                } else {
                    reg.overrides.insert(
                        app.key().to_owned(),
                        self.board.themes[n as usize - 1].id.clone(),
                    );
                }
            } else {
                continue;
            }
            changed.push(key);
        }
        if !changed.is_empty() {
            match save_theme_overrides(&reg.global, &reg.overrides) {
                Ok(()) => {
                    if changed.contains(&"Tema")
                        && let Some(spec) = reg.find(&reg.global)
                    {
                        sync_hypr_theme_borders(&spec);
                    }
                    self.theme_reg = reg;
                    for key in &changed {
                        if let Some(n) = self.board.draft.remove(key) {
                            self.board.base.insert(key, n);
                        }
                    }
                }
                Err(e) => self.board.error.push_str(&format!("Temas · {e}")),
            }
        }
        for (k, n) in self.board.draft.clone() {
            if changed.contains(&k) {
                continue;
            }
            match self.apply_option(k, n) {
                Ok(()) => {
                    self.board.base.insert(k, n);
                    self.board.draft.remove(k);
                }
                Err(e) => self.board.error.push_str(&format!("{k} · {e}  ")),
            }
        }
    }
    pub(super) fn board_key(
        &mut self,
        e: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let key = e.keystroke.key.as_str();
        if e.keystroke.modifiers.control
            && let Ok(index) = key.parse::<usize>()
            && (1..=GROUPS.len()).contains(&index)
        {
            self.board.group = index - 1;
            self.board.query.clear();
            self.content_scroll.set_offset(gpui::point(px(0.), px(0.)));
            self.refresh_group(cx);
            cx.notify();
            return true;
        }
        let searching = !self.board.query.is_empty();
        match key {
            "tab" => {
                if e.keystroke.modifiers.shift {
                    w.focus_prev(cx)
                } else {
                    w.focus_next(cx)
                }
            }
            "escape" if !self.board.query.is_empty() => self.board.query.clear(),
            "backspace" => {
                self.board.query.pop();
            }
            "enter" if e.keystroke.modifiers.control => self.apply_board(),
            "space" if !self.board.query.is_empty() => self.board.query.push(' '),
            _ => {
                if !e.keystroke.modifiers.control
                    && let Some(s) = &e.keystroke.key_char
                    && !s.chars().any(char::is_control)
                {
                    self.board.query.push_str(s)
                } else {
                    return false;
                }
            }
        }
        if !searching && !self.board.query.is_empty() {
            for tab in [
                ChoTab::Network,
                ChoTab::Display,
                ChoTab::System,
                ChoTab::Apps,
                ChoTab::Packages,
                ChoTab::Tail,
            ] {
                self.refresh_data(tab, cx);
            }
        }
        if key != "tab" {
            self.package_page = 0;
            self.content_scroll.set_offset(gpui::point(px(0.), px(0.)));
        }
        cx.notify();
        true
    }
}
impl ChoView {
    pub(super) fn button(
        &self,
        id: String,
        label: impl Into<String>,
        cx: &mut Context<Self>,
        action: impl Fn(&mut Self, &mut Context<Self>) + 'static,
    ) -> impl IntoElement {
        let p = self.palette;
        div()
            .id(id)
            .tab_index(0)
            .cursor_pointer()
            .min_w(px(40.))
            .min_h(px(40.))
            .px_2()
            .flex()
            .items_center()
            .justify_center()
            .rounded_md()
            .hover(move |s| s.bg(p.hover))
            .focus_visible(move |s| s.bg(p.selected).text_color(p.accent))
            .child(label.into())
            .on_click(cx.listener(move |v, _, _, cx| {
                action(v, cx);
                cx.notify()
            }))
    }
    pub(super) fn board_header(&self, compact: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        div()
            .flex()
            .items_center()
            .px_4()
            .when(!compact, |d| d.py_2())
            .gap_2()
            .border_b_1()
            .border_color(p.border)
            .child(
                div()
                    .flex_1()
                    .cursor_grab()
                    .on_mouse_down(MouseButton::Left, |_, w, _| w.start_window_move())
                    .text_size(px(20.))
                    .font_weight(FontWeight::BOLD)
                    .child("Cho")
                    .when(!compact, |d| {
                        d.child(
                            div()
                                .text_size(px(11.))
                                .text_color(p.text_muted)
                                .child("Configurações do Okami"),
                        )
                    }),
            )
            .when_some(self.busy_label.clone(), |d, msg| {
                d.child(
                    div()
                        .max_w(px(110.))
                        .truncate()
                        .text_size(px(12.))
                        .child(msg),
                )
            })
            .child(
                div()
                    .rounded_md()
                    .min_w_0()
                    .truncate()
                    .bg(p.surface)
                    .px_3()
                    .py_2()
                    .text_color(if self.board.query.is_empty() {
                        p.text_muted
                    } else {
                        p.text
                    })
                    .child(if self.board.query.is_empty() {
                        if compact {
                            "Buscar…".into()
                        } else {
                            "⌕  Buscar ajustes".into()
                        }
                    } else {
                        format!("⌕   {}│", self.board.query)
                    }),
            )
            .when(!self.board.query.is_empty(), |d| {
                d.child(self.button("clear".into(), "⌫", cx, |v, _| v.board.query.clear()))
            })
            .child(
                div()
                    .id("close-board")
                    .tab_index(0)
                    .min_w(px(40.))
                    .min_h(px(40.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .focus_visible(move |s| s.bg(p.selected))
                    .child("×")
                    .on_click(cx.listener(|v, _, w, cx| v.close_window(w, cx))),
            )
    }
    fn reset_drafts(&mut self) {
        self.board.draft.clear();
        self.board.defaults.clear();
        self.board.wallpaper = None;
        self.board.routes.clear();
        self.board.mixer.clear();
        self.board.error.clear();
    }
    pub(super) fn footer(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        let n = self.board.draft.len()
            + self.board.defaults.len()
            + self.board.routes.len()
            + self.board.mixer.len()
            + usize::from(self.board.wallpaper.is_some());
        div()
            .flex()
            .items_center()
            .gap_3()
            .bg(p.rail)
            .border_t_1()
            .border_color(p.raw.hairline)
            .px_5()
            .py_2()
            .child(
                div()
                    .flex_1()
                    .flex()
                    .items_center()
                    .gap_2()
                    .text_size(px(12.5))
                    .text_color(if n > 0 { p.text } else { p.text_muted })
                    .when(n > 0, |d| {
                        d.child(div().size(px(7.)).rounded_full().bg(p.accent))
                    })
                    .child(match n {
                        0 => "Todas as alterações salvas".to_string(),
                        1 => "1 alteração pendente".to_string(),
                        _ => format!("{n} alterações pendentes"),
                    })
                    .when(!self.board.error.is_empty(), |d| {
                        d.child(
                            div()
                                .text_size(px(12.))
                                .text_color(p.danger)
                                .child(format!("· {}", self.board.error)),
                        )
                    }),
            )
            .when(n > 0, |d| {
                d.child(self.button("discard".into(), "Descartar", cx, |v, _| v.reset_drafts()))
                    .child(
                        div()
                            .bg(p.accent)
                            .text_color(p.accent_fg)
                            .rounded(px(p.raw.radius_sm))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(
                                self.button("apply".into(), "Aplicar", cx, |v, _| v.apply_board()),
                            ),
                    )
            })
            .when(n == 0, |d| {
                d.child(
                    div()
                        .opacity(0.42)
                        .px_3()
                        .py_1()
                        .text_size(px(12.5))
                        .child("Aplicar"),
                )
            })
    }
    pub(super) fn preview_palette(&self) -> Palette {
        self.board
            .draft
            .get("Tema")
            .and_then(|&n| self.board.themes.get(n as usize))
            .map(|theme| Palette::from_ui(okami_ui::UiPalette::from_spec(theme)))
            .unwrap_or_else(Palette::okami)
    }
    pub(super) fn groups(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        let mut tabs = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_1()
            .bg(p.rail)
            .px_4()
            .border_b_1()
            .border_color(p.raw.hairline);
        for (i, name) in GROUPS.iter().enumerate() {
            let active = i == self.board.group;
            tabs = tabs.child(
                okami_ui::widgets::tab_strip_item(("group", i), *name, active, &p.raw)
                    .tab_index(0)
                    .on_click(cx.listener(move |v, _, _, cx| {
                        v.net_editor = None;
                        v.profile_action = None;
                        v.flag = None;
                        v.board.group = i;
                        v.board.query.clear();
                        v.content_scroll.set_offset(gpui::point(px(0.), px(0.)));
                        v.refresh_group(cx);
                        cx.notify();
                    })),
            );
        }
        tabs
    }
    pub(super) fn board_body(&self, width: f32, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        let b = &self.board;
        let query = b.query.trim().to_lowercase();
        let spacing = [10., 14., 20.][b.get("Densidade").unwrap_or(1) as usize];
        let icon_color = if b.get("Ícones monocromáticos") == Some(0) {
            p.accent
        } else {
            p.raw.text_tertiary
        };
        let _units = units(width);
        let page = div()
            .id("board-scroll")
            .track_scroll(&self.content_scroll)
            .overflow_y_scroll()
            .flex_1()
            .min_h_0()
            .w_full()
            .bg(p.bg);

        let mut col = div()
            .w_full()
            .max_w(px(760.))
            .mx_auto()
            .px(px(24.))
            .py(px(22.))
            .flex()
            .flex_col()
            .gap(px(spacing + 6.))
            .text_size(px(13.5))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .pb(px(4.))
                    .child(
                        div()
                            .text_size(px(22.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(p.text)
                            .child(if query.is_empty() {
                                GROUPS[b.group]
                            } else {
                                "Resultados da busca"
                            }),
                    )
                    .when(query.is_empty(), |d| {
                        d.child(
                            div()
                                .text_size(px(12.5))
                                .text_color(p.text_muted)
                                .child(DESCRIPTIONS[b.group]),
                        )
                    }),
            );

        if let Some(lua_err) = okami_core::lua_config::last_lua_error() {
            col = col.child(okami_ui::widgets::inline_banner(
                format!("Aviso no init.lua (mantido último tema válido): {lua_err}"),
                okami_ui::widgets::BannerTone::Warn,
                &p.raw,
            ));
        }

        let mut sections = vec![];
        for (id, &(group, title, tags, keys, _entry)) in PANELS.iter().enumerate() {
            if query.is_empty() && group != b.group {
                continue;
            }
            let matches_title = format!("{} {title} {tags}", GROUPS[group])
                .to_lowercase()
                .contains(&query);
            let palette_match = title == "Aparência"
                && b.themes
                    .iter()
                    .any(|t| t.name.to_lowercase().contains(&query));
            let all = matches_title
                || (title == "Pacotes" && self.packages.iter().any(|pkg| pkg.matches(&query)))
                || (title == "Mixer"
                    && self
                        .audio
                        .streams
                        .iter()
                        .any(|s| s.app_name.to_lowercase().contains(&query)))
                || (title == "Padrões"
                    && self
                        .mime_rows
                        .iter()
                        .any(|r| r.label.to_lowercase().contains(&query)));

            let shown: Vec<_> = keys
                .iter()
                .copied()
                .filter(|k| {
                    all || (*k == "Tema" && palette_match) || k.to_lowercase().contains(&query)
                })
                .collect();
            if !all && shown.is_empty() {
                continue;
            }
            let pending = b.draft.contains_key(title)
                || keys.iter().any(|k| b.draft.contains_key(k))
                || match title {
                    "Papéis de parede" => b.wallpaper.is_some(),
                    "Mixer" => !b.mixer.is_empty() || !b.routes.is_empty(),
                    "Padrões" => !b.defaults.is_empty(),
                    _ => false,
                };
            let subtitle = match title {
                "Aparência" => format!(
                    "{} temas · Letters (Washi / Sumi), Catppuccin Latte e comunidade",
                    b.themes.len()
                ),
                "Tipografia" => "Fonte, escala e cor do texto".to_string(),
                "Papéis de parede" => "Fundo da área de trabalho".into(),
                "Ícones" => "Tema dos ícones do sistema".into(),
                _ => String::new(),
            };
            let section_heading = div()
                .flex()
                .items_center()
                .justify_between()
                .px(px(4.))
                .pb(px(6.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(div().text_size(px(13.)).text_color(icon_color).child(ICONS[id]))
                        .child(
                            div()
                                .text_size(px(12.5))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(p.raw.text_tertiary)
                                .child(if query.is_empty() {
                                    title.to_string()
                                } else {
                                    format!("{}  /  {title}", GROUPS[group])
                                }),
                        )
                        .when(pending, |d| {
                            d.child(div().size(px(6.)).rounded_full().bg(p.accent))
                        }),
                )
                .when(!subtitle.is_empty(), |d| {
                    d.child(
                        div()
                            .text_size(px(11.))
                            .text_color(p.text_muted)
                            .child(subtitle),
                    )
                });
            let mut card = div()
                .id(("panel", id))
                .flex()
                .flex_col()
                .bg(p.surface)
                .rounded(px(p.card_radius))
                .border_1()
                .border_color(p.border_subtle)
                .shadow(okami_ui::card_shadow(&p.raw))
                .overflow_hidden()
                .px(px(14.))
                .py(px(10.))
                .gap(px(4.));
            for &title in if group == 6 {
                std::slice::from_ref(&title)
            } else if title == "Aparência" && all {
                &["Cho", "Miru", "Hibiki"][..]
            } else {
                &[]
            } {
                let n = b.get(title).unwrap_or(0);
                let name = if n == 0 {
                    "Seguir tema global".to_string()
                } else {
                    b.themes[n as usize - 1].name.clone()
                };
                if group == 6 {
                    let global = b.get("Tema").unwrap_or(0) as usize;
                    let mut strip = div().flex().flex_wrap().gap_1();
                    for (idx, t) in b.themes.iter().enumerate() {
                        let val = idx as i32 + 1;
                        strip = strip.child(
                            div()
                                .id(format!("theme-{title}-{idx}"))
                                .tab_index(0)
                                .cursor_pointer()
                                .size(px(40.))
                                .focus_visible(move |s| s.border_color(p.text))
                                .rounded_md()
                                .bg(rgb(t.bg))
                                .border_2()
                                .border_color(if n == val { p.accent } else { p.border_subtle })
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(div().size(px(11.)).rounded_full().bg(rgb(t.accent)))
                                .on_click(cx.listener(move |v, _, _, cx| {
                                    if v.board.base.get(title) == Some(&val) {
                                        v.board.draft.remove(title);
                                    } else {
                                        v.board.draft.insert(title, val);
                                    }
                                    cx.notify();
                                })),
                        );
                    }
                    card = card.child(strip).child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(if n == 0 {
                                b.themes[global].name.clone()
                            } else {
                                name.clone()
                            })
                            .child(self.button(
                                format!("reset-{title}"),
                                if n == 0 { "✓ Global" } else { "Usar global" },
                                cx,
                                move |v, _| {
                                    if v.board.base.get(title) == Some(&0) {
                                        v.board.draft.remove(title);
                                    } else {
                                        v.board.draft.insert(title, 0);
                                    }
                                },
                            )),
                    );
                } else {
                    let cycle = move |v: &mut Self, delta: i32| {
                        let next = (v.board.get(title).unwrap_or(0) + delta)
                            .rem_euclid(v.board.themes.len() as i32 + 1);
                        if v.board.base.get(title) == Some(&next) {
                            v.board.draft.remove(title);
                        } else {
                            v.board.draft.insert(title, next);
                        }
                    };
                    card = card.child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .flex_1()
                                    .text_color(p.text_muted)
                                    .child(if group == 6 { "Tema" } else { title }),
                            )
                            .child(self.button(format!("prev-{title}"), "‹", cx, move |v, _| {
                                cycle(v, -1)
                            }))
                            .child(name)
                            .child(self.button(format!("next-{title}"), "›", cx, move |v, _| {
                                cycle(v, 1)
                            })),
                    );
                }
                if b.draft.contains_key(title)
                    && let Some(app) = AppId::from_key(&title.to_lowercase())
                {
                    let idx = if n == 0 {
                        b.get("Tema").unwrap_or(0)
                    } else {
                        n - 1
                    };
                    if let Some(spec) = b.themes.get(idx as usize) {
                        card = card.child(
                            div()
                                .overflow_hidden()
                                .child(render_app_theme_preview(app, spec)),
                        );
                    }
                }
            }
            if title == "Papéis de parede" {
                card = card.child(
                    div()
                        .flex()
                        .flex_wrap()
                        .child(
                            self.button("folder-wall".into(), "Abrir pasta", cx, |v, cx| {
                                if let Err(e) = Command::new("xdg-open")
                                    .arg(primary_wallpaper_dir())
                                    .spawn()
                                {
                                    v.show_toast(e.to_string(), false, cx);
                                }
                            }),
                        )
                        .when(self.playing.is_some(), |d| {
                            d.child(self.button(
                                "stop-wall".into(),
                                "Parar animação",
                                cx,
                                |v, cx| match crate::helpers::stop_wall() {
                                    Ok(()) => v.playing = None,
                                    Err(e) => v.show_toast(e, false, cx),
                                },
                            ))
                        }),
                );
                let mut gallery = div().flex().flex_wrap().gap_1();
                for (index, path) in self.wallpapers.iter().enumerate().skip(6 * b.page).take(6) {
                    let selected = b.wallpaper.as_ref().or(self.playing.as_ref()).map_or_else(
                        || path.to_string_lossy() == self.visual.wallpaper,
                        |p| p == path,
                    );
                    let animated = crate::helpers::animated(path);
                    let target = path.clone();
                    gallery = gallery.child(
                        div()
                            .id(("wall", index))
                            .tab_index(0)
                            .cursor_pointer()
                            .rounded_md()
                            .overflow_hidden()
                            .w(gpui::relative(0.32))
                            .h(px(60.))
                            .border_2()
                            .border_color(if selected { p.accent } else { p.border_subtle })
                            .focus_visible(move |s| s.border_color(p.text))
                            .flex()
                            .items_center()
                            .justify_center()
                            .when(!animated, |d| {
                                d.child(
                                    img(path.clone())
                                        .w_full()
                                        .h_full()
                                        .object_fit(ObjectFit::Cover),
                                )
                            })
                            .when(animated, |d| {
                                d.text_size(px(11.)).child(format!(
                                    "▶ {}",
                                    path.file_stem().unwrap_or_default().to_string_lossy()
                                ))
                            })
                            .on_click(cx.listener(move |v, _, _, cx| {
                                let current = v.playing.as_ref().map_or_else(
                                    || target.to_string_lossy() == v.visual.wallpaper,
                                    |p| p == &target,
                                );
                                v.board.wallpaper = (!current
                                    && v.board.wallpaper.as_ref() != Some(&target))
                                .then(|| target.clone());
                                cx.notify();
                            })),
                    );
                }
                let pages = self.wallpapers.len().div_ceil(6);
                card = card
                    .child(gallery)
                    .when(pages == 0, |d| d.child("Nenhum arquivo encontrado"))
                    .when(pages > 1, |d| {
                        d.child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(self.button("previous-wall".into(), "‹", cx, |v, _| {
                                    v.board.page = v.board.page.saturating_sub(1)
                                }))
                                .child(format!("{} / {pages}", b.page + 1))
                                .child(self.button("next-wall".into(), "›", cx, move |v, _| {
                                    v.board.page = (v.board.page + 1).min(pages - 1)
                                })),
                        )
                    });
            }
            if all {
                match title {
                    "Mixer" => {
                        card=card.child("Volume e saída por app · confirme em Aplicar. Silenciar tem efeito imediato.");
                        if self.audio.streams.is_empty() {
                            card = card.child("Nenhum aplicativo reproduzindo áudio");
                        }
                        for (idx, st) in self.audio.streams.iter().enumerate() {
                            card = card.child(self.render_audio_stream_row(st, idx, cx));
                        }
                    }
                    "Visualizador" => card = card.child(self.pipewire_controls(cx)),
                    "Saída" | "Entrada" => {
                        let input = title == "Entrada";
                        let devs = if input {
                            &self.audio.sources
                        } else {
                            &self.audio.sinks
                        };
                        for (di, dev) in devs.iter().enumerate() {
                            let name = dev.name.clone();
                            let mute_name = name.clone();
                            let is_default = dev.is_default;
                            let is_muted = dev.muted;
                            card = card.child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .min_h(px(44.))
                                    .py(px(6.))
                                    .when(di > 0, |d| d.border_t_1().border_color(p.raw.hairline))
                                    .when(is_default, |d| {
                                        d.child(
                                            div()
                                                .size(px(6.))
                                                .rounded_full()
                                                .bg(p.accent)
                                                .flex_shrink_0(),
                                        )
                                    })
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .text_size(px(13.))
                                            .font_weight(if is_default {
                                                FontWeight::SEMIBOLD
                                            } else {
                                                FontWeight::NORMAL
                                            })
                                            .text_color(if is_muted { p.text_muted } else { p.text })
                                            .truncate()
                                            .child(dev.description.clone()),
                                    )
                                    .child(
                                        div()
                                            .id(format!("mute-{title}-{}", dev.id))
                                            .tab_index(0)
                                            .h(px(28.))
                                            .px(px(10.))
                                            .rounded(px(p.raw.radius_sm))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .cursor_pointer()
                                            .border_1()
                                            .border_color(if is_muted {
                                                p.danger
                                            } else {
                                                p.border_subtle
                                            })
                                            .bg(if is_muted { p.danger_bg } else { p.bg })
                                            .text_color(if is_muted { p.danger } else { p.text })
                                            .text_size(px(11.5))
                                            .hover(move |s| s.bg(p.hover).border_color(p.border))
                                            .child(if is_muted { "Ativar" } else { "Silenciar" })
                                            .on_click(cx.listener(move |v, _, _, cx| {
                                                let result = if input {
                                                    toggle_source_mute(&mute_name)
                                                } else {
                                                    toggle_sink_mute(&mute_name)
                                                };
                                                match result {
                                                    Ok(()) => v.refresh_data(ChoTab::Audio, cx),
                                                    Err(e) => v.show_toast(e, false, cx),
                                                }
                                            })),
                                    )
                                    .child(
                                        div()
                                            .id(format!("default-{title}-{}", dev.id))
                                            .tab_index(0)
                                            .h(px(28.))
                                            .px(px(10.))
                                            .rounded(px(p.raw.radius_sm))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .cursor_pointer()
                                            .border_1()
                                            .border_color(if is_default {
                                                p.accent
                                            } else {
                                                p.border_subtle
                                            })
                                            .bg(if is_default { p.selected } else { p.bg })
                                            .text_color(if is_default { p.accent } else { p.text })
                                            .font_weight(if is_default {
                                                FontWeight::SEMIBOLD
                                            } else {
                                                FontWeight::NORMAL
                                            })
                                            .text_size(px(11.5))
                                            .hover(move |s| s.bg(p.hover).border_color(p.border))
                                            .child(if is_default { "✓ Padrão" } else { "Usar agora" })
                                            .on_click(cx.listener(move |v, _, _, cx| {
                                                let result = if input {
                                                    set_default_source(&name)
                                                } else {
                                                    set_default_sink(&name)
                                                };
                                                if let Err(e) = result {
                                                    v.show_toast(e, false, cx);
                                                } else {
                                                    v.refresh_data(ChoTab::Audio, cx);
                                                }
                                            })),
                                    ),
                            );
                        }
                    }
                    "Ícones" => card = card.child(self.symbols(cx)),
                    _ => {}
                }
            }
            let info = |text: String| {
                div()
                    .py_1()
                    .text_size(px(13.))
                    .text_color(p.text_muted)
                    .child(text)
            };
            match title {
                "Monitores" => card = card.child(self.monitor_controls(cx)),
                "Rede" => card = card.child(self.network_controls(cx)),
                "Bluetooth" => {
                    for d in self.net.bluetooth.iter().filter(|d| !d.adapter) {
                        let device = d.clone();
                        card = card.child(
                            div()
                                .flex()
                                .items_center()
                                .child(div().flex_1().truncate().child(d.label.clone()))
                                .child(self.button(
                                    format!("device-{}", d.path),
                                    if d.connected {
                                        "Desconectar agora"
                                    } else {
                                        "Conectar agora"
                                    },
                                    cx,
                                    move |_, cx| {
                                        let device = device.clone();
                                        cx.spawn(async move |this, cx| {
                                            let result = cx
                                                .background_executor()
                                                .spawn(
                                                    async move { crate::bluetooth::toggle(device) },
                                                )
                                                .await;
                                            let _ = this.update(cx, |v, cx| {
                                                if let Err(e) = result {
                                                    v.show_toast(e, false, cx);
                                                }
                                                v.refresh_data(ChoTab::Network, cx);
                                            });
                                        })
                                        .detach();
                                    },
                                )),
                        );
                    }
                }
                "Padrões" => {
                    if self.mime_rows.is_empty() {
                        card = card.child(info("Sem associações disponíveis".into()));
                    }
                    for (i, row) in self.mime_rows.iter().enumerate() {
                        let key = row.primary_mime;
                        let current = b.defaults.get(key).unwrap_or(&row.current_desktop);
                        let name = row
                            .candidates
                            .iter()
                            .find(|(id, _)| id == current)
                            .map(|(_, name)| name.clone())
                            .unwrap_or_else(|| row.current_label.clone());
                        let mut line = div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .child(div().flex_1().child(row.label));
                        if row.candidates.is_empty() {
                            line = line.child(name);
                        } else {
                            let step = move |delta: i32| {
                                move |v: &mut Self, _: &mut Context<Self>| {
                                    let Some(row) =
                                        v.mime_rows.iter().find(|r| r.primary_mime == key)
                                    else {
                                        return;
                                    };
                                    let mut options = vec![row.current_desktop.clone()];
                                    options.extend(
                                        row.candidates
                                            .iter()
                                            .filter(|(id, _)| id != &row.current_desktop)
                                            .map(|(id, _)| id.clone()),
                                    );
                                    let n = options
                                        .iter()
                                        .position(|id| {
                                            id == v
                                                .board
                                                .defaults
                                                .get(key)
                                                .unwrap_or(&row.current_desktop)
                                        })
                                        .unwrap_or(0);
                                    let next = (n as i32 + delta).rem_euclid(options.len() as i32)
                                        as usize;
                                    if next == 0 {
                                        v.board.defaults.remove(key);
                                    } else {
                                        v.board.defaults.insert(key, options[next].clone());
                                    }
                                }
                            };
                            line = line
                                .child(self.button(format!("mime-prev{i}"), "‹", cx, step(-1)))
                                .child(div().max_w(px(155.)).truncate().child(name))
                                .child(self.button(format!("mime-next{i}"), "›", cx, step(1)));
                        }
                        card = card.child(line);
                    }
                }
                "Sistema" => {
                    card = card.child(info(format!(
                        "{} · {}",
                        b.system_name,
                        std::env::consts::ARCH
                    )));
                }
                "Sobre" => card = card.child(info("Rust · GPUI · Lua".into())),
                "Energia" | "Sessão" => {
                    card = card
                        .child(info(if title == "Sessão" {
                            std::env::var("XDG_CURRENT_DESKTOP")
                                .unwrap_or_else(|_| "Sessão local".into())
                        } else {
                            "Suspender, reiniciar ou desligar".into()
                        }))
                        .child(self.button(
                            format!("session-{id}"),
                            if title == "Sessão" {
                                "Bloquear ou sair pelo Mado"
                            } else {
                                "Revisar ações no Mado"
                            },
                            cx,
                            |v, cx| {
                                if let Err(e) = Command::new("mado").arg("--power").spawn() {
                                    v.show_toast(e.to_string(), false, cx);
                                }
                            },
                        ));
                }
                "Serviços" => {
                    card = card
                        .child(info("Reiniciar tem efeito imediato.".into()))
                        .child(self.services_panel(cx))
                }
                "Atalhos" => {
                    if let Some(cap_id) = &self.capturing_shortcut {
                        let label = self
                            .shortcuts
                            .iter()
                            .find(|e| e.id == cap_id)
                            .map(|e| e.label)
                            .unwrap_or("Atalho");
                        card = card.child(okami_ui::widgets::inline_banner(
                            format!(
                                "Capturando atalho para \"{label}\": pressione a nova combinação (ex.: SUPER + SHIFT + K). Esc cancela · Backspace desativa."
                            ),
                            okami_ui::widgets::BannerTone::Info,
                            &p.raw,
                        ));
                    }
                    for (si, entry) in self.shortcuts.iter().enumerate() {
                        let eid = entry.id;
                        let capturing = self.capturing_shortcut.as_deref() == Some(eid);
                        let combo_text = if capturing {
                            "Pressione as teclas…".to_string()
                        } else if entry.is_disabled() {
                            "Não atribuído".to_string()
                        } else {
                            entry.combo.clone()
                        };
                        let show_reset = !entry.is_default();
                        card = card.child(
                            div()
                                .id(("shortcut-row", si))
                                .flex()
                                .items_center()
                                .gap_2()
                                .min_h(px(46.))
                                .py(px(6.))
                                .px(px(6.))
                                .rounded(px(p.raw.radius_sm))
                                .when(si > 0, |d| d.border_t_1().border_color(p.raw.hairline))
                                .hover(move |s| s.bg(p.hover))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .flex()
                                        .flex_col()
                                        .child(
                                            div()
                                                .text_size(px(13.))
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(p.text)
                                                .child(entry.label),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(11.))
                                                .text_color(p.text_muted)
                                                .child(entry.category),
                                        ),
                                )
                                .child(
                                    div()
                                        .h(px(26.))
                                        .px(px(9.))
                                        .rounded(px(p.raw.radius_sm))
                                        .flex()
                                        .items_center()
                                        .border_1()
                                        .border_color(if capturing {
                                            p.accent
                                        } else {
                                            p.border_subtle
                                        })
                                        .bg(if capturing {
                                            p.selected
                                        } else {
                                            p.raw.surface_recessed
                                        })
                                        .text_size(px(11.5))
                                        .font_weight(if capturing || !entry.is_disabled() {
                                            FontWeight::SEMIBOLD
                                        } else {
                                            FontWeight::NORMAL
                                        })
                                        .text_color(if capturing {
                                            p.accent
                                        } else if entry.is_disabled() {
                                            p.text_muted
                                        } else {
                                            p.text
                                        })
                                        .child(combo_text),
                                )
                                .child(
                                    div()
                                        .id(("remap-shortcut", si))
                                        .tab_index(0)
                                        .h(px(28.))
                                        .px(px(10.))
                                        .rounded(px(p.raw.radius_sm))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .cursor_pointer()
                                        .border_1()
                                        .border_color(if capturing {
                                            p.accent
                                        } else {
                                            p.border_subtle
                                        })
                                        .bg(if capturing { p.selected } else { p.bg })
                                        .text_color(if capturing { p.accent } else { p.text })
                                        .text_size(px(11.5))
                                        .hover(move |s| s.bg(p.hover).border_color(p.border))
                                        .child(if capturing { "Cancelar" } else { "Remapear" })
                                        .on_click(cx.listener(move |v, _, _, cx| {
                                            if v.capturing_shortcut.as_deref() == Some(eid) {
                                                v.capturing_shortcut = None;
                                            } else {
                                                v.capturing_shortcut = Some(eid.to_string());
                                            }
                                            cx.notify();
                                        })),
                                )
                                .when(show_reset, |d| {
                                    d.child(
                                        div()
                                            .id(("reset-shortcut", si))
                                            .tab_index(0)
                                            .size(px(28.))
                                            .rounded(px(p.raw.radius_sm))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .cursor_pointer()
                                            .border_1()
                                            .border_color(p.border_subtle)
                                            .bg(p.bg)
                                            .text_color(p.text_muted)
                                            .text_size(px(12.))
                                            .hover(move |s| s.bg(p.hover).text_color(p.text))
                                            .child("↺")
                                            .on_click(cx.listener(move |v, _, _, cx| {
                                                if let Some(e) =
                                                    v.shortcuts.iter_mut().find(|e| e.id == eid)
                                                {
                                                    e.combo = e.default_combo.to_string();
                                                }
                                                match crate::shortcuts::save_shortcuts_and_reload(
                                                    &v.shortcuts,
                                                ) {
                                                    Ok(()) => v.show_toast(
                                                        "Atalho restaurado para o padrão",
                                                        true,
                                                        cx,
                                                    ),
                                                    Err(err) => v.show_toast(err, false, cx),
                                                }
                                            })),
                                    )
                                }),
                        );
                    }
                    card = card.child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .pt(px(8.))
                            .border_t_1()
                            .border_color(p.raw.hairline)
                            .child(self.tool_btn(
                                "shortcuts-restore-all",
                                "↺ Restaurar padrões",
                                cx.listener(|v, _, _, cx| {
                                    v.shortcuts = crate::shortcuts::default_shortcuts();
                                    v.capturing_shortcut = None;
                                    match crate::shortcuts::save_shortcuts_and_reload(&v.shortcuts)
                                    {
                                        Ok(()) => v.show_toast(
                                            "✓ Atalhos restaurados e Hyprland recarregado",
                                            true,
                                            cx,
                                        ),
                                        Err(e) => v.show_toast(e, false, cx),
                                    }
                                }),
                            ))
                            .child(self.tool_btn(
                                "shortcuts-open-lua",
                                "Abrir okami_shortcuts.lua",
                                cx.listener(|v, _, _, cx| {
                                    if let Err(e) = crate::packages::edit_config("okami-shortcuts")
                                    {
                                        v.show_toast(e, false, cx);
                                    }
                                }),
                            )),
                    );
                }
                "Terminal" => {
                    if let Some(term) = crate::packages::terminal() {
                        card = card
                            .child(info(term.into()))
                            .child(self.tool_btn(
                                "config-terminal",
                                "Abrir configuração",
                                cx.listener(move |v, _, _, cx| {
                                    if let Err(e) = crate::packages::edit_config(term) {
                                        v.show_toast(e, false, cx);
                                    }
                                }),
                            ));
                    } else {
                        card = card.child(info("Terminal indisponível".into()));
                    }
                }
                "Tailscale" => {
                    let ts_lines: Vec<&str> = self
                        .tailscale
                        .lines()
                        .map(|l| l.trim())
                        .filter(|l| !l.is_empty())
                        .collect();
                    let status_line = ts_lines.first().copied().unwrap_or("Tailscale");
                    card = card.child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .py(px(4.))
                            .child(
                                div()
                                    .text_size(px(12.5))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(p.text)
                                    .child(status_line.to_string()),
                            )
                            .child(self.tool_btn(
                                "ts-toggle-adv",
                                if self.tailscale_advanced {
                                    "Ocultar opções CLI ▴"
                                } else {
                                    "Opções avançadas (CLI) ▾"
                                },
                                cx.listener(|v, _, _, cx| {
                                    v.tailscale_advanced = !v.tailscale_advanced;
                                    if !v.tailscale_advanced {
                                        v.flag = None;
                                    }
                                    cx.notify();
                                }),
                            )),
                    );
                    for (li, line) in ts_lines.iter().skip(1).enumerate() {
                        let online = line.starts_with('●');
                        let clean = line.trim_start_matches(['●', '○', ' ']);
                        card = card.child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .min_h(px(34.))
                                .py(px(4.))
                                .when(li > 0, |d| d.border_t_1().border_color(p.raw.hairline))
                                .child(
                                    div()
                                        .size(px(6.5))
                                        .rounded_full()
                                        .bg(if online { p.ok } else { p.text_muted }),
                                )
                                .child(
                                    div()
                                        .text_size(px(12.5))
                                        .text_color(if online { p.text } else { p.text_muted })
                                        .child(clean.to_string()),
                                ),
                        );
                    }
                    if self.tailscale_advanced {
                        let mut opts = div().flex().flex_wrap().gap(px(6.)).pt(px(6.));
                        for (key, help, current, boolean) in &self.flags {
                            let initial = current.clone().unwrap_or_default();
                            let k = key.clone();
                            let active = self.flag.as_ref() == Some(key);
                            opts = opts.child(
                                div()
                                    .id(format!("vpn-{key}"))
                                    .tab_index(0)
                                    .h(px(26.))
                                    .px(px(8.))
                                    .rounded(px(p.raw.radius_sm))
                                    .flex()
                                    .items_center()
                                    .cursor_pointer()
                                    .border_1()
                                    .border_color(if active {
                                        p.accent
                                    } else {
                                        p.border_subtle
                                    })
                                    .bg(if active { p.selected } else { p.bg })
                                    .text_color(if active { p.accent } else { p.text_muted })
                                    .text_size(px(11.))
                                    .hover(move |s| s.bg(p.hover).text_color(p.text))
                                    .child(key.clone())
                                    .on_click(cx.listener(move |v, _, _, cx| {
                                        v.net_editor = None;
                                        v.profile_action = None;
                                        v.flag = Some(k.clone());
                                        v.value = initial.clone();
                                        cx.notify();
                                    })),
                            );
                            if active {
                                let choices: &[&str] = if *boolean {
                                    &["true", "false"]
                                } else if key == "exit-node" {
                                    &["", "auto:any"]
                                } else if key == "relay-server-port" {
                                    &["", "0"]
                                } else if key == "netfilter-mode" {
                                    &["on", "nodivert", "off"]
                                } else {
                                    &[]
                                };
                                let mut row = div().flex().flex_wrap().gap(px(6.));
                                for &val in choices {
                                    row = row.child(self.button(
                                        format!("set-{val}"),
                                        match val {
                                            "" => "Desativar",
                                            "auto:any" => "Automático",
                                            "0" => "Porta automática",
                                            "true" => "Ativar",
                                            "false" => "Desativar",
                                            _ => val,
                                        },
                                        cx,
                                        move |v, _| v.value = val.into(),
                                    ));
                                }
                                card = card
                                    .child(info(help.clone()))
                                    .child(info(format!(
                                        "Atual · {}",
                                        current
                                            .as_deref()
                                            .map(|s| if s.is_empty() { "Não definido" } else { s })
                                            .unwrap_or("Não informado pelo Tailscale")
                                    )))
                                    .child(row)
                                    .child(format!("--{key}={}│", self.value))
                                    .child(
                                        div()
                                            .flex()
                                            .flex_wrap()
                                            .gap(px(6.))
                                            .child(self.tool_btn(
                                                "cancel-vpn",
                                                "Cancelar",
                                                cx.listener(|v, _, _, cx| {
                                                    v.flag = None;
                                                    cx.notify();
                                                }),
                                            ))
                                            .child(self.tool_btn(
                                                "review-vpn",
                                                "Revisar no terminal",
                                                cx.listener(|v, _, _, cx| {
                                                    if let Some(key) = &v.flag {
                                                        if (key == "relay-server-port"
                                                            && !v.value.is_empty()
                                                            && v.value.parse::<u16>().is_err())
                                                            || (v
                                                                .flags
                                                                .iter()
                                                                .any(|(k, _, _, b)| k == key && *b)
                                                                && !matches!(
                                                                    v.value.as_str(),
                                                                    "true" | "false"
                                                                ))
                                                        {
                                                            v.show_toast(
                                                                "Escolha um valor válido",
                                                                false,
                                                                cx,
                                                            );
                                                            return;
                                                        }
                                                        match crate::tailscale::review(
                                                            key, &v.value,
                                                        ) {
                                                            Ok(()) => v.flag = None,
                                                            Err(e) => v.show_toast(e, false, cx),
                                                        }
                                                    }
                                                }),
                                            )),
                                    );
                            }
                        }
                        card = card.child(opts);
                    }
                }
                "Pacotes" => {
                    card =
                        card.child(self.packages_panel(if matches_title { "" } else { &query }, cx))
                }
                "Fumi" => {
                    card = card.child(self.button(
                        "configure-fumi".into(),
                        "Fonte e pauta",
                        cx,
                        |v, cx| {
                            if let Err(e) = Command::new("fumi").arg("--settings").spawn() {
                                v.show_toast(e.to_string(), false, cx);
                            }
                        },
                    ))
                }
                _ => {}
            }
            if group == 7 && title == "Sistema" {
                let user = std::env::var("USER").unwrap_or_else(|_| "user".into());
                let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_else(|_| "Hyprland".into());
                let session = std::env::var("XDG_SESSION_TYPE").unwrap_or_else(|_| "wayland".into());
                let shell_full = std::env::var("SHELL").unwrap_or_default();
                let shell_name = std::path::Path::new(&shell_full)
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("sh")
                    .to_string();
                let active_theme = self
                    .board
                    .themes
                    .iter()
                    .find(|t| t.id == self.theme_reg.global)
                    .map(|t| t.name.clone())
                    .unwrap_or_else(|| self.theme_reg.global.clone());
                let ff_rows = vec![
                    ("OS", b.system_name.clone()),
                    ("Kernel", b.sys_info.kernel.clone()),
                    ("WM", format!("{desktop} ({session})")),
                    ("Suíte", format!("Okami {}", env!("CARGO_PKG_VERSION"))),
                    ("Shell", shell_name),
                    ("CPU", b.sys_info.cpu.clone()),
                    ("Memória", b.sys_info.mem_gib.clone()),
                    ("Tema", active_theme.clone()),
                ];
                let copy_blob = format!(
                    "{user}@{}\n{}\n",
                    b.sys_info.hostname,
                    ff_rows
                        .iter()
                        .map(|(k, v)| format!("{k:<9} {v}"))
                        .collect::<Vec<_>>()
                        .join("\n")
                );
                const WOLF_ART: [&str; 9] = [
                    "   /\\      /\\   ",
                    "  /  \\____/  \\  ",
                    " /  /      \\  \\ ",
                    "/  (  ●  ●  )  \\",
                    "\\   \\  /\\  /   /",
                    " \\   \\____/   / ",
                    "  \\   \\__/   /  ",
                    "   \\________/   ",
                    "    狼 OKAMI    ",
                ];
                let wolf_box = div()
                    .flex_shrink_0()
                    .px(px(14.))
                    .py(px(12.))
                    .rounded(px(p.raw.radius_sm))
                    .bg(p.raw.surface_recessed)
                    .border_1()
                    .border_color(p.raw.hairline)
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(px(1.))
                    .font_family("JetBrains Mono")
                    .children(WOLF_ART.iter().enumerate().map(|(li, line)| {
                        div()
                            .text_size(px(11.5))
                            .font_weight(if li == 8 {
                                FontWeight::BOLD
                            } else {
                                FontWeight::MEDIUM
                            })
                            .text_color(if li == 3 || li == 8 {
                                p.accent
                            } else {
                                p.text
                            })
                            .whitespace_nowrap()
                            .child(*line)
                    }));

                let mut info_col = div()
                    .flex_1()
                    .min_w(px(240.))
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .pb(px(6.))
                            .mb(px(2.))
                            .border_b_1()
                            .border_color(p.raw.hairline)
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .text_size(px(14.))
                                    .font_weight(FontWeight::BOLD)
                                    .child(div().text_color(p.accent).child(user.clone()))
                                    .child(div().text_color(p.text_muted).child("@"))
                                    .child(
                                        div()
                                            .text_color(p.accent)
                                            .child(b.sys_info.hostname.clone()),
                                    ),
                            )
                            .child(self.tool_btn(
                                "copy-fastfetch",
                                "Copiar",
                                cx.listener(move |v, _, _, cx| {
                                    if let Ok(mut child) = Command::new("wl-copy")
                                        .stdin(Stdio::piped())
                                        .stdout(Stdio::null())
                                        .stderr(Stdio::null())
                                        .spawn()
                                    {
                                        if let Some(mut stdin) = child.stdin.take() {
                                            use std::io::Write;
                                            let _ = stdin.write_all(copy_blob.as_bytes());
                                        }
                                        let _ = child.wait();
                                        v.show_toast("✓ Informações copiadas", true, cx);
                                    }
                                }),
                            )),
                    );

                for (k, v) in ff_rows {
                    info_col = info_col.child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .w(px(74.))
                                    .flex_shrink_0()
                                    .text_size(px(12.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(p.raw.text_tertiary)
                                    .child(k),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(px(12.5))
                                    .text_color(p.text)
                                    .child(v),
                            ),
                    );
                }

                // Swatches da paleta ativa (estilo barra de cores do fastfetch)
                info_col = info_col.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(5.))
                        .pt(px(8.))
                        .children(
                            [
                                p.rail,
                                p.bg,
                                p.surface_alt,
                                p.text_muted,
                                p.text,
                                p.accent,
                                p.ok,
                                p.warn,
                                p.danger,
                            ]
                            .into_iter()
                            .map(|c| {
                                div()
                                    .size(px(15.))
                                    .rounded(px(4.))
                                    .border_1()
                                    .border_color(p.raw.hairline)
                                    .bg(c)
                            }),
                        ),
                );

                card = card.child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(px(16.))
                        .py(px(6.))
                        .child(wolf_box)
                        .child(info_col),
                );
            } else if group == 7 {
                let rows = match title {
                    "Usuário" => vec![
                        ("Usuário", std::env::var("USER").unwrap_or_default()),
                        ("Shell", std::env::var("SHELL").unwrap_or_default()),
                        ("Idioma", std::env::var("LANG").unwrap_or_default()),
                        (
                            "Sessão",
                            std::env::var("XDG_SESSION_TYPE").unwrap_or_default(),
                        ),
                        (
                            "Desktop",
                            std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default(),
                        ),
                    ],
                    _ => vec![
                        ("Versão", format!("Okami {}", env!("CARGO_PKG_VERSION"))),
                        ("Tema ativo", self.theme_reg.global.clone()),
                        ("Aplicativos", AppId::ALL.len().to_string()),
                        (
                            "Configuração",
                            okami_core::lua_config::config_dir().display().to_string(),
                        ),
                    ],
                };
                for (ri, (key, val)) in rows.into_iter().enumerate() {
                    card = card.child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_3()
                            .min_h(px(38.))
                            .py(px(6.))
                            .when(ri > 0, |d| d.border_t_1().border_color(p.raw.hairline))
                            .child(
                                div()
                                    .text_size(px(12.5))
                                    .text_color(p.text_muted)
                                    .child(key),
                            )
                            .child(
                                div()
                                    .text_size(px(12.5))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(p.text)
                                    .child(val.trim().to_owned()),
                            ),
                    );
                }
            }
            if title == "Teclado" {
                card = card.child(self.button(
                    "keyboard-popup".into(),
                    "Alternar teclado virtual",
                    cx,
                    |v, cx| {
                        let result = crate::helpers::keyboard();
                        let ok = result.is_ok();
                        v.show_toast(result.unwrap_or_else(|e| e), ok, cx);
                    },
                ));
            }
            if title == "Aparência" && (all || shown.contains(&"Tema")) {
                let filtered: Vec<(usize, &ThemeSpec)> = b
                    .themes
                    .iter()
                    .enumerate()
                    .filter(|(_, t)| {
                        all || !palette_match || t.name.to_lowercase().contains(&query)
                    })
                    .collect();
                let cols = if width >= 660. { 3 } else { 2 };
                let mut grid = div().flex().flex_col().gap(px(8.)).py_2();
                for chunk in filtered.chunks(cols) {
                    let mut row = div().flex().items_stretch().gap(px(8.));
                    for &(idx, t) in chunk {
                        let selected = b.get("Tema") == Some(idx as i32);
                        row = row.child(
                            div()
                                .id(("swatch", idx))
                                .tab_index(0)
                                .cursor_pointer()
                                .flex_1()
                                .min_w_0()
                                .rounded(px(t.card_radius.min(9.)))
                                .overflow_hidden()
                                .bg(rgb(t.bg))
                                .border_1()
                                .border_color(rgb(if selected { t.accent } else { t.border }))
                                .hover(move |s| s.border_color(rgb(t.accent)))
                                .flex()
                                .flex_col()
                                // Mini barra superior (`rail`) + selo Hanko (`accent`)
                                .child(
                                    div()
                                        .h(px(14.))
                                        .px(px(8.))
                                        .bg(rgb(t.rail))
                                        .border_b_1()
                                        .border_color(rgb(t.border_subtle))
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap(px(4.))
                                                .child(
                                                    div()
                                                        .size(px(5.))
                                                        .rounded(px(if t.is_editorial { 1. } else { 99. }))
                                                        .bg(rgb(t.accent)),
                                                )
                                                .child(
                                                    div()
                                                        .w(px(22.))
                                                        .h(px(3.))
                                                        .rounded_full()
                                                        .bg(rgb(t.text_muted)),
                                                ),
                                        )
                                        .when(selected, |d| {
                                            d.child(
                                                div()
                                                    .text_size(px(9.5))
                                                    .font_weight(FontWeight::BOLD)
                                                    .text_color(rgb(t.accent))
                                                    .child("✓"),
                                            )
                                        }),
                                )
                                // Corpo da mini-folha editorial
                                .child(
                                    div()
                                        .p(px(8.))
                                        .flex()
                                        .flex_col()
                                        .gap(px(4.))
                                        .child(
                                            div()
                                                .text_size(px(12.))
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(rgb(t.text))
                                                .truncate()
                                                .child(t.name.clone()),
                                        )
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .justify_between()
                                                .gap_1()
                                                .child(
                                                    div()
                                                        .text_size(px(10.))
                                                        .text_color(rgb(t.text_muted))
                                                        .truncate()
                                                        .child(if t.is_editorial {
                                                            "Editorial · Sumi-e"
                                                        } else if t.is_dark() {
                                                            "Escuro"
                                                        } else {
                                                            "Claro"
                                                        }),
                                                )
                                                .child(
                                                    div().flex().gap(px(3.)).children(
                                                        [t.surface, t.text, t.accent, t.ok]
                                                            .into_iter()
                                                            .map(|c| {
                                                                div()
                                                                    .size(px(8.))
                                                                    .rounded_full()
                                                                    .bg(rgb(c))
                                                            }),
                                                    ),
                                                ),
                                        ),
                                )
                                .on_click(cx.listener(move |v, _, _, cx| {
                                    if v.board.base.get("Tema") == Some(&(idx as i32)) {
                                        v.board.draft.remove("Tema");
                                    } else {
                                        v.board.draft.insert("Tema", idx as i32);
                                    }
                                    cx.notify();
                                })),
                        );
                    }
                    // Preenche colunas sobrando para manter alinhamento geométrico perfeito
                    for _ in chunk.len()..cols {
                        row = row.child(div().flex_1().min_w_0());
                    }
                    grid = grid.child(row);
                }
                card = card.child(grid);

                // Controles diretos de Transparência/Opacidade, Blur e Som de folha Washi ao abrir apps
                let app_cfg = okami_core::appearance::load_appearance();
                let op_pct = app_cfg.opacity_pct;
                let blur_on = app_cfg.blur;
                let sfx_on = app_cfg.app_sound;
                card = card
                    .child(
                        div()
                            .id("surface-opacity-row")
                            .min_h(px(44.))
                            .px(px(6.))
                            .py(px(6.))
                            .border_t_1()
                            .border_color(p.raw.hairline)
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_3()
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .child(
                                        div()
                                            .text_size(px(13.))
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(p.text)
                                            .child("Opacidade das superfícies"),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(11.))
                                            .text_color(p.text_muted)
                                            .child("Controla a transparência de janelas e popups (80%–100%)"),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .px(px(4.))
                                    .py(px(2.))
                                    .rounded(px(p.raw.radius_sm))
                                    .bg(p.raw.surface_recessed)
                                    .border_1()
                                    .border_color(p.border_subtle)
                                    .child(self.button(
                                        "surface-opacity-dn".into(),
                                        "−",
                                        cx,
                                        move |v, cx| {
                                            let mut cfg = okami_core::appearance::load_appearance();
                                            cfg.opacity_pct = cfg.opacity_pct.saturating_sub(2).max(80);
                                            if let Err(e) = okami_core::appearance::save_appearance(&cfg) {
                                                v.show_toast(e.to_string(), false, cx);
                                            }
                                        },
                                    ))
                                    .child(
                                        div()
                                            .min_w(px(48.))
                                            .text_center()
                                            .text_size(px(12.5))
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(p.text)
                                            .child(format!("{op_pct}%")),
                                    )
                                    .child(self.button(
                                        "surface-opacity-up".into(),
                                        "+",
                                        cx,
                                        move |v, cx| {
                                            let mut cfg = okami_core::appearance::load_appearance();
                                            cfg.opacity_pct = (cfg.opacity_pct + 2).min(100);
                                            if let Err(e) = okami_core::appearance::save_appearance(&cfg) {
                                                v.show_toast(e.to_string(), false, cx);
                                            }
                                        },
                                    )),
                            ),
                    )
                    .child(
                        div()
                            .id("surface-blur-row")
                            .min_h(px(44.))
                            .px(px(6.))
                            .py(px(6.))
                            .border_t_1()
                            .border_color(p.raw.hairline)
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_3()
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .child(
                                        div()
                                            .text_size(px(13.))
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(p.text)
                                            .child("Desfoque de fundo (Blur)"),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(11.))
                                            .text_color(p.text_muted)
                                            .child("Preferência de desfoque translúcido da suíte"),
                                    ),
                            )
                            .child(
                                okami_ui::widgets::toggle_switch("surface-blur-toggle", blur_on, &p.raw)
                                    .tab_index(0)
                                    .on_click(cx.listener(move |v, _, _, cx| {
                                        let mut cfg = okami_core::appearance::load_appearance();
                                        cfg.blur = !cfg.blur;
                                        if let Err(e) = okami_core::appearance::save_appearance(&cfg) {
                                            v.show_toast(e.to_string(), false, cx);
                                        }
                                        cx.notify();
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .id("surface-sfx-row")
                            .min_h(px(44.))
                            .px(px(6.))
                            .py(px(6.))
                            .border_t_1()
                            .border_color(p.raw.hairline)
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_3()
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .child(
                                        div()
                                            .text_size(px(13.))
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(p.text)
                                            .child("Som ao abrir aplicativos (papel washi)"),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(11.))
                                            .text_color(p.text_muted)
                                            .child("Micro-efeito orgânico tipo folha sendo rasgada"),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(self.tool_btn(
                                        "test-washi-sfx",
                                        "Testar",
                                        cx.listener(|_, _, _, _| {
                                            okami_core::sound::play_paper_sfx(true);
                                        }),
                                    ))
                                    .child(
                                        okami_ui::widgets::toggle_switch("surface-sfx-toggle", sfx_on, &p.raw)
                                            .tab_index(0)
                                            .on_click(cx.listener(move |v, _, _, cx| {
                                                let mut cfg = okami_core::appearance::load_appearance();
                                                cfg.app_sound = !cfg.app_sound;
                                                if cfg.app_sound {
                                                    okami_core::sound::play_paper_sfx(true);
                                                }
                                                if let Err(e) = okami_core::appearance::save_appearance(&cfg) {
                                                    v.show_toast(e.to_string(), false, cx);
                                                }
                                                cx.notify();
                                            })),
                                    ),
                            ),
                    );
            }
            let shown_opts: Vec<_> = shown.into_iter().filter(|k| *k != "Tema").collect();
            for (oi, key) in shown_opts.into_iter().enumerate() {
                let is_draft = b.draft.contains_key(key);
                let is_bool = b.get(key).is_some() && matches!(b.label(key).as_str(), "Sim" | "Não");
                let mut row = div()
                    .id(("opt-row", id * 100 + oi))
                    .relative()
                    .min_h(px(46. + (spacing - 10.).max(0.) * 0.5))
                    .px(px(6.))
                    .py(px(6.))
                    .rounded(px(p.raw.radius_sm))
                    .flex()
                    .items_center()
                    .gap_3()
                    .when(oi > 0, |d| d.border_t_1().border_color(p.raw.hairline))
                    .when(b.get(key).is_some(), |d| {
                        d.hover(move |s| s.bg(p.hover))
                    })
                    .when(is_draft, |d| {
                        d.child(
                            div()
                                .w(px(2.5))
                                .h(px(20.))
                                .rounded_full()
                                .bg(p.accent)
                                .flex_shrink_0(),
                        )
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(13.))
                            .font_weight(if is_draft {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::MEDIUM
                            })
                            .text_color(if is_draft { p.accent } else { p.text })
                            .child(key),
                    );
                if b.get(key).is_none() {
                    row = row.child(
                        div()
                            .text_size(px(12.))
                            .text_color(p.text_muted)
                            .child("Indisponível"),
                    );
                } else if is_bool {
                    let on = b.get(key) == Some(1);
                    row = row.child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .text_color(p.text_muted)
                                    .child(b.label(key)),
                            )
                            .child(
                                okami_ui::widgets::toggle_switch(key, on, &p.raw)
                                    .tab_index(0)
                                    .on_click(cx.listener(move |v, _, _, cx| {
                                        v.board.step(key, 1);
                                        cx.notify();
                                    })),
                            ),
                    );
                } else {
                    row = row.child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .px(px(4.))
                            .py(px(2.))
                            .rounded(px(p.raw.radius_sm))
                            .bg(p.raw.surface_recessed)
                            .border_1()
                            .border_color(p.border_subtle)
                            .child(self.button(format!("{key}-"), "−", cx, move |v, _| {
                                v.board.step(key, -1)
                            }))
                            .child(
                                div()
                                    .min_w(px(56.))
                                    .px_2()
                                    .text_center()
                                    .text_size(px(12.5))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(p.text)
                                    .child(b.label(key)),
                            )
                            .child(
                                self.button(format!("{key}+"), "+", cx, move |v, _| {
                                    v.board.step(key, 1)
                                }),
                            ),
                    );
                }
                card = card.child(row);
            }
            sections.push(
                div()
                    .flex()
                    .flex_col()
                    .child(section_heading)
                    .child(card),
            );
        }
        if sections.is_empty() {
            return page.child(col.child(okami_ui::widgets::inline_banner(
                "Nenhum ajuste encontrado. Limpe a busca para voltar.",
                okami_ui::widgets::BannerTone::Info,
                &p.raw,
            )));
        }
        for section in sections {
            col = col.child(section);
        }
        page.child(col)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn icon_selection_is_reversible() {
        let mut b = Board::new();
        b.icons = vec!["Adwaita".into(), "Papirus".into()];
        b.base.insert("Tema de ícones", 0);
        b.step("Tema de ícones", 1);
        assert_eq!(b.label("Tema de ícones"), "Papirus");
        b.step("Tema de ícones", 1);
        assert_eq!(b.label("Tema de ícones"), "Papirus");
        b.step("Tema de ícones", -1);
        assert!(b.draft.is_empty());
    }
    #[test]
    fn direct_entries_match_panel_groups() {
        for &(group, _, _, _, tool) in PANELS {
            if let Some(tab) = tool {
                assert_eq!(tab.group(7), group);
                assert_eq!(ChoTab::from_arg(tab.tag()), Some(tab));
            }
        }
        for group in 0..GROUPS.len() {
            assert_eq!(ChoTab::User.group(group), group);
        }
    }
    #[test]
    fn logical_widths_at_desktop_scales() {
        for factor in [1., 1.25, 1.5, 1.75, 2.] {
            for pixels in [1280., 1920., 2560.] {
                let width = pixels / factor;
                for group in 0..8 {
                    let input: Vec<_> = PANELS
                        .iter()
                        .filter(|p| p.0 == group)
                        .map(|p| wide(p.1))
                        .collect();
                    let units = units(width);
                    let spans = fit_spans(&input, units);
                    assert!(spans.iter().all(|s| *s >= 2 && *s <= units));
                    assert_eq!(spans.iter().sum::<usize>() % units, 0);
                }
            }
        }
        assert_eq!(fit_spans(&[true, false, true, false], 6), vec![4, 2, 4, 2]);
    }
    #[test]
    fn complete_groups() {
        assert_eq!(PANELS.len(), 31);
        for (i, n) in [4, 4, 3, 3, 4, 3, 7, 3].into_iter().enumerate() {
            assert_eq!(PANELS.iter().filter(|p| p.0 == i).count(), n);
        }
    }
}
