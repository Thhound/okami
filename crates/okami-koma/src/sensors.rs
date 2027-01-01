use std::fs;
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

// =============================================================================
// CONFIG (~/.config/koma/config.json) & UI SETTINGS (~/.config/okami/koma.json)
// =============================================================================

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum BarStyle {
    #[default]
    Capsula,
    Fios,
    Vida,
}

impl BarStyle {
    pub const ALL: [BarStyle; 3] = [BarStyle::Capsula, BarStyle::Fios, BarStyle::Vida];

    pub fn label(self) -> &'static str {
        match self {
            Self::Capsula => "Cápsula",
            Self::Fios => "Fios",
            Self::Vida => "Vida",
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Capsula => "capsula",
            Self::Fios => "fios",
            Self::Vida => "vida",
        }
    }

    pub fn parse(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "fios" => Self::Fios,
            "vida" => Self::Vida,
            _ => Self::Capsula,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct KomaSettings {
    pub bar_style: BarStyle,
}

impl KomaSettings {
    pub fn default_path() -> PathBuf {
        let home = std::env::var("HOME").unwrap_or_else(|_| "/".into());
        PathBuf::from(home).join(".config/okami/koma.json")
    }

    pub fn load() -> Self {
        Self::load_from(&Self::default_path())
    }

    pub fn load_from(path: &Path) -> Self {
        let Ok(raw) = fs::read_to_string(path) else {
            return Self::default();
        };
        let bar_style = extract_json_str(&raw, "bar_style")
            .map(|s| BarStyle::parse(&s))
            .unwrap_or_default();
        Self { bar_style }
    }

    pub fn save(&self) -> std::io::Result<()> {
        self.save_to(&Self::default_path())
    }

    pub fn save_to(&self, path: &Path) -> std::io::Result<()> {
        let json = format!("{{\n  \"bar_style\": \"{}\"\n}}\n", self.bar_style.as_str());
        okami_core::atomic::write_atomic_str(path, &json)
    }
}

#[derive(Clone, Debug)]
pub struct ServerConfig {
    pub name: String,
    pub ip: String,
    pub tailscale_ip: String,
    pub tailscale_host: String,
    pub ssh_user: String,
    pub casaos_url: String,
    pub sftp_path: String,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            name: "Servidor".into(),
            ip: String::new(),
            tailscale_ip: String::new(),
            tailscale_host: String::new(),
            ssh_user: String::new(),
            casaos_url: String::new(),
            sftp_path: "/".into(),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct KomaConfig {
    pub weather_city: String,
    pub server: ServerConfig,
}

impl KomaConfig {
    pub fn load() -> Self {
        let home = std::env::var("HOME").unwrap_or_else(|_| "/".into());
        let path = PathBuf::from(&home).join(".config/koma/config.json");
        let Ok(raw) = fs::read_to_string(&path) else {
            return Self::default();
        };
        let mut cfg = Self::default();
        if let Some(c) = extract_json_str(&raw, "city") {
            cfg.weather_city = c;
        }
        if let Some(v) = extract_json_str(&raw, "name") {
            if !v.is_empty() {
                cfg.server.name = v;
            }
        }
        if let Some(v) = extract_json_str(&raw, "ip") {
            if !v.is_empty() {
                cfg.server.ip = v;
            }
        }
        if let Some(v) = extract_json_str(&raw, "tailscale_ip") {
            if !v.is_empty() {
                cfg.server.tailscale_ip = v;
            }
        }
        if let Some(v) = extract_json_str(&raw, "tailscale_host") {
            if !v.is_empty() {
                cfg.server.tailscale_host = v;
            }
        }
        if let Some(v) = extract_json_str(&raw, "ssh_user") {
            cfg.server.ssh_user = v;
        }
        if let Some(v) = extract_json_str(&raw, "casaos_url") {
            if !v.is_empty() {
                cfg.server.casaos_url = v;
            }
        }
        if let Some(v) = extract_json_str(&raw, "sftp_path") {
            if !v.is_empty() {
                cfg.server.sftp_path = v;
            }
        }
        cfg
    }
}

// =============================================================================
// LIVE SYSTEM METRICS (CPU, RX 6600, VRAM, RAM/zram, NET, TIME, CALENDAR)
// =============================================================================

#[derive(Clone, Debug, Default)]
#[allow(dead_code)]
pub struct LiveMetrics {
    pub time_str: String,
    pub date_str: String,
    pub uptime_str: String,

    pub cpu_pct: f32,
    pub cpu_temp: Option<f32>,

    pub gpu_name: String,
    pub gpu_pct: f32,
    pub gpu_temp: Option<f32>,
    pub gpu_watts: Option<f32>,
    pub gpu_rpm: Option<u32>,
    pub vram_used_gib: f32,
    pub vram_total_gib: f32,

    pub ram_used_gib: f32,
    pub ram_total_gib: f32,
    pub ram_pct: f32,
    pub swap_used_gib: f32,
    pub swap_total_gib: f32,

    pub net_iface: String,
    pub net_link: String,
    pub net_rx_bps: f64,
    pub net_tx_bps: f64,
    pub local_ip: String,
    pub gateway_ip: String,

    pub notif_count: u32,
    pub dnd_active: bool,
    pub coffee_active: bool,
}

impl LiveMetrics {
    pub fn initial_fast() -> Self {
        let (time_str, date_str) = read_local_time_date();
        let uptime_str = read_uptime();
        let (ram_used_gib, ram_total_gib, ram_pct, swap_used_gib, swap_total_gib) = read_meminfo();
        Self {
            time_str,
            date_str,
            uptime_str,
            gpu_name: "RX 6600".into(),
            ram_used_gib,
            ram_total_gib,
            ram_pct,
            swap_used_gib,
            swap_total_gib,
            net_link: "—".into(),
            local_ip: "—".into(),
            gateway_ip: "—".into(),
            coffee_active: is_coffee_active(),
            ..Default::default()
        }
    }
}

pub struct SensorReader {
    prev_cpu: Option<(u64, u64)>,
    prev_net: Option<(Instant, String, u64, u64)>,
    cpu_temp_path: Option<PathBuf>,
    gpu_dir: Option<PathBuf>,
    gpu_temp_path: Option<PathBuf>,
    gpu_power_path: Option<PathBuf>,
    gpu_fan_path: Option<PathBuf>,
}

impl SensorReader {
    pub fn new() -> Self {
        let cpu_temp_path = find_hwmon_temp(&["k10temp", "zenpower", "coretemp"]);
        let gpu_dir = find_dedicated_gpu_dir();
        let (gpu_temp_path, gpu_power_path, gpu_fan_path) = find_gpu_hwmon(gpu_dir.as_deref());
        Self {
            prev_cpu: read_cpu_totals(),
            prev_net: None,
            cpu_temp_path,
            gpu_dir,
            gpu_temp_path,
            gpu_power_path,
            gpu_fan_path,
        }
    }

    pub fn sample(&mut self) -> LiveMetrics {
        let (time_str, date_str) = read_local_time_date();
        let uptime_str = read_uptime();

        // CPU %
        let mut cpu_pct = 0.0;
        if let Some((tot, idle)) = read_cpu_totals() {
            if let Some((pt, pi)) = self.prev_cpu {
                let dt = tot.saturating_sub(pt);
                let di = idle.saturating_sub(pi);
                if dt > 0 {
                    cpu_pct = ((dt.saturating_sub(di)) as f32 / dt as f32) * 100.0;
                }
            }
            self.prev_cpu = Some((tot, idle));
        }
        let cpu_temp = self
            .cpu_temp_path
            .as_deref()
            .and_then(read_millideg);

        // GPU (RX 6600)
        let mut gpu_pct = 0.0;
        let mut vram_used_gib = 0.0;
        let mut vram_total_gib = 0.0;
        if let Some(ref dir) = self.gpu_dir {
            gpu_pct = read_u64(&dir.join("gpu_busy_percent")).unwrap_or(0) as f32;
            vram_used_gib =
                read_u64(&dir.join("mem_info_vram_used")).unwrap_or(0) as f32 / 1073741824.0;
            vram_total_gib =
                read_u64(&dir.join("mem_info_vram_total")).unwrap_or(0) as f32 / 1073741824.0;
        }
        let gpu_temp = self.gpu_temp_path.as_deref().and_then(read_millideg);
        let gpu_watts = self
            .gpu_power_path
            .as_deref()
            .and_then(read_u64)
            .map(|uw| uw as f32 / 1_000_000.0);
        let gpu_rpm = self
            .gpu_fan_path
            .as_deref()
            .and_then(read_u64)
            .map(|v| v as u32);

        // RAM + zram
        let (ram_used_gib, ram_total_gib, ram_pct, swap_used_gib, swap_total_gib) = read_meminfo();

        // Net
        let (net_iface, net_link, local_ip, gateway_ip, rx_bytes, tx_bytes) = read_primary_net();
        let mut net_rx_bps = 0.0;
        let mut net_tx_bps = 0.0;
        let now = Instant::now();
        if let Some((pt, ref p_if, prx, ptx)) = self.prev_net {
            if *p_if == net_iface {
                let dt = now.duration_since(pt).as_secs_f64();
                if dt > 0.1 {
                    net_rx_bps = rx_bytes.saturating_sub(prx) as f64 / dt;
                    net_tx_bps = tx_bytes.saturating_sub(ptx) as f64 / dt;
                }
            }
        }
        self.prev_net = Some((now, net_iface.clone(), rx_bytes, tx_bytes));

        let (notif_count, dnd_active) = read_suzu_status();
        let coffee_active = is_coffee_active();

        LiveMetrics {
            time_str,
            date_str,
            uptime_str,
            cpu_pct,
            cpu_temp,
            gpu_name: "RX 6600".into(),
            gpu_pct,
            gpu_temp,
            gpu_watts,
            gpu_rpm,
            vram_used_gib,
            vram_total_gib,
            ram_used_gib,
            ram_total_gib,
            ram_pct,
            swap_used_gib,
            swap_total_gib,
            net_iface,
            net_link,
            net_rx_bps,
            net_tx_bps,
            local_ip,
            gateway_ip,
            notif_count,
            dnd_active,
            coffee_active,
        }
    }
}

// =============================================================================
// COFFEE (CAFFEINE) — survives closing koma!
// =============================================================================

fn coffee_pid_path() -> PathBuf {
    let uid = unsafe { libc::geteuid() };
    PathBuf::from(format!("/run/user/{uid}/koma-coffee.pid"))
}

pub fn is_coffee_active() -> bool {
    let Ok(raw) = fs::read_to_string(coffee_pid_path()) else {
        return false;
    };
    let Ok(pid) = raw.trim().parse::<i32>() else {
        return false;
    };
    if pid <= 1 {
        return false;
    }
    let alive = unsafe { libc::kill(pid, 0) == 0 };
    if !alive {
        let _ = fs::remove_file(coffee_pid_path());
    }
    alive
}

pub fn toggle_coffee() -> bool {
    if is_coffee_active() {
        if let Ok(raw) = fs::read_to_string(coffee_pid_path()) {
            if let Ok(pid) = raw.trim().parse::<i32>() {
                unsafe {
                    libc::kill(pid, libc::SIGTERM);
                }
            }
        }
        let _ = fs::remove_file(coffee_pid_path());
        false
    } else {
        let spawned = Command::new("systemd-inhibit")
            .args([
                "--what=idle",
                "--who=koma",
                "--why=Modo Café ativo",
                "sleep",
                "infinity",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        if let Ok(child) = spawned {
            let _ = fs::write(coffee_pid_path(), format!("{}\n", child.id()));
            true
        } else {
            false
        }
    }
}

// =============================================================================
// WEATHER (cached 30 min in /tmp/koma-weather.cache) & PUBLIC IP
// =============================================================================

pub fn fetch_weather_cached(city: &str) -> String {
    let cache = PathBuf::from("/tmp/koma-weather.cache");
    if let Ok(meta) = fs::metadata(&cache) {
        if let Ok(modified) = meta.modified() {
            if modified.elapsed().unwrap_or(Duration::from_secs(9999)) < Duration::from_secs(1800) {
                if let Ok(s) = fs::read_to_string(&cache) {
                    let t = s.trim();
                    if !t.is_empty() {
                        return t.to_string();
                    }
                }
            }
        }
    }
    let url = if city.trim().is_empty() {
        "https://wttr.in/?format=%l:+%c+%t+(sens+%f)&lang=pt".to_string()
    } else {
        format!(
            "https://wttr.in/{}?format=%l:+%c+%t+(sens+%f)&lang=pt",
            city.trim().replace(' ', "+")
        )
    };
    let out = Command::new("curl")
        .args(["-fsS", "--max-time", "4", &url])
        .output();
    if let Ok(o) = out {
        if o.status.success() {
            let s = String::from_utf8_lossy(&o.stdout)
                .trim()
                .replace("  ", " ");
            if !s.is_empty() && !s.contains("Unknown") && !s.contains("<html") {
                let _ = fs::write(&cache, &s);
                return s;
            }
        }
    }
    "Clima indisponível".into()
}

pub fn fetch_public_ip() -> String {
    let out = Command::new("curl")
        .args(["-fsS", "--max-time", "4", "https://api.ipify.org"])
        .output();
    if let Ok(o) = out {
        if o.status.success() {
            let ip = String::from_utf8_lossy(&o.stdout).trim().to_string();
            if !ip.is_empty() && ip.len() < 48 {
                return ip;
            }
        }
    }
    "Indisponível".into()
}

// =============================================================================
// DISKS (lsblk + statvfs + udisksctl) — opens directly in tana!
// =============================================================================

#[derive(Clone, Debug)]
pub struct DiskPart {
    pub dev: String,
    pub label: String,
    pub fstype: String,
    pub mountpoint: Option<String>,
    pub size_bytes: u64,
    pub used_bytes: u64,
    pub avail_bytes: u64,
    pub is_system: bool,
    pub removable: bool,
}

#[derive(Clone, Debug)]
pub struct DiskGroup {
    pub dev: String,
    pub model: String,
    pub tran: String,
    pub size_bytes: u64,
    pub removable: bool,
    pub temp_c: Option<f32>,
    pub parts: Vec<DiskPart>,
}

pub fn scan_disks() -> Vec<DiskGroup> {
    let Ok(out) = Command::new("lsblk")
        .args([
            "-b",
            "-P",
            "-o",
            "NAME,KNAME,TYPE,SIZE,FSTYPE,LABEL,MOUNTPOINT,MODEL,TRAN,RM,PKNAME",
        ])
        .output()
    else {
        return Vec::new();
    };
    let raw = String::from_utf8_lossy(&out.stdout);
    let nvme_temp = find_hwmon_temp(&["nvme"]).and_then(|p| read_millideg(&p));

    let mut disks: Vec<DiskGroup> = Vec::new();
    let mut parts_by_parent: std::collections::HashMap<String, Vec<DiskPart>> =
        std::collections::HashMap::new();

    for line in raw.lines() {
        let map = parse_lsblk_pairs(line);
        let ty = map.get("TYPE").map(String::as_str).unwrap_or("");
        let kname = map.get("KNAME").cloned().unwrap_or_default();
        if kname.is_empty() || kname.starts_with("zram") || kname.starts_with("loop") {
            continue;
        }
        let size_bytes = map
            .get("SIZE")
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(0);
        let rm = map.get("RM").map(|s| s == "1").unwrap_or(false);

        if ty == "disk" {
            let tran = map
                .get("TRAN")
                .map(|s| s.to_uppercase())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| if kname.starts_with("nvme") { "NVME".into() } else { "DISK".into() });
            let model = map
                .get("MODEL")
                .cloned()
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| kname.clone());
            disks.push(DiskGroup {
                dev: format!("/dev/{kname}"),
                model,
                tran: tran.clone(),
                size_bytes,
                removable: rm,
                temp_c: if tran == "NVME" { nvme_temp } else { None },
                parts: Vec::new(),
            });
        } else if ty == "part" {
            let pk = map.get("PKNAME").cloned().unwrap_or_default();
            let mp = map.get("MOUNTPOINT").cloned().filter(|s| !s.is_empty());
            let fstype = map.get("FSTYPE").cloned().unwrap_or_default();
            let label = map
                .get("LABEL")
                .cloned()
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| match mp.as_deref() {
                    Some("/") => "Sistema".into(),
                    Some("/boot") | Some("/boot/efi") => "boot".into(),
                    _ => kname.clone(),
                });
            let is_system = matches!(mp.as_deref(), Some("/") | Some("/boot") | Some("/boot/efi"));
            let (used_bytes, avail_bytes, eff_total) = mp
                .as_deref()
                .and_then(read_statvfs)
                .unwrap_or((0, 0, size_bytes));
            parts_by_parent.entry(pk).or_default().push(DiskPart {
                dev: format!("/dev/{kname}"),
                label,
                fstype,
                mountpoint: mp,
                size_bytes: eff_total.max(size_bytes),
                used_bytes,
                avail_bytes,
                is_system,
                removable: rm,
            });
        }
    }

    for d in &mut disks {
        let short = d.dev.trim_start_matches("/dev/");
        if let Some(ps) = parts_by_parent.remove(short) {
            d.parts = ps;
        }
    }
    disks.sort_by(|a, b| b.removable.cmp(&a.removable).then_with(|| a.dev.cmp(&b.dev)));
    disks
}

pub fn udisks_action(action: &str, dev: &str) -> Result<String, String> {
    let out = Command::new("udisksctl")
        .args([action, "-b", dev])
        .output()
        .map_err(|e| format!("Falha ao executar udisksctl: {e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

// =============================================================================
// SERVER PROBE (zero-login ping + TCP ports 22 / 80 / 445)
// =============================================================================

#[derive(Clone, Debug, Default)]
pub struct ServerProbe {
    pub checked: bool,
    pub online: bool,
    pub ping_ms: Option<f32>,
    pub ssh_open: bool,
    pub http_open: bool,
    pub smb_open: bool,
}

pub fn probe_server(ip: &str) -> ServerProbe {
    if ip.is_empty(){return ServerProbe::default();}
    let ping_ms = ping_once_ms(ip);
    let ssh_open = tcp_open(ip, 22);
    let http_open = tcp_open(ip, 80);
    let smb_open = tcp_open(ip, 445);
    let online = ping_ms.is_some() || ssh_open || http_open || smb_open;
    ServerProbe {
        checked: true,
        online,
        ping_ms,
        ssh_open,
        http_open,
        smb_open,
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TailscalePeer {
    pub name: String,
    pub ip: String,
    pub os: String,
    pub online: bool,
    pub is_self: bool,
}

#[allow(dead_code)]
#[derive(Clone, Debug, Default)]
pub struct TailscaleStatus {
    pub checked: bool,
    pub installed: bool,
    pub online: bool,
    pub self_name: String,
    pub self_ip: String,
    pub peers: Vec<TailscalePeer>,
}

pub fn parse_tailscale_status(raw: &str, self_ip: &str) -> TailscaleStatus {
    let mut peers = Vec::new();
    let mut self_name = String::new();
    let mut resolved_self_ip = self_ip.trim().to_string();

    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let cols: Vec<&str> = trimmed.split_whitespace().collect();
        if cols.len() < 4 {
            continue;
        }
        let ip = cols[0];
        if !ip.starts_with("100.") {
            continue;
        }
        let name = cols[1].to_string();
        let os = cols[3].to_string();
        let rest = if cols.len() > 4 {
            cols[4..].join(" ")
        } else {
            String::new()
        };
        let is_self = !resolved_self_ip.is_empty() && ip == resolved_self_ip;
        let online = is_self || !rest.to_lowercase().contains("offline");
        if is_self {
            self_name = name.clone();
        } else if resolved_self_ip.is_empty() && peers.is_empty() {
            resolved_self_ip = ip.to_string();
            self_name = name.clone();
        }
        peers.push(TailscalePeer {
            name,
            ip: ip.to_string(),
            os,
            online,
            is_self: ip == resolved_self_ip,
        });
    }

    let online = !resolved_self_ip.is_empty();
    TailscaleStatus {
        checked: true,
        installed: true,
        online,
        self_name,
        self_ip: resolved_self_ip,
        peers,
    }
}

pub fn probe_tailscale() -> TailscaleStatus {
    let self_ip = Command::new("tailscale")
        .args(["ip", "-4"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .next()
                .unwrap_or("")
                .trim()
                .to_string()
        })
        .unwrap_or_default();

    let Ok(out) = Command::new("tailscale").arg("status").output() else {
        return TailscaleStatus {
            checked: true,
            installed: false,
            ..Default::default()
        };
    };

    if !out.status.success() {
        return TailscaleStatus {
            checked: true,
            installed: true,
            online: false,
            self_ip,
            ..Default::default()
        };
    }

    let raw = String::from_utf8_lossy(&out.stdout);
    parse_tailscale_status(&raw, &self_ip)
}

pub fn open_server_sftp_in_tana_at(cfg: &ServerConfig, target_ip: &str, remote_path: &str) {
    let user_pfx = if cfg.ssh_user.is_empty() {
        String::new()
    } else {
        format!("{}@", cfg.ssh_user)
    };
    let clean_path = if remote_path.is_empty() {
        "/"
    } else {
        remote_path
    };
    let mount_uri = format!("sftp://{user_pfx}{target_ip}/");
    // Mount via GVFS if not already mounted, then open in tana!
    let _ = Command::new("gio").args(["mount", &mount_uri]).output();
    let uid = unsafe { libc::geteuid() };
    let gvfs_dir = PathBuf::from(format!("/run/user/{uid}/gvfs"));
    let mut target: Option<PathBuf> = None;
    if let Ok(rd) = fs::read_dir(&gvfs_dir) {
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().into_owned();
            if n.starts_with("sftp:") && n.contains(target_ip) {
                let p = e.path();
                let sub = clean_path.trim_start_matches('/');
                target = Some(if sub.is_empty() { p } else { p.join(sub) });
                break;
            }
        }
    }
    let home = std::env::var("HOME").unwrap_or_else(|_| "/".into());
    let tana = format!("{home}/.local/bin/tana");
    if let Some(t) = target {
        let _ = spawn_detached(&tana, &[&t.to_string_lossy()]);
    } else {
        let _ = spawn_detached(&tana, &[]);
    }
}

// =============================================================================
// CALENDAR & FORMATTING HELPERS
// =============================================================================

pub fn current_ymd() -> (i32, u32, u32) {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as libc::time_t)
        .unwrap_or(0);
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    unsafe {
        libc::localtime_r(&secs, &mut tm);
    }
    (tm.tm_year + 1900, (tm.tm_mon + 1) as u32, tm.tm_mday as u32)
}

pub fn month_name_pt(month: u32) -> &'static str {
    match month {
        1 => "Janeiro",
        2 => "Fevereiro",
        3 => "Março",
        4 => "Abril",
        5 => "Maio",
        6 => "Junho",
        7 => "Julho",
        8 => "Agosto",
        9 => "Setembro",
        10 => "Outubro",
        11 => "Novembro",
        12 => "Dezembro",
        _ => "",
    }
}

pub fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if (year % 4 == 0 && year % 100 != 0) || year % 400 == 0 {
                29
            } else {
                28
            }
        }
        _ => 30,
    }
}

