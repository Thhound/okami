use std::collections::{HashMap, HashSet, VecDeque};
use std::ffi::{CStr, CString};
use std::fs;
use std::net::{Ipv4Addr, Ipv6Addr};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const HISTORY_LEN: usize = 60;
const PSS_CACHE_TTL: Duration = Duration::from_secs(3);

// =============================================================================
// MYAKU SETTINGS (~/.config/okami/myaku.json)
// =============================================================================

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum NetMeterStyle {
    #[default]
    Onda,
    Equalizador,
    Fios,
    Blocos,
}

impl NetMeterStyle {
    pub const ALL: [NetMeterStyle; 4] = [
        NetMeterStyle::Onda,
        NetMeterStyle::Equalizador,
        NetMeterStyle::Fios,
        NetMeterStyle::Blocos,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Onda => "Onda",
            Self::Equalizador => "Equalizador",
            Self::Fios => "Fios",
            Self::Blocos => "Blocos",
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Onda => "onda",
            Self::Equalizador => "equalizador",
            Self::Fios => "fios",
            Self::Blocos => "blocos",
        }
    }

    pub fn parse(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "equalizador" => Self::Equalizador,
            "fios" => Self::Fios,
            "blocos" => Self::Blocos,
            _ => Self::Onda,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct MyakuSettings {
    pub net_meter_style: NetMeterStyle,
}

impl MyakuSettings {
    pub fn default_path() -> PathBuf {
        let home = std::env::var("HOME").unwrap_or_else(|_| "/".into());
        PathBuf::from(home).join(".config/okami/myaku.json")
    }

    pub fn load() -> Self {
        Self::load_from(&Self::default_path())
    }

    pub fn load_from(path: &Path) -> Self {
        let Ok(raw) = fs::read_to_string(path) else {
            return Self::default();
        };
        let net_meter_style = extract_json_str(&raw, "net_meter_style")
            .map(|s| NetMeterStyle::parse(&s))
            .unwrap_or_default();
        Self { net_meter_style }
    }

    pub fn save(&self) -> std::io::Result<()> {
        self.save_to(&Self::default_path())
    }

    pub fn save_to(&self, path: &Path) -> std::io::Result<()> {
        let json = format!(
            "{{\n  \"net_meter_style\": \"{}\"\n}}\n",
            self.net_meter_style.as_str()
        );
        okami_core::atomic::write_atomic_str(path, &json)
    }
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ProcessIdentity {
    pub pid: i32,
    pub start_time: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MemoryMetric {
    Pss,
    Mixed,
    RssFallback,
}

#[derive(Clone, Copy, Debug)]
pub struct SampleOptions {
    pub collect_processes: bool,
    pub collect_sockets: bool,
    pub collect_app_pss: bool,
}

impl Default for SampleOptions {
    fn default() -> Self {
        Self {
            collect_processes: true,
            collect_sockets: false,
            collect_app_pss: true,
        }
    }
}

#[derive(Clone, Debug)]
pub struct ProcessInfo {
    pub pid: i32,
    pub ppid: i32,
    pub start_time: u64,
    pub name: String,
    pub cmdline: String,
    pub state: char,
    pub cpu_pct: f32,
    pub rss_bytes: u64,
    pub pss_bytes: Option<u64>,
    pub is_mine: bool,
}

impl ProcessInfo {
    pub fn identity(&self) -> ProcessIdentity {
        ProcessIdentity {
            pid: self.pid,
            start_time: self.start_time,
        }
    }
}

#[derive(Clone, Debug)]
pub struct AppGroup {
    pub main_pid: i32,
    pub main_start_time: u64,
    pub display_name: String,
    pub state: char,
    pub mem_bytes: u64,
    pub rss_bytes: u64,
    pub mem_metric: MemoryMetric,
    pub cpu_pct: f32,
    pub proc_count: usize,
    pub pids: Vec<i32>,
    pub identities: Vec<ProcessIdentity>,
    pub cmdline: String,
}

impl AppGroup {
    pub fn root_identity(&self) -> ProcessIdentity {
        ProcessIdentity {
            pid: self.main_pid,
            start_time: self.main_start_time,
        }
    }
}

#[derive(Clone, Debug)]
pub struct TcpSocketInfo {
    pub process: String,
    pub local: String,
    pub remote: String,
    pub state: &'static str,
}

#[derive(Clone, Debug)]
pub struct DiskIoInfo {
    pub name: String,
    pub read_bps: f64,
    pub write_bps: f64,
}

#[derive(Clone, Debug)]
pub struct DiskSummary {
    pub name: String,
    pub model: String,
    pub size_bytes: u64,
    pub transport: &'static str,
}

#[derive(Clone, Debug, Default)]
pub struct HardwareSpec {
    pub cpu_model: String,
    pub cpu_physical_cores: usize,
    pub cpu_logical_threads: usize,
    pub cpu_max_mhz: Option<f32>,
    pub cpu_l3_cache: String,

    pub gpu_primary_name: String,
    pub gpu_secondary_name: Option<String>,
    pub gpu_driver: String,

    pub board_vendor: String,
    pub board_name: String,
    pub bios_version: String,
    pub bios_date: String,

    pub os_name: String,
    pub kernel_release: String,
    pub arch: String,
    pub hostname: String,

    pub displays: Vec<String>,
    pub disks: Vec<DiskSummary>,
}

#[derive(Clone, Debug, Default)]
pub struct SystemSnapshot {
    // CPU
    pub cpu_pct: f32,
    pub cpu_per_core: Vec<f32>,
    pub cpu_history: Vec<f32>,
    pub cpu_temp: Option<f32>,
    pub cpu_freq_mhz: Option<f32>,
    pub load_avg: String,

    // GPU (live + 60s history)
    pub gpu_pct: f32,
    pub gpu_history: Vec<f32>,
    pub gpu_temp: Option<f32>,
    pub gpu_temp_history: Vec<f32>,
    pub gpu_watts: Option<f32>,
    pub gpu_watts_history: Vec<f32>,
    pub gpu_rpm: Option<u32>,
    pub gpu_sclk_mhz: Option<u32>,
    pub gpu_mclk_mhz: Option<u32>,
    pub vram_used_gib: f32,
    pub vram_total_gib: f32,

    // Extra board & storage sensors
    pub nvme_temp: Option<f32>,
    pub board_temp: Option<f32>,
    pub disk_io: Vec<DiskIoInfo>,

    // RAM & zram
    pub ram_used_gib: f32,
    pub ram_total_gib: f32,
    pub ram_cached_gib: f32,
    pub ram_pct: f32,
    pub swap_used_gib: f32,
    pub swap_total_gib: f32,
    pub swap_pct: f32,

    // Root disk usage (live)
    pub root_used_gib: f32,
    pub root_total_gib: f32,
    pub root_pct: f32,

    // Network
    pub net_iface: String,
    pub net_kind: &'static str,
    pub net_state: String,
    pub net_speed_mbps: Option<u32>,
    pub net_mac: String,
    pub net_mtu: Option<u32>,
    pub net_local_ip: String,
    pub net_gateway: String,
    pub net_dns: Vec<String>,
    pub net_rx_bps: f64,
    pub net_tx_bps: f64,
    pub net_rx_total: u64,
    pub net_tx_total: u64,
    pub net_rx_history: Vec<f64>,
    pub net_tx_history: Vec<f64>,
    pub tcp_sockets: Vec<TcpSocketInfo>,

    // General & Processes
    pub uptime_secs: u64,
    pub total_procs: usize,
    pub running_procs: usize,
    pub processes: Vec<ProcessInfo>,
    pub apps: Vec<AppGroup>,
}

pub struct SystemCollector {
    my_uid: u32,
    page_size: u64,
    cpu_temp_path: Option<PathBuf>,
    gpu_dev_dir: Option<PathBuf>,
    gpu_temp_path: Option<PathBuf>,
    gpu_power_path: Option<PathBuf>,
    gpu_fan_path: Option<PathBuf>,
    gpu_sclk_path: Option<PathBuf>,
    gpu_mclk_path: Option<PathBuf>,
    nvme_temp_path: Option<PathBuf>,
    board_temp_path: Option<PathBuf>,

    prev_cpu_total: Option<(u64, u64)>,
    prev_cpu_cores: Vec<(u64, u64)>,
    prev_proc_ticks: HashMap<ProcessIdentity, u64>,
    pss_cache: HashMap<ProcessIdentity, (Option<u64>, u64, Instant)>,
    prev_net: Option<(Instant, String, u64, u64)>,
    prev_disk: Option<(Instant, HashMap<String, (u64, u64)>)>,

    cpu_hist: VecDeque<f32>,
    gpu_hist: VecDeque<f32>,
    gpu_temp_hist: VecDeque<f32>,
    gpu_watts_hist: VecDeque<f32>,
    rx_hist: VecDeque<f64>,
    tx_hist: VecDeque<f64>,

    pub hardware: HardwareSpec,
}

impl SystemCollector {
    pub fn new() -> Self {
        let my_uid = unsafe { libc::getuid() };
        let page_size = unsafe { libc::sysconf(libc::_SC_PAGESIZE) }.max(4096) as u64;

        let cpu_temp_path = find_hwmon_temp(&["k10temp", "zenpower", "coretemp"]);
        let nvme_temp_path = find_hwmon_temp(&["nvme"]);
        let board_temp_path = find_hwmon_temp(&["gigabyte_wmi", "nct6775", "it87"]);
        let gpu_dev_dir = find_gpu_dir();
        let (gpu_temp_path, gpu_power_path, gpu_fan_path, gpu_sclk_path, gpu_mclk_path) =
            find_gpu_hwmon(gpu_dev_dir.as_deref());
        let hardware = collect_hardware_spec(gpu_dev_dir.as_deref());

        Self {
            my_uid,
            page_size,
            cpu_temp_path,
            gpu_dev_dir,
            gpu_temp_path,
            gpu_power_path,
            gpu_fan_path,
            gpu_sclk_path,
            gpu_mclk_path,
            nvme_temp_path,
            board_temp_path,
            prev_cpu_total: None,
            prev_cpu_cores: Vec::new(),
            prev_proc_ticks: HashMap::new(),
            pss_cache: HashMap::new(),
            prev_net: None,
            prev_disk: None,
            cpu_hist: VecDeque::from(vec![0.0; HISTORY_LEN]),
            gpu_hist: VecDeque::from(vec![0.0; HISTORY_LEN]),
            gpu_temp_hist: VecDeque::from(vec![0.0; HISTORY_LEN]),
            gpu_watts_hist: VecDeque::from(vec![0.0; HISTORY_LEN]),
            rx_hist: VecDeque::from(vec![0.0; HISTORY_LEN]),
            tx_hist: VecDeque::from(vec![0.0; HISTORY_LEN]),
            hardware,
        }
    }

    #[allow(dead_code)]
    pub fn sample(&mut self) -> SystemSnapshot {
        self.sample_with_options(SampleOptions::default())
    }

    pub fn sample_with_options(&mut self, opts: SampleOptions) -> SystemSnapshot {
        let mut snap = SystemSnapshot::default();

        // 1. CPU total + per-core deltas
        let (cur_total, cur_cores) = read_cpu_all_raw();
        let mut cpu_delta_total: u64 = 0;

        if let (Some((tot, idle)), Some((ptot, pidle))) = (cur_total, self.prev_cpu_total) {
            let dt = tot.saturating_sub(ptot);
            let di = idle.saturating_sub(pidle);
            cpu_delta_total = dt;
            if dt > 0 {
                snap.cpu_pct = ((1.0 - (di as f64 / dt as f64)) * 100.0).clamp(0.0, 100.0) as f32;
            }
        }
        self.prev_cpu_total = cur_total;

        if self.prev_cpu_cores.len() == cur_cores.len() {
            snap.cpu_per_core = cur_cores
                .iter()
                .zip(self.prev_cpu_cores.iter())
                .map(|(&(t, i), &(pt, pi))| {
                    let dt = t.saturating_sub(pt);
                    let di = i.saturating_sub(pi);
                    if dt > 0 {
                        ((1.0 - (di as f64 / dt as f64)) * 100.0).clamp(0.0, 100.0) as f32
                    } else {
                        0.0
                    }
                })
                .collect();
        } else {
            snap.cpu_per_core = vec![0.0; cur_cores.len()];
        }
        self.prev_cpu_cores = cur_cores;

        push_hist(&mut self.cpu_hist, snap.cpu_pct);
        snap.cpu_history = self.cpu_hist.iter().copied().collect();

        if let Some(ref p) = self.cpu_temp_path {
            if let Some(v) = read_i64(p) {
                snap.cpu_temp = Some(v as f32 / 1000.0);
            }
        }
        snap.cpu_freq_mhz = read_avg_cpu_freq_mhz();
        snap.load_avg = read_loadavg();

        // 2. GPU live telemetry
        if let Some(ref dir) = self.gpu_dev_dir {
            if let Some(b) = read_u64(&dir.join("gpu_busy_percent")) {
                snap.gpu_pct = (b as f32).clamp(0.0, 100.0);
            }
            if let (Some(vu), Some(vt)) = (
                read_u64(&dir.join("mem_info_vram_used")),
                read_u64(&dir.join("mem_info_vram_total")),
            ) {
                if vt > 0 {
                    snap.vram_used_gib = vu as f32 / (1024.0 * 1024.0 * 1024.0);
                    snap.vram_total_gib = vt as f32 / (1024.0 * 1024.0 * 1024.0);
                }
            }
        }
        if let Some(ref p) = self.gpu_temp_path {
            if let Some(v) = read_i64(p) {
                snap.gpu_temp = Some(v as f32 / 1000.0);
            }
        }
        if let Some(ref p) = self.gpu_power_path {
            if let Some(v) = read_u64(p) {
                snap.gpu_watts = Some(v as f32 / 1_000_000.0);
            }
        }
        if let Some(ref p) = self.gpu_fan_path {
            if let Some(v) = read_u64(p) {
                snap.gpu_rpm = Some(v as u32);
            }
        }
        if let Some(ref p) = self.gpu_sclk_path {
            if let Some(v) = read_u64(p) {
                snap.gpu_sclk_mhz = Some((v / 1_000_000) as u32);
            }
        }
        if let Some(ref p) = self.gpu_mclk_path {
            if let Some(v) = read_u64(p) {
                snap.gpu_mclk_mhz = Some((v / 1_000_000) as u32);
            }
        }
        push_hist(&mut self.gpu_hist, snap.gpu_pct);
        push_hist(&mut self.gpu_temp_hist, snap.gpu_temp.unwrap_or(0.0));
        push_hist(&mut self.gpu_watts_hist, snap.gpu_watts.unwrap_or(0.0));
        snap.gpu_history = self.gpu_hist.iter().copied().collect();
        snap.gpu_temp_history = self.gpu_temp_hist.iter().copied().collect();
        snap.gpu_watts_history = self.gpu_watts_hist.iter().copied().collect();

        if let Some(ref p) = self.nvme_temp_path {
            if let Some(v) = read_i64(p) {
                snap.nvme_temp = Some(v as f32 / 1000.0);
            }
        }
        if let Some(ref p) = self.board_temp_path {
            if let Some(v) = read_i64(p) {
                snap.board_temp = Some(v as f32 / 1000.0);
            }
        }
        snap.disk_io = self.sample_disk_io();

        // 3. RAM & zram
        read_meminfo(&mut snap);

        // 4. Root filesystem usage
        let (ru, rt, rp) = read_root_fs_usage();
        snap.root_used_gib = ru;
        snap.root_total_gib = rt;
        snap.root_pct = rp;

        // 5. Network details & history
        let (iface, gw) = find_default_route();
        snap.net_gateway = gw.unwrap_or_else(|| "—".into());
        snap.net_dns = read_dns_servers();

        if let Some(iface) = iface {
            snap.net_iface = iface.clone();
            let net_dir = Path::new("/sys/class/net").join(&iface);
            snap.net_kind = if net_dir.join("wireless").exists() {
                "Wi-Fi"
            } else {
                "Cabo"
            };
            snap.net_state = fs::read_to_string(net_dir.join("operstate"))
                .map(|s| s.trim().to_uppercase())
                .unwrap_or_else(|_| "—".into());
            snap.net_speed_mbps = read_i64(&net_dir.join("speed"))
                .filter(|&v| v > 0)
                .map(|v| v as u32);
            snap.net_mac = fs::read_to_string(net_dir.join("address"))
                .map(|s| s.trim().to_string())
                .unwrap_or_else(|_| "—".into());
            snap.net_mtu = read_u64(&net_dir.join("mtu")).map(|v| v as u32);
            snap.net_local_ip = get_iface_ipv4(&iface).unwrap_or_else(|| "—".into());

            if let Some((rx, tx)) = read_net_bytes(&iface) {
                snap.net_rx_total = rx;
                snap.net_tx_total = tx;
                let now = Instant::now();
                if let Some((prev_t, ref prev_if, prx, ptx)) = self.prev_net {
                    if prev_if == &iface {
                        let dt = now.duration_since(prev_t).as_secs_f64();
                        if dt > 0.05 {
                            snap.net_rx_bps = rx.saturating_sub(prx) as f64 / dt;
                            snap.net_tx_bps = tx.saturating_sub(ptx) as f64 / dt;
                        }
                    }
                }
                self.prev_net = Some((now, iface, rx, tx));
            }
        } else {
            snap.net_iface = "offline".into();
            snap.net_kind = "—";
            snap.net_state = "DOWN".into();
            snap.net_mac = "—".into();
            snap.net_local_ip = "—".into();
        }

        push_hist(&mut self.rx_hist, snap.net_rx_bps);
        push_hist(&mut self.tx_hist, snap.net_tx_bps);
        snap.net_rx_history = self.rx_hist.iter().copied().collect();
        snap.net_tx_history = self.tx_hist.iter().copied().collect();
        if opts.collect_sockets {
            snap.tcp_sockets = read_tcp_sockets();
        }
        snap.uptime_secs = read_uptime_secs();

        // 7. Processes & grouped user apps (skipped when paused to avoid wasted /proc scans)
        if opts.collect_processes {
            let mut next_ticks = HashMap::with_capacity(self.prev_proc_ticks.len().max(256));
            let mut procs = Vec::with_capacity(256);
            let now = Instant::now();

            if let Ok(entries) = fs::read_dir("/proc") {
                for entry in entries.flatten() {
                    let fname = entry.file_name();
                    let Some(name_str) = fname.to_str() else {
                        continue;
                    };
                    if !name_str
                        .as_bytes()
                        .first()
                        .is_some_and(|b| b.is_ascii_digit())
                    {
                        continue;
                    }
                    let Ok(pid) = name_str.parse::<i32>() else {
                        continue;
                    };
                    let pdir = entry.path();
                    let is_mine = entry
                        .metadata()
                        .map(|m| m.uid() == self.my_uid)
                        .unwrap_or(false);
                    if let Some((mut info, ticks)) = read_process(
                        &pdir,
                        pid,
                        self.page_size,
                        is_mine,
                        cpu_delta_total,
                        &self.prev_proc_ticks,
                    ) {
                        if info.state == 'R' {
                            snap.running_procs += 1;
                        }
                        if opts.collect_app_pss && info.is_mine && !is_session_background_proc(&info) {
                            info.pss_bytes = self.read_pss_cached(&pdir, info.identity(), info.rss_bytes, now);
                        }
                        next_ticks.insert(info.identity(), ticks);
                        procs.push(info);
                    }
                }
            }

            self.prev_proc_ticks = next_ticks;
            self.pss_cache.retain(|id, _| self.prev_proc_ticks.contains_key(id));
            snap.total_procs = procs.len();
            snap.apps = build_user_app_groups(&procs);
            snap.processes = procs;
        } else {
            self.prev_proc_ticks.clear();
        }
        snap
    }

    fn read_pss_cached(
        &mut self,
        pdir: &Path,
        id: ProcessIdentity,
        rss_bytes: u64,
        now: Instant,
    ) -> Option<u64> {
        if let Some(&(cached_pss, last_rss, sampled_at)) = self.pss_cache.get(&id) {
            let rss_diff = rss_bytes.abs_diff(last_rss);
            let rss_thresh = (last_rss / 10).max(16 * 1024 * 1024);
            if now.duration_since(sampled_at) < PSS_CACHE_TTL && rss_diff <= rss_thresh {
                return cached_pss;
            }
        }
        let pss = read_process_pss_bytes(pdir);
        self.pss_cache.insert(id, (pss, rss_bytes, now));
        pss
    }

    fn sample_disk_io(&mut self) -> Vec<DiskIoInfo> {
        let now = Instant::now();
        let cur = read_diskstats_map(&self.hardware.disks);
        let mut out = Vec::new();
        if let Some((prev_t, ref prev_map)) = self.prev_disk {
            let dt = now.duration_since(prev_t).as_secs_f64();
            if dt > 0.05 {
                for d in &self.hardware.disks {
                    if let (Some(&(r, w)), Some(&(pr, pw))) = (cur.get(&d.name), prev_map.get(&d.name)) {
                        out.push(DiskIoInfo {
                            name: d.name.clone(),
                            read_bps: (r.saturating_sub(pr) as f64 * 512.0) / dt,
                            write_bps: (w.saturating_sub(pw) as f64 * 512.0) / dt,
                        });
                    }
                }
            }
        }
        if out.is_empty() {
            for d in &self.hardware.disks {
                out.push(DiskIoInfo {
                    name: d.name.clone(),
                    read_bps: 0.0,
                    write_bps: 0.0,
                });
            }
        }
        self.prev_disk = Some((now, cur));
        out
    }
}

pub fn parse_proc_stat_start_time(stat_raw: &str) -> Option<u64> {
    let open_paren = stat_raw.find('(')?;
    let close_paren = stat_raw.rfind(')')?;
    if close_paren <= open_paren {
        return None;
    }
    let rest = stat_raw.get(close_paren + 2..)?;
    let fields: Vec<&str> = rest.split_whitespace().collect();
    fields.get(19)?.parse::<u64>().ok()
}

pub fn read_process_start_time(pid: i32) -> Option<u64> {
    let stat_raw = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    parse_proc_stat_start_time(&stat_raw)
}

pub fn verify_process_identity(id: ProcessIdentity) -> Result<(), String> {
    let my_pid = std::process::id() as i32;
    if id.pid <= 1 {
        return Err("Processo protegido do sistema.".into());
    }
    if id.pid == my_pid {
        return Err("Não é possível encerrar o próprio myaku por aqui.".into());
    }
    match read_process_start_time(id.pid) {
        None => Err("Processo já foi encerrado.".into()),
        Some(cur) if cur != id.start_time => {
            Err("Identidade do processo mudou (PID reutilizado).".into())
        }
        Some(_) => Ok(()),
    }
}

pub fn send_process_signal(pid: i32, sig: i32) -> Result<(), String> {
    let my_pid = std::process::id() as i32;
    if pid <= 1 {
        return Err("Processo protegido do sistema.".into());
    }
    if pid == my_pid {
        return Err("Não é possível encerrar o próprio myaku por aqui.".into());
    }
    let rc = unsafe { libc::kill(pid, sig) };
    if rc == 0 {
        Ok(())
    } else {
        let err = std::io::Error::last_os_error();
        match err.raw_os_error() {
            Some(libc::EPERM) => Err("Sem permissão (processo de root/sistema).".into()),
            Some(libc::ESRCH) => Err("Processo já foi encerrado.".into()),
            _ => Err(format!("Falha ao enviar sinal: {err}")),
        }
    }
}

pub fn send_process_signal_checked(id: ProcessIdentity, sig: i32) -> Result<(), String> {
    verify_process_identity(id)?;
    send_process_signal(id.pid, sig)
}

pub fn send_group_signal_checked(
    identities: &[ProcessIdentity],
    main: ProcessIdentity,
    sig: i32,
) -> Result<usize, String> {
    let my_pid = std::process::id() as i32;
    if sig == libc::SIGTERM {
        // Send polite SIGTERM to main/root process first; fallback to all if needed
        if main.pid > 1 && main.pid != my_pid {
            if send_process_signal_checked(main, sig).is_ok() {
                return Ok(1);
            }
        }
    }
    let mut ok_count = 0usize;
    let mut last_err = None;
    for &id in identities {
        if id.pid <= 1 || id.pid == my_pid {
            continue;
        }
        match send_process_signal_checked(id, sig) {
            Ok(()) => ok_count += 1,
            Err(e) => last_err = Some(e),
        }
    }
    if ok_count > 0 {
        Ok(ok_count)
    } else {
        Err(last_err.unwrap_or_else(|| "Nenhum processo encerrável no grupo.".into()))
    }
}

fn push_hist<T>(q: &mut VecDeque<T>, val: T) {
    if q.len() >= HISTORY_LEN {
        q.pop_front();
    }
    q.push_back(val);
}

fn is_session_background_proc(p: &ProcessInfo) -> bool {
    let n = p.name.to_lowercase();
    let c = p.cmdline.to_lowercase();
    if c.contains("koma.py") || n == "myaku" {
        return true;
    }
    const IGNORED_EXACT: &[&str] = &[
        "systemd",
        "sd-pam",
        "(sd-pam)",
        "dbus-daemon",
        "dbus-broker",
        "dbus-broker-lau",
        "pipewire",
        "pipewire-pulse",
        "wireplumber",
        "hyprland",
        "xwayland",
        "waybar",
        "obi",
        "swaync",
        "swaync-client",
        "suzu",
        "hyprpaper",
        "hypridle",
        "hyprpolkitagent",
        "oo7-daemon",
        "oo7-portal",
        "dconf-service",
        "tumblerd",
        "cliphist",
        "wl-paste",
        "wl-copy",
        "udevadm",
        "ssh-agent",
        "gpg-agent",
        "fusermount3",
        "bash",
        "sh",
        "zsh",
        "sleep",
        "cat",
        "grep",
        "ps",
        "start-hyprland",
        "login",
        "xdg-desktop-por",
        "xdg-document-po",
        "xdg-permission-",
    ];
    if IGNORED_EXACT.contains(&n.as_str()) {
        return true;
    }
    n.starts_with("gvfs")
        || n.starts_with("at-spi")
        || n.starts_with("xdg-")
        || n.starts_with("oo7-")
        || n.starts_with("portal")
        || n.starts_with("obex")
}

fn find_app_root<'a>(p: &'a ProcessInfo, by_pid: &HashMap<i32, &'a ProcessInfo>) -> &'a ProcessInfo {
    let mut cur = p;
    let mut visited = HashSet::new();
    visited.insert(cur.pid);
    for _ in 0..64 {
        if cur.ppid <= 1 || visited.contains(&cur.ppid) {
            break;
        }
        let Some(&parent) = by_pid.get(&cur.ppid) else {
            break;
        };
        if !parent.is_mine || is_session_background_proc(parent) {
            break;
        }
        visited.insert(parent.pid);
        cur = parent;
    }
    cur
}

fn app_display_label(root: &ProcessInfo) -> String {
    let raw = root.name.to_lowercase();
    let cmd = root.cmdline.to_lowercase();

    if raw.contains("helium") || cmd.contains("/helium") {
        return "Helium".into();
    }
    if raw.contains("discord") || cmd.contains("discord") {
        return "Discord".into();
    }
    if raw.contains("antigravity") || cmd.contains("antigravity") {
        return "Antigravity".into();
    }
    if raw.contains("steam") || cmd.contains("steamwebhelper") {
        return "Steam".into();
    }
    if raw == "kitty" {
        return "Kitty".into();
    }
    if raw.contains("thunar") {
        return "Thunar".into();
    }
    if raw.contains("obsidian") || cmd.contains("obsidian") {
        return "Obsidian".into();
    }
    if raw.starts_with("zed") {
        return "Zed".into();
    }
    if raw.contains("transmission") {
        return "Transmission".into();
    }
    if raw == "obs" || cmd.contains("com.obsproject.studio") {
        return "OBS Studio".into();
    }
    if raw.contains("pcsx2") {
        return "PCSX2".into();
    }
    if raw.contains("firefox") || raw.contains("librewolf") {
        return "Firefox".into();
    }
    if raw.contains("spotify") {
        return "Spotify".into();
    }
    if raw == "btop" {
        return "btop".into();
    }
    if raw == "yazi" {
        return "Yazi".into();
    }
    if raw == "python3" && cmd.contains("hyprset") {
        return "HyprSet".into();
    }

    // Capitalize first letter nicely for any other user app
    let mut chars = root.name.chars();
    match chars.next() {
        Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
        None => root.name.clone(),
    }
}

fn build_user_app_groups(procs: &[ProcessInfo]) -> Vec<AppGroup> {
    let by_pid: HashMap<i32, &ProcessInfo> = procs.iter().map(|p| (p.pid, p)).collect();
    let mut groups: HashMap<ProcessIdentity, (AppGroup, usize, usize)> = HashMap::new();

    for p in procs {
        if !p.is_mine || is_session_background_proc(p) {
            continue;
        }
        let root = find_app_root(p, &by_pid);
        let root_id = root.identity();
        let (entry, pss_cnt, rss_fallback_cnt) = groups.entry(root_id).or_insert_with(|| {
            (
                AppGroup {
                    main_pid: root.pid,
                    main_start_time: root.start_time,
                    display_name: app_display_label(root),
                    state: root.state,
                    mem_bytes: 0,
                    rss_bytes: 0,
                    mem_metric: MemoryMetric::RssFallback,
                    cpu_pct: 0.0,
                    proc_count: 0,
                    pids: Vec::new(),
                    identities: Vec::new(),
                    cmdline: root.cmdline.clone(),
                },
                0,
                0,
            )
        });

        match p.pss_bytes {
            Some(pss) => {
                entry.mem_bytes = entry.mem_bytes.saturating_add(pss);
                *pss_cnt += 1;
            }
            None => {
                entry.mem_bytes = entry.mem_bytes.saturating_add(p.rss_bytes);
                *rss_fallback_cnt += 1;
            }
        }
        entry.rss_bytes = entry.rss_bytes.saturating_add(p.rss_bytes);
        entry.cpu_pct = (entry.cpu_pct + p.cpu_pct).min(100.0);
        entry.proc_count += 1;
        entry.pids.push(p.pid);
        entry.identities.push(p.identity());
        if p.state == 'R' {
            entry.state = 'R';
        }
    }

    let mut list: Vec<AppGroup> = groups
        .into_values()
        .map(|(mut group, pss_cnt, rss_fallback_cnt)| {
            group.mem_metric = match (pss_cnt, rss_fallback_cnt) {
                (p, 0) if p > 0 => MemoryMetric::Pss,
                (p, r) if p > 0 && r > 0 => MemoryMetric::Mixed,
                _ => MemoryMetric::RssFallback,
            };
            group.pids.sort_unstable();
            group.identities.sort_by_key(|id| (id.pid, id.start_time));
            group
        })
        .collect();
    list.sort_by(|a, b| {
        b.mem_bytes
            .cmp(&a.mem_bytes)
            .then_with(|| a.main_pid.cmp(&b.main_pid))
    });
    list
}

fn parse_smaps_rollup_pss_bytes(raw: &str) -> Option<u64> {
    for line in raw.lines() {
        if let Some(rest) = line.strip_prefix("Pss:") {
            let kb = rest.split_whitespace().next()?.parse::<u64>().ok()?;
            return Some(kb.saturating_mul(1024));
        }
    }
    None
}

fn read_process_pss_bytes(pdir: &Path) -> Option<u64> {
    let raw = fs::read_to_string(pdir.join("smaps_rollup")).ok()?;
    parse_smaps_rollup_pss_bytes(&raw)
}

fn read_process(
    pdir: &Path,
    pid: i32,
    page_size: u64,
    is_mine: bool,
    cpu_delta_total: u64,
    prev_ticks: &HashMap<ProcessIdentity, u64>,
) -> Option<(ProcessInfo, u64)> {
    let stat_raw = fs::read_to_string(pdir.join("stat")).ok()?;
    let open_paren = stat_raw.find('(')?;
    let close_paren = stat_raw.rfind(')')?;
    if close_paren <= open_paren {
        return None;
    }

    let name = stat_raw[open_paren + 1..close_paren].to_string();
    let rest = stat_raw.get(close_paren + 2..)?;
    let fields: Vec<&str> = rest.split_whitespace().collect();
    if fields.len() < 22 {
        return None;
    }

    let state = fields[0].chars().next().unwrap_or('?');
    let ppid = fields[1].parse::<i32>().unwrap_or(0);
    let utime = fields[11].parse::<u64>().unwrap_or(0);
    let stime = fields[12].parse::<u64>().unwrap_or(0);
    let start_time = fields[19].parse::<u64>().unwrap_or(0);
    let rss_pages = fields[21].parse::<i64>().unwrap_or(0).max(0) as u64;
    let rss_bytes = rss_pages.saturating_mul(page_size);

    let id = ProcessIdentity { pid, start_time };
    let ticks = utime.saturating_add(stime);
    let cpu_pct = if cpu_delta_total > 0 {
        if let Some(&prev) = prev_ticks.get(&id) {
            let dp = ticks.saturating_sub(prev);
            ((dp as f64 / cpu_delta_total as f64) * 100.0).clamp(0.0, 100.0) as f32
        } else {
            0.0
        }
    } else {
        0.0
    };

    let cmdline = fs::read(pdir.join("cmdline"))
        .ok()
        .map(|bytes| {
            bytes
                .split(|&b| b == 0)
                .filter(|s| !s.is_empty())
                .map(|s| String::from_utf8_lossy(s).into_owned())
                .collect::<Vec<_>>()
                .join(" ")
        })
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("[{name}]"));

    Some((
        ProcessInfo {
            pid,
            ppid,
            start_time,
            name,
            cmdline,
            state,
            cpu_pct,
            rss_bytes,
            pss_bytes: None,
            is_mine,
        },
        ticks,
    ))
}

fn parse_cpu_line(line: &str) -> Option<(u64, u64)> {
    let vals: Vec<u64> = line
        .split_whitespace()
        .skip(1)
        .take(8)
        .filter_map(|s| s.parse::<u64>().ok())
        .collect();
    if vals.len() < 4 {
        return None;
    }
    let idle = vals[3].saturating_add(vals.get(4).copied().unwrap_or(0));
    let total: u64 = vals.iter().sum();
    Some((total, idle))
}

fn read_cpu_all_raw() -> (Option<(u64, u64)>, Vec<(u64, u64)>) {
    let Ok(raw) = fs::read_to_string("/proc/stat") else {
        return (None, Vec::new());
    };
    let mut total = None;
    let mut cores = Vec::new();
    for line in raw.lines() {
        if line.starts_with("cpu ") {
            total = parse_cpu_line(line);
        } else if line.starts_with("cpu") {
            if let Some(pair) = parse_cpu_line(line) {
                cores.push(pair);
            }
        } else if !cores.is_empty() {
            break;
        }
    }
    (total, cores)
}

fn read_avg_cpu_freq_mhz() -> Option<f32> {
    let mut sum = 0.0f64;
    let mut cnt = 0usize;
    if let Ok(entries) = fs::read_dir("/sys/devices/system/cpu") {
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with("cpu") && name[3..].bytes().all(|b| b.is_ascii_digit()) {
                let p = e.path().join("cpufreq/scaling_cur_freq");
                if let Some(khz) = read_u64(&p) {
                    sum += khz as f64 / 1000.0;
                    cnt += 1;
                }
            }
        }
    }
    if cnt > 0 {
        return Some((sum / cnt as f64) as f32);
    }
    None
}

fn read_loadavg() -> String {
    if let Ok(raw) = fs::read_to_string("/proc/loadavg") {
        let cols: Vec<&str> = raw.split_whitespace().take(3).collect();
        if cols.len() == 3 {
            return format!("{} · {} · {}", cols[0], cols[1], cols[2]);
        }
    }
    "—".into()
}

fn read_meminfo(snap: &mut SystemSnapshot) {
    let Ok(raw) = fs::read_to_string("/proc/meminfo") else {
        return;
    };
    parse_meminfo(&raw, snap);
}

fn parse_meminfo(raw: &str, snap: &mut SystemSnapshot) {
    let mut mem_total = 0u64;
    let mut mem_avail = 0u64;
    let mut cached = 0u64;
    let mut buffers = 0u64;
    let mut swap_total = 0u64;
    let mut swap_free = 0u64;

    for line in raw.lines() {
        let Some((k, rest)) = line.split_once(':') else {
            continue;
        };
        let Some(num) = rest
            .split_whitespace()
            .next()
            .and_then(|v| v.parse::<u64>().ok())
        else {
            continue;
        };
        match k {
            "MemTotal" => mem_total = num,
            "MemAvailable" => mem_avail = num,
            "Cached" => cached = num,
            "Buffers" => buffers = num,
            "SwapTotal" => swap_total = num,
            "SwapFree" => swap_free = num,
            _ => {}
        }
    }

    let kb_to_gib = 1024.0 * 1024.0;
    snap.ram_total_gib = mem_total as f32 / kb_to_gib;
    let used = mem_total.saturating_sub(mem_avail);
    snap.ram_used_gib = used as f32 / kb_to_gib;
    snap.ram_cached_gib = cached.saturating_add(buffers) as f32 / kb_to_gib;
    snap.ram_pct = if mem_total > 0 {
        (used as f32 / mem_total as f32) * 100.0
    } else {
        0.0
    };
    snap.swap_total_gib = swap_total as f32 / kb_to_gib;
    let sw_used = swap_total.saturating_sub(swap_free);
    snap.swap_used_gib = sw_used as f32 / kb_to_gib;
    snap.swap_pct = if swap_total > 0 {
        (sw_used as f32 / swap_total as f32) * 100.0
    } else {
        0.0
    };
}

fn read_root_fs_usage() -> (f32, f32, f32) {
    let Ok(cpath) = CString::new("/") else {
        return (0.0, 0.0, 0.0);
    };
    let mut stat: libc::statvfs = unsafe { std::mem::zeroed() };
    let rc = unsafe { libc::statvfs(cpath.as_ptr(), &mut stat) };
    if rc != 0 || stat.f_blocks == 0 {
        return (0.0, 0.0, 0.0);
    }
    let frsize = stat.f_frsize as f64;
    let total = stat.f_blocks as f64 * frsize;
    let avail = stat.f_bavail as f64 * frsize;
    let used = (total - avail).max(0.0);
    let gib = 1024.0 * 1024.0 * 1024.0;
    (
        (used / gib) as f32,
        (total / gib) as f32,
        ((used / total) * 100.0) as f32,
    )
}

fn find_default_route() -> (Option<String>, Option<String>) {
    if let Ok(raw) = fs::read_to_string("/proc/net/route") {
        for line in raw.lines().skip(1) {
            let cols: Vec<&str> = line.split_whitespace().collect();
            if cols.len() >= 3 && cols[1] == "00000000" {
                let gw = u32::from_str_radix(cols[2], 16)
                    .ok()
                    .map(|raw_ip| Ipv4Addr::from(u32::from_be(raw_ip)).to_string());
                return (Some(cols[0].to_string()), gw);
            }
        }
    }
    if let Ok(entries) = fs::read_dir("/sys/class/net") {
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if name == "lo" {
                continue;
            }
            if let Ok(st) = fs::read_to_string(e.path().join("operstate")) {
                if st.trim() == "up" {
                    return (Some(name), None);
                }
            }
        }
    }
    (None, None)
}

