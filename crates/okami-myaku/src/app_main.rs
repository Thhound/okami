mod charts;
mod process_table;
mod tabs;

use std::cmp::Ordering;
use std::collections::HashSet;
use std::fs;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering as AtomicOrdering};
use std::time::{Duration, Instant};

use gpui::{
    App, Bounds, Context, FocusHandle, FontWeight, KeyDownEvent, Render, ScrollStrategy,
    UniformListScrollHandle, Window, WindowBounds, WindowDecorations, WindowOptions, div,
    prelude::*, px, relative, size, uniform_list,
};
use gpui_platform::application;

use crate::system::{
    HardwareSpec, MemoryMetric, MyakuSettings, NetMeterStyle, ProcessIdentity, SampleOptions,
    SystemCollector, SystemSnapshot, copy_to_clipboard, fmt_mem, fmt_rate, fmt_storage, fmt_uptime,
    ping_host_ms, read_koma_server_ip, send_group_signal_checked, send_process_signal_checked,
};
use crate::theme::Palette;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MainTab {
    Ram,
    Cpu,
    Net,
    Hardware,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RamSubTab {
    Apps,
    Processes,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CpuSubTab {
    Cpu,
    Gpu,
}

#[derive(Clone, Debug, Default)]
struct PingResults {
    running: bool,
    ran_once: bool,
    gw_ms: Option<f32>,
    server_name: String,
    server_ms: Option<f32>,
    inet_ms: Option<f32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SortColumn {
    Pid,
    Name,
    State,
    Memory,
    Cpu,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum SelectionIdentity {
    Process(ProcessIdentity),
    Group {
        root: ProcessIdentity,
        members: Vec<ProcessIdentity>,
    },
}

impl SelectionIdentity {
    fn matches_row(&self, row: &DisplayRow) -> bool {
        match (self, &row.group_identities) {
            (Self::Process(id), None) => *id == row.identity,
            (Self::Group { root, .. }, Some(_)) => *root == row.identity,
            _ => false,
        }
    }
}

#[derive(Clone, Debug)]
struct PendingKill {
    target: SelectionIdentity,
    expires_at: Instant,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum KillDecision {
    Armed,
    Execute,
}

const KILL_CONFIRM_TTL: Duration = Duration::from_secs(5);

fn evaluate_kill_confirmation(
    pending: &mut Option<PendingKill>,
    target: &SelectionIdentity,
    now: Instant,
) -> KillDecision {
    if let Some(pk) = pending.as_ref() {
        if pk.expires_at > now && &pk.target == target {
            *pending = None;
            return KillDecision::Execute;
        }
    }
    *pending = Some(PendingKill {
        target: target.clone(),
        expires_at: now + KILL_CONFIRM_TTL,
    });
    KillDecision::Armed
}

fn is_process_table_visible_for(active_tab: MainTab, cpu_subtab: CpuSubTab) -> bool {
    active_tab == MainTab::Ram || (active_tab == MainTab::Cpu && cpu_subtab == CpuSubTab::Cpu)
}

#[derive(Clone, Debug)]
struct ExpandedGroupFilter {
    label: String,
    root: ProcessIdentity,
    pids: HashSet<i32>,
}

#[derive(Clone, Debug)]
struct DisplayRow {
    pid: i32,
    identity: ProcessIdentity,
    name: String,
    badge: Option<String>,
    state: char,
    mem_bytes: u64,
    mem_metric: Option<MemoryMetric>,
    cpu_pct: f32,
    cmdline: String,
    is_mine: bool,
    group_identities: Option<Vec<ProcessIdentity>>,
}

impl DisplayRow {
    fn selection_identity(&self) -> SelectionIdentity {
        if let Some(ref members) = self.group_identities {
            SelectionIdentity::Group {
                root: self.identity,
                members: members.clone(),
            }
        } else {
            SelectionIdentity::Process(self.identity)
        }
    }
}

#[derive(Clone, Debug)]
struct StatusMessage {
    text: String,
    is_error: bool,
    created_at: Instant,
}

const NET_METER_BINS: usize = 36;

#[derive(Clone, Debug)]
struct NetMeterAnim {
    display: [f32; NET_METER_BINS],
    target: [f32; NET_METER_BINS],
    peaks: [f32; NET_METER_BINS],
    scale_max: f64,
}

impl Default for NetMeterAnim {
    fn default() -> Self {
        Self {
            display: [0.0; NET_METER_BINS],
            target: [0.0; NET_METER_BINS],
            peaks: [0.0; NET_METER_BINS],
            scale_max: 1024.0,
        }
    }
}

impl NetMeterAnim {
    fn update_from_history(&mut self, history: &[f64]) {
        let len = history.len();
        let start = len.saturating_sub(NET_METER_BINS);
        let slice = &history[start..];
        let raw_max = slice.iter().copied().fold(0.0_f64, f64::max).max(1024.0);
        if raw_max > self.scale_max {
            self.scale_max = raw_max;
        } else {
            self.scale_max = (self.scale_max * 0.84 + raw_max * 0.16).max(1024.0);
        }

        let pad = NET_METER_BINS.saturating_sub(slice.len());
        for i in 0..NET_METER_BINS {
            let v = if i < pad { 0.0 } else { slice[i - pad] };
            self.target[i] = (v / self.scale_max).clamp(0.0, 1.0) as f32;
        }
    }

    fn step(&mut self) -> bool {
        let mut changed = false;
        for i in 0..NET_METER_BINS {
            let diff = self.target[i] - self.display[i];
            if diff.abs() > 0.0008 {
                self.display[i] += diff * 0.28;
                changed = true;
            } else if self.display[i] != self.target[i] {
                self.display[i] = self.target[i];
                changed = true;
            }

            if self.display[i] >= self.peaks[i] {
                if (self.display[i] - self.peaks[i]).abs() > 0.0005 {
                    changed = true;
                }
                self.peaks[i] = self.display[i];
            } else {
                let next_peak = (self.peaks[i] - 0.012).max(self.display[i]);
                if (next_peak - self.peaks[i]).abs() > 0.0005 {
                    self.peaks[i] = next_peak;
                    changed = true;
                } else {
                    self.peaks[i] = self.display[i];
                }
            }
        }
        changed
    }
}

struct MyakuView {
    focus_handle: FocusHandle,
    ram_scroll: UniformListScrollHandle,
    cpu_scroll: UniformListScrollHandle,
    hardware: HardwareSpec,
    force_refresh: bool,
    wake_collector: Arc<AtomicBool>,
    snapshot: SystemSnapshot,
    palette: Palette,
    settings: MyakuSettings,
    net_style_menu_open: bool,
    net_rx_anim: NetMeterAnim,
    net_tx_anim: NetMeterAnim,

    active_tab: MainTab,
    ram_subtab: RamSubTab,
    cpu_subtab: CpuSubTab,
    only_mine_procs: bool,
    paused: bool,

    query: String,
    search_active: bool,
    expanded_group: Option<ExpandedGroupFilter>,

    ram_sort_col: SortColumn,
    ram_sort_desc: bool,
    cpu_sort_col: SortColumn,
    cpu_sort_desc: bool,

    ram_rows: Vec<DisplayRow>,
    cpu_rows: Vec<DisplayRow>,
    selected_id: Option<SelectionIdentity>,
    pending_kill: Option<PendingKill>,
    status: Option<StatusMessage>,
    ping: PingResults,
}

impl MyakuView {
    fn new(initial_tab: MainTab, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus_handle = cx.focus_handle();
        focus_handle.focus(window, cx);

        let palette = Palette::load_active();
        let settings = MyakuSettings::load();
        let (srv_name, _) = read_koma_server_ip();
        let wake_collector = Arc::new(AtomicBool::new(false));
        let wake_bg = Arc::clone(&wake_collector);

        let mut view = Self {
            focus_handle,
            ram_scroll: UniformListScrollHandle::new(),
            cpu_scroll: UniformListScrollHandle::new(),
            hardware: HardwareSpec::default(),
            force_refresh: false,
            wake_collector,
            snapshot: SystemSnapshot::default(),
            palette,
            settings,
            net_style_menu_open: false,
            net_rx_anim: NetMeterAnim::default(),
            net_tx_anim: NetMeterAnim::default(),
            active_tab: initial_tab,
            ram_subtab: RamSubTab::Apps,
            cpu_subtab: CpuSubTab::Cpu,
            only_mine_procs: true,
            paused: false,
            query: String::new(),
            search_active: false,
            expanded_group: None,
            ram_sort_col: SortColumn::Memory,
            ram_sort_desc: true,
            cpu_sort_col: SortColumn::Cpu,
            cpu_sort_desc: true,
            ram_rows: Vec::new(),
            cpu_rows: Vec::new(),
            selected_id: None,
            pending_kill: None,
            status: None,
            ping: PingResults {
                server_name: srv_name,
                ..Default::default()
            },
        };
        if initial_tab == MainTab::Net {
            view.trigger_ping(cx);
        }

        // Fast 50ms animation ticker for smooth network meter interpolation + peak-hold decay
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(50))
                    .await;
                let keep_going = this.update(cx, |this, cx| {
                    if this.active_tab == MainTab::Net {
                        let rx_moved = this.net_rx_anim.step();
                        let tx_moved = this.net_tx_anim.step();
                        if rx_moved || tx_moved {
                            cx.notify();
                        }
                    }
                });
                if keep_going.is_err() {
                    break;
                }
            }
        })
        .detach();

        // Non-blocking initialization & sampling loop on background executor
        cx.spawn(async move |this, cx| {
            let init_opts = SampleOptions {
                collect_processes: true,
                collect_sockets: initial_tab == MainTab::Net,
                collect_app_pss: initial_tab == MainTab::Ram,
            };
            let (mut collector, hw, first_snap) = cx
                .background_executor()
                .spawn(async move {
                    let mut collector = SystemCollector::new();
                    let hw = collector.hardware.clone();
                    let first = collector.sample_with_options(init_opts);
                    (collector, hw, first)
                })
                .await;

            let init_res = this.update(cx, |this, cx| {
                this.hardware = hw;
                this.refresh_tick(first_snap, init_opts);
                cx.notify();
            });
            if init_res.is_err() {
                return;
            }

            // Quick second sample after 120ms for immediate CPU/network delta without blocking startup
            cx.background_executor()
                .timer(Duration::from_millis(120))
                .await;

            let mut first_delta = true;
            loop {
                if !first_delta {
                    for _ in 0..10 {
                        if wake_bg.swap(false, AtomicOrdering::AcqRel) {
                            break;
                        }
                        cx.background_executor()
                            .timer(Duration::from_millis(100))
                            .await;
                    }
                }
                first_delta = false;

                let opts = match this.update(cx, |this, _| this.current_sample_options()) {
                    Ok(opts) => opts,
                    Err(_) => break,
                };

                let (returned, next) = cx
                    .background_executor()
                    .spawn(async move {
                        let next = collector.sample_with_options(opts);
                        (collector, next)
                    })
                    .await;
                collector = returned;

                let res = this.update(cx, |this, cx| {
                    let forced = std::mem::take(&mut this.force_refresh);
                    let was_paused = this.paused;
                    if forced {
                        this.paused = false;
                    }
                    this.refresh_tick(next, opts);
                    this.paused = was_paused;
                    cx.notify();
                });
                if res.is_err() {
                    break;
                }
            }
        })
        .detach();

        view
    }

    fn current_sample_options(&self) -> SampleOptions {
        let collect_processes = !self.paused || self.force_refresh;
        let collect_sockets = self.active_tab == MainTab::Net;
        let collect_app_pss =
            collect_processes && self.active_tab == MainTab::Ram && self.ram_subtab == RamSubTab::Apps;
        SampleOptions {
            collect_processes,
            collect_sockets,
            collect_app_pss,
        }
    }

    fn request_immediate_sample(&self) {
        self.wake_collector.store(true, AtomicOrdering::Release);
    }

    fn refresh_tick(&mut self, next: SystemSnapshot, opts: SampleOptions) {
        self.palette = Palette::load_active();
        if let Some(ref st) = self.status {
            if st.created_at.elapsed() > Duration::from_secs(4) {
                self.status = None;
            }
        }
        if let Some(ref pk) = self.pending_kill {
            if pk.expires_at <= Instant::now() {
                self.pending_kill = None;
            }
        }

        if self.paused || !opts.collect_processes {
            // Keep live meters/charts moving while freezing process list order
            self.snapshot.cpu_pct = next.cpu_pct;
            self.snapshot.cpu_per_core = next.cpu_per_core;
            self.snapshot.cpu_history = next.cpu_history;
            self.snapshot.cpu_temp = next.cpu_temp;
            self.snapshot.cpu_freq_mhz = next.cpu_freq_mhz;
            self.snapshot.load_avg = next.load_avg;
            self.snapshot.gpu_pct = next.gpu_pct;
            self.snapshot.gpu_history = next.gpu_history;
            self.snapshot.gpu_temp = next.gpu_temp;
            self.snapshot.gpu_temp_history = next.gpu_temp_history;
            self.snapshot.gpu_watts = next.gpu_watts;
            self.snapshot.gpu_watts_history = next.gpu_watts_history;
            self.snapshot.gpu_rpm = next.gpu_rpm;
            self.snapshot.gpu_sclk_mhz = next.gpu_sclk_mhz;
            self.snapshot.gpu_mclk_mhz = next.gpu_mclk_mhz;
            self.snapshot.vram_used_gib = next.vram_used_gib;
            self.snapshot.vram_total_gib = next.vram_total_gib;
            self.snapshot.nvme_temp = next.nvme_temp;
            self.snapshot.board_temp = next.board_temp;
            self.snapshot.disk_io = next.disk_io;
            self.snapshot.ram_used_gib = next.ram_used_gib;
            self.snapshot.ram_total_gib = next.ram_total_gib;
            self.snapshot.ram_cached_gib = next.ram_cached_gib;
            self.snapshot.ram_pct = next.ram_pct;
            self.snapshot.swap_used_gib = next.swap_used_gib;
            self.snapshot.swap_total_gib = next.swap_total_gib;
            self.snapshot.swap_pct = next.swap_pct;
            self.snapshot.root_used_gib = next.root_used_gib;
            self.snapshot.root_total_gib = next.root_total_gib;
            self.snapshot.root_pct = next.root_pct;
            self.snapshot.net_iface = next.net_iface;
            self.snapshot.net_kind = next.net_kind;
            self.snapshot.net_state = next.net_state;
            self.snapshot.net_speed_mbps = next.net_speed_mbps;
            self.snapshot.net_mac = next.net_mac;
            self.snapshot.net_mtu = next.net_mtu;
            self.snapshot.net_local_ip = next.net_local_ip;
            self.snapshot.net_gateway = next.net_gateway;
            self.snapshot.net_dns = next.net_dns;
            self.snapshot.net_rx_bps = next.net_rx_bps;
            self.snapshot.net_tx_bps = next.net_tx_bps;
            self.snapshot.net_rx_total = next.net_rx_total;
            self.snapshot.net_tx_total = next.net_tx_total;
            self.snapshot.net_rx_history = next.net_rx_history;
            self.snapshot.net_tx_history = next.net_tx_history;
            self.net_rx_anim
                .update_from_history(&self.snapshot.net_rx_history);
            self.net_tx_anim
                .update_from_history(&self.snapshot.net_tx_history);
            if opts.collect_sockets {
                self.snapshot.tcp_sockets = next.tcp_sockets;
            }
            self.snapshot.uptime_secs = next.uptime_secs;
        } else {
            let prev_sockets = if !opts.collect_sockets {
                std::mem::take(&mut self.snapshot.tcp_sockets)
            } else {
                Vec::new()
            };
            self.snapshot = next;
            self.net_rx_anim
                .update_from_history(&self.snapshot.net_rx_history);
            self.net_tx_anim
                .update_from_history(&self.snapshot.net_tx_history);
            if !opts.collect_sockets {
                self.snapshot.tcp_sockets = prev_sockets;
            }
            self.rebuild_rows();
        }
    }

    fn sort_display_rows(rows: &mut [DisplayRow], col: SortColumn, desc: bool) {
        rows.sort_by(|a, b| {
            let ord = match col {
                SortColumn::Pid => a.pid.cmp(&b.pid),
                SortColumn::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
                SortColumn::State => a.state.cmp(&b.state),
                SortColumn::Memory => a.mem_bytes.cmp(&b.mem_bytes),
                SortColumn::Cpu => a
                    .cpu_pct
                    .partial_cmp(&b.cpu_pct)
                    .unwrap_or(Ordering::Equal),
            };
            let ord = if desc { ord.reverse() } else { ord };
            if ord == Ordering::Equal {
                b.mem_bytes.cmp(&a.mem_bytes).then_with(|| a.pid.cmp(&b.pid))
            } else {
                ord
            }
        });
    }

    fn rebuild_rows(&mut self) {
        let q = self.query.trim().to_lowercase();

        if let Some(ref mut grp) = self.expanded_group {
            if let Some(live_app) = self
                .snapshot
                .apps
                .iter()
                .find(|app| app.root_identity() == grp.root)
            {
                grp.pids = live_app.pids.iter().copied().collect();
            }
        }

        // 1. RAM tab rows (Apps grouped OR individual Processes)
        let mut ram_rows: Vec<DisplayRow> = match self.ram_subtab {
            RamSubTab::Apps => self
                .snapshot
                .apps
                .iter()
                .filter(|app| {
                    if q.is_empty() {
                        return true;
                    }
                    app.display_name.to_lowercase().contains(&q)
                        || app.cmdline.to_lowercase().contains(&q)
                        || app.main_pid.to_string().contains(&q)
                })
                .map(|app| DisplayRow {
                    pid: app.main_pid,
                    identity: app.root_identity(),
                    name: app.display_name.clone(),
                    badge: (app.proc_count > 1).then(|| format!("{} procs", app.proc_count)),
                    state: app.state,
                    mem_bytes: app.mem_bytes,
                    mem_metric: Some(app.mem_metric),
                    cpu_pct: app.cpu_pct,
                    cmdline: app.cmdline.clone(),
                    is_mine: true,
                    group_identities: Some(app.identities.clone()),
                })
                .collect(),
            RamSubTab::Processes => self
                .snapshot
                .processes
                .iter()
                .filter(|p| {
                    if let Some(ref grp) = self.expanded_group {
                        if !grp.pids.contains(&p.pid) {
                            return false;
                        }
                    } else if self.only_mine_procs && !p.is_mine {
                        return false;
                    }
                    if q.is_empty() {
                        return true;
                    }
                    p.name.to_lowercase().contains(&q)
                        || p.cmdline.to_lowercase().contains(&q)
                        || p.pid.to_string().contains(&q)
                })
                .map(|p| DisplayRow {
                    pid: p.pid,
                    identity: p.identity(),
                    name: p.name.clone(),
                    badge: None,
                    state: p.state,
                    mem_bytes: p.rss_bytes,
                    mem_metric: None,
                    cpu_pct: p.cpu_pct,
                    cmdline: p.cmdline.clone(),
                    is_mine: p.is_mine,
                    group_identities: None,
                })
                .collect(),
        };
        Self::sort_display_rows(&mut ram_rows, self.ram_sort_col, self.ram_sort_desc);
        self.ram_rows = ram_rows;

        // 2. CPU tab rows (all processes, filtered by query if present)
        let mut cpu_rows: Vec<DisplayRow> = self
            .snapshot
            .processes
            .iter()
            .filter(|p| {
                if q.is_empty() {
                    return true;
                }
                p.name.to_lowercase().contains(&q)
                    || p.cmdline.to_lowercase().contains(&q)
                    || p.pid.to_string().contains(&q)
            })
            .map(|p| DisplayRow {
                pid: p.pid,
                identity: p.identity(),
                name: p.name.clone(),
                badge: None,
                state: p.state,
                mem_bytes: p.rss_bytes,
                mem_metric: None,
                cpu_pct: p.cpu_pct,
                cmdline: p.cmdline.clone(),
                is_mine: p.is_mine,
                group_identities: None,
            })
            .collect();
        Self::sort_display_rows(&mut cpu_rows, self.cpu_sort_col, self.cpu_sort_desc);
        self.cpu_rows = cpu_rows;

        self.ensure_valid_selection();
    }

    fn is_process_table_visible(&self) -> bool {
        is_process_table_visible_for(self.active_tab, self.cpu_subtab)
    }

    fn current_rows(&self) -> &[DisplayRow] {
        if !self.is_process_table_visible() {
            return &[];
        }
        match self.active_tab {
            MainTab::Ram => &self.ram_rows,
            MainTab::Cpu => &self.cpu_rows,
            _ => &[],
        }
    }

    fn ensure_valid_selection(&mut self) {
        let rows = self.current_rows();
        if rows.is_empty() {
            self.selected_id = None;
            self.pending_kill = None;
            return;
        }
        if let Some(ref sel) = self.selected_id {
            if let Some(row) = rows.iter().find(|r| sel.matches_row(r)) {
                let updated = row.selection_identity();
                if let Some(ref pk) = self.pending_kill {
                    if pk.target != updated {
                        self.pending_kill = None;
                    }
                }
                self.selected_id = Some(updated);
                return;
            }
        }
        self.selected_id = Some(rows[0].selection_identity());
        self.pending_kill = None;
    }

    fn selected_row(&self) -> Option<&DisplayRow> {
        let sel = self.selected_id.as_ref()?;
        self.current_rows().iter().find(|r| sel.matches_row(r))
    }

    fn selected_index(&self) -> Option<usize> {
        let sel = self.selected_id.as_ref()?;
        self.current_rows().iter().position(|r| sel.matches_row(r))
    }

    fn is_kill_armed_for_selection(&self) -> bool {
        let Some(ref pk) = self.pending_kill else {
            return false;
        };
        if pk.expires_at <= Instant::now() {
            return false;
        }
        self.selected_row()
            .is_some_and(|row| row.selection_identity() == pk.target)
    }

    fn switch_tab(&mut self, tab: MainTab, cx: &mut Context<Self>) {
        if self.active_tab == tab {
            return;
        }
        self.active_tab = tab;
        self.search_active = false;
        self.pending_kill = None;
        self.ensure_valid_selection();
        if tab == MainTab::Net {
            self.request_immediate_sample();
            if !self.ping.ran_once && !self.ping.running {
                self.trigger_ping(cx);
            }
        }
    }

    fn switch_ram_subtab(&mut self, sub: RamSubTab) {
        if self.ram_subtab == sub {
            return;
        }
        self.ram_subtab = sub;
        self.pending_kill = None;
        if sub == RamSubTab::Apps {
            self.expanded_group = None;
            self.request_immediate_sample();
        }
        self.rebuild_rows();
        self.ram_scroll.scroll_to_item(0, ScrollStrategy::Top);
    }

    fn switch_cpu_subtab(&mut self, sub: CpuSubTab) {
        if self.cpu_subtab == sub {
            return;
        }
        self.cpu_subtab = sub;
        self.search_active = false;
        self.pending_kill = None;
        self.ensure_valid_selection();
    }

    fn expand_selected_app(&mut self) {
        if self.active_tab != MainTab::Ram || self.ram_subtab != RamSubTab::Apps {
            return;
        }
        let Some(row) = self.selected_row().cloned() else {
            return;
        };
        let pids: HashSet<i32> = row
            .group_identities
            .as_ref()
            .map(|ids| ids.iter().map(|id| id.pid).collect())
            .unwrap_or_else(|| HashSet::from([row.pid]));
        self.expanded_group = Some(ExpandedGroupFilter {
            label: row.name,
            root: row.identity,
            pids,
        });
        self.query.clear();
        self.pending_kill = None;
        self.ram_subtab = RamSubTab::Processes;
        self.only_mine_procs = true;
        self.rebuild_rows();
        self.ram_scroll.scroll_to_item(0, ScrollStrategy::Top);
    }

    fn copy_selected_info(&mut self) {
        let to_copy = match self.active_tab {
            MainTab::Ram | MainTab::Cpu => self.selected_row().map(|r| {
                (
                    format!("PID {} · {}", r.pid, r.cmdline),
                    format!("✓ Copiado comando de {} (PID {})", r.name, r.pid),
                )
            }),
            MainTab::Net => {
                if self.snapshot.net_local_ip != "—" {
                    Some((
                        self.snapshot.net_local_ip.clone(),
                        format!("✓ IP local copiado ({})", self.snapshot.net_local_ip),
                    ))
                } else {
                    None
                }
            }
            MainTab::Hardware => Some((
                format!(
                    "{} | {} | {:.1} GiB RAM | {}",
                    self.hardware.cpu_model,
                    self.hardware.gpu_primary_name,
                    self.snapshot.ram_total_gib,
                    self.hardware.kernel_release
                ),
                "✓ Resumo de hardware copiado".to_string(),
            )),
        };

        if let Some((payload, msg)) = to_copy {
            let ok = copy_to_clipboard(&payload);
            self.status = Some(StatusMessage {
                text: if ok {
                    msg
                } else {
                    "✕ Falha ao copiar (wl-copy indisponível)".into()
                },
                is_error: !ok,
                created_at: Instant::now(),
            });
        }
    }

    fn trigger_ping(&mut self, cx: &mut Context<Self>) {
        if self.ping.running {
            return;
        }
        self.ping.running = true;
        let gw = self.snapshot.net_gateway.clone();
        let (srv_name, srv_ip) = read_koma_server_ip();
        self.ping.server_name = srv_name;

        cx.spawn(async move |this, cx| {
            let (gw_ms, srv_ms, inet_ms) = cx
                .background_executor()
                .spawn(async move {
                    let g = ping_host_ms(&gw);
                    let s = ping_host_ms(&srv_ip);
                    let i = ping_host_ms("1.1.1.1");
                    (g, s, i)
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.ping.running = false;
                this.ping.ran_once = true;
                this.ping.gw_ms = gw_ms;
                this.ping.server_ms = srv_ms;
                this.ping.inet_ms = inet_ms;
                cx.notify();
            });
        })
        .detach();
    }

    fn toggle_sort(&mut self, col: SortColumn) {
        match self.active_tab {
            MainTab::Ram => {
                if self.ram_sort_col == col {
                    self.ram_sort_desc = !self.ram_sort_desc;
                } else {
                    self.ram_sort_col = col;
                    self.ram_sort_desc = matches!(col, SortColumn::Memory | SortColumn::Cpu);
                }
            }
            MainTab::Cpu => {
                if self.cpu_sort_col == col {
                    self.cpu_sort_desc = !self.cpu_sort_desc;
                } else {
                    self.cpu_sort_col = col;
                    self.cpu_sort_desc = matches!(col, SortColumn::Memory | SortColumn::Cpu);
                }
            }
            _ => return,
        }
        self.rebuild_rows();
    }

    fn move_selection(&mut self, delta: isize) {
        let rows = self.current_rows();
        if rows.is_empty() {
            return;
        }
        let len = rows.len() as isize;
        let cur = self.selected_index().map(|i| i as isize).unwrap_or(0);
        let next = (cur + delta).clamp(0, len - 1) as usize;
        let next_sel = rows[next].selection_identity();
        if self.selected_id.as_ref() != Some(&next_sel) {
            self.pending_kill = None;
        }
        self.selected_id = Some(next_sel);
        match self.active_tab {
            MainTab::Ram => self
                .ram_scroll
                .scroll_to_item(next, ScrollStrategy::Nearest),
            MainTab::Cpu => self
                .cpu_scroll
                .scroll_to_item(next, ScrollStrategy::Nearest),
            _ => {}
        }
    }

    fn signal_selected(&mut self, sig: i32) {
        if !self.is_process_table_visible() {
            self.pending_kill = None;
            return;
        }
        let Some(row) = self.selected_row().cloned() else {
            self.pending_kill = None;
            return;
        };
        let target = row.selection_identity();

        if sig == libc::SIGKILL {
            match evaluate_kill_confirmation(&mut self.pending_kill, &target, Instant::now()) {
                KillDecision::Armed => {
                    let scope = row
                        .group_identities
                        .as_ref()
                        .filter(|ids| ids.len() > 1)
                        .map(|ids| format!(" ({} processos)", ids.len()))
                        .unwrap_or_default();
                    self.status = Some(StatusMessage {
                        text: format!(
                            "⚠ Confirmar SIGKILL (-9) em {}{} [PID {}]? Pressione Shift+Del ou clique em 'Confirmar -9' (Esc cancela)",
                            row.name, scope, row.pid
                        ),
                        is_error: true,
                        created_at: Instant::now(),
                    });
                    return;
                }
                KillDecision::Execute => {okami_core::diagnostics::record(okami_core::diagnostics::Event::ProcessActionConfirmed,None);}
            }
        } else {
            self.pending_kill = None;
        }

        let sig_label = if sig == libc::SIGKILL {
            "SIGKILL (-9)"
        } else {
            "SIGTERM"
        };

        let result = if let Some(ref ids) = row.group_identities {
            send_group_signal_checked(ids, row.identity, sig).map(|cnt| {
                if cnt > 1 {
                    format!("✓ {} enviado para {} ({} processos)", sig_label, row.name, cnt)
                } else {
                    format!("✓ {} enviado para {} (PID {})", sig_label, row.name, row.pid)
                }
            })
        } else {
            send_process_signal_checked(row.identity, sig)
                .map(|()| format!("✓ {} enviado para {} (PID {})", sig_label, row.name, row.pid))
        };

        match result {
            Ok(msg) => {
                self.status = Some(StatusMessage {
                    text: msg,
                    is_error: false,
                    created_at: Instant::now(),
                });
                self.force_refresh = true;
                self.request_immediate_sample();
            }
            Err(err) => {
                self.status = Some(StatusMessage {
                    text: format!("✕ {} (PID {}): {}", row.name, row.pid, err),
                    is_error: true,
                    created_at: Instant::now(),
                });
            }
        }
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let ks = &event.keystroke;
        let key = ks.key.as_str();

        // Global shortcuts
        if ks.modifiers.control && key == "q" {
            window.remove_window();
            return;
        }
        if ks.modifiers.control && key == "p" {
            self.paused = !self.paused;
            if !self.paused {
                self.request_immediate_sample();
            }
            cx.notify();
            return;
        }
        if ks.modifiers.control && key == "c" {
            self.copy_selected_info();
            cx.notify();
            return;
        }
        if ks.modifiers.control && key == "f" {
            if self.is_process_table_visible() {
                self.search_active = true;
                self.pending_kill = None;
                cx.notify();
            }
            return;
        }

        // Search input mode
        if self.search_active {
            match key {
                "escape" => {
                    if !self.query.is_empty() {
                        self.query.clear();
                        self.rebuild_rows();
                    }
                    self.search_active = false;
                    cx.notify();
                }
                "enter" => {
                    self.search_active = false;
                    cx.notify();
                }
                "backspace" => {
                    if self.query.pop().is_some() {
                        self.rebuild_rows();
                        cx.notify();
                    }
                }
                "u" if ks.modifiers.control => {
                    self.query.clear();
                    self.rebuild_rows();
                    cx.notify();
                }
                "up" => {
                    self.move_selection(-1);
                    cx.notify();
                }
                "down" => {
                    self.move_selection(1);
                    cx.notify();
                }
                _ => {
                    if !ks.modifiers.control && !ks.modifiers.alt && !ks.modifiers.platform {
                        if let Some(ref ch) = ks.key_char {
                            if !ch.is_empty() && !ch.chars().any(|c| c.is_control()) {
                                self.query.push_str(ch);
                                self.rebuild_rows();
                                match self.active_tab {
                                    MainTab::Ram => {
                                        self.ram_scroll.scroll_to_item(0, ScrollStrategy::Top)
                                    }
                                    MainTab::Cpu => {
                                        self.cpu_scroll.scroll_to_item(0, ScrollStrategy::Top)
                                    }
                                    _ => {}
                                }
                                cx.notify();
                            }
                        }
                    }
                }
            }
            return;
        }

        // Navigation mode (1-4 tabs, A/D sub-tabs, / search, arrows, Del, Esc)
        if key == "escape" {
            if self.pending_kill.take().is_some() {
                self.status = Some(StatusMessage {
                    text: "SIGKILL cancelado.".into(),
                    is_error: false,
                    created_at: Instant::now(),
                });
                cx.notify();
            } else if self.active_tab == MainTab::Ram && self.expanded_group.take().is_some() {
                self.rebuild_rows();
                cx.notify();
            } else if !self.query.is_empty() && self.is_process_table_visible() {
                self.query.clear();
                self.rebuild_rows();
                cx.notify();
            } else {
                window.remove_window();
            }
            return;
        }

        let no_mods = !ks.modifiers.control && !ks.modifiers.alt && !ks.modifiers.platform;
        if no_mods {
            match key {
                "1" => {
                    self.switch_tab(MainTab::Ram, cx);
                    cx.notify();
                    return;
                }
                "2" => {
                    self.switch_tab(MainTab::Cpu, cx);
                    cx.notify();
                    return;
                }
                "3" => {
                    self.switch_tab(MainTab::Net, cx);
                    cx.notify();
                    return;
                }
                "4" => {
                    self.switch_tab(MainTab::Hardware, cx);
                    cx.notify();
                    return;
                }
                "a" | "left" if self.active_tab == MainTab::Ram => {
                    self.switch_ram_subtab(RamSubTab::Apps);
                    cx.notify();
                    return;
                }
                "d" | "right" if self.active_tab == MainTab::Ram => {
                    self.switch_ram_subtab(RamSubTab::Processes);
                    cx.notify();
                    return;
                }
                "a" | "left" if self.active_tab == MainTab::Cpu => {
                    self.switch_cpu_subtab(CpuSubTab::Cpu);
                    cx.notify();
                    return;
                }
                "d" | "right" if self.active_tab == MainTab::Cpu => {
                    self.switch_cpu_subtab(CpuSubTab::Gpu);
                    cx.notify();
                    return;
                }
                "enter" if self.active_tab == MainTab::Ram && self.ram_subtab == RamSubTab::Apps => {
                    self.expand_selected_app();
                    cx.notify();
                    return;
                }
                "/" if self.is_process_table_visible() => {
                    self.search_active = true;
                    self.pending_kill = None;
                    cx.notify();
                    return;
                }
                _ => {}
            }
            if ks.key_char.as_deref() == Some("/") && self.is_process_table_visible() {
                self.search_active = true;
                self.pending_kill = None;
                cx.notify();
                return;
            }
        }

        if !self.is_process_table_visible() {
            return;
        }

        match key {
            "up" => {
                self.move_selection(-1);
                cx.notify();
            }
            "down" => {
                self.move_selection(1);
                cx.notify();
            }
            "pageup" => {
                self.move_selection(-12);
                cx.notify();
            }
            "pagedown" => {
                self.move_selection(12);
                cx.notify();
            }
            "home" => {
                self.move_selection(-100_000);
                cx.notify();
            }
            "end" => {
                self.move_selection(100_000);
                cx.notify();
            }
            "delete" => {
                let sig = if ks.modifiers.shift {
                    libc::SIGKILL
                } else {
                    libc::SIGTERM
                };
                self.signal_selected(sig);
                cx.notify();
            }
            _ => {}
        }
    }
}

impl Render for MyakuView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.palette = Palette::manga();
        let p = self.palette;
        let show_pause = self.active_tab == MainTab::Ram
            || (self.active_tab == MainTab::Cpu && self.cpu_subtab == CpuSubTab::Cpu);

        let tab_btn = |id: &'static str, key_num: &'static str, label: &'static str, target: MainTab, cx: &mut Context<Self>| {
            let active = self.active_tab == target;
            div()
                .id(id)
                .cursor_pointer()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(5.0))
                .px(px(10.0))
                .py(px(3.5))
                .rounded_md()
                .bg(if active { p.selected } else { p.surface })
                .when(!active, |el| {
                    el.hover(move |s| s.bg(p.hover).text_color(p.text))
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.switch_tab(target, cx);
                    cx.notify();
                }))
                .child(
                    div()
                        .text_size(okami_ui::typeface::text_px(9.5))
                        .font_weight(FontWeight::BOLD)
                        .text_color(if active { p.text } else { p.text_muted })
                        .child(key_num),
                )
                .child(
                    div()
                        .text_size(okami_ui::typeface::text_px(11.5))
                        .font_weight(if active {
                            FontWeight::BOLD
                        } else {
                            FontWeight::MEDIUM
                        })
                        .text_color(if active { p.text } else { p.text_muted })
                        .child(label),
                )
        };

        div()
            .id("myaku-root")
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::on_key_down))
            .size_full()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .p(px(8.0))
            .bg(p.rail)
            .text_color(p.text)
            .font_family(p.font_family)
            .border_1()
            .border_color(p.border_subtle)
            .rounded(px(p.card_radius))
            .overflow_hidden()

            .child(
                div()
                    .w_full()
                    .flex_shrink_0()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .px(px(6.0))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(12.0))
                            .child(okami_ui::app_brand_badge(okami_theme::AppId::Myaku, &p))
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(3.0))
                                    .p(px(3.0))
                                    .bg(p.surface)
                                    .border_1()
                                    .border_color(p.border_subtle)
                                    .rounded_md()
                                    .child(tab_btn("tab-ram", "1", "RAM", MainTab::Ram, cx))
                                    .child(tab_btn("tab-cpu", "2", "CPU / GPU", MainTab::Cpu, cx))
                                    .child(tab_btn("tab-net", "3", "Rede", MainTab::Net, cx))
                                    .child(tab_btn("tab-hw", "4", "Hardware", MainTab::Hardware, cx)),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .text_size(okami_ui::typeface::text_px(10.5))
                                    .text_color(p.text_muted)
                                    .bg(p.surface)
                                    .border_1()
                                    .border_color(p.border_subtle)
                                    .rounded_md()
                                    .px(px(9.0))
                                    .py(px(3.0))
                                    .child(format!("󰅐 {}", fmt_uptime(self.snapshot.uptime_secs))),
                            )
                            .when(show_pause, |el| {
                                el.child(
                                    div()
                                        .id("btn-pause")
                                        .cursor_pointer()
                                        .text_size(okami_ui::typeface::text_px(10.5))
                                        .px(px(10.0))
                                        .py(px(3.0))
                                        .rounded_md()
                                        .border_1()
                                        .border_color(if self.paused {
                                            p.accent
                                        } else {
                                            p.border_subtle
                                        })
                                        .bg(if self.paused { p.selected } else { p.surface })
                                        .text_color(p.text)
                                        .hover(|s| s.bg(p.hover))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.paused = !this.paused;
                                            if !this.paused {
                                                this.request_immediate_sample();
                                            }
                                            cx.notify();
                                        }))
                                        .child(if self.paused {
                                            "󰐊 Pausado"
                                        } else {
                                            "󰏤 Pausar"
                                        }),
                                )
                            })
                            .child(
                                div()
                                    .id("btn-close")
                                    .cursor_pointer()
                                    .text_size(okami_ui::typeface::text_px(12.5))
                                    .font_weight(FontWeight::BOLD)
                                    .px(px(9.0))
                                    .py(px(2.0))
                                    .rounded_md()
                                    .bg(p.surface)
                                    .border_1()
                                    .border_color(p.border_subtle)
                                    .text_color(p.text_muted)
                                    .hover(|s| s.bg(p.hover).border_color(p.border).text_color(p.text))
                                    .on_click(|_, window, _| {
                                        window.remove_window();
                                    })
                                    .child("×"),
                            ),
                    ),
            )
            .child(self.diagnosis(cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .bg(p.bg)
                    .border_1()
                    .border_color(p.border_subtle)
                    .rounded(px(p.card_radius))
                    .overflow_hidden()
                    .child(match self.active_tab {
                        MainTab::Ram => self.render_ram_tab(cx).into_any_element(),
                        MainTab::Cpu => self.render_cpu_tab(cx).into_any_element(),
                        MainTab::Net => self.render_net_tab(cx).into_any_element(),
                        MainTab::Hardware => self.render_hardware_tab().into_any_element(),
                    }),
            )
    }
}