/// Sakamoto's algorithm: 0 = Sunday .. 6 = Saturday
pub fn first_weekday_of_month(year: i32, month: u32) -> usize {
    const T: [i32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let y = if month < 3 { year - 1 } else { year };
    let w = (y + y / 4 - y / 100 + y / 400 + T[(month - 1) as usize] + 1) % 7;
    w.rem_euclid(7) as usize
}

pub fn fmt_bytes(b: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    let f = b as f64;
    if f >= GB {
        format!("{:.1} GB", f / GB)
    } else if f >= MB {
        format!("{:.1} MB", f / MB)
    } else if f >= KB {
        format!("{:.0} KB", f / KB)
    } else {
        format!("{b} B")
    }
}

pub fn fmt_rate(bps: f64) -> String {
    if bps >= 1024.0 * 1024.0 {
        format!("{:.1} MB/s", bps / (1024.0 * 1024.0))
    } else if bps >= 1024.0 {
        format!("{:.0} KB/s", bps / 1024.0)
    } else {
        format!("{:.0} B/s", bps)
    }
}

pub fn copy_text(text: &str) {
    if let Ok(mut child) = Command::new("wl-copy")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        if let Some(mut stdin) = child.stdin.take() {
            use std::io::Write;
            let _ = stdin.write_all(text.as_bytes());
        }
        let _ = child.wait();
    }
}

