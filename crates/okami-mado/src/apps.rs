use std::collections::{HashMap, HashSet};
use std::ffi::CString;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{
    Mutex, OnceLock,
    atomic::{AtomicBool, Ordering},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AppCategory {
    Okami, Custom(u32),
    Jogos,
    Codigo,
    Internet,
    Midia,
    Escritorio,
    Sistema,
}

impl AppCategory {
    pub const ALL: [AppCategory; 7] = [
        AppCategory::Okami,
        AppCategory::Jogos,
        AppCategory::Codigo,
        AppCategory::Internet,
        AppCategory::Midia,
        AppCategory::Escritorio,
        AppCategory::Sistema,
    ];

    pub fn storage(self)->String{match self{Self::Custom(n)=>format!("custom-{n}"),_=>self.key().into()}}
    pub fn key(self) -> &'static str {
        match self {
            Self::Okami=>"okami", Self::Custom(_)=>"custom", Self::Jogos => "jogos",
            Self::Codigo => "codigo",
            Self::Internet => "internet",
            Self::Midia => "midia",
            Self::Escritorio => "escritorio",
            Self::Sistema => "sistema",
        }
    }

    pub fn from_key(k: &str) -> Option<Self> {
        if let Some(id)=k.strip_prefix("custom-"){return id.parse().ok().map(Self::Custom)}
        match k {
            "okami"=>Some(Self::Okami),
            "jogos" => Some(Self::Jogos),
            "codigo" => Some(Self::Codigo),
            "internet" => Some(Self::Internet),
            "midia" => Some(Self::Midia),
            "escritorio" => Some(Self::Escritorio),
            "sistema" => Some(Self::Sistema),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Okami=>"Okami",Self::Custom(_)=>"Pessoal",Self::Jogos => "Jogos",
            Self::Codigo => "Código",
            Self::Internet => "Internet",
            Self::Midia => "Mídia",
            Self::Escritorio => "Escritório",
            Self::Sistema => "Sistema",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Self::Okami=>"◉",Self::Custom(_)=>"·",Self::Jogos => "󰊗",
            Self::Codigo => "󰨞",
            Self::Internet => "󰖟",
            Self::Midia => "󰎁",
            Self::Escritorio => "󰈙",
            Self::Sistema => "󰒓",
        }
    }
}

#[derive(Clone, Debug)]
pub struct AppEntry {
    pub id: String,
    pub name: String,
    pub generic: String,
    pub comment: String,
    pub exec: String,
    pub working_dir: Option<String>,
    pub terminal: bool,
    pub category: AppCategory,
    pub icon: &'static str,
    pub desktop_icon: DesktopIcon,
    pub keywords: String,
}

/// Linux `inotify` watcher for XDG `.desktop` application folders.
pub struct DesktopWatcher {
    fd: i32,
}

impl DesktopWatcher {
    pub fn watch_dirs(dirs: &[PathBuf]) -> Option<Self> {
        let fd = unsafe { libc::inotify_init1(libc::IN_NONBLOCK | libc::IN_CLOEXEC) };
        if fd < 0 {
            return None;
        }
        let mask = libc::IN_CREATE
            | libc::IN_DELETE
            | libc::IN_MODIFY
            | libc::IN_MOVED_TO
            | libc::IN_MOVED_FROM;
        let mut added = 0usize;
        for dir in dirs {
            if !dir.is_dir() {
                continue;
            }
            if let Ok(cpath) = CString::new(dir.as_os_str().as_encoded_bytes()) {
                let wd = unsafe { libc::inotify_add_watch(fd, cpath.as_ptr(), mask) };
                if wd >= 0 {
                    added += 1;
                }
            }
        }
        if added == 0 {
            unsafe { libc::close(fd) };
            return None;
        }
        Some(Self { fd })
    }

    /// Drains pending inotify events and returns true if any directory changed.
    pub fn poll_changed(&self) -> bool {
        let mut buf = [0u8; 4096];
        let mut changed = false;
        loop {
            let n = unsafe { libc::read(self.fd, buf.as_mut_ptr().cast(), buf.len()) };
            if n > 0 {
                changed = true;
            } else {
                break;
            }
        }
        changed
    }
}

impl Drop for DesktopWatcher {
    fn drop(&mut self) {
        unsafe { libc::close(self.fd) };
    }
}