fn get_iface_ipv4(iface: &str) -> Option<String> {
    let mut addrs: *mut libc::ifaddrs = std::ptr::null_mut();
    if unsafe { libc::getifaddrs(&mut addrs) } != 0 {
        return None;
    }
    let mut result = None;
    let mut cur = addrs;
    while !cur.is_null() {
        let ifa = unsafe { &*cur };
        if !ifa.ifa_name.is_null() && !ifa.ifa_addr.is_null() {
            let name = unsafe { CStr::from_ptr(ifa.ifa_name) }.to_string_lossy();
            let family = unsafe { (*ifa.ifa_addr).sa_family } as i32;
            if name == iface && family == libc::AF_INET {
                let sin = unsafe { &*(ifa.ifa_addr as *const libc::sockaddr_in) };
                let ip = Ipv4Addr::from(u32::from_be(sin.sin_addr.s_addr));
                result = Some(ip.to_string());
                break;
            }
        }
        cur = ifa.ifa_next;
    }
    unsafe { libc::freeifaddrs(addrs) };
    result
}

fn read_dns_servers() -> Vec<String> {
    let mut list = Vec::new();
    if let Ok(raw) = fs::read_to_string("/etc/resolv.conf") {
        for line in raw.lines() {
            let trimmed = line.trim();
            if let Some(rest) = trimmed.strip_prefix("nameserver") {
                if let Some(ip) = rest.split_whitespace().next() {
                    if !list.contains(&ip.to_string()) {
                        list.push(ip.to_string());
                    }
                }
            }
        }
    }
    list
}