pub fn spawn_detached(bin: &str, args: &[&str]) -> Result<(), String> {
    Command::new(bin)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Falha ao abrir {bin}: {e}"))
}

// =============================================================================
// INTERNAL SYSFS / PROC READERS
// =============================================================================

fn read_local_time_date() -> (String, String) {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as libc::time_t)
        .unwrap_or(0);
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    unsafe {
        libc::localtime_r(&secs, &mut tm);
    }
    let wday = match tm.tm_wday {
        0 => "Domingo",
        1 => "Segunda",
        2 => "Terça",
        3 => "Quarta",
        4 => "Quinta",
        5 => "Sexta",
        6 => "Sábado",
        _ => "",
    };
    let mon_short = match tm.tm_mon + 1 {
        1 => "jan",
        2 => "fev",
        3 => "mar",
        4 => "abr",
        5 => "mai",
        6 => "jun",
        7 => "jul",
        8 => "ago",
        9 => "set",
        10 => "out",
        11 => "nov",
        12 => "dez",
        _ => "",
    };
    let time_str = format!("{:02}:{:02}:{:02}", tm.tm_hour, tm.tm_min, tm.tm_sec);
    let date_str = format!(
        "{wday}, {:02} {mon_short} {}",
        tm.tm_mday,
        tm.tm_year + 1900
    );
    (time_str, date_str)
}