static DESKTOP_DIRTY: AtomicBool = AtomicBool::new(true);
static DESKTOP_CACHE: OnceLock<Mutex<Vec<AppEntry>>> = OnceLock::new();
static WATCHER_STARTED: OnceLock<()> = OnceLock::new();

fn start_desktop_watcher_once(dirs: Vec<PathBuf>) {
    WATCHER_STARTED.get_or_init(|| {
        if let Some(watcher) = DesktopWatcher::watch_dirs(&dirs) {
            std::thread::spawn(move || {
                loop {
                    std::thread::sleep(std::time::Duration::from_millis(500));
                    if watcher.poll_changed() {
                        DESKTOP_DIRTY.store(true, Ordering::SeqCst);
                    }
                }
            });
        }
    });
}

fn desktop_app_dirs() -> Vec<PathBuf> {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/".into());
    let mut dirs: Vec<PathBuf> = Vec::new();
    let data_home = std::env::var("XDG_DATA_HOME")
        .ok()
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(&home).join(".local/share"));
    dirs.push(data_home.join("applications"));
    dirs.push(PathBuf::from(&home).join(".local/share/flatpak/exports/share/applications"));

    let data_dirs = std::env::var("XDG_DATA_DIRS")
        .ok()
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    for base in data_dirs.split(':').filter(|s| !s.is_empty()) {
        let cand = PathBuf::from(base).join("applications");
        if !dirs.contains(&cand) {
            dirs.push(cand);
        }
    }
    for extra in [
        PathBuf::from("/usr/local/share/applications"),
        PathBuf::from("/usr/share/applications"),
        PathBuf::from("/var/lib/flatpak/exports/share/applications"),
    ] {
        if !dirs.contains(&extra) {
            dirs.push(extra);
        }
    }
    dirs
}

pub fn scan_desktop_apps(overrides: &HashMap<String, String>) -> Vec<AppEntry> {
    let dirs = desktop_app_dirs();
    start_desktop_watcher_once(dirs.clone());
    let cache = DESKTOP_CACHE.get_or_init(|| Mutex::new(Vec::new()));
    let mut base_apps = if DESKTOP_DIRTY.swap(false, Ordering::SeqCst) {
        let fresh = scan_desktop_apps_in_dirs(&dirs, &HashMap::new());
        if let Ok(mut guard) = cache.lock() {
            *guard = fresh.clone();
        }
        fresh
    } else {
        cache
            .lock()
            .map(|g| g.clone())
            .unwrap_or_else(|_| scan_desktop_apps_in_dirs(&dirs, &HashMap::new()))
    };

    for entry in &mut base_apps {
        if let Some(ov) = overrides.get(&entry.id).and_then(|k| AppCategory::from_key(k)) {
            entry.category = ov;
        }
    }
    let mut apps = base_apps;

    for app in okami_theme::AppId::ALL {
        let key=app.key();
        let id=format!("{key}.desktop");
        if let Some(entry)=apps.iter_mut().find(|a|a.id==id){
            if !overrides.contains_key(&id){entry.category=AppCategory::Okami;}
        }else{
            let command=match key{"obi"|"hibiki"|"mado"=>"cho --tab sistema".to_string(),"suzu"=>"suzu --toggle".into(),_=>key.to_string()};
            let category=overrides.get(&id).and_then(|s|AppCategory::from_key(s)).unwrap_or(AppCategory::Okami);
            apps.push(AppEntry{id,name:key.to_string(),generic:app.role_pt().into(),comment:app.role_pt().into(),exec:command,working_dir:None,terminal:false,category,desktop_icon:Default::default(),icon:"",keywords:"okami".into()});
        }
    }
    apps.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    apps
}

fn scan_desktop_apps_in_dirs(
    dirs: &[PathBuf],
    overrides: &HashMap<String, String>,
) -> Vec<AppEntry> {
    let mut seen: HashSet<String> = HashSet::new();
    let mut apps: Vec<AppEntry> = Vec::new();

    for dir in dirs {
        let Ok(rd) = fs::read_dir(dir) else {
            continue;
        };
        for item in rd.flatten() {
            let path = item.path();
            if path.extension().and_then(|e| e.to_str()) != Some("desktop") {
                continue;
            }
            let Some(id) = path.file_name().map(|s| s.to_string_lossy().into_owned()) else {
                continue;
            };
            // Skip self and entries already shadowed by a higher-precedence XDG directory
            if id == "mado.desktop" || !seen.insert(id.clone()) {
                continue;
            }
            if let Some(mut entry) = parse_desktop_file(&path, &id) {
                if let Some(ov) = overrides.get(&id).and_then(|k| AppCategory::from_key(k)) {
                    entry.category = ov;
                }
                apps.push(entry);
            }
        }
    }
    apps
}