fn pid_file_path() -> PathBuf {
    okami_core::instance::runtime_pid_file("myaku")
}

fn try_toggle_existing() -> bool {
    let path = pid_file_path();
    let Ok(raw) = fs::read_to_string(&path) else {
        return false;
    };
    let Ok(pid) = raw.trim().parse::<i32>() else {
        let _ = fs::remove_file(&path);
        return false;
    };
    if okami_core::instance::stop_previous_for(pid, "myaku") {
        let _ = fs::remove_file(&path);
        return true;
    }
    false
}

struct PidGuard(PathBuf);

impl PidGuard {
    fn acquire() -> Self {
        let path = pid_file_path();
        let _ = fs::write(&path, format!("{}\n", std::process::id()));
        Self(path)
    }
}

impl Drop for PidGuard {
    fn drop(&mut self) {
        if let Ok(raw) = fs::read_to_string(&self.0) {
            if raw.trim() == std::process::id().to_string() {
                let _ = fs::remove_file(&self.0);
            }
        }
    }
}

fn extract_app_args(raw: &[String], app_name: &str) -> Vec<String> {
    let invoked = raw
        .first()
        .and_then(|s| Path::new(s).file_name())
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let rest = if raw.len() > 1 { &raw[1..] } else { &[] };
    if invoked.eq_ignore_ascii_case(app_name) {
        return rest.to_vec();
    }
    if let Some(first) = rest.first() {
        if first.eq_ignore_ascii_case(app_name) {
            return rest[1..].to_vec();
        }
        if first == "--app"
            && rest
                .get(1)
                .is_some_and(|a| a.eq_ignore_ascii_case(app_name))
        {
            return rest[2..].to_vec();
        }
    }
    rest.to_vec()
}