fn read_uptime() -> String {
    let Ok(raw) = fs::read_to_string("/proc/uptime") else {
        return "—".into();
    };
    let secs = raw
        .split_whitespace()
        .next()
        .and_then(|s| s.parse::<f64>().ok())
        .unwrap_or(0.0) as u64;
    let d = secs / 86400;
    let h = (secs % 86400) / 3600;
    let m = (secs % 3600) / 60;
    if d > 0 {
        format!("{d}d {h}h {m}m")
    } else if h > 0 {
        format!("{h}h {m}m")
    } else {
        format!("{m}m")
    }
}

fn read_cpu_totals() -> Option<(u64, u64)> {
    let raw = fs::read_to_string("/proc/stat").ok()?;
    let line = raw.lines().next()?;
    let vals: Vec<u64> = line
        .split_whitespace()
        .skip(1)
        .filter_map(|v| v.parse::<u64>().ok())
        .collect();
    if vals.len() < 4 {
        return None;
    }
    let total: u64 = vals.iter().sum();
    let idle = vals[3] + vals.get(4).copied().unwrap_or(0);
    Some((total, idle))
}

fn read_meminfo() -> (f32, f32, f32, f32, f32) {
    let Ok(raw) = fs::read_to_string("/proc/meminfo") else {
        return (0.0, 0.0, 0.0, 0.0, 0.0);
    };
    let mut mem_total = 0u64;
    let mut mem_avail = 0u64;
    let mut swap_total = 0u64;
    let mut swap_free = 0u64;
    for line in raw.lines() {
        let mut parts = line.split_whitespace();
        let Some(key) = parts.next() else { continue };
        let val = parts.next().and_then(|v| v.parse::<u64>().ok()).unwrap_or(0);
        match key {
            "MemTotal:" => mem_total = val,
            "MemAvailable:" => mem_avail = val,
            "SwapTotal:" => swap_total = val,
            "SwapFree:" => swap_free = val,
            _ => {}
        }
    }
    let kib_to_gib = 1.0 / (1024.0 * 1024.0);
    let total_g = mem_total as f32 * kib_to_gib;
    let used_g = mem_total.saturating_sub(mem_avail) as f32 * kib_to_gib;
    let pct = if mem_total > 0 {
        (mem_total.saturating_sub(mem_avail) as f32 / mem_total as f32) * 100.0
    } else {
        0.0
    };
    let sw_tot = swap_total as f32 * kib_to_gib;
    let sw_used = swap_total.saturating_sub(swap_free) as f32 * kib_to_gib;
    (used_g, total_g, pct, sw_used, sw_tot)
}