#[derive(Clone, Debug, Default)]
pub struct DesktopIcon {
    name: String,
    path: std::sync::OnceLock<Option<PathBuf>>,
}

impl DesktopIcon {
    pub fn path(&self) -> Option<&PathBuf> {
        self.path.get_or_init(|| desktop_icon(&self.name)).as_ref()
    }
}

#[test]
fn desktop_icon_accepts_existing_absolute_paths_only() {
    let path = std::env::current_exe().unwrap();
    assert_eq!(desktop_icon(path.to_str().unwrap()), Some(path.clone()));
    assert!(desktop_icon(path.join("missing.png").to_str().unwrap()).is_none());
    assert!(desktop_icon("../missing").is_none());
}

fn desktop_icon(name: &str) -> Option<PathBuf> {
    let path = Path::new(name);
    if path.is_absolute() {
        return path.is_file().then(|| path.to_owned());
    }
    if name.is_empty() || name.contains('/') {
        return None;
    }
    for dir in desktop_app_dirs() {
        let base = dir.parent()?;
        for subdir in ["icons/hicolor/32x32/apps", "icons/hicolor/48x48/apps",
                       "icons/hicolor/64x64/apps", "icons/hicolor/128x128/apps",
                       "icons/hicolor/scalable/apps", "pixmaps"] {
            let ext = if subdir.contains("scalable") { "svg" } else { "png" };
            let candidate = base.join(subdir).join(format!("{name}.{ext}"));
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

fn parse_desktop_file(path: &Path, id: &str) -> Option<AppEntry> {
    let raw = fs::read_to_string(path).ok()?;
    let mut in_main = false;
    let mut entry_type = String::new();
    let mut name = String::new();
    let mut name_pt = String::new();
    let mut icon_name = "";
    let mut generic = String::new();
    let mut comment = String::new();
    let mut exec = String::new();
    let mut try_exec = String::new();
    let mut working_dir = String::new();
    let mut only_show_in = String::new();
    let mut not_show_in = String::new();
    let mut categories = String::new();
    let mut keywords = String::new();
    let mut no_display = false;
    let mut hidden = false;
    let mut terminal = false;

    for line in raw.lines() {
        let t = line.trim();
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        if t.starts_with('[') && t.ends_with(']') {
            in_main = t == "[Desktop Entry]";
            continue;
        }
        if !in_main {
            continue;
        }
        let Some((k, v)) = t.split_once('=') else {
            continue;
        };
        let k = k.trim();
        let v = v.trim();
        match k {
            "Icon" => icon_name = v,
            "Type" => entry_type = v.to_string(),
            "Name" => name = v.to_string(),
            "Name[pt_BR]" | "Name[pt]" if name_pt.is_empty() => name_pt = v.to_string(),
            "GenericName" if generic.is_empty() => generic = v.to_string(),
            "GenericName[pt_BR]" => generic = v.to_string(),
            "Comment" if comment.is_empty() => comment = v.to_string(),
            "Comment[pt_BR]" => comment = v.to_string(),
            "Exec" => exec = v.to_string(),
            "TryExec" => try_exec = v.to_string(),
            "Path" => working_dir = v.to_string(),
            "OnlyShowIn" => only_show_in = v.to_string(),
            "NotShowIn" => not_show_in = v.to_string(),
            "Categories" => categories = v.to_string(),
            "Keywords" | "Keywords[pt_BR]" => {
                keywords.push(' ');
                keywords.push_str(v);
            }
            "NoDisplay" => no_display = v.eq_ignore_ascii_case("true"),
            "Hidden" => hidden = v.eq_ignore_ascii_case("true"),
            "Terminal" => terminal = v.eq_ignore_ascii_case("true"),
            _ => {}
        }
    }

    if entry_type != "Application" || no_display || hidden || exec.is_empty() {
        return None;
    }

    if !try_exec.is_empty() && !executable_exists(&try_exec) {
        return None;
    }

    let cur_desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    if !desktop_allowed(&cur_desktop, &only_show_in, &not_show_in) {
        return None;
    }

    let final_name = if !name_pt.is_empty() { name_pt } else { name };
    if final_name.is_empty() {
        return None;
    }

    // Filter noisy sub-entries like vlc-openbd / kitty-open
    if id.starts_with("vlc-open") || id == "kitty-open.desktop" || id == "avahi-discover.desktop" {
        return None;
    }

    let category = classify_category(id, &final_name, &categories);
    let icon = pick_app_glyph(id, &final_name, category);

    Some(AppEntry {
        id: id.to_string(),
        name: final_name,
        generic,
        comment,
        exec,
        working_dir: (!working_dir.is_empty()).then_some(working_dir),
        terminal,
        category,
        icon,
        desktop_icon: DesktopIcon { name: icon_name.into(), ..Default::default() },
        keywords,
    })
}

fn executable_exists(bin: &str) -> bool {
    let p = Path::new(bin);
    if p.components().count() > 1 {
        return p.is_file();
    }
    let Some(path_var) = std::env::var_os("PATH") else {
        return false;
    };
    std::env::split_paths(&path_var).any(|dir| dir.join(bin).is_file())
}

fn desktop_allowed(current_desktop: &str, only_show_in: &str, not_show_in: &str) -> bool {
    let cur: Vec<&str> = current_desktop
        .split(':')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    if !only_show_in.is_empty() {
        let allowed: Vec<&str> = only_show_in
            .split(';')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect();
        if !allowed.is_empty() && !cur.iter().any(|c| allowed.iter().any(|a| a.eq_ignore_ascii_case(c))) {
            return false;
        }
    }
    if !not_show_in.is_empty() {
        let denied: Vec<&str> = not_show_in
            .split(';')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect();
        if cur.iter().any(|c| denied.iter().any(|d| d.eq_ignore_ascii_case(c))) {
            return false;
        }
    }
    true
}

fn classify_category(id: &str, name: &str, cats: &str) -> AppCategory {
    let low_id = id.to_lowercase();
    let low_name = name.to_lowercase();
    let tokens: Vec<String> = cats
        .split(';')
        .filter(|s| !s.is_empty())
        .map(|s| s.to_lowercase())
        .collect();
    let has = |t: &str| tokens.iter().any(|x| x == t);

    if has("game")
        || low_id.contains("steam")
        || low_id.contains("lutris")
        || low_id.contains("heroic")
        || low_id.contains("retroarch")
        || low_id.contains("pcsx2")
        || low_id.contains("rpcs3")
    {
        return AppCategory::Jogos;
    }
    if has("development")
        || has("ide")
        || has("terminalemulator")
        || low_id.contains("zed")
        || low_id.contains("antigravity")
        || low_id.contains("code")
        || low_id.contains("kitty")
        || low_id.contains("alacritty")
    {
        return AppCategory::Codigo;
    }
    if has("network")
        || has("webbrowser")
        || has("instantmessaging")
        || has("chat")
        || low_id.contains("helium")
        || low_id.contains("discord")
        || low_id.contains("firefox")
        || low_id.contains("chromium")
        || low_id.contains("telegram")
    {
        return AppCategory::Internet;
    }
    if has("audiovideo")
        || has("audio")
        || has("video")
        || has("graphics")
        || low_id.contains("blender")
        || low_id.contains("mpv")
        || low_id.contains("vlc")
        || low_id.contains("obs-studio")
        || low_id.contains("com.obsproject")
        || low_id.contains("gimp")
        || low_id.contains("pavucontrol")
    {
        return AppCategory::Midia;
    }
    if has("office")
        || has("education")
        || has("texteditor")
        || low_id.contains("obsidian")
        || low_id.contains("libreoffice")
        || low_name.contains("writer")
        || low_name.contains("calc")
    {
        return AppCategory::Escritorio;
    }
    AppCategory::Sistema
}

fn pick_app_glyph(id: &str, name: &str, cat: AppCategory) -> &'static str {
    let low = format!("{} {}", id.to_lowercase(), name.to_lowercase());
    if low.contains("helium") || low.contains("firefox") || low.contains("chrom") || low.contains("browser") {
        "󰖟"
    } else if low.contains("discord") {
        "󰙯"
    } else if low.contains("steam") {
        "󰓓"
    } else if low.contains("kitty") || low.contains("alacritty") || low.contains("terminal") {
        "󰆍"
    } else if low.contains("tana") || low.contains("thunar") || low.contains("file") || low.contains("arquiv") {
        "󰉋"
    } else if low.contains("myaku") || low.contains("btop") || low.contains("htop") || low.contains("monitor") {
        "󰍛"
    } else if low.contains("blender") {
        "󰂫"
    } else if low.contains("obsidian") {
        "󰠮"
    } else if low.contains("zed") || low.contains("antigravity") || low.contains("code") {
        "󰨞"
    } else if low.contains("mpv") || low.contains("vlc") || low.contains("celluloid") {
        "󰕧"
    } else if low.contains("pavucontrol") || low.contains("volume") || low.contains("audio") {
        "󰕾"
    } else if low.contains("network") || low.contains("nm-connection") || low.contains("rede") {
        "󰛳"
    } else {
        cat.icon()
    }
}

pub(crate) fn search_key(text: &str) -> String {
    use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};
    if text.is_ascii() { return text.to_ascii_lowercase(); }
    text.nfd().filter(|c| !is_combining_mark(*c)).flat_map(char::to_lowercase).collect()
}

#[test]
fn search_handles_accents() {
    assert_eq!(search_key("Música"), "musica");
    assert_eq!(search_key("Configurações"), "configuracoes");
}

/// Fuzzy score: higher is better, None means no match.
pub fn score_app(app: &AppEntry, query: &str, usage: u32) -> Option<i32> {
    let q = search_key(&query.trim());
    if q.is_empty() {
        return Some(usage as i32);
    }
    let name_low = search_key(&app.name);
    let id_low = search_key(&app.id);
    let meta_low = format!(
        "{} {} {}",
        search_key(&app.generic),
        search_key(&app.comment),
        search_key(&app.keywords)
    );

    let base = if name_low == q {
        1000
    } else if name_low.starts_with(&q) {
        700
    } else if name_low.contains(&q) {
        480
    } else if id_low.contains(&q) {
        360
    } else if meta_low.contains(&q) {
        220
    } else if is_subsequence(&q, &name_low) {
        150
    } else {
        return None;
    };

    Some(base + (usage.min(80) as i32) * 3)
}

fn is_subsequence(needle: &str, haystack: &str) -> bool {
    let mut chars = haystack.chars();
    for nc in needle.chars() {
        if !chars.any(|hc| hc == nc) {
            return false;
        }
    }
    true
}

fn detach_session(cmd: &mut Command) {
    use std::os::unix::process::CommandExt;
    unsafe {
        cmd.pre_exec(|| {
            let _ = libc::setsid();
            Ok(())
        });
    }
}

/// Launches a .desktop entry detached cleanly from mado, forwarding activation tokens.
pub fn launch_app(app: &AppEntry) -> Result<(), String> {
    let token = std::env::var("XDG_ACTIVATION_TOKEN").ok();
    launch_app_with_token(app, token.as_deref())
}

pub fn launch_app_with_token(app: &AppEntry, activation_token: Option<&str>) -> Result<(), String> {
    let cleaned = strip_field_codes(&app.exec);
    let args = split_exec_args(&cleaned);
    let Some((bin, rest)) = args.split_first() else {
        return Err("Comando Exec vazio".into());
    };

    let mut cmd = if app.terminal {
        let mut c = Command::new("kitty");
        c.arg("-e").arg(bin).args(rest);
        c
    } else {
        let mut c = Command::new(bin);
        c.args(rest);
        c
    };

    if let Some(dir) = app.working_dir.as_deref() {
        let p = Path::new(dir);
        if p.is_dir() {
            cmd.current_dir(p);
        }
    }
    if let Some(tok) = activation_token.map(str::trim).filter(|s| !s.is_empty()) {
        cmd.env("XDG_ACTIVATION_TOKEN", tok);
        cmd.env("DESKTOP_STARTUP_ID", tok);
    }
    detach_session(&mut cmd);
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("Falha ao abrir {}: {e}", app.name))?;
    Ok(())
}