fn read_net_bytes(iface: &str) -> Option<(u64, u64)> {
    let raw = fs::read_to_string("/proc/net/dev").ok()?;
    for line in raw.lines().skip(2) {
        let Some((name, rest)) = line.split_once(':') else {
            continue;
        };
        if name.trim() == iface {
            let cols: Vec<&str> = rest.split_whitespace().collect();
            if cols.len() >= 9 {
                let rx = cols[0].parse::<u64>().ok()?;
                let tx = cols[8].parse::<u64>().ok()?;
                return Some((rx, tx));
            }
        }
    }
    None
}

fn parse_proc_hex_addr(token: &str) -> Option<String> {
    let (ip_hex, port_hex) = token.split_once(':')?;
    let port = u16::from_str_radix(port_hex, 16).ok()?;
    match ip_hex.len() {
        8 => {
            let ip_num = u32::from_str_radix(ip_hex, 16).ok()?;
            let ip = Ipv4Addr::from(u32::from_be(ip_num));
            Some(format!("{ip}:{port}"))
        }
        32 => {
            let mut bytes = [0u8; 16];
            for i in 0..4 {
                let word = u32::from_str_radix(&ip_hex[i * 8..(i + 1) * 8], 16).ok()?;
                bytes[i * 4..(i + 1) * 4].copy_from_slice(&word.to_ne_bytes());
            }
            let ip = Ipv6Addr::from(bytes);
            Some(format!("[{ip}]:{port}"))
        }
        _ => None,
    }
}