fn find_hwmon_temp(names: &[&str]) -> Option<PathBuf> {
    find_hwmon_temp_in(Path::new("/sys/class/hwmon"), names)
}

fn find_hwmon_temp_in(hwmon_root: &Path, names: &[&str]) -> Option<PathBuf> {
    let rd = fs::read_dir(hwmon_root).ok()?;
    for e in rd.flatten() {
        let p = e.path();
        let n = fs::read_to_string(p.join("name"))
            .unwrap_or_default()
            .trim()
            .to_lowercase();
        if names.iter().any(|want| n.contains(want)) {
            let t1 = p.join("temp1_input");
            if t1.is_file() {
                return Some(t1);
            }
        }
    }
    None
}

fn find_dedicated_gpu_dir() -> Option<PathBuf> {
    find_dedicated_gpu_dir_in(Path::new("/sys/class/drm"))
}

fn find_dedicated_gpu_dir_in(drm_root: &Path) -> Option<PathBuf> {
    let mut best: Option<(u64, PathBuf)> = None;
    let rd = fs::read_dir(drm_root).ok()?;
    for e in rd.flatten() {
        let n = e.file_name().to_string_lossy().into_owned();
        if !n.starts_with("card") || n.contains('-') {
            continue;
        }
        let dev = e.path().join("device");
        if dev.join("gpu_busy_percent").is_file() {
            let vram = read_u64(&dev.join("mem_info_vram_total")).unwrap_or(0);
            if best.as_ref().is_none_or(|(bv, _)| vram > *bv) {
                best = Some((vram, dev));
            }
        }
    }
    best.map(|(_, d)| d)
}