pub fn spawn_detached(bin: &str, args: &[&str]) -> Result<(), String> {
    let mut cmd = Command::new(bin);
    cmd.args(args);
    detach_session(&mut cmd);
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("Falha ao executar {bin}: {e}"))?;
    Ok(())
}

fn strip_field_codes(exec: &str) -> String {
    let mut out = String::with_capacity(exec.len());
    let chars: Vec<char> = exec.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '%' && i + 1 < chars.len() {
            let next = chars[i + 1];
            if next == '%' {
                out.push('%');
                i += 2;
                continue;
            }
            if matches!(
                next,
                'f' | 'F' | 'u' | 'U' | 'd' | 'D' | 'n' | 'N' | 'i' | 'c' | 'k' | 'v' | 'm'
            ) {
                i += 2;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

fn split_exec_args(cmd: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;

    for c in cmd.chars() {
        if escaped {
            cur.push(c);
            escaped = false;
            continue;
        }
        if c == '\\' && !in_single {
            escaped = true;
            continue;
        }
        if c == '\'' && !in_double {
            in_single = !in_single;
            continue;
        }
        if c == '"' && !in_single {
            in_double = !in_double;
            continue;
        }
        if c.is_whitespace() && !in_single && !in_double {
            if !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
            }
            continue;
        }
        cur.push(c);
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

// =============================================================================
// QUICK CALCULATOR (triggered when query starts with '=')
// =============================================================================

pub fn eval_calculator(query: &str) -> Option<String> {
    let expr = query.trim().strip_prefix('=')?.trim();
    if expr.is_empty() {
        return None;
    }
    let normalized = expr.replace(',', ".").replace('x', "*").replace('×', "*").replace('÷', "/");
    let tokens = tokenize_expr(&normalized)?;
    let mut idx = 0;
    let val = parse_add_sub(&tokens, &mut idx)?;
    if idx != tokens.len() || !val.is_finite() {
        return None;
    }
    if (val - val.round()).abs() < 1e-9 && val.abs() < 1e14 {
        Some(format!("{}", val.round() as i64))
    } else {
        let s = format!("{val:.6}");
        Some(s.trim_end_matches('0').trim_end_matches('.').to_string())
    }
}

#[derive(Debug, Clone)]
enum Tok {
    Num(f64),
    Plus,
    Minus,
    Mul,
    Div,
    Mod,
    Pow,
    LParen,
    RParen,
}

fn tokenize_expr(s: &str) -> Option<Vec<Tok>> {
    let mut out = Vec::new();
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        if b.is_ascii_digit() || b == b'.' {
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'.') {
                i += 1;
            }
            let num: f64 = s[start..i].parse().ok()?;
            out.push(Tok::Num(num));
            continue;
        }
        match b {
            b'+' => out.push(Tok::Plus),
            b'-' => out.push(Tok::Minus),
            b'*' => out.push(Tok::Mul),
            b'/' => out.push(Tok::Div),
            b'%' => out.push(Tok::Mod),
            b'^' => out.push(Tok::Pow),
            b'(' => out.push(Tok::LParen),
            b')' => out.push(Tok::RParen),
            _ => return None,
        }
        i += 1;
    }
    Some(out)
}

fn parse_add_sub(t: &[Tok], i: &mut usize) -> Option<f64> {
    let mut left = parse_mul_div(t, i)?;
    while *i < t.len() {
        match t[*i] {
            Tok::Plus => {
                *i += 1;
                left += parse_mul_div(t, i)?;
            }
            Tok::Minus => {
                *i += 1;
                left -= parse_mul_div(t, i)?;
            }
            _ => break,
        }
    }
    Some(left)
}

fn parse_mul_div(t: &[Tok], i: &mut usize) -> Option<f64> {
    let mut left = parse_pow(t, i)?;
    while *i < t.len() {
        match t[*i] {
            Tok::Mul => {
                *i += 1;
                left *= parse_pow(t, i)?;
            }
            Tok::Div => {
                *i += 1;
                let r = parse_pow(t, i)?;
                if r.abs() < 1e-12 {
                    return None;
                }
                left /= r;
            }
            Tok::Mod => {
                *i += 1;
                let r = parse_pow(t, i)?;
                if r.abs() < 1e-12 {
                    return None;
                }
                left %= r;
            }
            _ => break,
        }
    }
    Some(left)
}

fn parse_pow(t: &[Tok], i: &mut usize) -> Option<f64> {
    let base = parse_unary(t, i)?;
    if *i < t.len() && matches!(t[*i], Tok::Pow) {
        *i += 1;
        let exp = parse_pow(t, i)?;
        return Some(base.powf(exp));
    }
    Some(base)
}

fn parse_unary(t: &[Tok], i: &mut usize) -> Option<f64> {
    if *i >= t.len() {
        return None;
    }
    match t[*i] {
        Tok::Minus => {
            *i += 1;
            Some(-parse_unary(t, i)?)
        }
        Tok::Plus => {
            *i += 1;
            parse_unary(t, i)
        }
        Tok::Num(n) => {
            *i += 1;
            Some(n)
        }
        Tok::LParen => {
            *i += 1;
            let v = parse_add_sub(t, i)?;
            if *i < t.len() && matches!(t[*i], Tok::RParen) {
                *i += 1;
                Some(v)
            } else {
                None
            }
        }
        _ => None,
    }
}

// =============================================================================
// CLIPBOARD HISTORY (cliphist + wl-copy)
// =============================================================================

#[derive(Clone, Debug)]
pub struct ClipEntry {
    pub raw_line: String,
    pub id: String,
    pub preview: String,
    pub is_image: bool,
}

pub fn list_cliphist() -> Vec<ClipEntry> {
    let Ok(out) = Command::new("cliphist").arg("list").output() else {
        return Vec::new();
    };
    let stdout = String::from_utf8_lossy(&out.stdout);
    let mut list = Vec::new();
    for line in stdout.lines().take(120) {
        if let Some((id, body)) = line.split_once('\t') {
            let trimmed = body.trim();
            let is_image = trimmed.starts_with("[[ binary data");
            let preview = if is_image {
                format!("󰈟 Imagem ({})", trimmed.trim_matches(|c| c == '[' || c == ']').trim())
            } else {
                trimmed.to_string()
            };
            list.push(ClipEntry {
                raw_line: line.to_string(),
                id: id.to_string(),
                preview,
                is_image,
            });
        }
    }
    list
}

pub fn restore_cliphist_entry(raw_line: &str) -> Result<(), String> {
    let mut dec = Command::new("cliphist")
        .arg("decode")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("Falha ao decodificar clipboard: {e}"))?;
    if let Some(mut stdin) = dec.stdin.take() {
        let _ = stdin.write_all(raw_line.as_bytes());
    }
    let out = dec.wait_with_output().map_err(|e| e.to_string())?;
    let mut copy = Command::new("wl-copy")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("Falha ao copiar: {e}"))?;
    if let Some(mut stdin) = copy.stdin.take() {
        let _ = stdin.write_all(&out.stdout);
    }
    let _ = copy.wait();
    Ok(())
}