fn read_uptime_secs() -> u64 {
    if let Ok(raw) = fs::read_to_string("/proc/uptime") {
        if let Some(tok) = raw.split_whitespace().next() {
            if let Ok(secs) = tok.parse::<f64>() {
                return secs.max(0.0) as u64;
            }
        }
    }
    0
}

fn read_diskstats_map(disks: &[DiskSummary]) -> HashMap<String, (u64, u64)> {
    let mut map = HashMap::new();
    let Ok(raw) = fs::read_to_string("/proc/diskstats") else {
        return map;
    };
    for line in raw.lines() {
        let cols: Vec<&str> = line.split_whitespace().collect();
        if cols.len() < 10 {
            continue;
        }
        let name = cols[2];
        if disks.iter().any(|d| d.name == name) {
            let rd = cols[5].parse::<u64>().unwrap_or(0);
            let wr = cols[9].parse::<u64>().unwrap_or(0);
            map.insert(name.to_string(), (rd, wr));
        }
    }
    map
}

fn build_socket_inode_owners() -> HashMap<u64, String> {
    let mut owners = HashMap::new();
    let Ok(entries) = fs::read_dir("/proc") else {
        return owners;
    };
    for entry in entries.flatten() {
        let fname = entry.file_name();
        let Some(pid_str) = fname.to_str() else {
            continue;
        };
        if !pid_str.as_bytes().first().is_some_and(|b| b.is_ascii_digit()) {
            continue;
        }
        let fd_dir = entry.path().join("fd");
        let Ok(fds) = fs::read_dir(&fd_dir) else {
            continue;
        };
        let mut proc_name: Option<String> = None;
        for fd in fds.flatten() {
            let Ok(target) = fs::read_link(fd.path()) else {
                continue;
            };
            let Some(s) = target.to_str() else {
                continue;
            };
            if let Some(inner) = s.strip_prefix("socket:[").and_then(|x| x.strip_suffix(']')) {
                if let Ok(inode) = inner.parse::<u64>() {
                    let name = proc_name.get_or_insert_with(|| {
                        read_trimmed(&entry.path().join("comm")).unwrap_or_else(|| pid_str.to_string())
                    });
                    owners.insert(inode, name.clone());
                }
            }
        }
    }
    owners
}