fn find_gpu_hwmon(dev_dir: Option<&Path>) -> (Option<PathBuf>, Option<PathBuf>, Option<PathBuf>) {
    let Some(dir) = dev_dir else {
        return (None, None, None);
    };
    let Ok(rd) = fs::read_dir(dir.join("hwmon")) else {
        return (None, None, None);
    };
    for e in rd.flatten() {
        let h = e.path();
        let temp = h.join("temp1_input").is_file().then(|| h.join("temp1_input"));
        let pwr = if h.join("power1_average").is_file() {
            Some(h.join("power1_average"))
        } else if h.join("power1_input").is_file() {
            Some(h.join("power1_input"))
        } else {
            None
        };
        let fan = h.join("fan1_input").is_file().then(|| h.join("fan1_input"));
        return (temp, pwr, fan);
    }
    (None, None, None)
}

fn read_u64(p: &Path) -> Option<u64> {
    fs::read_to_string(p).ok()?.trim().parse::<u64>().ok()
}

fn read_millideg(p: &Path) -> Option<f32> {
    read_u64(p).map(|v| v as f32 / 1000.0)
}

fn read_primary_net() -> (String, String, String, String, u64, u64) {
    let mut iface = String::new();
    let mut gw = String::new();
    if let Ok(out) = Command::new("ip").args(["-4", "route", "show", "default"]).output() {
        if let Some(line) = String::from_utf8_lossy(&out.stdout).lines().next() {
            let cols: Vec<&str> = line.split_whitespace().collect();
            gw = cols
                .windows(2)
                .find(|w| w[0] == "via")
                .map(|w| w[1].to_string())
                .unwrap_or_default();
            iface = cols
                .windows(2)
                .find(|w| w[0] == "dev")
                .map(|w| w[1].to_string())
                .unwrap_or_default();
        }
    }
    if iface.is_empty() {
        return ("—".into(), "Desconectado".into(), "—".into(), "—".into(), 0, 0);
    }
    let base = Path::new("/sys/class/net").join(&iface);
    let rx = read_u64(&base.join("statistics/rx_bytes")).unwrap_or(0);
    let tx = read_u64(&base.join("statistics/tx_bytes")).unwrap_or(0);
    let spd = fs::read_to_string(base.join("speed"))
        .ok()
        .and_then(|s| s.trim().parse::<i32>().ok())
        .filter(|&v| v > 0);
    let dup = fs::read_to_string(base.join("duplex"))
        .ok()
        .map(|s| s.trim().to_string())
        .unwrap_or_default();
    let link = match spd {
        Some(s) if !dup.is_empty() => format!("{iface} · {s} Mb/s {dup}"),
        Some(s) => format!("{iface} · {s} Mb/s"),
        None => format!("{iface} · UP"),
    };
    let mut local_ip = "—".to_string();
    if let Ok(out) = Command::new("ip").args(["-br", "-4", "addr", "show", "dev", &iface]).output() {
        let line = String::from_utf8_lossy(&out.stdout);
        if let Some(addr) = line.split_whitespace().nth(2) {
            local_ip = addr.split('/').next().unwrap_or(addr).to_string();
        }
    }
    if gw.is_empty() {
        gw = "—".into();
    }
    (iface, link, local_ip, gw, rx, tx)
}