pub fn decode_cliphist_image_to_tmp(id: &str, raw_line: &str) -> Option<PathBuf> {
    let path = PathBuf::from(format!("/tmp/mado_clip_{id}.png"));
    if path.exists() {
        return Some(path);
    }
    let mut dec = Command::new("cliphist")
        .arg("decode")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    if let Some(mut stdin) = dec.stdin.take() {
        let _ = stdin.write_all(raw_line.as_bytes());
    }
    let out = dec.wait_with_output().ok()?;
    if out.stdout.is_empty() {
        return None;
    }
    fs::write(&path, &out.stdout).ok()?;
    Some(path)
}

pub fn copy_text(text: &str) {
    if let Ok(mut child) = Command::new("wl-copy")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(text.as_bytes());
        }
        let _ = child.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calculator_handles_precedence_parens_power_and_errors() {
        assert_eq!(eval_calculator("=2 + 3 * 4").as_deref(), Some("14"));
        assert_eq!(eval_calculator("=(2 + 3) * 4").as_deref(), Some("20"));
        assert_eq!(eval_calculator("=2^10").as_deref(), Some("1024"));
        assert_eq!(eval_calculator("=-5 + 12,5").as_deref(), Some("7.5"));
        assert_eq!(eval_calculator("=10 ÷ 2").as_deref(), Some("5"));
        assert_eq!(eval_calculator("=10 / 0"), None);
        assert_eq!(eval_calculator("2 + 2"), None);
        assert_eq!(eval_calculator("firefox"), None);
    }

    #[test]
    fn strip_field_codes_and_split_exec_args_work_with_quotes() {
        let cleaned = strip_field_codes(r#"env FOO=1 "/opt/My App/run" %U --flag %f"#);
        assert!(!cleaned.contains("%U"));
        assert!(!cleaned.contains("%f"));
        let args = split_exec_args(&cleaned);
        assert_eq!(args, vec!["env", "FOO=1", "/opt/My App/run", "--flag"]);
    }

    #[test]
    fn fuzzy_subsequence_and_app_scoring() {
        assert!(is_subsequence("dsc", "discord"));
        assert!(!is_subsequence("xyz", "discord"));

        let app = AppEntry {
            id: "discord".into(),
            name: "Discord".into(),
            generic: "Chat".into(),
            comment: "Mensagens".into(),
            exec: "discord".into(),
            working_dir: None,
            terminal: false,
            category: AppCategory::Internet,
            desktop_icon: Default::default(),
            icon: "󰙯",
            keywords: "chat voz".into(),
        };
        let exact = score_app(&app, "discord", 0).unwrap();
        let fuzzy = score_app(&app, "dsc", 0).unwrap();
        assert!(exact > fuzzy);
        assert_eq!(score_app(&app, "blender", 0), None);
    }

    #[test]
    fn classify_category_routes_common_apps() {
        assert_eq!(classify_category("steam", "Steam", "Game;"), AppCategory::Jogos);
        assert_eq!(classify_category("kitty", "Kitty", "System;TerminalEmulator;"), AppCategory::Codigo);
        assert_eq!(classify_category("mpv", "mpv", "AudioVideo;Player;"), AppCategory::Midia);
    }

    #[test]
    fn xdg_precedence_local_nodisplay_hides_global_entry() {
        let dir = std::env::temp_dir().join(format!("mado-xdg-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let local = dir.join("local");
        let global = dir.join("global");
        fs::create_dir_all(&local).unwrap();
        fs::create_dir_all(&global).unwrap();

        fs::write(
            global.join("demo.desktop"),
            "[Desktop Entry]\nType=Application\nName=Demo Global\nExec=demo\n",
        )
        .unwrap();
        fs::write(
            global.join("keep.desktop"),
            "[Desktop Entry]\nType=Application\nName=Keep\nExec=keep\n",
        )
        .unwrap();
        fs::write(
            local.join("demo.desktop"),
            "[Desktop Entry]\nType=Application\nName=Demo Oculto\nExec=demo\nNoDisplay=true\n",
        )
        .unwrap();

        let apps = scan_desktop_apps_in_dirs(&[local, global], &HashMap::new());
        assert!(apps.iter().all(|a| a.id != "demo.desktop"));
        assert!(apps.iter().any(|a| a.id == "keep.desktop"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn try_exec_and_desktop_filters_work() {
        assert!(executable_exists("sh"));
        assert!(!executable_exists("definitely-nonexistent-okami-bin-999"));
        assert!(desktop_allowed("Hyprland", "Hyprland;Sway;", ""));
        assert!(!desktop_allowed("Hyprland", "GNOME;KDE;", ""));
        assert!(!desktop_allowed("Hyprland", "", "Hyprland;"));
        assert!(desktop_allowed("Hyprland", "", "GNOME;"));
    }

    #[test]
    fn inotify_desktop_watcher_detects_new_entry() {
        let dir = std::env::temp_dir().join(format!("mado-inotify-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let watcher = DesktopWatcher::watch_dirs(std::slice::from_ref(&dir)).expect("inotify");
        assert!(!watcher.poll_changed());
        fs::write(
            dir.join("novo.desktop"),
            "[Desktop Entry]\nType=Application\nName=Novo\nExec=true\n",
        )
        .unwrap();
        assert!(watcher.poll_changed());
        assert!(!watcher.poll_changed());
        let _ = fs::remove_dir_all(&dir);
    }
}

#[test]
fn user_category_storage_round_trip() {
    for category in [AppCategory::Okami, AppCategory::Custom(42)] {
        assert_eq!(AppCategory::from_key(&category.storage()), Some(category));
    }
    assert!(AppCategory::from_key("custom-abc").is_none());
}