fn parse_proc_net_tcp_lines(raw: &str, owners: &HashMap<u64, String>, out: &mut Vec<TcpSocketInfo>) {
    for line in raw.lines().skip(1) {
        let cols: Vec<&str> = line.split_whitespace().collect();
        if cols.len() < 10 {
            continue;
        }
        let state = match cols[3] {
            "0A" => "OUVINDO",
            "01" => "ATIVA",
            "02" => "CONECTANDO",
            "06" => "TIME_WAIT",
            _ => continue,
        };
        let inode = cols[9].parse::<u64>().unwrap_or(0);
        let process = owners
            .get(&inode)
            .cloned()
            .unwrap_or_else(|| "sistema".to_string());
        if let (Some(local), Some(remote)) = (
            parse_proc_hex_addr(cols[1]),
            parse_proc_hex_addr(cols[2]),
        ) {
            out.push(TcpSocketInfo {
                process,
                local,
                remote,
                state,
            });
        }
    }
}

fn read_tcp_sockets() -> Vec<TcpSocketInfo> {
    let tcp4 = fs::read_to_string("/proc/net/tcp").ok();
    let tcp6 = fs::read_to_string("/proc/net/tcp6").ok();
    if tcp4.is_none() && tcp6.is_none() {
        return Vec::new();
    }
    let owners = build_socket_inode_owners();
    let mut out = Vec::new();
    if let Some(ref raw) = tcp4 {
        parse_proc_net_tcp_lines(raw, &owners, &mut out);
    }
    if let Some(ref raw) = tcp6 {
        parse_proc_net_tcp_lines(raw, &owners, &mut out);
    }
    out.sort_by_key(|s| match s.state {
        "ATIVA" => 0,
        "OUVINDO" => 1,
        "CONECTANDO" => 2,
        _ => 3,
    });
    out.truncate(24);
    out
}