fn read_suzu_status() -> (u32, bool) {
    use std::io::{BufRead, BufReader, Write};
    use std::os::unix::net::UnixStream;

    let rt = std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| {
        let uid = unsafe { libc::geteuid() };
        format!("/run/user/{uid}")
    });
    let sock = PathBuf::from(rt).join("suzu.sock");
    let Ok(mut stream) = UnixStream::connect(&sock) else {
        return (0, false);
    };
    let _ = stream.set_read_timeout(Some(Duration::from_millis(150)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(150)));
    if stream.write_all(b"{\"cmd\":\"status\"}\n").is_err() {
        return (0, false);
    }
    let _ = stream.flush();
    let mut line = String::new();
    let mut reader = BufReader::new(stream);
    if reader.read_line(&mut line).is_err() {
        return (0, false);
    }
    let count = line
        .split("\"count\":")
        .nth(1)
        .and_then(|s| s.split(|c: char| !c.is_ascii_digit()).next())
        .and_then(|n| n.parse::<u32>().ok())
        .unwrap_or(0);
    let dnd = line.contains("\"dnd\":true");
    (count, dnd)
}

fn read_statvfs(mountpoint: &str) -> Option<(u64, u64, u64)> {
    let cstr = std::ffi::CString::new(mountpoint).ok()?;
    let mut st: libc::statvfs = unsafe { std::mem::zeroed() };
    let rc = unsafe { libc::statvfs(cstr.as_ptr(), &mut st) };
    if rc != 0 {
        return None;
    }
    let fr = st.f_frsize as u64;
    let total = st.f_blocks as u64 * fr;
    let avail = st.f_bavail as u64 * fr;
    let free = st.f_bfree as u64 * fr;
    let used = total.saturating_sub(free);
    Some((used, avail, total))
}

fn parse_lsblk_pairs(line: &str) -> std::collections::HashMap<String, String> {
    let mut map = std::collections::HashMap::new();
    let bytes = line.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        let ks = i;
        while i < bytes.len() && bytes[i] != b'=' {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        let key = line[ks..i].to_string();
        i += 1; // '='
        if i < bytes.len() && bytes[i] == b'"' {
            i += 1;
            let mut val = String::new();
            while i < bytes.len() && bytes[i] != b'"' {
                if bytes[i] == b'\\' && i + 1 < bytes.len() {
                    val.push(bytes[i + 1] as char);
                    i += 2;
                } else {
                    let ch = line[i..].chars().next().unwrap();
                    val.push(ch);
                    i += ch.len_utf8();
                }
            }
            if i < bytes.len() {
                i += 1;
            }
            map.insert(key, val);
        }
    }
    map
}

fn ping_once_ms(host: &str) -> Option<f32> {
    let out = Command::new("ping")
        .args(["-c", "1", "-W", "1", host])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let s = String::from_utf8_lossy(&out.stdout);
    let idx = s.find("time=")?;
    let num: String = s[idx + 5..]
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    num.parse::<f32>().ok()
}

const TCP_PROBE_TIMEOUT: Duration = Duration::from_millis(250);

fn tcp_open(ip: &str, port: u16) -> bool {
    let Ok(addr) = format!("{ip}:{port}").parse::<SocketAddr>() else {
        return false;
    };
    TcpStream::connect_timeout(&addr, TCP_PROBE_TIMEOUT).is_ok()
}