fn parse_initial_tab(args: &[String]) -> (MainTab, bool) {
    args.windows(2)
        .find(|w| w[0] == "--tab")
        .map(|w| match w[1].as_str() {
            "2" | "cpu" => (MainTab::Cpu, false),
            "gpu" => (MainTab::Cpu, true),
            "3" | "net" | "rede" => (MainTab::Net, false),
            "4" | "hw" | "hardware" => (MainTab::Hardware, false),
            _ => (MainTab::Ram, false),
        })
        .unwrap_or((MainTab::Ram, false))
}

pub fn run() {
    let raw_args: Vec<String> = std::env::args().collect();
    let args = extract_app_args(&raw_args, "myaku");
    let toggle_mode = args.iter().any(|a| a == "--toggle" || a == "-t");
    if toggle_mode && try_toggle_existing() {
        return;
    }

    let (initial_tab, initial_gpu) = parse_initial_tab(&args);

    let _pid_guard = PidGuard::acquire();

    application().run(move |cx: &mut App| {
        cx.on_window_closed(|cx, _id| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();

        let bounds = Bounds::centered(None, size(px(940.0), px(620.0)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: None,
                focus: true,
                show: true,
                app_id: Some("myaku".to_string()),
                window_decorations: Some(WindowDecorations::Client),
                ..Default::default()
            },
            move |window, cx| {
                window.set_window_title("myaku");
                cx.activate(true);
                cx.new(|cx| {
                    let mut v = MyakuView::new(initial_tab, window, cx);
                    if initial_gpu {
                        v.switch_cpu_subtab(CpuSubTab::Gpu);
                    }
                    v
                })
            },
        )
        .detach_and_log_err(cx);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn process_table_visibility_blocks_gpu_net_and_hardware() {
        assert!(is_process_table_visible_for(MainTab::Ram, CpuSubTab::Cpu));
        assert!(is_process_table_visible_for(MainTab::Ram, CpuSubTab::Gpu));
        assert!(is_process_table_visible_for(MainTab::Cpu, CpuSubTab::Cpu));
        assert!(!is_process_table_visible_for(MainTab::Cpu, CpuSubTab::Gpu));
        assert!(!is_process_table_visible_for(MainTab::Net, CpuSubTab::Cpu));
        assert!(!is_process_table_visible_for(
            MainTab::Hardware,
            CpuSubTab::Cpu
        ));
    }

    #[test]
    fn kill_confirmation_requires_matching_identity_within_ttl() {
        let now = Instant::now();
        let target_a = SelectionIdentity::Process(ProcessIdentity {
            pid: 4242,
            start_time: 100,
        });
        let target_recycled = SelectionIdentity::Process(ProcessIdentity {
            pid: 4242,
            start_time: 200,
        });

        let mut pending = None;
        // First press/click arms only
        assert_eq!(
            evaluate_kill_confirmation(&mut pending, &target_a, now),
            KillDecision::Armed
        );
        // PID recycled (different start_time) must NOT execute, only re-arm
        assert_eq!(
            evaluate_kill_confirmation(&mut pending, &target_recycled, now + Duration::from_secs(1)),
            KillDecision::Armed
        );
        // Expired confirmation must NOT execute, only re-arm
        assert_eq!(
            evaluate_kill_confirmation(
                &mut pending,
                &target_recycled,
                now + Duration::from_secs(10)
            ),
            KillDecision::Armed
        );
        // Matching identity within TTL executes and clears pending state
        assert_eq!(
            evaluate_kill_confirmation(
                &mut pending,
                &target_recycled,
                now + Duration::from_secs(11)
            ),
            KillDecision::Execute
        );
        assert!(pending.is_none());
    }

    #[test]
    fn expanded_group_filters_by_exact_pids_not_name() {
        let grp = ExpandedGroupFilter {
            label: "Helium".into(),
            root: ProcessIdentity {
                pid: 100,
                start_time: 1000,
            },
            pids: HashSet::from([100, 101]),
        };
        let procs = vec![
            (100, "helium"),
            (101, "node"), // child with different name MUST be included
            (200, "helium"), // unrelated process with same name MUST be excluded
        ];
        let matched: Vec<i32> = procs
            .into_iter()
            .filter(|(pid, _)| grp.pids.contains(pid))
            .map(|(pid, _)| pid)
            .collect();
        assert_eq!(matched, vec![100, 101]);
    }

    #[test]
    fn extract_app_args_supports_symlink_and_multicall() {
        let symlink: Vec<String> = vec![
            "/home/demo/.local/bin/myaku".into(),
            "--toggle".into(),
            "--tab".into(),
            "gpu".into(),
        ];
        assert_eq!(
            extract_app_args(&symlink, "myaku"),
            vec!["--toggle", "--tab", "gpu"]
        );

        let subcmd: Vec<String> = vec![
            "okami".into(),
            "myaku".into(),
            "--toggle".into(),
            "--tab".into(),
            "rede".into(),
        ];
        assert_eq!(
            extract_app_args(&subcmd, "myaku"),
            vec!["--toggle", "--tab", "rede"]
        );

        let flag_app: Vec<String> = vec![
            "/usr/bin/okami".into(),
            "--app".into(),
            "myaku".into(),
            "--tab".into(),
            "cpu".into(),
        ];
        assert_eq!(extract_app_args(&flag_app, "myaku"), vec!["--tab", "cpu"]);
    }

    #[test]
    fn parse_initial_tab_supports_all_aliases() {
        assert_eq!(
            parse_initial_tab(&["--tab".into(), "gpu".into()]),
            (MainTab::Cpu, true)
        );
        assert_eq!(
            parse_initial_tab(&["--tab".into(), "rede".into()]),
            (MainTab::Net, false)
        );
        assert_eq!(
            parse_initial_tab(&["--tab".into(), "hw".into()]),
            (MainTab::Hardware, false)
        );
        assert_eq!(parse_initial_tab(&[]), (MainTab::Ram, false));
    }

    #[test]
    fn palette_resolves_for_myaku() {
        let p = Palette::manga();
        assert!(p.card_radius > 0.0);
        assert!(p.radius >= 0.0);
    }

    #[test]
    fn net_meter_anim_interpolates_and_decays_peak_hold() {
        let mut anim = NetMeterAnim::default();
        let mut spike = vec![0.0; NET_METER_BINS];
        spike[NET_METER_BINS - 1] = 10_000.0;
        anim.update_from_history(&spike);

        // Step moves smoothly towards target and raises peak
        assert!(anim.step());
        let after_one = anim.display[NET_METER_BINS - 1];
        assert!(after_one > 0.1 && after_one < 1.0);
        assert!((anim.peaks[NET_METER_BINS - 1] - after_one).abs() < 0.001);

        for _ in 0..30 {
            anim.step();
        }
        assert!(anim.display[NET_METER_BINS - 1] > 0.99);
        assert!(anim.peaks[NET_METER_BINS - 1] > 0.99);

        // Drop target to 0: display falls faster than peak hold
        anim.update_from_history(&vec![0.0; NET_METER_BINS]);
        for _ in 0..5 {
            anim.step();
        }
        assert!(anim.peaks[NET_METER_BINS - 1] > anim.display[NET_METER_BINS - 1]);
    }
}

fn sustained_cpu(samples: &[f32]) -> bool {
    samples.len() >= 5 && samples.iter().rev().take(5).all(|v| *v >= 90.)
}
#[test]
fn cpu_warning_requires_five_recent_samples() {
    assert!(!sustained_cpu(&[100.;4]));
    assert!(!sustained_cpu(&[100.,100.,89.,100.,100.,100.]));
    assert!(sustained_cpu(&[0.,90.,91.,92.,99.,100.]));
}

#[test]
#[ignore = "Run with OKAMI_BUSY_CORE set to the index of a temporarily busy CPU"]
fn live_core_warning() {
    let core: usize = std::env::var("OKAMI_BUSY_CORE").unwrap().parse().unwrap();
    let mut collector = SystemCollector::new();
    let mut samples = Vec::new();
    for _ in 0..12 {
        let snap = collector.sample();
        samples.push(snap.cpu_per_core[core]);
        if sustained_cpu(&samples) {
            return;
        }
        std::thread::sleep(Duration::from_millis(400));
    }
    panic!("CPU samples: {samples:?}");
}