pub fn ping_host_ms(host: &str) -> Option<f32> {
    if host.is_empty() || host == "—" {
        return None;
    }
    let out = std::process::Command::new("ping")
        .args(["-c", "1", "-W", "1", host])
        .env("LC_ALL", "C")
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    for tok in stdout.split_whitespace() {
        if let Some(val) = tok.strip_prefix("time=") {
            if let Ok(ms) = val.parse::<f32>() {
                return Some(ms);
            }
        }
    }
    None
}

pub fn read_koma_server_ip() -> (String, String) {
    let default = (String::new(), String::new());
    let Ok(home) = std::env::var("HOME") else {
        return default;
    };
    let Ok(raw) = fs::read_to_string(PathBuf::from(home).join(".config/koma/config.json")) else {
        return default;
    };
    let mut name = default.0;
    let mut ip = default.1;
    for line in raw.lines() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix("\"name\"") {
            if let Some((_, v)) = rest.split_once(':') {
                let s = v.trim().trim_end_matches(',').trim_matches('"');
                if !s.is_empty() {
                    name = s.to_string();
                }
            }
        } else if let Some(rest) = t.strip_prefix("\"ip\"") {
            if let Some((_, v)) = rest.split_once(':') {
                let s = v.trim().trim_end_matches(',').trim_matches('"');
                if !s.is_empty() {
                    ip = s.to_string();
                }
            }
        }
    }
    (name, ip)
}

pub fn copy_to_clipboard(text: &str) -> bool {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let Ok(mut child) = Command::new("wl-copy")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        return false;
    };
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(text.as_bytes());
    }
    child.wait().map(|s| s.success()).unwrap_or(false)
}

fn collect_hardware_spec(gpu_dev: Option<&Path>) -> HardwareSpec {
    let mut hw = HardwareSpec {
        cpu_logical_threads: std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1),
        arch: std::env::consts::ARCH.to_string(),
        ..Default::default()
    };

    // CPU model & physical core count from /proc/cpuinfo
    if let Ok(raw) = fs::read_to_string("/proc/cpuinfo") {
        let mut phys_cores = None;
        for line in raw.lines() {
            if hw.cpu_model.is_empty() && line.starts_with("model name") {
                if let Some((_, v)) = line.split_once(':') {
                    hw.cpu_model = v.trim().to_string();
                }
            }
            if phys_cores.is_none() && line.starts_with("cpu cores") {
                if let Some((_, v)) = line.split_once(':') {
                    phys_cores = v.trim().parse::<usize>().ok();
                }
            }
        }
        hw.cpu_physical_cores = phys_cores.unwrap_or(hw.cpu_logical_threads);
    }

    if let Some(khz) = read_u64(Path::new("/sys/devices/system/cpu/cpu0/cpufreq/cpuinfo_max_freq")) {
        hw.cpu_max_mhz = Some(khz as f32 / 1000.0);
    }

    // L3 cache
    if let Ok(entries) = fs::read_dir("/sys/devices/system/cpu/cpu0/cache") {
        for e in entries.flatten() {
            let p = e.path();
            let lvl = fs::read_to_string(p.join("level")).unwrap_or_default();
            if lvl.trim() == "3" {
                if let Ok(sz) = fs::read_to_string(p.join("size")) {
                    let s = sz.trim();
                    hw.cpu_l3_cache = if let Some(kb_str) = s.strip_suffix('K') {
                        if let Ok(kb) = kb_str.parse::<u64>() {
                            if kb >= 1024 && kb % 1024 == 0 {
                                format!("{} MB", kb / 1024)
                            } else {
                                s.to_string()
                            }
                        } else {
                            s.to_string()
                        }
                    } else {
                        s.to_string()
                    };
                    break;
                }
            }
        }
    }

    // GPUs from /sys/class/drm
    let mut gpu_names: Vec<(bool, String, String)> = Vec::new();
    if let Ok(entries) = fs::read_dir("/sys/class/drm") {
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if !name.starts_with("card") || name.contains('-') {
                continue;
            }
            let dev = e.path().join("device");
            let is_primary = gpu_dev.is_some_and(|g| g == dev);
            let vendor = fs::read_to_string(dev.join("vendor"))
                .unwrap_or_default()
                .trim()
                .to_lowercase();
            let dev_id = fs::read_to_string(dev.join("device"))
                .unwrap_or_default()
                .trim()
                .to_lowercase();
            let driver = fs::read_link(dev.join("driver"))
                .ok()
                .and_then(|p| p.file_name().map(|s| s.to_string_lossy().into_owned()))
                .unwrap_or_else(|| "drm".into());
            let label = identify_amd_gpu(&vendor, &dev_id);
            gpu_names.push((is_primary, label, driver));
        }
    }
    gpu_names.sort_by_key(|(prim, _, _)| !*prim);
    if let Some((_, name, drv)) = gpu_names.first() {
        hw.gpu_primary_name = name.clone();
        hw.gpu_driver = drv.clone();
    } else {
        hw.gpu_primary_name = "GPU desconhecida".into();
        hw.gpu_driver = "—".into();
    }
    if let Some((_, name, _)) = gpu_names.get(1) {
        hw.gpu_secondary_name = Some(name.clone());
    }

    // Motherboard / BIOS
    let dmi = Path::new("/sys/devices/virtual/dmi/id");
    hw.board_vendor = read_trimmed(&dmi.join("board_vendor")).unwrap_or_else(|| "—".into());
    hw.board_name = read_trimmed(&dmi.join("board_name")).unwrap_or_else(|| "—".into());
    hw.bios_version = read_trimmed(&dmi.join("bios_version")).unwrap_or_else(|| "—".into());
    hw.bios_date = read_trimmed(&dmi.join("bios_date")).unwrap_or_else(|| "—".into());

    // OS / Kernel / Hostname
    hw.os_name = read_os_pretty_name().unwrap_or_else(|| "Linux".into());
    hw.kernel_release =
        read_trimmed(Path::new("/proc/sys/kernel/osrelease")).unwrap_or_else(|| "—".into());
    hw.hostname = read_trimmed(Path::new("/proc/sys/kernel/hostname")).unwrap_or_else(|| "—".into());

    // Connected Displays
    if let Ok(entries) = fs::read_dir("/sys/class/drm") {
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if !name.contains('-') {
                continue;
            }
            let p = e.path();
            if read_trimmed(&p.join("status")).as_deref() == Some("connected") {
                let mode = fs::read_to_string(p.join("modes"))
                    .ok()
                    .and_then(|m| m.lines().next().map(|l| l.trim().to_string()))
                    .unwrap_or_else(|| "ativo".into());
                let port = name.split_once('-').map(|(_, r)| r).unwrap_or(&name);
                hw.displays.push(format!("{port} · {mode}"));
            }
        }
    }

    // Physical Disks
    if let Ok(entries) = fs::read_dir("/sys/block") {
        let mut names: Vec<String> = entries
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.starts_with("nvme") || n.starts_with("sd") || n.starts_with("vd"))
            .collect();
        names.sort();
        for name in names {
            let bdir = Path::new("/sys/block").join(&name);
            let sectors = read_u64(&bdir.join("size")).unwrap_or(0);
            if sectors == 0 {
                continue;
            }
            let size_bytes = sectors.saturating_mul(512);
            let model = read_trimmed(&bdir.join("device/model")).unwrap_or_else(|| name.clone());
            let transport = if name.starts_with("nvme") {
                "NVMe"
            } else if read_u64(&bdir.join("removable")) == Some(1) {
                "USB"
            } else {
                "SATA"
            };
            hw.disks.push(DiskSummary {
                name,
                model,
                size_bytes,
                transport,
            });
        }
    }

    hw
}