fn extract_json_str(block: &str, key: &str) -> Option<String> {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calendar_leap_year_and_month_lengths() {
        assert_eq!(days_in_month(2024, 2), 29);
        assert_eq!(days_in_month(2026, 2), 28);
        assert_eq!(days_in_month(2000, 2), 29);
        assert_eq!(days_in_month(1900, 2), 28);
        assert_eq!(days_in_month(2026, 12), 31);
        assert_eq!(month_name_pt(12), "Dezembro");
    }

    #[test]
    fn calendar_first_weekday_known_date() {
        // 2026-12-01 is Tuesday (Dom=0, Seg=1, Ter=2)
        assert_eq!(first_weekday_of_month(2026, 12), 2);
    }

    #[test]
    fn byte_and_rate_formatters() {
        assert_eq!(fmt_bytes(512), "512 B");
        assert_eq!(fmt_bytes(1024 * 1024), "1.0 MB");
        assert_eq!(fmt_rate(0.0), "0 B/s");
        assert_eq!(fmt_rate(2048.0), "2 KB/s");
    }

    #[test]
    fn parse_lsblk_pairs_handles_quotes_and_escapes() {
        let m = parse_lsblk_pairs(r#"NAME="nvme0n1p2" FSTYPE="ext4" LABEL="Sistema \"A\"""#);
        assert_eq!(m.get("NAME").map(String::as_str), Some("nvme0n1p2"));
        assert_eq!(m.get("FSTYPE").map(String::as_str), Some("ext4"));
        assert_eq!(m.get("LABEL").map(String::as_str), Some("Sistema \"A\""));
    }

    #[test]
    fn extract_json_str_reads_nested_key() {
        let raw = r#"{"server": "servidor", "ip": "192.0.2.20"}"#;
        assert_eq!(extract_json_str(raw, "ip").as_deref(), Some("192.0.2.20"));
        assert_eq!(extract_json_str(raw, "missing"), None);
    }

    #[test]
    fn parse_tailscale_status_reads_peers_and_online_state() {
        let sample = "\
100.64.0.1     desktop          user@  linux    -\n\
100.64.0.2    servidor-1  user@  linux    active; direct 192.0.2.20:41641\n\
100.64.0.3  servidor    user@  linux    offline, last seen 2d ago\n\
100.64.0.4     android-demo    user@  android  -\n";
        let st = parse_tailscale_status(sample, "100.64.0.1");
        assert!(st.online);
        assert_eq!(st.self_name, "desktop");
        assert_eq!(st.self_ip, "100.64.0.1");
        assert_eq!(st.peers.len(), 4);
        assert!(st.peers[0].is_self);
        assert!(st.peers[1].online);
        assert!(!st.peers[2].online);
        assert_eq!(st.peers[3].name, "android-demo");
    }

    #[test]
    fn koma_settings_atomic_roundtrip_and_fallback() {
        let dir = std::env::temp_dir().join(format!("okami-koma-cfg-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("nested/koma.json");

        // Missing file falls back to Capsula
        assert_eq!(KomaSettings::load_from(&path), KomaSettings::default());
        assert_eq!(KomaSettings::default().bar_style, BarStyle::Capsula);

        // Save and reload every style atomically
        for style in BarStyle::ALL {
            let cfg = KomaSettings { bar_style: style };
            cfg.save_to(&path).unwrap();
            let loaded = KomaSettings::load_from(&path);
            assert_eq!(loaded, cfg);
        }

        // Unknown value falls back safely to Capsula
        okami_core::atomic::write_atomic_str(&path, r#"{"bar_style": "desconhecido"}"#).unwrap();
        assert_eq!(KomaSettings::load_from(&path).bar_style, BarStyle::Capsula);

        // Corrupted/truncated JSON falls back safely to Capsula
        okami_core::atomic::write_atomic_str(&path, r#"{"bar_style": "broken"#).unwrap();
        assert_eq!(KomaSettings::load_from(&path).bar_style, BarStyle::Capsula);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn hwmon_and_gpu_discovery_in_temp_sysfs() {
        let dir = std::env::temp_dir().join(format!("koma-test-sysfs-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);

        // Missing roots return None without panic
        assert!(find_hwmon_temp_in(&dir.join("no-hwmon"), &["k10temp"]).is_none());
        assert!(find_dedicated_gpu_dir_in(&dir.join("no-drm")).is_none());

        // Dynamic hwmon discovery (index independent)
        let hw0 = dir.join("hwmon/hwmon0");
        let hw7 = dir.join("hwmon/hwmon7");
        fs::create_dir_all(&hw0).unwrap();
        fs::create_dir_all(&hw7).unwrap();
        fs::write(hw0.join("name"), "nvme\n").unwrap();
        fs::write(hw7.join("name"), "k10temp\n").unwrap();
        fs::write(hw7.join("temp1_input"), "54250\n").unwrap();

        let temp_path = find_hwmon_temp_in(&dir.join("hwmon"), &["k10temp", "coretemp"]).unwrap();
        assert_eq!(temp_path, hw7.join("temp1_input"));
        assert!((read_millideg(&temp_path).unwrap() - 54.25).abs() < 0.01);

        // Invalid value degrades gracefully to None
        fs::write(hw7.join("temp1_input"), "not-a-number\n").unwrap();
        assert!(read_millideg(&temp_path).is_none());

        // Dynamic AMD GPU discovery picks dedicated card with larger VRAM
        let card0 = dir.join("drm/card0/device");
        let card1 = dir.join("drm/card1/device");
        let card1_hw = card1.join("hwmon/hwmon4");
        fs::create_dir_all(&card0).unwrap();
        fs::create_dir_all(&card1_hw).unwrap();
        fs::write(card0.join("gpu_busy_percent"), "5\n").unwrap();
        fs::write(card0.join("mem_info_vram_total"), "536870912\n").unwrap();
        fs::write(card1.join("gpu_busy_percent"), "42\n").unwrap();
        fs::write(card1.join("mem_info_vram_total"), "8589934592\n").unwrap();
        fs::write(card1_hw.join("temp1_input"), "61000\n").unwrap();
        fs::write(card1_hw.join("power1_average"), "110000000\n").unwrap();

        let gpu_dir = find_dedicated_gpu_dir_in(&dir.join("drm")).unwrap();
        assert_eq!(gpu_dir, card1);
        let (t, pwr, fan) = find_gpu_hwmon(Some(&gpu_dir));
        assert!(t.is_some());
        assert!(pwr.is_some());
        assert!(fan.is_none());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn tcp_probe_timeout_is_bounded_under_300ms() {
        assert!(TCP_PROBE_TIMEOUT <= Duration::from_millis(300));
        let start = Instant::now();
        // Loopback closed port or non-routable IP returns quickly and within budget
        let _ = tcp_open("127.0.0.1", 1);
        assert!(start.elapsed() < Duration::from_millis(450));
    }
}