fn identify_amd_gpu(vendor: &str, dev_id: &str) -> String {
    if vendor == "0x1002" {
        match dev_id {
            "0x73ff" => "AMD Radeon RX 6600".into(),
            "0x15bf" | "0x15c8" | "0x15e7" | "0x1900" => "AMD Radeon 740M (iGPU)".into(),
            _ => format!("AMD Radeon ({dev_id})"),
        }
    } else if vendor == "0x10de" {
        format!("NVIDIA ({dev_id})")
    } else if vendor == "0x8086" {
        format!("Intel Graphics ({dev_id})")
    } else {
        format!("GPU {vendor}:{dev_id}")
    }
}

fn read_os_pretty_name() -> Option<String> {
    let raw = fs::read_to_string("/etc/os-release").ok()?;
    for line in raw.lines() {
        if let Some(rest) = line.strip_prefix("PRETTY_NAME=") {
            return Some(rest.trim().trim_matches('"').to_string());
        }
    }
    None
}

fn find_hwmon_temp(targets: &[&str]) -> Option<PathBuf> {
    let root = Path::new("/sys/class/hwmon");
    let entries: Vec<PathBuf> = fs::read_dir(root)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .collect();
    for &target in targets {
        for h in &entries {
            if let Ok(name) = fs::read_to_string(h.join("name")) {
                if name.trim() == target {
                    let p = h.join("temp1_input");
                    if p.exists() {
                        return Some(p);
                    }
                }
            }
        }
    }
    None
}

fn find_gpu_dir() -> Option<PathBuf> {
    if let Ok(home) = std::env::var("HOME") {
        let link = PathBuf::from(home).join(".config/hypr/gpu-rx6600");
        if let Ok(real) = fs::canonicalize(&link) {
            if let Some(card_name) = real.file_name() {
                let cand = Path::new("/sys/class/drm").join(card_name).join("device");
                if cand.join("gpu_busy_percent").exists() {
                    return Some(cand);
                }
            }
        }
    }
    find_gpu_dir_in(Path::new("/sys/class/drm"))
}

fn find_gpu_dir_in(drm_root: &Path) -> Option<PathBuf> {
    let mut best: Option<PathBuf> = None;
    let mut best_vram = 0u64;
    if let Ok(entries) = fs::read_dir(drm_root) {
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if !name.starts_with("card") || name.contains('-') {
                continue;
            }
            let dev = e.path().join("device");
            if !dev.join("gpu_busy_percent").exists() {
                continue;
            }
            let vram = read_u64(&dev.join("mem_info_vram_total")).unwrap_or(0);
            if vram >= best_vram {
                best_vram = vram;
                best = Some(dev);
            }
        }
    }
    best
}

fn find_gpu_hwmon(
    gpu_dev: Option<&Path>,
) -> (
    Option<PathBuf>,
    Option<PathBuf>,
    Option<PathBuf>,
    Option<PathBuf>,
    Option<PathBuf>,
) {
    let Some(dev) = gpu_dev else {
        return (None, None, None, None, None);
    };
    let Ok(entries) = fs::read_dir(dev.join("hwmon")) else {
        return (None, None, None, None, None);
    };
    for e in entries.flatten() {
        let h = e.path();
        let t1 = h.join("temp1_input");
        let pwr = if h.join("power1_average").exists() {
            h.join("power1_average")
        } else {
            h.join("power1_input")
        };
        let fan = h.join("fan1_input");
        let sclk = h.join("freq1_input");
        let mclk = h.join("freq2_input");
        return (
            t1.exists().then_some(t1),
            pwr.exists().then_some(pwr),
            fan.exists().then_some(fan),
            sclk.exists().then_some(sclk),
            mclk.exists().then_some(mclk),
        );
    }
    (None, None, None, None, None)
}

fn read_trimmed(path: &Path) -> Option<String> {
    let s = fs::read_to_string(path).ok()?.trim().to_string();
    (!s.is_empty()).then_some(s)
}

fn read_u64(path: &Path) -> Option<u64> {
    fs::read_to_string(path).ok()?.trim().parse::<u64>().ok()
}

fn read_i64(path: &Path) -> Option<i64> {
    fs::read_to_string(path).ok()?.trim().parse::<i64>().ok()
}

pub fn fmt_mem(bytes: u64) -> String {
    let mib = bytes as f64 / (1024.0 * 1024.0);
    if mib >= 1024.0 {
        format!("{:.2} GiB", mib / 1024.0)
    } else if mib >= 10.0 {
        format!("{:.0} MiB", mib)
    } else if mib >= 1.0 {
        format!("{:.1} MiB", mib)
    } else {
        format!("{} KiB", bytes / 1024)
    }
}

pub fn fmt_storage(bytes: u64) -> String {
    let gb = bytes as f64 / 1_000_000_000.0;
    if gb >= 1000.0 {
        format!("{:.2} TB", gb / 1000.0)
    } else {
        format!("{:.0} GB", gb)
    }
}

pub fn fmt_rate(bps: f64) -> String {
    if bps < 1024.0 {
        format!("{:.0} B/s", bps)
    } else if bps < 1024.0 * 1024.0 {
        format!("{:.1} KB/s", bps / 1024.0)
    } else {
        format!("{:.2} MB/s", bps / (1024.0 * 1024.0))
    }
}

pub fn fmt_uptime(secs: u64) -> String {
    let days = secs / 86400;
    let hours = (secs % 86400) / 3600;
    let mins = (secs % 3600) / 60;
    if days > 0 {
        format!("{}d {}h {:02}m", days, hours, mins)
    } else if hours > 0 {
        format!("{}h {:02}m", hours, mins)
    } else {
        format!("{}m", mins)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_cpu_line_sums_total_and_idle_correctly() {
        let line = "cpu  100 10 50 800 40 0 0 0 0 0";
        assert_eq!(parse_cpu_line(line), Some((1000, 840)));
        assert_eq!(parse_cpu_line("cpu  1 2"), None);
    }

    #[test]
    fn parse_proc_hex_addr_decodes_little_endian_ipv4_and_port() {
        // 192.0.2.20:22 -> 140200C0:0016
        assert_eq!(
            parse_proc_hex_addr("140200C0:0016").as_deref(),
            Some("192.0.2.20:22")
        );
        assert_eq!(parse_proc_hex_addr("0100007F:1F90").as_deref(), Some("127.0.0.1:8080"));
        assert_eq!(parse_proc_hex_addr("bad"), None);
    }

    #[test]
    fn parse_proc_hex_addr_decodes_ipv6_loopback_wildcard_and_mapped() {
        assert_eq!(
            parse_proc_hex_addr("00000000000000000000000001000000:1F90").as_deref(),
            Some("[::1]:8080")
        );
        assert_eq!(
            parse_proc_hex_addr("00000000000000000000000000000000:0016").as_deref(),
            Some("[::]:22")
        );
        assert_eq!(
            parse_proc_hex_addr("0000000000000000FFFF00000100007F:01BB").as_deref(),
            Some("[::ffff:127.0.0.1]:443")
        );
    }

    #[test]
    fn parse_proc_net_tcp_lines_handles_ipv4_and_ipv6() {
        let mut owners = HashMap::new();
        owners.insert(12345, "sshd".to_string());
        owners.insert(67890, "helium".to_string());
        let tcp6 = "\
  sl  local_address                         remote_address                        st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode
   0: 00000000000000000000000000000000:0016 00000000000000000000000000000000:0000 0A 00000000:00000000 00:00000000 00000000     0        0 12345 1 0 100 0 0 10 0
   1: 00000000000000000000000001000000:9C40 00000000000000000000000001000000:01BB 01 00000000:00000000 00:00000000 00000000  1000        0 67890 1 0 100 0 0 10 0
";
        let mut out = Vec::new();
        parse_proc_net_tcp_lines(tcp6, &owners, &mut out);
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].process, "sshd");
        assert_eq!(out[0].local, "[::]:22");
        assert_eq!(out[0].state, "OUVINDO");
        assert_eq!(out[1].process, "helium");
        assert_eq!(out[1].local, "[::1]:40000");
        assert_eq!(out[1].remote, "[::1]:443");
        assert_eq!(out[1].state, "ATIVA");
    }

    #[test]
    fn parse_smaps_rollup_pss_bytes_extracts_pss_or_none() {
        let sample = "\
55c123400000-7fff98765000 ---p 00000000 00:00 0                          [rollup]
Rss:               12340 kB
Pss:                4567 kB
Pss_Anon:           3000 kB
";
        assert_eq!(parse_smaps_rollup_pss_bytes(sample), Some(4567 * 1024));
        assert_eq!(parse_smaps_rollup_pss_bytes("Rss: 100 kB\n"), None);
    }

    #[test]
    fn background_session_filter_includes_obi_and_suzu() {
        let mk = |name: &str| ProcessInfo {
            pid: 100,
            ppid: 1,
            start_time: 10,
            name: name.into(),
            cmdline: name.into(),
            state: 'S',
            cpu_pct: 0.0,
            rss_bytes: 10_000_000,
            pss_bytes: None,
            is_mine: true,
        };
        assert!(is_session_background_proc(&mk("obi")));
        assert!(is_session_background_proc(&mk("suzu")));
        assert!(is_session_background_proc(&mk("pipewire")));
        assert!(!is_session_background_proc(&mk("discord")));
    }

    #[test]
    fn build_user_app_groups_aggregates_by_root_with_pss_and_fallback() {
        let procs = vec![
            // Root 1: Helium with PSS on both processes (child has lower PID to test wrap-around)
            ProcessInfo {
                pid: 100,
                ppid: 1,
                start_time: 1000,
                name: "helium".into(),
                cmdline: "/usr/bin/helium".into(),
                state: 'S',
                cpu_pct: 1.5,
                rss_bytes: 200 * 1024 * 1024,
                pss_bytes: Some(120 * 1024 * 1024),
                is_mine: true,
            },
            ProcessInfo {
                pid: 50,
                ppid: 100,
                start_time: 1005,
                name: "renderer-helper".into(),
                cmdline: "/usr/bin/helium --type=renderer".into(),
                state: 'R',
                cpu_pct: 2.5,
                rss_bytes: 150 * 1024 * 1024,
                pss_bytes: Some(80 * 1024 * 1024),
                is_mine: true,
            },
            // Root 2: Separate Kitty instance (must NOT merge with Root 3 Kitty!)
            ProcessInfo {
                pid: 200,
                ppid: 1,
                start_time: 2000,
                name: "kitty".into(),
                cmdline: "/usr/bin/kitty --title one".into(),
                state: 'S',
                cpu_pct: 0.5,
                rss_bytes: 90 * 1024 * 1024,
                pss_bytes: None,
                is_mine: true,
            },
            // Root 3: Another Kitty instance with mixed PSS/RSS
            ProcessInfo {
                pid: 300,
                ppid: 1,
                start_time: 3000,
                name: "kitty".into(),
                cmdline: "/usr/bin/kitty --title two".into(),
                state: 'S',
                cpu_pct: 0.5,
                rss_bytes: 60 * 1024 * 1024,
                pss_bytes: Some(40 * 1024 * 1024),
                is_mine: true,
            },
            ProcessInfo {
                pid: 301,
                ppid: 300,
                start_time: 3001,
                name: "node".into(),
                cmdline: "node server.js".into(),
                state: 'S',
                cpu_pct: 0.2,
                rss_bytes: 30 * 1024 * 1024,
                pss_bytes: None,
                is_mine: true,
            },
            // Background session process (ignored)
            ProcessInfo {
                pid: 20,
                ppid: 1,
                start_time: 20,
                name: "obi".into(),
                cmdline: "/home/demo/.local/bin/obi".into(),
                state: 'S',
                cpu_pct: 0.0,
                rss_bytes: 50 * 1024 * 1024,
                pss_bytes: Some(10 * 1024 * 1024),
                is_mine: true,
            },
        ];
        let groups = build_user_app_groups(&procs);
        assert_eq!(groups.len(), 3);

        // Helium: 120 + 80 = 200 MiB PSS, main_pid stays 100 (actual root, not child 50)
        assert_eq!(groups[0].display_name, "Helium");
        assert_eq!(groups[0].main_pid, 100);
        assert_eq!(groups[0].proc_count, 2);
        assert_eq!(groups[0].mem_bytes, 200 * 1024 * 1024);
        assert_eq!(groups[0].rss_bytes, 350 * 1024 * 1024);
        assert_eq!(groups[0].mem_metric, MemoryMetric::Pss);
        assert_eq!(groups[0].pids, vec![50, 100]);
        assert!((groups[0].cpu_pct - 4.0).abs() < 0.01);

        // Kitty #1 (PID 200): 90 MiB RSS fallback
        assert_eq!(groups[1].main_pid, 200);
        assert_eq!(groups[1].mem_bytes, 90 * 1024 * 1024);
        assert_eq!(groups[1].mem_metric, MemoryMetric::RssFallback);

        // Kitty #2 (PID 300): 40 MiB PSS + 30 MiB RSS fallback = 70 MiB Mixed, includes child "node"
        assert_eq!(groups[2].main_pid, 300);
        assert_eq!(groups[2].mem_bytes, 70 * 1024 * 1024);
        assert_eq!(groups[2].mem_metric, MemoryMetric::Mixed);
        assert_eq!(groups[2].pids, vec![300, 301]);
    }

    #[test]
    fn sample_with_options_skips_processes_and_sockets_when_disabled() {
        let mut collector = SystemCollector::new();
        let paused_snap = collector.sample_with_options(SampleOptions {
            collect_processes: false,
            collect_sockets: false,
            collect_app_pss: false,
        });
        assert!(paused_snap.processes.is_empty());
        assert!(paused_snap.apps.is_empty());
        assert!(paused_snap.tcp_sockets.is_empty());

        let active_snap = collector.sample_with_options(SampleOptions {
            collect_processes: true,
            collect_sockets: false,
            collect_app_pss: false,
        });
        assert!(!active_snap.processes.is_empty());
        assert!(active_snap.tcp_sockets.is_empty());
    }

    #[test]
    fn verify_process_identity_rejects_protected_and_mismatched_start_time() {
        assert!(verify_process_identity(ProcessIdentity { pid: 1, start_time: 0 }).is_err());
        let my_pid = std::process::id() as i32;
        assert!(verify_process_identity(ProcessIdentity { pid: my_pid, start_time: 0 }).is_err());
        // Non-existent PID
        assert!(verify_process_identity(ProcessIdentity { pid: i32::MAX, start_time: 1 }).is_err());
    }

    #[test]
    fn formatters_mem_rate_uptime() {
        assert_eq!(fmt_mem(512 * 1024), "512 KiB");
        assert_eq!(fmt_mem(2 * 1024 * 1024 * 1024), "2.00 GiB");
        assert_eq!(fmt_uptime(90061), "1d 1h 01m");
        assert_eq!(fmt_rate(1536.0), "1.5 KB/s");
    }

    #[test]
    fn myaku_settings_atomic_roundtrip_and_fallback() {
        let dir = std::env::temp_dir().join(format!("okami-myaku-cfg-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("nested/myaku.json");

        // Missing file falls back to Onda
        assert_eq!(MyakuSettings::load_from(&path), MyakuSettings::default());
        assert_eq!(MyakuSettings::default().net_meter_style, NetMeterStyle::Onda);

        // Save and reload all 4 styles atomically
        for style in NetMeterStyle::ALL {
            let cfg = MyakuSettings {
                net_meter_style: style,
            };
            cfg.save_to(&path).unwrap();
            let loaded = MyakuSettings::load_from(&path);
            assert_eq!(loaded, cfg);
        }

        // Unknown value falls back safely to Onda
        okami_core::atomic::write_atomic_str(&path, r#"{"net_meter_style": "invalido"}"#).unwrap();
        assert_eq!(
            MyakuSettings::load_from(&path).net_meter_style,
            NetMeterStyle::Onda
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn parse_proc_stat_handles_spaces_and_nested_parens() {
        let stat_spaces = "4242 (Web Content) S 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 987654 20";
        assert_eq!(parse_proc_stat_start_time(stat_spaces), Some(987654));

        let stat_nested = "9999 (foo (bar) baz) R 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 123456 20";
        assert_eq!(parse_proc_stat_start_time(stat_nested), Some(123456));

        assert_eq!(parse_proc_stat_start_time("malformed"), None);
    }

    #[test]
    fn parse_meminfo_no_underflow_when_available_exceeds_total() {
        let mut snap = SystemSnapshot::default();
        parse_meminfo(
            "MemTotal: 1000 kB\nMemAvailable: 5000 kB\nSwapTotal: 100 kB\nSwapFree: 900 kB\n",
            &mut snap,
        );
        assert_eq!(snap.ram_used_gib, 0.0);
        assert_eq!(snap.ram_pct, 0.0);
        assert_eq!(snap.swap_used_gib, 0.0);
        assert_eq!(snap.swap_pct, 0.0);
    }

    #[test]
    fn gpu_and_hwmon_discovery_in_temp_sysfs_no_panic() {
        let dir = std::env::temp_dir().join(format!("myaku-test-sysfs-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);

        assert!(find_gpu_dir_in(&dir.join("missing")).is_none());

        let dev = dir.join("drm/card1/device");
        let hw = dev.join("hwmon/hwmon3");
        fs::create_dir_all(&hw).unwrap();
        fs::write(dev.join("gpu_busy_percent"), "").unwrap();
        fs::write(dev.join("mem_info_vram_total"), "invalid").unwrap();

        let found = find_gpu_dir_in(&dir.join("drm")).unwrap();
        assert_eq!(found, dev);
        let (t1, pwr, fan, _, _) = find_gpu_hwmon(Some(&found));
        assert!(t1.is_none());
        assert!(pwr.is_none());
        assert!(fan.is_none());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn verify_process_identity_rejects_recycled_pid() {
        let mut child = std::process::Command::new("sleep").arg("5").spawn().unwrap();
        let pid = child.id() as i32;
        let real_start = read_process_start_time(pid).expect("child start_time");
        assert!(
            verify_process_identity(ProcessIdentity {
                pid,
                start_time: real_start,
            })
            .is_ok()
        );
        let stale = verify_process_identity(ProcessIdentity {
            pid,
            start_time: real_start.wrapping_add(1),
        });
        assert!(stale.is_err());
        let _ = child.kill();
        let _ = child.wait();
    }
}
