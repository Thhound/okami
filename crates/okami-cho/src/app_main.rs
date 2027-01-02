use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::Duration;

use gpui::{
    App, Bounds, Context, FocusHandle, FontWeight, KeyDownEvent, MouseButton, ObjectFit, Render,
    ResizeEdge, ScrollHandle, Window, WindowBackgroundAppearance, WindowBounds, WindowDecorations,
    WindowOptions, div, img, prelude::*, px, rgb, size,
};
use gpui_platform::application;
use okami_core::atomic::write_atomic_str;
use okami_core::hypr::sync_hypr_theme_borders;
use okami_core::instance::{runtime_pid_file, stop_previous_for};
use okami_core::lua_config::{load_theme_registry, save_theme_overrides};
use okami_theme::{AppId, ThemeRegistry, ThemeSpec};
use okami_ui::previews::render_app_theme_preview;

use crate::audio::{
    AudioCard, AudioSnapshot, AudioStream, move_stream_to_sink, play_speaker_test,
    restart_pipewire, run_pipewire_diagnostics, scan_audio, set_card_profile, set_default_sink,
    set_default_source, set_pipewire_min_quantum, set_sink_volume, set_source_volume,
    set_stream_volume, toggle_sink_mute, toggle_source_mute, toggle_stream_mute,
};
use crate::display_visual::{
    MimeCategoryRow, MonitorInfo, VisualSettings, apply_monitor_spec, apply_wallpaper,
    build_monitor_spec, clear_monitor_override, has_monitor_override, primary_wallpaper_dir,
    read_hypr_monitors, run_display_diagnostics, save_monitors_for_boot, scan_default_apps,
    scan_wallpapers, set_default_for_mimes,
};
use crate::network::{
    NetInterface, NetworkSnapshot, NmProfile, ProfileAction, fmt_bytes, reconnect_profile,
    run_dns_diagnostics, run_ethtool_readonly, run_flush_dns, run_ping_diagnostics, run_ufw_status,
    save_safe_profile, scan_network,
};
use crate::system_input::{
    InputSettings, ServiceStatus, restart_session_service, scan_session_services,
};
use crate::theme::{Palette, ToolReport};

const WIN_W: f32 = 1040.0;
const WIN_H: f32 = 680.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ChoTab {
    User,
    Tail,
    About,
    Packages,
    Suite,
    Mixer,
    Themes,
    Visual,
    Display,
    Audio,
    Network,
    Apps,
    System,
}

impl ChoTab {
    fn group(self, current: usize) -> usize {
        match self {
            Self::User => current,
            Self::Themes | Self::Visual => 0,
            Self::Audio | Self::Mixer => 1,
            Self::Network | Self::Tail => 2,
            Self::Display => 3,
            Self::System => 4,
            Self::Apps | Self::Packages => 5,
            Self::Suite => 6,
            Self::About => 7,
        }
    }

    fn tag(self) -> &'static str {
        match self {
            Self::Suite => "okami",
            Self::Mixer => "mixer",
            Self::Packages => "pacotes",
            Self::User => "usuario",
            Self::Tail => "tailscale",
            Self::About => "sobre",
            Self::Themes => "temas",
            Self::Visual => "visual",
            Self::Display => "tela",
            Self::Audio => "audio",
            Self::Network => "rede",
            Self::Apps => "apps",
            Self::System => "sistema",
        }
    }

    fn from_arg(arg: &str) -> Option<Self> {
        match arg.trim().to_lowercase().as_str() {
            "okami" => Some(Self::Suite),
            "mixer" => Some(Self::Mixer),
            "pacotes" | "packages" => Some(Self::Packages),
            "usuario" | "0" => Some(Self::User),
            "tailscale" | "8" => Some(Self::Tail),
            "sobre" | "9" => Some(Self::About),
            "temas" | "tema" | "themes" | "theme" | "1" => Some(Self::Themes),
            "visual" | "wallpaper" | "wallpapers" | "2" => Some(Self::Visual),
            "tela" | "display" | "displays" | "monitor" | "3" => Some(Self::Display),
            "audio" | "áudio" | "sound" | "som" | "4" => Some(Self::Audio),
            "rede" | "network" | "net" | "5" => Some(Self::Network),
            "apps" | "padrao" | "padrão" | "mime" | "default" | "6" => Some(Self::Apps),
            "sistema" | "system" | "input" | "servicos" | "7" => Some(Self::System),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum NetEditField {
    Extra(usize),
    Ipv4Addr,
    Ipv4Gw,
    Dns,
}

#[derive(Clone, Debug)]
struct NetProfileEditor {
    original: NmProfile,
    require_pmf: bool,
    advanced: [String; 5],
    profile_name: String,
    was_active: bool,
    ipv4_method: String, // "auto" | "manual"
    ipv4_addr: String,
    ipv4_gw: String,
    dns: String,
    autoconnect: bool,
    focused_field: NetEditField,
}

#[derive(Clone, Debug)]
struct PendingDisplayRevert {
    monitor_name: String,
    prev_spec: String,
    seconds_left: u32,
    gen_id: u64,
}

#[path = "board.rs"]
mod board;
struct ChoView {
    board: board::Board,
    packages: Vec<crate::packages::Package>,
    category: usize,
    flags: Vec<(String, String, Option<String>, bool)>,
    flag: Option<String>,
    value: String,
    package_page: usize,
    package_detail: String,
    tailscale: String,
    focus_handle: FocusHandle,
    palette: Palette,
    content_scroll: ScrollHandle,
    report_scroll: ScrollHandle,

    // Estúdio de Temas Okami (independente por app + prévia ao vivo)
    theme_reg: ThemeRegistry,

    net: NetworkSnapshot,
    net_loaded: bool,
    profile_action: Option<ProfileAction>,
    net_editor: Option<NetProfileEditor>,

    audio: AudioSnapshot,
    audio_loaded: bool,
    expanded_audio_cards: HashSet<u32>,

    monitors: Vec<MonitorInfo>,
    monitors_loaded: bool,
    monitor_boot_saved: bool,
    expanded_monitors: HashSet<String>,
    display_guard: Option<std::process::Child>,
    pending_revert: Option<PendingDisplayRevert>,
    revert_gen: u64,

    shortcuts: Vec<crate::shortcuts::ShortcutEntry>,
    capturing_shortcut: Option<String>,
    tailscale_advanced: bool,

    visual: VisualSettings,
    wallpapers: Vec<PathBuf>,
    playing: Option<PathBuf>,

    meters: std::collections::HashMap<(u32, u32), crate::meter::Meter>,
    mime_rows: Vec<MimeCategoryRow>,

    services: Vec<ServiceStatus>,
    services_loaded: bool,
    input_cfg: InputSettings,

    report_modal: Option<ToolReport>,
    busy_label: Option<String>,
    toast: Option<(String, bool)>,
    toast_gen: u64,
}

impl ChoView {
    fn new(initial_tab: ChoTab, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus_handle = cx.focus_handle();
        focus_handle.focus(window, cx);
        let theme_reg = load_theme_registry();

        let mut view = Self {
            board: board::Board::new(),
            focus_handle,
            palette: Palette::okami(),
            packages: vec![],
            category: 0,
            flags: vec![],
            flag: None,
            value: String::new(),
            package_page: 0,
            package_detail: String::new(),
            tailscale: String::new(),
            content_scroll: ScrollHandle::new(),
            report_scroll: ScrollHandle::new(),

            theme_reg,

            net: NetworkSnapshot::default(),
            net_loaded: false,
            profile_action: None,
            net_editor: None,

            audio: AudioSnapshot::default(),
            audio_loaded: false,
            expanded_audio_cards: HashSet::new(),

            monitors: Vec::new(),
            monitors_loaded: false,
            monitor_boot_saved: has_monitor_override(),
            expanded_monitors: HashSet::new(),
            display_guard: None,
            pending_revert: None,
            revert_gen: 0,

            shortcuts: crate::shortcuts::load_shortcuts(),
            capturing_shortcut: None,
            tailscale_advanced: false,

            visual: VisualSettings::load(),
            wallpapers: Vec::new(),
            playing: None,

            meters: Default::default(),
            mime_rows: Vec::new(),

            services: Vec::new(),
            services_loaded: false,
            input_cfg: InputSettings::load(),

            report_modal: None,
            busy_label: None,
            toast: None,
            toast_gen: 0,
        };

        view.board.group = initial_tab.group(view.board.group);
        view.load_board(cx);
        cx.spawn(async move |this, cx| {
            let mut delay = 250;
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(delay))
                    .await;
                let Ok(ms) = this.update(cx, |v, cx| {
                    if v.board.group != 1 {
                        v.meters.clear();
                        return 250;
                    }
                    let mut changed = false;
                    for m in v.meters.values_mut() {
                        changed |= m.tick();
                    }
                    if changed {
                        cx.notify();
                    }
                    66
                }) else {
                    break;
                };
                delay = ms;
            }
        })
        .detach();
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(2)).await;
                if this
                    .update(cx, |view, cx| {
                        if view.board.group == 1 {
                            view.refresh_data(ChoTab::Mixer, cx);
                        }
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        view
    }

    fn show_toast(&mut self, msg: impl Into<String>, ok: bool, cx: &mut Context<Self>) {
        self.toast_gen = self.toast_gen.wrapping_add(1);
        let gen_id = self.toast_gen;
        self.toast = Some((msg.into(), ok));
        cx.notify();

        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(3600))
                .await;
            let _ = this.update(cx, |view, cx| {
                if view.toast_gen == gen_id {
                    view.toast = None;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn close_window(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.meters.clear();
        std::thread::spawn(crate::bluetooth::stop_discovery);
        if let Some(pending) = self.pending_revert.take() {
            self.cancel_guard();
            self.revert_gen = self.revert_gen.wrapping_add(1);
            let _ = apply_monitor_spec(&pending.prev_spec);
        }
        window.remove_window();
        cx.notify();
    }
}

impl Drop for ChoView {
    fn drop(&mut self) {
        self.meters.clear();
    }
}

impl ChoView {

    fn refresh_data(&mut self, tab: ChoTab, cx: &mut Context<Self>) {
        match tab {
            ChoTab::Packages => {
                cx.spawn(async move |this, cx| {
                    let list = cx
                        .background_executor()
                        .spawn(async { crate::packages::installed() })
                        .await;
                    let _ = this.update(cx, |view, cx| {
                        view.packages = list;
                        cx.notify();
                    });
                })
                .detach();
            }
            ChoTab::Tail => {
                self.tailscale = "Consultando…".into();
                cx.spawn(async move |this, cx| {
                    let report = cx
                        .background_executor()
                        .spawn(async { crate::tailscale::scan() })
                        .await;
                    let _ = this.update(cx, |view, cx| {
                        (view.tailscale, view.flags) = report;
                        cx.notify();
                    });
                })
                .detach();
            }
            ChoTab::User | ChoTab::Themes | ChoTab::Visual | ChoTab::About => {}
            ChoTab::Network => {
                cx.spawn(async move |this, cx| {
                    let snap = cx
                        .background_executor()
                        .spawn(async move { scan_network() })
                        .await;
                    let _ = this.update(cx, |view, cx| {
                        view.net = snap;
                        view.net_loaded = true;
                        cx.notify();
                    });
                })
                .detach();
            }
            ChoTab::Suite => {}
            ChoTab::Audio | ChoTab::Mixer => {
                cx.spawn(async move |this, cx| {
                    let snap = cx
                        .background_executor()
                        .spawn(async move { scan_audio() })
                        .await;
                    let _ = this.update(cx, |view, cx| {
                        if view.board.group == 1 {
                            view.meters.retain(|key, _| {
                                snap.streams.iter().any(|s| (s.id, s.sink_id) == *key)
                            });
                            for st in &snap.streams {
                                if let Some(sink) = snap.sinks.iter().find(|d| d.id == st.sink_id) {
                                    if let std::collections::hash_map::Entry::Vacant(slot) =
                                        view.meters.entry((st.id, st.sink_id))
                                    {
                                        if let Some(m) = crate::meter::Meter::new(st.id, &sink.name)
                                        {
                                            slot.insert(m);
                                        }
                                    }
                                }
                            }
                        }
                        for (key, devices) in
                            [("Volume", &snap.sinks), ("Microfone", &snap.sources)]
                        {
                            if let Some(dev) = devices.iter().find(|d| d.is_default) {
                                view.board.update_volume(key, dev.volume_pct);
                            }
                        }
                        view.audio = snap;
                        view.audio_loaded = true;
                        cx.notify();
                    });
                })
                .detach();
            }
            ChoTab::Display => {
                cx.spawn(async move |this, cx| {
                    let (mons, has_ov) = cx
                        .background_executor()
                        .spawn(async move { (read_hypr_monitors(), has_monitor_override()) })
                        .await;
                    let _ = this.update(cx, |view, cx| {
                        view.monitors = mons;
                        view.monitor_boot_saved = has_ov;
                        view.monitors_loaded = true;
                        cx.notify();
                    });
                })
                .detach();
            }
            ChoTab::Apps => {
                cx.spawn(async move |this, cx| {
                    let rows = cx
                        .background_executor()
                        .spawn(async move { scan_default_apps() })
                        .await;
                    let _ = this.update(cx, |view, cx| {
                        view.mime_rows = rows;
                        cx.notify();
                    });
                })
                .detach();
            }
            ChoTab::System => {
                cx.spawn(async move |this, cx| {
                    let svcs = cx
                        .background_executor()
                        .spawn(async { scan_session_services() })
                        .await;
                    let _ = this.update(cx, |view, cx| {
                        view.services = svcs;
                        view.services_loaded = true;
                        cx.notify();
                    });
                })
                .detach();
            }
        }
    }

    fn run_report_tool<F>(&mut self, label: &str, job: F, cx: &mut Context<Self>)
    where
        F: FnOnce() -> ToolReport + Send + 'static,
    {
        if self.busy_label.is_some() {
            return;
        }
        self.busy_label = Some(label.to_string());
        cx.notify();

        cx.spawn(async move |this, cx| {
            let report = cx.background_executor().spawn(async move { job() }).await;
            let _ = this.update(cx, |view, cx| {
                view.busy_label = None;
                view.report_scroll.set_offset(gpui::point(px(0.0), px(0.0)));
                view.report_modal = Some(report);
                cx.notify();
            });
        })
        .detach();
    }

    fn cancel_guard(&mut self) {
        use std::io::Write;
        if let Some(mut child) = self.display_guard.take() {
            if let Some(mut pipe) = child.stdin.take() {
                let _ = pipe.write_all(b"keep\n");
            }
            std::thread::spawn(move || {
                let _ = child.wait();
            });
        }
    }

    fn apply_display_change_safely(
        &mut self,
        mon: &MonitorInfo,
        new_mode: &str,
        new_scale: f32,
        new_transform: u8,
        cx: &mut Context<Self>,
    ) {
        let prev_spec = self
            .pending_revert
            .as_ref()
            .filter(|r| r.monitor_name == mon.name)
            .map(|r| r.prev_spec.clone())
            .unwrap_or_else(|| mon.current_spec());
        let next_spec = build_monitor_spec(
            &mon.name,
            new_mode,
            &mon.position_str(),
            new_scale,
            new_transform,
        );

        if next_spec == prev_spec && self.pending_revert.is_none() {
            self.show_toast("Esta configuração já está ativa", true, cx);
            return;
        }

        if self.pending_revert.is_some() {
            self.show_toast("Confirme ou reverta a mudança anterior", false, cx);
            return;
        }
        match crate::display_visual::guard_display(&prev_spec) {
            Ok(child) => self.display_guard = Some(child),
            Err(e) => {
                self.show_toast(e, false, cx);
                return;
            }
        }
        if let Err(err) = apply_monitor_spec(&next_spec) {
            self.cancel_guard();
            self.show_toast(format!("Erro ao aplicar tela: {err}"), false, cx);
            return;
        }

        self.revert_gen = self.revert_gen.wrapping_add(1);
        let gen_id = self.revert_gen;
        let mon_name = mon.name.clone();

        self.pending_revert = Some(PendingDisplayRevert {
            monitor_name: mon_name,
            prev_spec,
            seconds_left: 10,
            gen_id,
        });
        cx.notify();

        // Refresh monitor list shortly after Hyprland settles the mode
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(350))
                .await;
            let mons = cx
                .background_executor()
                .spawn(async move { read_hypr_monitors() })
                .await;
            let _ = this.update(cx, |view, cx| {
                view.monitors = mons;
                cx.notify();
            });
        })
        .detach();

        // 10-second Auto-Revert Safety Net
        cx.spawn(async move |this, cx| {
            for rem in (0..10u32).rev() {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                let still_pending = this
                    .update(cx, |view, cx| {
                        let Some(pending) = view.pending_revert.as_mut() else {
                            return false;
                        };
                        if pending.gen_id != gen_id {
                            return false;
                        }
                        if rem == 0 {
                            view.pending_revert = None;
                            if let Some(mut child) = view.display_guard.take() {
                                std::thread::spawn(move || {
                                    let _ = child.wait();
                                });
                            }
                            view.show_toast(
                                "↩ Configuração de tela revertida automaticamente",
                                false,
                                cx,
                            );
                            view.refresh_data(ChoTab::Display, cx);
                            return false;
                        }
                        pending.seconds_left = rem;
                        cx.notify();
                        true
                    })
                    .unwrap_or(false);
                if !still_pending {
                    break;
                }
            }
        })
        .detach();
    }

    fn confirm_display_change(&mut self, cx: &mut Context<Self>) {
        if self.pending_revert.take().is_some() {
            self.cancel_guard();
            self.revert_gen = self.revert_gen.wrapping_add(1);
            self.show_toast("✓ Nova configuração de tela mantida", true, cx);
        }
    }

    fn revert_display_now(&mut self, cx: &mut Context<Self>) {
        if let Some(pending) = self.pending_revert.take() {
            self.cancel_guard();
            self.revert_gen = self.revert_gen.wrapping_add(1);
            let spec = pending.prev_spec;
            match apply_monitor_spec(&spec) {
                Ok(()) => {
                    self.show_toast("↩ Configuração de tela restaurada", true, cx);
                    self.refresh_data(ChoTab::Display, cx);
                }
                Err(e) => self.show_toast(format!("Erro ao reverter: {e}"), false, cx),
            }
        }
    }

    fn open_net_editor(&mut self, prof: &NmProfile, cx: &mut Context<Self>) {
        self.profile_action = None;
        self.flag = None;
        self.net_editor = Some(NetProfileEditor {
            original: prof.clone(),
            require_pmf: false,
            advanced: prof.advanced.clone(),
            profile_name: prof.name.clone(),
            was_active: prof.active,
            ipv4_method: if prof.ipv4_method == "manual" {
                "manual".into()
            } else {
                "auto".into()
            },
            ipv4_addr: prof.ipv4_addr.clone(),
            ipv4_gw: prof.ipv4_gw.clone(),
            dns: prof.dns.clone(),
            autoconnect: prof.autoconnect,
            focused_field: if prof.ipv4_method == "manual" {
                NetEditField::Ipv4Addr
            } else {
                NetEditField::Dns
            },
        });
        cx.notify();
    }

    fn save_net_editor(&mut self, cx: &mut Context<Self>) {
        let Some(ed) = self.net_editor.clone() else {
            return;
        };
        self.busy_label = Some(format!("Salvando perfil {}...", ed.profile_name));
        cx.notify();

        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    save_safe_profile(
                        &ed.original,
                        ed.require_pmf,
                        &ed.advanced,
                        &ed.ipv4_method,
                        &ed.ipv4_addr,
                        &ed.ipv4_gw,
                        &ed.dns,
                        ed.autoconnect,
                        ed.was_active,
                    )
                })
                .await;
            let _ = this.update(cx, |view, cx| {
                view.busy_label = None;
                match res {
                    Ok(msg) => {
                        view.net_editor = None;
                        view.show_toast(msg, true, cx);
                        view.refresh_data(ChoTab::Network, cx);
                    }
                    Err(err) => {
                        view.show_toast(err, false, cx);
                    }
                }
            });
        })
        .detach();
    }

    fn handle_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = event.keystroke.key.as_str();
        let ctrl = event.keystroke.modifiers.control;

        // 0. Captura de nova combinação de atalho (Remap)
        if let Some(target_id) = self.capturing_shortcut.clone() {
            if key == "escape" {
                self.capturing_shortcut = None;
                cx.notify();
                return;
            }
            if key == "backspace" || key == "delete" {
                if let Some(entry) = self.shortcuts.iter_mut().find(|e| e.id == target_id) {
                    entry.combo.clear();
                }
                self.capturing_shortcut = None;
                match crate::shortcuts::save_shortcuts_and_reload(&self.shortcuts) {
                    Ok(()) => self.show_toast("Atalho desativado e Hyprland recarregado", true, cx),
                    Err(e) => self.show_toast(e, false, cx),
                }
                return;
            }
            if let Some(combo) = crate::shortcuts::keystroke_to_hypr_combo(&event.keystroke) {
                if let Some(conflict) =
                    crate::shortcuts::find_conflict(&self.shortcuts, &target_id, &combo)
                {
                    let msg = format!(
                        "Conflito: {combo} já está atribuído a {}",
                        conflict.label
                    );
                    self.capturing_shortcut = None;
                    self.show_toast(msg, false, cx);
                    return;
                }
                if let Some(entry) = self.shortcuts.iter_mut().find(|e| e.id == target_id) {
                    entry.combo = combo.clone();
                }
                self.capturing_shortcut = None;
                match crate::shortcuts::save_shortcuts_and_reload(&self.shortcuts) {
                    Ok(()) => self.show_toast(
                        format!("✓ Atalho salvo ({combo}) e Hyprland recarregado"),
                        true,
                        cx,
                    ),
                    Err(e) => self.show_toast(e, false, cx),
                }
            }
            return;
        }

        // 1. Report modal active
        if self.report_modal.is_some() {
            if key == "escape" || key == "enter" {
                self.report_modal = None;
                cx.notify();
            }
            return;
        }

        if let Some(action) = self.profile_action.as_mut() {
            if key == "escape" {
                self.profile_action = None;
            } else if let ProfileAction::Create {
                name,
                security,
                enterprise,
                field,
                target,
            } = action
            {
                let count = match *security {
                    "tls" => 6,
                    "peap" | "ttls" => 4,
                    _ => 1,
                };
                let first = usize::from(target.is_some());
                if first == count {
                    return;
                }
                if key == "tab" {
                    let n = count - first;
                    *field = first
                        + (*field - first
                            + if event.keystroke.modifiers.shift {
                                n - 1
                            } else {
                                1
                            })
                            % n;
                    cx.notify();
                    return;
                }
                let name = if *field == 0 {
                    name
                } else {
                    &mut enterprise[*field - 1]
                };
                if key == "backspace" {
                    name.pop();
                } else if let Some(c) = event
                    .keystroke
                    .key_char
                    .as_ref()
                    .filter(|s| !s.chars().any(char::is_control))
                {
                    name.push_str(c);
                }
            }
            cx.notify();
            return;
        }
        if let Some(ed) = self.net_editor.as_mut() {
            match key {
                "escape" => {
                    self.net_editor = None;
                    cx.notify();
                }
                "enter" => {
                    self.save_net_editor(cx);
                }
                "tab" => {
                    ed.focused_field = match (ed.ipv4_method.as_str(), ed.focused_field) {
                        ("manual", NetEditField::Ipv4Addr) => NetEditField::Ipv4Gw,
                        ("manual", NetEditField::Ipv4Gw) => NetEditField::Dns,
                        (_, NetEditField::Dns) => NetEditField::Extra(0),
                        (_, NetEditField::Extra(i)) if i < 4 => NetEditField::Extra(i + 1),
                        ("manual", NetEditField::Extra(_)) => NetEditField::Ipv4Addr,
                        (_, _) => NetEditField::Dns,
                    };
                    cx.notify();
                }
                "backspace" => {
                    let target = match ed.focused_field {
                        NetEditField::Ipv4Addr => &mut ed.ipv4_addr,
                        NetEditField::Ipv4Gw => &mut ed.ipv4_gw,
                        NetEditField::Dns => &mut ed.dns,
                        NetEditField::Extra(i) => &mut ed.advanced[i],
                    };
                    target.pop();
                    cx.notify();
                }
                "u" if ctrl => {
                    let target = match ed.focused_field {
                        NetEditField::Ipv4Addr => &mut ed.ipv4_addr,
                        NetEditField::Ipv4Gw => &mut ed.ipv4_gw,
                        NetEditField::Dns => &mut ed.dns,
                        NetEditField::Extra(i) => &mut ed.advanced[i],
                    };
                    target.clear();
                    cx.notify();
                }
                "v" if ctrl => {
                    if let Ok(out) = Command::new("wl-paste").arg("--no-newline").output() {
                        let pasted = String::from_utf8_lossy(&out.stdout)
                            .chars()
                            .filter(|c| !c.is_control())
                            .take(64)
                            .collect::<String>();
                        let target = match ed.focused_field {
                            NetEditField::Ipv4Addr => &mut ed.ipv4_addr,
                            NetEditField::Ipv4Gw => &mut ed.ipv4_gw,
                            NetEditField::Dns => &mut ed.dns,
                            NetEditField::Extra(i) => &mut ed.advanced[i],
                        };
                        target.push_str(&pasted);
                        cx.notify();
                    }
                }
                _ => {
                    if !ctrl && !event.keystroke.modifiers.alt {
                        if let Some(ch) = event.keystroke.key_char.as_deref() {
                            if !ch.is_empty() && ch.chars().all(|c| !c.is_control()) {
                                let target = match ed.focused_field {
                                    NetEditField::Ipv4Addr => &mut ed.ipv4_addr,
                                    NetEditField::Ipv4Gw => &mut ed.ipv4_gw,
                                    NetEditField::Dns => &mut ed.dns,
                                    NetEditField::Extra(i) => &mut ed.advanced[i],
                                };
                                if target.len() < 64 {
                                    target.push_str(ch);
                                    cx.notify();
                                }
                            }
                        }
                    }
                }
            }
            return;
        }

        if key == "escape" && self.pending_revert.is_some() {
            self.revert_display_now(cx);
            return;
        }
        if let Some(flag) = &self.flag {
            if key != "escape"
                && (flag == "netfilter-mode"
                    || self
                        .flags
                        .iter()
                        .any(|(k, _, _, boolean)| k == flag && *boolean))
            {
                return;
            }
            match key {
                "escape" => self.flag = None,
                "backspace" => {
                    self.value.pop();
                }
                _ => {
                    if let Some(c) = &event.keystroke.key_char {
                        if !c.chars().any(char::is_control) {
                            self.value.push_str(c)
                        }
                    }
                }
            }
            cx.notify();
            return;
        }
        if self.board_key(event, window, cx) {
            return;
        }
        // 3. Global keyboard shortcuts
        match key {
            "q" if ctrl => {
                self.close_window(window, cx);
            }
            "escape" => {
                self.close_window(window, cx);
            }
            "f5" => self.load_board(cx),
            "r" if ctrl => {
                self.load_board(cx);
            }
            _ => {}
        }
    }
    fn network_controls(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;

        if !self.net_loaded {
            return div()
                .text_size(okami_ui::typeface::text_px(12.0))
                .text_color(p.text_muted)
                .child("Carregando interfaces e perfis de rede...");
        }

        let primary_gw = self
            .net
            .interfaces
            .iter()
            .find(|i| i.is_up && !i.gateway.is_empty())
            .map(|i| i.gateway.clone())
            .unwrap_or_default();
        let srv_name = self.net.server_name.clone();
        let srv_ip = self.net.server_ip.clone();

        // 1. Safe Network Tools bar
        let tools_bar = div()
            .w_full()
            .py_2()
            .border_t_1()
            .border_color(p.border_subtle)
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(okami_ui::typeface::text_px(11.0))
                            .font_weight(FontWeight::BOLD)
                            .child("Diagnóstico"),
                    )
                    .child(
                        div()
                            .text_size(okami_ui::typeface::text_px(10.0))
                            .text_color(p.ok)
                            .child(""),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .flex_wrap()
                    .gap(px(6.0))
                    .child(self.tool_btn(
                        "net-tool-ping",
                        "󰓅 Ping & Latência",
                        cx.listener(move |this, _, _, cx| {
                            let gw = primary_gw.clone();
                            let sn = srv_name.clone();
                            let si = srv_ip.clone();
                            this.run_report_tool(
                                "Testando ping...",
                                move || run_ping_diagnostics(&gw, &sn, &si),
                                cx,
                            );
                        }),
                    ))
                    .child(self.tool_btn(
                        "net-tool-dns",
                        "󰖟 Teste DNS",
                        cx.listener(|this, _, _, cx| {
                            this.run_report_tool("Testando DNS...", run_dns_diagnostics, cx);
                        }),
                    ))
                    .child(self.tool_btn(
                        "net-tool-flush",
                        "󰃢 Limpar Cache DNS",
                        cx.listener(|this, _, _, cx| {
                            this.run_report_tool("Limpando cache DNS...", run_flush_dns, cx);
                        }),
                    ))
                    .child(self.tool_btn(
                        "net-tool-ufw",
                        "󰒃 Firewall (UFW)",
                        cx.listener(|this, _, _, cx| {
                            this.run_report_tool("Consultando UFW...", run_ufw_status, cx);
                        }),
                    )),
            );

        // 2. Active Interface Hardware Cards
        let mut iface_list = div().flex().flex_col().gap(px(10.0));
        if self.net.interfaces.is_empty() {
            iface_list = iface_list.child(
                div()
                    .py_2()
                    .border_t_1()
                    .border_color(p.border_subtle)
                    .text_size(okami_ui::typeface::text_px(12.0))
                    .text_color(p.text_muted)
                    .child("Nenhuma interface de rede física detectada."),
            );
        } else {
            for iface in &self.net.interfaces {
                iface_list = iface_list.child(self.render_interface_card(iface, cx));
            }
        }

        // 3. Saved NM Profiles
        let mut prof_list = div().flex().flex_col().gap(px(6.0));
        let mut add = div().flex().flex_wrap().gap_1();
        for (security, label) in [
            ("ethernet", "+ Ethernet"),
            ("wpa-psk", "+ WPA2 pessoal"),
            ("sae", "+ WPA3 pessoal"),
            ("owe", "+ OWE"),
            ("peap", "+ PEAP · MSCHAPv2"),
            ("ttls", "+ TTLS · PAP"),
            ("tls", "+ EAP-TLS"),
        ] {
            add = add.child(
                self.button(format!("new-{security}"), label, cx, move |v, _| {
                    v.net_editor = None;
                    v.flag = None;
                    v.profile_action = Some(ProfileAction::Create {
                        security,
                        enterprise: Default::default(),
                        target: None,
                        field: 0,
                        name: String::new(),
                    });
                }),
            );
        }
        prof_list = prof_list.child(add);
        if let Some(action) = &self.profile_action {
            let editing = matches!(
                action,
                ProfileAction::Create {
                    target: Some(_),
                    ..
                }
            );
            if let ProfileAction::Create {
                target: Some(_),
                name,
                security,
                ..
            } = action
            {
                prof_list=prof_list.child(format!("{name} · {} · A troca substitui a autenticação e remove as credenciais salvas. O SSID e o IP serão mantidos.",security.to_uppercase()));
            }
            let (prompt, confirm) = match action {
                ProfileAction::Create {
                    security,
                    name,
                    enterprise,
                    field,
                    ..
                } if matches!(*security, "peap" | "ttls" | "tls") => {
                    for (i, (label, value)) in [
                        ("SSID", name),
                        ("Identidade", &enterprise[0]),
                        ("Domínio do servidor", &enterprise[1]),
                        ("CA · vazio usa o sistema", &enterprise[2]),
                        ("Certificado do cliente", &enterprise[3]),
                        ("Chave privada · caminho", &enterprise[4]),
                    ]
                    .into_iter()
                    .enumerate()
                    .take(if *security == "tls" { 6 } else { 4 })
                    .skip(usize::from(editing))
                    {
                        prof_list = prof_list.child(self.button(
                            format!("eap-{i}"),
                            format!("{label}  {value}{}", if *field == i { "│" } else { "" }),
                            cx,
                            move |v, _| {
                                if let Some(ProfileAction::Create { field, .. }) =
                                    &mut v.profile_action
                                {
                                    *field = i;
                                }
                            },
                        ));
                    }
                    (
                        format!(
                            "{} · Caminhos absolutos · senha não armazenada",
                            security.to_uppercase()
                        ),
                        "Criar sem ativar",
                    )
                }
                ProfileAction::Create {
                    target: Some(_), ..
                } => (String::new(), "Substituir autenticação"),
                ProfileAction::Create { security, name, .. } => (
                    format!(
                        "{}  {}│",
                        if *security != "ethernet" {
                            "SSID"
                        } else {
                            "Nome da conexão"
                        },
                        name
                    ),
                    "Criar sem ativar",
                ),
                ProfileAction::Delete { name, .. } => (
                    format!("Excluir definitivamente o perfil {name}?"),
                    "Confirmar exclusão",
                ),
            };
            let confirm = if editing {
                "Substituir autenticação"
            } else {
                confirm
            };
            prof_list = prof_list.child(prompt).child(
                div()
                    .flex()
                    .flex_wrap()
                    .child(
                        self.button("profile-cancel".into(), "Cancelar", cx, |v, _| {
                            v.profile_action = None
                        }),
                    )
                    .child(self.button("profile-confirm".into(), confirm, cx, |v, cx| {
                        let Some(action) = v.profile_action.take() else {
                            return;
                        };
                        cx.spawn(async move |this, cx| {
                            let result = cx
                                .background_executor()
                                .spawn(async move { action.run() })
                                .await;
                            let _ = this.update(cx, |view, cx| {
                                let ok = result.is_ok();
                                view.show_toast(result.unwrap_or_else(|e| e), ok, cx);
                                view.refresh_data(ChoTab::Network, cx);
                            });
                        })
                        .detach();
                    })),
            );
        }
        for prof in &self.net.profiles {
            prof_list = prof_list.child(self.render_nm_profile_row(prof, cx));
            if let Some(ed) = self
                .net_editor
                .as_ref()
                .filter(|e| e.original.uuid == prof.uuid)
            {
                prof_list = prof_list.child(self.profile_fields(ed, cx));
                if prof.wifi && !prof.active {
                    let mut choices = div()
                        .flex()
                        .flex_wrap()
                        .gap_1()
                        .child("Trocar autenticação");
                    for (security, label) in [
                        ("wpa-psk", "WPA2"),
                        ("sae", "WPA3"),
                        ("owe", "OWE"),
                        ("peap", "PEAP"),
                        ("ttls", "TTLS"),
                        ("tls", "EAP-TLS"),
                    ] {
                        let uuid = prof.uuid.clone();
                        let name = prof.name.clone();
                        choices = choices.child(self.button(
                            format!("security-{uuid}-{security}"),
                            label,
                            cx,
                            move |v, _| {
                                v.net_editor = None;
                                v.profile_action = Some(ProfileAction::Create {
                                    security,
                                    name: name.clone(),
                                    enterprise: Default::default(),
                                    target: Some(uuid.clone()),
                                    field: 1,
                                });
                            },
                        ));
                    }
                    prof_list = prof_list.child(choices);
                }
                if !prof.active {
                    let uuid = prof.uuid.clone();
                    let name = prof.name.clone();
                    prof_list = prof_list.child(self.button(
                        format!("delete-{uuid}"),
                        "Excluir perfil…",
                        cx,
                        move |v, _| {
                            v.net_editor = None;
                            v.profile_action = Some(ProfileAction::Delete {
                                uuid: uuid.clone(),
                                name: name.clone(),
                            });
                        },
                    ));
                }
            }
        }
        if self.net.profiles.is_empty() {
            prof_list = prof_list.child(
                div()
                    .py_2()
                    .border_t_1()
                    .border_color(p.border_subtle)
                    .text_size(okami_ui::typeface::text_px(11.0))
                    .text_color(p.text_muted)
                    .child("Nenhum perfil NetworkManager encontrado."),
            );
        }

        div()
            .flex()
            .flex_col()
            .gap(px(14.0))
            .child(tools_bar)
            .child(self.section_heading("INTERFACES DE HARDWARE", self.net.interfaces.len()))
            .child(iface_list)
            .child(self.section_heading("PERFIS SALVOS (NETWORKMANAGER)", self.net.profiles.len()))
            .child(prof_list)
    }
    fn render_interface_card(
        &self,
        iface: &NetInterface,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let p = self.palette;
        let icon = if iface.kind == "Wi-Fi" {
            "󰖩"
        } else if iface.kind.starts_with("USB") {
            "󰕓"
        } else {
            "󰈀"
        };

        let speed_txt = match iface.speed_mbps {
            Some(sp) => {
                let dup = if iface.duplex.is_empty() {
                    String::new()
                } else {
                    format!(" {}", capitalize(&iface.duplex))
                };
                format!("{sp} Mb/s{dup}")
            }
            None => iface.operstate.to_uppercase(),
        };

        let dns_str = if iface.dns.is_empty() {
            "—".to_string()
        } else {
            iface.dns.join(", ")
        };
        let ipv4_str = if iface.ipv4.is_empty() {
            "—"
        } else {
            &iface.ipv4
        };
        let gw_str = if iface.gateway.is_empty() {
            "—"
        } else {
            &iface.gateway
        };
        let prof_str = if iface.profile_name.is_empty() {
            "—"
        } else {
            &iface.profile_name
        };

        let dev_name = iface.name.clone();
        let prof_for_renew = iface.profile_name.clone();

        div()
            .w_full()
            .border_1()
            .border_color(if iface.is_up {
                p.border
            } else {
                p.border_subtle
            })
            .bg(p.bg)
            .flex()
            .flex_col()
            .child(
                div()
                    .px(px(12.0))
                    .py(px(9.0))
                    .bg(if iface.is_up {
                        p.surface
                    } else {
                        p.surface_alt
                    })
                    .border_b_1()
                    .border_color(p.border_subtle)
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .text_size(okami_ui::typeface::text_px(14.0))
                                    .child(icon),
                            )
                            .child(
                                div()
                                    .text_size(okami_ui::typeface::text_px(13.0))
                                    .font_weight(FontWeight::BOLD)
                                    .child(iface.name.clone()),
                            )
                            .child(
                                div()
                                    .text_size(okami_ui::typeface::text_px(11.0))
                                    .text_color(p.text_muted)
                                    .child(format!("· {}", iface.kind)),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .when_some(iface.mtu, |el, mtu| {
                                el.child(self.badge_muted(format!("MTU {mtu}")))
                            })
                            .child(self.badge_muted(speed_txt))
                            .child(
                                div()
                                    .px(px(7.0))
                                    .py(px(2.0))
                                    .bg(if iface.is_up { p.accent } else { p.surface })
                                    .border_1()
                                    .border_color(if iface.is_up {
                                        p.accent
                                    } else {
                                        p.border_subtle
                                    })
                                    .text_size(okami_ui::typeface::text_px(10.0))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(if iface.is_up {
                                        p.accent_fg
                                    } else {
                                        p.text_muted
                                    })
                                    .child(if iface.is_up { "UP" } else { "DOWN" }),
                            ),
                    ),
            )
            .child(
                div()
                    .p(px(12.0))
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex()
                            .gap(px(16.0))
                            .child(self.kv_pair("IPv4", ipv4_str))
                            .child(self.kv_pair("Gateway", gw_str))
                            .child(self.kv_pair("DNS", &dns_str)),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(px(16.0))
                            .child(self.kv_pair("Driver", &iface.driver))
                            .child(self.kv_pair("MAC", &iface.mac))
                            .child(self.kv_pair(
                                "Tráfego",
                                &format!(
                                    "↓ {}  ↑ {}",
                                    fmt_bytes(iface.rx_bytes),
                                    fmt_bytes(iface.tx_bytes)
                                ),
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(px(16.0))
                            .child(self.kv_pair("Perfil ativo", prof_str))
                            .when(!iface.ipv6.is_empty(), |el| {
                                el.child(self.kv_pair("IPv6", &iface.ipv6))
                            }),
                    ),
            )
            .child(
                div()
                    .px(px(12.0))
                    .py(px(8.0))
                    .border_t_1()
                    .border_color(p.border_subtle)
                    .bg(p.surface_alt)
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(self.tool_btn(
                        format!("ethtool-{}", iface.name),
                        "󰈀 Diagnóstico Físico (ethtool)",
                        cx.listener(move |this, _, _, cx| {
                            let d = dev_name.clone();
                            this.run_report_tool(
                                &format!("Lendo ethtool ({d})..."),
                                move || run_ethtool_readonly(&d),
                                cx,
                            );
                        }),
                    ))
                    .when(!prof_for_renew.is_empty(), |el| {
                        let p_name = prof_for_renew.clone();
                        el.child(self.tool_btn(
                            format!("dhcp-renew-{}", iface.name),
                            "󰑐 Renovar DHCP",
                            cx.listener(move |this, _, _, cx| {
                                let name = p_name.clone();
                                this.busy_label = Some(format!("Renovando {name}..."));
                                cx.notify();
                                cx.spawn(async move |this, cx| {
                                    let res = cx
                                        .background_executor()
                                        .spawn(async move { reconnect_profile(&name) })
                                        .await;
                                    let _ = this.update(cx, |view, cx| {
                                        view.busy_label = None;
                                        match res {
                                            Ok(m) => {
                                                view.show_toast(m, true, cx);
                                                view.refresh_data(ChoTab::Network, cx);
                                            }
                                            Err(e) => view.show_toast(e, false, cx),
                                        }
                                    });
                                })
                                .detach();
                            }),
                        ))
                    }),
            )
    }

    fn render_nm_profile_row(&self, prof: &NmProfile, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        let method_lbl = if prof.ipv4_method == "manual" {
            format!("IP Fixo ({})", prof.ipv4_addr)
        } else {
            "DHCP Automático".into()
        };
        let dns_lbl = if prof.dns.is_empty() {
            "DNS automático".into()
        } else {
            format!("DNS: {}", prof.dns)
        };
        let prof_for_edit = prof.clone();
        let prof_for_up = prof.name.clone();

        div()
            .w_full()
            .px(px(12.0))
            .py(px(9.0))
            .border_1()
            .border_color(if prof.active {
                p.border
            } else {
                p.border_subtle
            })
            .bg(p.bg)
            .flex()
            .items_center()
            .justify_between()
            .gap(px(10.0))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(3.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .text_size(okami_ui::typeface::text_px(12.0))
                                    .font_weight(FontWeight::BOLD)
                                    .child(prof.name.clone()),
                            )
                            .when(prof.active, |el| {
                                el.child(
                                    div()
                                        .px(px(5.0))
                                        .py(px(1.0))
                                        .bg(p.accent)
                                        .text_color(p.accent_fg)
                                        .text_size(okami_ui::typeface::text_px(9.0))
                                        .font_weight(FontWeight::BOLD)
                                        .child(format!("ATIVO · {}", prof.device)),
                                )
                            })
                            .when(prof.autoconnect, |el| {
                                el.child(self.badge_muted("Auto".into()))
                            }),
                    )
                    .child(
                        div()
                            .text_size(okami_ui::typeface::text_px(10.5))
                            .text_color(p.text_muted)
                            .child(format!("{method_lbl}  ·  {dns_lbl}")),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(self.tool_btn(
                        format!("nm-up-{}", prof.uuid),
                        "󰑐 Reconectar",
                        cx.listener(move |this, _, _, cx| {
                            let name = prof_for_up.clone();
                            this.busy_label = Some(format!("Reconectando {name}..."));
                            cx.notify();
                            cx.spawn(async move |this, cx| {
                                let res = cx
                                    .background_executor()
                                    .spawn(async move { reconnect_profile(&name) })
                                    .await;
                                let _ = this.update(cx, |view, cx| {
                                    view.busy_label = None;
                                    match res {
                                        Ok(m) => {
                                            view.show_toast(m, true, cx);
                                            view.refresh_data(ChoTab::Network, cx);
                                        }
                                        Err(e) => view.show_toast(e, false, cx),
                                    }
                                });
                            })
                            .detach();
                        }),
                    ))
                    .child(self.tool_btn(
                        format!("nm-edit-{}", prof.uuid),
                        "󰏫 Editar",
                        cx.listener(move |this, _, _, cx| {
                            this.open_net_editor(&prof_for_edit, cx);
                        }),
                    )),
            )
    }

    fn pipewire_controls(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;

        if !self.audio_loaded {
            return div()
                .text_size(okami_ui::typeface::text_px(12.0))
                .text_color(p.text_muted)
                .child("Consultando PipeWire e dispositivos de áudio...");
        }

        // 1. PipeWire Tools & Anti-Stutter Quantum Bar
        let cur_min_q = self.audio.min_quantum.as_str();
        let quantum_items: Vec<gpui::AnyElement> = [
            (32u32, "32 · Padrão"),
            (512u32, "512 · Estável"),
            (1024u32, "1024 · Anti-Stutter"),
        ]
        .into_iter()
        .map(|(val, label)| {
            let active = cur_min_q == val.to_string();
            okami_ui::widgets::segmented_item(format!("pw-minq-{val}"), label, active, &p.raw)
                .tab_index(0)
                .on_click(cx.listener(move |this, _, _, cx| {
                    match set_pipewire_min_quantum(val) {
                        Ok(m) => {
                            this.audio.min_quantum = val.to_string();
                            this.show_toast(m, true, cx);
                        }
                        Err(e) => this.show_toast(e, false, cx),
                    }
                }))
                .into_any_element()
        })
        .collect();
        let quantum_row = okami_ui::widgets::segmented_group(quantum_items, &p.raw);

        let pw_tools = div()
            .w_full()
            .py_2()
            .border_t_1()
            .border_color(p.border_subtle)
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(okami_ui::typeface::text_px(11.0))
                            .font_weight(FontWeight::BOLD)
                            .child("PipeWire"),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap(px(6.0))
                            .child(self.badge_muted(format!("{} Hz", self.audio.sample_rate)))
                            .child(self.badge_muted(format!("Quantum {}", self.audio.quantum)))
                            .child(self.badge_muted(format!("Min {}", self.audio.min_quantum))),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .flex_wrap()
                            .gap(px(6.0))
                            .child(self.tool_btn(
                                "audio-test-l",
                                "󰕾 Testar Esq",
                                cx.listener(|this, _, _, cx| match play_speaker_test(1) {
                                    Ok(m) => this.show_toast(m, true, cx),
                                    Err(e) => this.show_toast(e, false, cx),
                                }),
                            ))
                            .child(self.tool_btn(
                                "audio-test-r",
                                "󰕾 Testar Dir",
                                cx.listener(|this, _, _, cx| match play_speaker_test(2) {
                                    Ok(m) => this.show_toast(m, true, cx),
                                    Err(e) => this.show_toast(e, false, cx),
                                }),
                            ))
                            .child(self.tool_btn(
                                "audio-restart-pw",
                                "󰑐 Reiniciar PipeWire",
                                cx.listener(|this, _, _, cx| {
                                    this.busy_label = Some("Reiniciando PipeWire...".into());
                                    cx.notify();
                                    cx.spawn(async move |this, cx| {
                                        let res = cx
                                            .background_executor()
                                            .spawn(async move { restart_pipewire() })
                                            .await;
                                        cx.background_executor()
                                            .timer(Duration::from_millis(600))
                                            .await;
                                        let _ = this.update(cx, |view, cx| {
                                            view.busy_label = None;
                                            match res {
                                                Ok(m) => {
                                                    view.show_toast(m, true, cx);
                                                    view.refresh_data(ChoTab::Audio, cx);
                                                }
                                                Err(e) => view.show_toast(e, false, cx),
                                            }
                                        });
                                    })
                                    .detach();
                                }),
                            ))
                            .child(self.tool_btn(
                                "audio-diag",
                                "󰋼 Diagnóstico PipeWire",
                                cx.listener(|this, _, _, cx| {
                                    this.run_report_tool(
                                        "Coletando status PipeWire...",
                                        run_pipewire_diagnostics,
                                        cx,
                                    );
                                }),
                            )),
                    ),
            )
            .child(
                div()
                    .pt(px(4.0))
                    .border_t_1()
                    .border_color(p.border_subtle)
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .child(
                        div()
                            .text_size(okami_ui::typeface::text_px(10.5))
                            .text_color(p.text_muted)
                            .child("Buffer mínimo (reduz estalos/stutter sem alterar configs):"),
                    )
                    .child(quantum_row),
            );

        let mut cards_col = div().flex().flex_col().gap(px(8.0));
        for card in &self.audio.cards {
            if !card.profiles.is_empty() {
                cards_col = cards_col.child(self.render_audio_card_profiles(card, cx));
            }
        }
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(pw_tools)
            .child(cards_col)
    }
    fn adjust_stream(&mut self, id: u32, pct: u32, cx: &mut Context<Self>) {
        let value = pct.min(if self.board.get("Amplificação") == Some(1) {
            200
        } else {
            100
        });
        if let Some(st) = self.audio.streams.iter().find(|s| s.id == id) {
            if st.volume_pct == value {
                self.board.mixer.remove(&id);
            } else {
                self.board.mixer.insert(id, (st.app_name.clone(), value));
            }
            cx.notify();
        }
    }
    fn render_audio_stream_row(
        &self,
        st: &AudioStream,
        idx: usize,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let p = self.palette;
        let stream_id = st.id;
        let limit = if self.board.get("Amplificação") == Some(1) {
            200
        } else {
            100
        };
        let vol = self
            .board
            .mixer
            .get(&stream_id)
            .filter(|(name, _)| name == &st.app_name)
            .map_or(st.volume_pct, |(_, v)| *v)
            .min(limit);

        let mut sink_pills = div().flex().flex_wrap().items_center().gap(px(6.0));
        for sink in &self.audio.sinks {
            let current = sink.id == st.sink_id;
            let active = self
                .board
                .routes
                .get(&stream_id)
                .map_or(current, |(_, name)| name == &sink.name);
            let app = st.app_name.clone();
            let sink_name = sink.name.clone();
            let short_desc = truncate_chars(&sink.description, 26);
            sink_pills = sink_pills.child(
                div()
                    .id(format!("st-{idx}-mv-{}", sink.id))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if current {
                            this.board.routes.remove(&stream_id);
                        } else {
                            this.board
                                .routes
                                .insert(stream_id, (app.clone(), sink_name.clone()));
                        }
                        cx.notify();
                    }))
                    .tab_index(0)
                    .h(px(26.))
                    .px(px(9.0))
                    .rounded(px(p.raw.radius_sm))
                    .flex()
                    .items_center()
                    .gap(px(5.0))
                    .focus_visible(move |s| s.bg(p.selected).text_color(p.accent))
                    .cursor_pointer()
                    .border_1()
                    .border_color(if active { p.accent } else { p.border_subtle })
                    .bg(if active { p.selected } else { p.bg })
                    .text_color(if active { p.accent } else { p.text_muted })
                    .text_size(okami_ui::typeface::text_px(11.0))
                    .font_weight(if active {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::NORMAL
                    })
                    .when(!active, |el| {
                        el.hover(move |s| s.bg(p.hover).border_color(p.border))
                    })
                    .when(active, |el| {
                        el.child(div().size(px(5.5)).rounded_full().bg(p.accent))
                    })
                    .child(short_desc),
            );
        }

        div()
            .w_full()
            .py(px(10.0))
            .border_t_1()
            .border_color(p.raw.hairline)
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .text_size(okami_ui::typeface::text_px(12.5))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(p.text)
                                    .child(st.app_name.clone()),
                            )
                            .when(!st.media_name.is_empty(), |el| {
                                el.child(
                                    div()
                                        .text_size(okami_ui::typeface::text_px(11.0))
                                        .text_color(p.text_muted)
                                        .child(format!("· {}", truncate_chars(&st.media_name, 42))),
                                )
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .id(format!("st-{idx}-dn"))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        let next = vol.saturating_sub(10);
                                        this.adjust_stream(stream_id, next, cx);
                                    }))
                                    .tab_index(0)
                                    .h(px(26.))
                                    .px(px(8.0))
                                    .rounded(px(p.raw.radius_sm))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .focus_visible(move |s| s.bg(p.selected).text_color(p.accent))
                                    .cursor_pointer()
                                    .bg(p.bg)
                                    .border_1()
                                    .border_color(p.border_subtle)
                                    .hover(move |s| s.bg(p.hover).border_color(p.border))
                                    .text_size(okami_ui::typeface::text_px(11.0))
                                    .child("−10%"),
                            )
                            .child(
                                div()
                                    .min_w(px(38.0))
                                    .text_center()
                                    .text_size(okami_ui::typeface::text_px(11.5))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(if st.muted { p.text_muted } else { p.text })
                                    .child(format!("{vol}%")),
                            )
                            .child(
                                div()
                                    .id(format!("st-{idx}-up"))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        let next = (vol + 10).min(limit);
                                        this.adjust_stream(stream_id, next, cx);
                                    }))
                                    .tab_index(0)
                                    .h(px(26.))
                                    .px(px(8.0))
                                    .rounded(px(p.raw.radius_sm))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .focus_visible(move |s| s.bg(p.selected).text_color(p.accent))
                                    .cursor_pointer()
                                    .bg(p.bg)
                                    .border_1()
                                    .border_color(p.border_subtle)
                                    .hover(move |s| s.bg(p.hover).border_color(p.border))
                                    .text_size(okami_ui::typeface::text_px(11.0))
                                    .child("+10%"),
                            )
                            .child(
                                div()
                                    .id(format!("st-{idx}-mute"))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        match toggle_stream_mute(stream_id) {
                                            Ok(()) => {
                                                if let Some(s) = this
                                                    .audio
                                                    .streams
                                                    .iter_mut()
                                                    .find(|s| s.id == stream_id)
                                                {
                                                    s.muted = !s.muted;
                                                }
                                                cx.notify();
                                            }
                                            Err(_) => this.refresh_data(ChoTab::Audio, cx),
                                        }
                                    }))
                                    .tab_index(0)
                                    .h(px(26.))
                                    .min_w(px(28.))
                                    .px(px(8.0))
                                    .rounded(px(p.raw.radius_sm))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .focus_visible(move |s| s.bg(p.selected).text_color(p.accent))
                                    .cursor_pointer()
                                    .border_1()
                                    .border_color(if st.muted { p.danger } else { p.border_subtle })
                                    .bg(if st.muted { p.danger_bg } else { p.bg })
                                    .text_color(if st.muted { p.danger } else { p.text })
                                    .text_size(okami_ui::typeface::text_px(11.5))
                                    .hover(move |s| s.bg(p.hover))
                                    .child(if st.muted { "󰝟 Mudo" } else { "󰕾" }),
                            ),
                    ),
            )
            .when_some(self.meters.get(&(stream_id, st.sink_id)), |d, m| {
                let mut signal = div().flex().items_center().h(px(12.)).w_full();
                for i in 0..40 {
                    signal = signal.child(
                        div()
                            .flex_1()
                            .h(px(crate::meter::height(
                                self.board.get("Estilo").unwrap_or(0) as usize,
                                i,
                            )
                            .min(12.)))
                            .when(self.board.get("Estilo").unwrap_or(0) as usize > 1, |d| {
                                d.mr(px(2.))
                            })
                            .bg(if i * 100 < m.level as usize * 40 {
                                p.accent
                            } else {
                                p.bar_track
                            }),
                    );
                }
                d.child(signal)
            })
            .child({
                let mut bar = div()
                    .flex()
                    .items_center()
                    .w_full()
                    .h(px(18.))
                    .cursor_pointer();
                let mut track = div()
                    .flex()
                    .w_full()
                    .h(px(6.))
                    .rounded_full()
                    .overflow_hidden()
                    .bg(p.bar_track);
                for n in 0..=limit / 5 {
                    let value = n * 5;
                    track = track.child(
                        div()
                            .id(format!("stream-{stream_id}-{n}"))
                            .flex_1()
                            .h_full()
                            .cursor_pointer()
                            .bg(if vol == 0 || value > vol {
                                p.bar_track
                            } else if st.muted {
                                p.text_muted
                            } else if value > 100 {
                                p.danger
                            } else {
                                p.bar_fill
                            })
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, _, cx| {
                                    this.adjust_stream(stream_id, value, cx)
                                }),
                            )
                            .on_mouse_move(cx.listener(
                                move |this, e: &gpui::MouseMoveEvent, _, cx| {
                                    if e.pressed_button == Some(MouseButton::Left) {
                                        this.adjust_stream(stream_id, value, cx);
                                    }
                                },
                            )),
                    );
                }
                bar = bar.child(track);
                bar
            })
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(6.0))
                    .child(
                        div()
                            .text_size(okami_ui::typeface::text_px(11.0))
                            .text_color(p.text_muted)
                            .child("Saída:"),
                    )
                    .child(sink_pills),
            )
    }

    fn render_audio_card_profiles(
        &self,
        card: &AudioCard,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let p = self.palette;
        let expanded = self.expanded_audio_cards.contains(&card.id);
        let active_desc = card
            .profiles
            .iter()
            .find(|(k, _)| *k == card.active_profile)
            .map(|(_, d)| d.clone())
            .unwrap_or_else(|| card.active_profile.clone());
        let hidden_count = card.profiles.len();
        let card_id = card.id;

        let mut list = div().flex().flex_col().gap(px(4.0));
        if expanded {
            for (p_idx, (pkey, pdesc)) in card.profiles.iter().enumerate() {
                let active = *pkey == card.active_profile;
                let cname = card.name.clone();
                let key_clone = pkey.clone();
                let hint = if pkey == "off" {
                    "Desativa esta placa"
                } else if pkey == "pro-audio" {
                    "Canais individuais para produção de áudio"
                } else if pkey.contains("input:") && pkey.contains("output:") {
                    "Duplex · reproduz e grava ao mesmo tempo"
                } else if pkey.contains("input:") {
                    "Entrada · captura microfone ou linha"
                } else if pkey.contains("hdmi") {
                    "Saída digital para monitor ou TV"
                } else {
                    "Saída · reproduz áudio neste dispositivo"
                };
                list = list.child(
                    div()
                        .id(format!("card-{}-p{p_idx}", card.id))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            match set_card_profile(&cname, &key_clone) {
                                Ok(()) => {
                                    this.expanded_audio_cards.remove(&card_id);
                                    this.show_toast("✓ Perfil da placa atualizado", true, cx);
                                    this.refresh_data(ChoTab::Audio, cx);
                                }
                                Err(e) => this.show_toast(e, false, cx),
                            }
                        }))
                        .tab_index(0)
                        .min_h(px(36.))
                        .px(px(10.0))
                        .py(px(6.0))
                        .rounded(px(p.raw.radius_sm))
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .focus_visible(move |s| s.bg(p.selected).text_color(p.accent))
                        .cursor_pointer()
                        .border_1()
                        .border_color(if active { p.accent } else { p.border_subtle })
                        .bg(if active { p.selected } else { p.bg })
                        .hover(move |s| s.bg(p.hover))
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(if active { p.accent } else { p.text_muted })
                                .child(if active { "●" } else { "○" }),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .child(
                                    div()
                                        .text_size(okami_ui::typeface::text_px(11.5))
                                        .font_weight(if active {
                                            FontWeight::SEMIBOLD
                                        } else {
                                            FontWeight::NORMAL
                                        })
                                        .text_color(if active { p.accent } else { p.text })
                                        .child(pdesc.clone()),
                                )
                                .child(
                                    div()
                                        .text_size(px(10.5))
                                        .text_color(p.text_muted)
                                        .child(hint),
                                ),
                        ),
                );
            }
        }

        div()
            .w_full()
            .py(px(8.0))
            .border_t_1()
            .border_color(p.raw.hairline)
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.0))
                                    .child(
                                        div()
                                            .text_size(okami_ui::typeface::text_px(12.0))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(p.text)
                                            .child(card.description.clone()),
                                    )
                                    .child(self.badge_muted(format!("#{}", card.id))),
                            )
                            .child(
                                div()
                                    .text_size(okami_ui::typeface::text_px(11.0))
                                    .text_color(p.text_muted)
                                    .child(active_desc),
                            ),
                    )
                    .child(
                        div()
                            .id(format!("card-{card_id}-toggle-adv"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if this.expanded_audio_cards.contains(&card_id) {
                                    this.expanded_audio_cards.remove(&card_id);
                                } else {
                                    this.expanded_audio_cards.insert(card_id);
                                }
                                cx.notify();
                            }))
                            .tab_index(0)
                            .h(px(28.))
                            .px(px(10.0))
                            .rounded(px(p.raw.radius_sm))
                            .flex()
                            .items_center()
                            .justify_center()
                            .focus_visible(move |s| s.bg(p.selected).text_color(p.accent))
                            .cursor_pointer()
                            .border_1()
                            .border_color(p.border_subtle)
                            .bg(p.bg)
                            .hover(move |s| s.bg(p.hover).border_color(p.border))
                            .text_size(okami_ui::typeface::text_px(11.0))
                            .text_color(p.text)
                            .child(if expanded {
                                "Fechar ▴".to_string()
                            } else {
                                format!("Alterar ({hidden_count}) ▾")
                            }),
                    ),
            )
            .when(expanded, |d| d.child(list))
    }

    fn monitor_controls(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;

        if !self.monitors_loaded {
            return div()
                .text_size(okami_ui::typeface::text_px(12.0))
                .text_color(p.text_muted)
                .child("Consultando monitores via Hyprland...");
        }

        let mut root = div().flex().flex_col().gap(px(14.0));

        // 10-Second Auto-Revert Safety Banner!
        if let Some(pending) = &self.pending_revert {
            root = root.child(
                div()
                    .w_full()
                    .p(px(12.0))
                    .bg(p.danger_bg)
                    .border_1()
                    .border_color(p.warn)
                    .flex().flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap(px(12.0))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .text_size(okami_ui::typeface::text_px(12.0))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(p.warn)
                                    .child(format!(
                                        "⚠ Manter nova configuração de {}?",
                                        pending.monitor_name
                                    )),
                            )
                            .child(
                                div()
                                    .text_size(okami_ui::typeface::text_px(11.0))
                                    .text_color(p.text)
                                    .child(format!(
                                        "Revertendo automaticamente para a configuração anterior em {}s...",
                                        pending.seconds_left
                                    )),
                            ),
                    )
                    .child(
                        div()
                            .flex().flex_wrap()
                            .items_center()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .id("btn-disp-revert-now")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.revert_display_now(cx);
                                    }))
                                    .tab_index(0).min_h(px(40.)).min_w(px(40.)).focus_visible(move |s|s.bg(p.selected).text_color(p.accent)).cursor_pointer()
                                    .px(px(10.0))
                                    .py(px(6.0))
                                    .border_1()
                                    .border_color(p.border)
                                    .bg(p.bg)
                                    .hover(move |s| s.bg(p.hover))
                                    .text_size(okami_ui::typeface::text_px(11.0))
                                    .child("↩ Reverter agora"),
                            )
                            .child(
                                div()
                                    .id("btn-disp-keep")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.confirm_display_change(cx);
                                    }))
                                    .tab_index(0).min_h(px(40.)).min_w(px(40.)).focus_visible(move |s|s.bg(p.selected).text_color(p.accent)).cursor_pointer()
                                    .px(px(10.0))
                                    .py(px(6.0))
                                    .bg(p.accent)
                                    .text_color(p.accent_fg)
                                    .text_size(okami_ui::typeface::text_px(11.0))
                                    .font_weight(FontWeight::BOLD)
                                    .child("✓ Manter"),
                            ),
                    ),
            );
        }

        // Top Tools Bar (2-row Manga layout, matches Rede & Áudio with zero clipping)
        root = root.child(
            div()
                .w_full()
                .py_2().border_t_1().border_color(p.border_subtle).flex()
                .flex_col()
                .gap(px(8.0))
                .child(
                    div()
                        .flex().flex_wrap()
                        .items_center()
                        .justify_between()
                        .gap(px(8.0))
                        .child(
                            div()
                                .text_size(okami_ui::typeface::text_px(11.0))
                                .font_weight(FontWeight::BOLD)
                                .child("󰒓 FERRAMENTAS DE TELA & SEGURANÇA"),
                        )
                        .child(
                            div()
                                .text_size(okami_ui::typeface::text_px(10.0))
                                .text_color(p.ok)
                                .child("✓ Reversão automática em 10s se não confirmada"),
                        ),
                )
                .child(
                    div()
                        .flex().flex_wrap()
                        .flex_wrap()
                        .items_center()
                        .gap(px(6.0))
                        .child(self.tool_btn(
                            "disp-tool-drm",
                            "󰋼 Diagnóstico DRM",
                            cx.listener(|this, _, _, cx| {
                                this.run_report_tool(
                                    "Inspecionando conectores DRM...",
                                    run_display_diagnostics,
                                    cx,
                                );
                            }),
                        ))
                        .child(self.tool_btn(
                            "disp-tool-save-boot",
                            "󰆓 Salvar para próximos boots",
                            cx.listener(|this, _, _, cx| {
                                if this.pending_revert.is_some() {
                                    this.show_toast(
                                        "Clique primeiro em 'Manter' para confirmar antes de salvar no boot",
                                        false,
                                        cx,
                                    );
                                    return;
                                }
                                match save_monitors_for_boot(&this.monitors) {
                                    Ok(m) => {
                                        this.monitor_boot_saved = true;
                                        this.show_toast(m, true, cx);
                                    }
                                    Err(e) => this.show_toast(e, false, cx),
                                }
                            }),
                        ))
                        .when(self.monitor_boot_saved, |el| {
                            el.child(self.tool_btn(
                                "disp-tool-clear-boot",
                                "󰑐 Remover override do boot",
                                cx.listener(|this, _, _, cx| match clear_monitor_override() {
                                    Ok(m) => {
                                        this.monitor_boot_saved = false;
                                        this.cancel_guard(); this.pending_revert = None;
                                        this.revert_gen = this.revert_gen.wrapping_add(1);
                                        this.show_toast(m, true, cx);
                                        this.refresh_data(ChoTab::Display, cx);
                                    }
                                    Err(e) => this.show_toast(e, false, cx),
                                }),
                            ))
                        })
                        .child(self.tool_btn(
                            "disp-tool-reload",
                            "󰑐 Restaurar hyprland.lua",
                            cx.listener(|this, _, _, cx| {
                                let _ = okami_core::wm::default_backend().reload_config();
                                this.cancel_guard(); this.pending_revert = None;
                                this.revert_gen = this.revert_gen.wrapping_add(1);
                                this.show_toast(
                                    "✓ Config de monitor recarregada do hyprland.lua",
                                    true,
                                    cx,
                                );
                                this.refresh_data(ChoTab::Display, cx);
                            }),
                        )),
                ),
        );

        for mon in &self.monitors {
            root = root.child(self.render_monitor_card(mon, cx));
        }

        root
    }
    fn symbols(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        let mut icons = div().flex().flex_wrap().gap_2();
        for key in AppId::ALL.into_iter().map(|app| app.key()).chain([
            "folder",
            "file",
            "ext.pdf",
            "ext.rs",
            "ext.png",
            "notification",
        ]) {
            let glyph = okami_ui::icons::glyph(key, "·");
            icons = icons.child(
                div()
                    .id(format!("glyph-{key}"))
                    .tab_index(0)
                    .min_h(px(40.))
                    .min_w(px(40.))
                    .focus_visible(move |s| s.bg(p.selected).text_color(p.accent))
                    .cursor_pointer()
                    .rounded_md()
                    .bg(p.surface)
                    .px_2()
                    .py_1()
                    .child(format!("{glyph}  {key}"))
                    .on_click(cx.listener(move |this, ev: &gpui::ClickEvent, _, cx| {
                        let symbol = if ev.modifiers().shift {
                            cx.read_from_clipboard()
                                .and_then(|v| v.text())
                                .unwrap_or_default()
                        } else {
                            match okami_ui::icons::glyph(key, "").as_str() {
                                "" => "◆",
                                "◆" => "○",
                                "○" => "✦",
                                _ => "",
                            }
                            .to_string()
                        };
                        match okami_ui::icons::set(key, symbol.trim()) {
                            Ok(()) => cx.notify(),
                            Err(e) => this.show_toast(e, false, cx),
                        }
                    })),
            );
        }
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child("Clique para alternar ou Shift + clique para colar um símbolo.")
            .child(icons)
    }
    fn render_monitor_card(&self, mon: &MonitorInfo, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        let expanded = self.expanded_monitors.contains(&mon.name);
        let mon_name_toggle = mon.name.clone();

        let mut modes_wrap = div().flex().flex_col().gap(px(6.0));
        let mut resolutions: Vec<((u32, u32), gpui::Div)> = Vec::new();
        for (m_idx, mode) in mon.available_modes.iter().enumerate() {
            let clean = mode.trim_end_matches("Hz");
            let Some((w, h)) = clean
                .split('@')
                .next()
                .and_then(|m| m.split_once('x'))
                .and_then(|(w, h)| Some((w.parse::<u32>().ok()?, h.parse::<u32>().ok()?)))
            else {
                continue;
            };
            if w as f32 / mon.scale < 640. || h as f32 / mon.scale < 420. {
                continue;
            }
            let different = w as u64 * mon.height as u64 != h as u64 * mon.width as u64;
            let is_cur = mode_matches(clean, mon.width, mon.height, mon.refresh);
            let mon_c = mon.clone();
            let mode_c = clean.to_string();

            let idx = resolutions
                .iter()
                .position(|r| r.0 == (w, h))
                .unwrap_or_else(|| {
                    resolutions.push((
                        (w, h),
                        div().flex().flex_wrap().gap(px(6.0)).items_center().child(
                            div()
                                .w(px(124.))
                                .text_size(px(12.5))
                                .font_weight(if w == mon.width && h == mon.height {
                                    FontWeight::SEMIBOLD
                                } else {
                                    FontWeight::NORMAL
                                })
                                .text_color(if different { p.warn } else { p.text })
                                .child(format!("{w} × {h}{}", if different { " *" } else { "" })),
                        ),
                    ));
                    resolutions.len() - 1
                });
            let row = &mut resolutions[idx].1;
            *row = std::mem::replace(row, div()).child(
                div()
                    .id(format!("mon-{}-mode-{m_idx}", mon.name))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.apply_display_change_safely(
                            &mon_c,
                            &mode_c,
                            mon_c.scale,
                            mon_c.transform,
                            cx,
                        );
                    }))
                    .tab_index(0)
                    .h(px(28.))
                    .px(px(10.0))
                    .rounded(px(p.raw.radius_sm))
                    .flex()
                    .items_center()
                    .justify_center()
                    .focus_visible(move |s| s.bg(p.selected).text_color(p.accent))
                    .cursor_pointer()
                    .border_1()
                    .border_color(if is_cur { p.accent } else { p.border_subtle })
                    .bg(if is_cur { p.selected } else { p.surface })
                    .text_color(if is_cur { p.accent } else { p.text })
                    .text_size(okami_ui::typeface::text_px(11.0))
                    .font_weight(if is_cur {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::NORMAL
                    })
                    .when(!is_cur, |el| {
                        el.hover(move |s| s.bg(p.hover).border_color(p.border))
                    })
                    .child(format!(
                        "{} Hz",
                        clean.split_once('@').map_or(clean, |(_, hz)| hz)
                    )),
            );
        }
        let total_res = resolutions.len();
        let other_res = total_res.saturating_sub(1);
        for ((w, h), row) in resolutions {
            if expanded || (w == mon.width && h == mon.height) {
                modes_wrap = modes_wrap.child(row);
            }
        }
        if other_res > 0 {
            modes_wrap = modes_wrap.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .pt(px(4.0))
                    .child(
                        div()
                            .id(format!("mon-{}-toggle-res", mon.name))
                            .tab_index(0)
                            .h(px(28.))
                            .px(px(10.0))
                            .rounded(px(p.raw.radius_sm))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .border_1()
                            .border_color(p.border_subtle)
                            .bg(p.surface)
                            .hover(move |s| s.bg(p.hover).border_color(p.border))
                            .text_size(px(11.0))
                            .text_color(p.text)
                            .child(if expanded {
                                "Recolher resoluções ▴".to_string()
                            } else {
                                format!("Outras resoluções ({other_res}) ▾")
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if this.expanded_monitors.contains(&mon_name_toggle) {
                                    this.expanded_monitors.remove(&mon_name_toggle);
                                } else {
                                    this.expanded_monitors.insert(mon_name_toggle.clone());
                                }
                                cx.notify();
                            })),
                    )
                    .when(expanded, |d| {
                        d.child(
                            div()
                                .text_color(p.text_muted)
                                .text_size(px(11.))
                                .child("* Proporção diferente da atual"),
                        )
                    }),
            );
        }
        // Scale pills
        let mut scale_row = div().flex().flex_wrap().gap(px(6.0));
        for sc in [1.0f32, 1.25, 1.5, 2.0] {
            if mon.width as f32 / sc < 640. || mon.height as f32 / sc < 420. {
                continue;
            }
            let active = (mon.scale - sc).abs() < 0.03;
            let mon_c = mon.clone();
            scale_row = scale_row.child(
                div()
                    .id(format!("mon-{}-sc-{:.0}", mon.name, sc * 100.0))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let cur_mode = mon_c.current_mode_str();
                        this.apply_display_change_safely(
                            &mon_c,
                            &cur_mode,
                            sc,
                            mon_c.transform,
                            cx,
                        );
                    }))
                    .tab_index(0)
                    .h(px(28.))
                    .px(px(10.0))
                    .rounded(px(p.raw.radius_sm))
                    .flex()
                    .items_center()
                    .justify_center()
                    .focus_visible(move |s| s.bg(p.selected).text_color(p.accent))
                    .cursor_pointer()
                    .border_1()
                    .border_color(if active { p.accent } else { p.border_subtle })
                    .bg(if active { p.selected } else { p.surface })
                    .text_color(if active { p.accent } else { p.text })
                    .text_size(okami_ui::typeface::text_px(11.0))
                    .font_weight(if active {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::NORMAL
                    })
                    .when(!active, |el| {
                        el.hover(move |s| s.bg(p.hover).border_color(p.border))
                    })
                    .child(format!("{sc:.2}×")),
            );
        }

        // Transform / Rotation pills
        let mut rot_row = div().flex().flex_wrap().gap(px(6.0));
        for (tr, lbl) in [(0u8, "0° Normal"), (1, "90°"), (2, "180°"), (3, "270°")] {
            let active = mon.transform == tr;
            let mon_c = mon.clone();
            rot_row = rot_row.child(
                div()
                    .id(format!("mon-{}-rot-{tr}", mon.name))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let cur_mode = mon_c.current_mode_str();
                        this.apply_display_change_safely(&mon_c, &cur_mode, mon_c.scale, tr, cx);
                    }))
                    .tab_index(0)
                    .h(px(28.))
                    .px(px(10.0))
                    .rounded(px(p.raw.radius_sm))
                    .flex()
                    .items_center()
                    .justify_center()
                    .focus_visible(move |s| s.bg(p.selected).text_color(p.accent))
                    .cursor_pointer()
                    .border_1()
                    .border_color(if active { p.accent } else { p.border_subtle })
                    .bg(if active { p.selected } else { p.surface })
                    .text_color(if active { p.accent } else { p.text })
                    .text_size(okami_ui::typeface::text_px(11.0))
                    .font_weight(if active {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::NORMAL
                    })
                    .when(!active, |el| {
                        el.hover(move |s| s.bg(p.hover).border_color(p.border))
                    })
                    .child(lbl),
            );
        }

        div()
            .w_full()
            .rounded_md()
            .border_color(p.border)
            .bg(p.bg)
            .flex()
            .flex_col()
            .child(
                div()
                    .px(px(12.0))
                    .py(px(10.0))
                    .bg(p.surface)
                    .rounded_md()
                    .border_color(p.border_subtle)
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .text_size(okami_ui::typeface::text_px(15.0))
                                    .child("󰍹"),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .child(
                                        div()
                                            .text_size(okami_ui::typeface::text_px(13.0))
                                            .font_weight(FontWeight::BOLD)
                                            .child(mon.name.clone()),
                                    )
                                    .child(
                                        div()
                                            .text_size(okami_ui::typeface::text_px(10.5))
                                            .text_color(p.text_muted)
                                            .child(mon.description.clone()),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(self.badge_muted(format!(
                                "{}×{} @ {:.2} Hz",
                                mon.width, mon.height, mon.refresh
                            )))
                            .child(self.badge_muted(format!("{:.2}×", mon.scale))),
                    ),
            )
            .gap_2()
            .child("Resolução e frequência")
            .child(modes_wrap)
            .child("Escala")
            .child(scale_row)
            .child("Orientação")
            .child(rot_row)
    }
    fn services_panel(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        let mut svc_col = div().flex().flex_col().gap(px(6.0));
        if !self.services_loaded {
            svc_col = svc_col.child(
                div()
                    .text_size(okami_ui::typeface::text_px(12.0))
                    .text_color(p.text_muted)
                    .child("Verificando serviços da sessão..."),
            );
        } else {
            for svc in &self.services {
                let sid = svc.id;
                let slabel = svc.label;
                svc_col = svc_col.child(
                    div()
                        .w_full()
                        .px(px(12.0))
                        .py(px(9.0))
                        .border_1()
                        .border_color(if svc.running { p.border_subtle } else { p.warn })
                        .bg(p.bg)
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(10.0))
                        .child(
                            div()
                                .flex()
                                .flex_1()
                                .min_w_0()
                                .flex_col()
                                .gap(px(2.0))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(8.0))
                                        .child(
                                            div()
                                                .text_size(okami_ui::typeface::text_px(12.0))
                                                .font_weight(FontWeight::BOLD)
                                                .child(svc.label),
                                        )
                                        .child(
                                            div()
                                                .px(px(6.0))
                                                .py(px(1.0))
                                                .border_1()
                                                .border_color(if svc.running {
                                                    p.ok
                                                } else {
                                                    p.danger
                                                })
                                                .bg(if svc.running { p.bg } else { p.danger_bg })
                                                .text_color(if svc.running {
                                                    p.ok
                                                } else {
                                                    p.danger
                                                })
                                                .text_size(okami_ui::typeface::text_px(9.5))
                                                .font_weight(FontWeight::BOLD)
                                                .child(if svc.running {
                                                    "ATIVO"
                                                } else {
                                                    "PARADO"
                                                }),
                                        ),
                                )
                                .child(
                                    div()
                                        .text_size(okami_ui::typeface::text_px(10.5))
                                        .text_color(p.text_muted)
                                        .child(svc.description),
                                ),
                        )
                        .child(self.tool_btn(
                            format!("sys-svc-{sid}"),
                            "󰑐 Reiniciar agora",
                            cx.listener(move |this, _, _, cx| {
                                this.busy_label = Some(format!("Reiniciando {slabel}..."));
                                cx.notify();
                                cx.spawn(async move |this, cx| {
                                    let res = cx
                                        .background_executor()
                                        .spawn(async move { restart_session_service(sid) })
                                        .await;
                                    cx.background_executor()
                                        .timer(Duration::from_millis(350))
                                        .await;
                                    let _ = this.update(cx, |view, cx| {
                                        view.busy_label = None;
                                        match res {
                                            Ok(m) => {
                                                view.show_toast(m, true, cx);
                                                view.refresh_data(ChoTab::System, cx);
                                            }
                                            Err(e) => view.show_toast(e, false, cx),
                                        }
                                    });
                                })
                                .detach();
                            }),
                        )),
                );
            }
        }
        svc_col
    }
    fn packages_panel(&self, q: &str, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        let matches = self
            .packages
            .iter()
            .filter(|pkg| (self.category == 0 || pkg.kind == self.category) && pkg.matches(q));
        let bytes = matches.clone().map(|p| p.mib).sum::<f64>();
        let total = matches.clone().count();
        let pages = total.div_ceil(8).max(1);
        let page = self.package_page.min(pages - 1);
        let filter_items: Vec<gpui::AnyElement> =
            ["Todos", "Explícitos", "Dependências", "Órfãos"]
                .iter()
                .enumerate()
                .map(|(i, label)| {
                    okami_ui::widgets::segmented_item(
                        format!("cat{i}"),
                        *label,
                        self.category == i,
                        &p.raw,
                    )
                    .tab_index(0)
                    .on_click(cx.listener(move |v, _, _, cx| {
                        v.category = i;
                        v.package_page = 0;
                        cx.notify();
                    }))
                    .into_any_element()
                })
                .collect();
        let filters = okami_ui::widgets::segmented_group(filter_items, &p.raw);

        let pager = div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_2()
            .py(px(4.0))
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(p.text_muted)
                    .child(format!("{bytes:.1} MiB · {total} pacotes")),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .when(page > 0, |d| {
                        d.child(self.tool_btn(
                            "prev-page",
                            "‹ Anterior",
                            cx.listener(move |this, _, _, cx| {
                                this.package_page = page - 1;
                                cx.notify();
                            }),
                        ))
                    })
                    .child(
                        div()
                            .px_2()
                            .text_size(px(12.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.text)
                            .child(format!("{} / {pages}", page + 1)),
                    )
                    .when(page + 1 < pages, |d| {
                        d.child(self.tool_btn(
                            "next-page",
                            "Próxima ›",
                            cx.listener(move |this, _, _, cx| {
                                this.package_page = page + 1;
                                cx.notify();
                            }),
                        ))
                    }),
            );

        let mut list = div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(filters)
            .child(pager);
        if self.packages.is_empty() {
            list = list.child("Aguardando o Pacman ou gerenciador indisponível.")
        }
        for (idx, pkg) in matches.skip(page * 8).take(8).enumerate() {
            let (name, description, metadata) = (&pkg.name, &pkg.desc, &pkg.meta);
            let package = name.clone();
            let toggle = package.clone();
            let open = self.package_detail == *name;
            list = list.child(
                div()
                    .flex()
                    .flex_col()
                    .py_2()
                    .gap_2()
                    .border_b_1()
                    .border_color(p.border_subtle)
                    .child(
                        div()
                            .id(("package", idx))
                            .tab_index(0)
                            .min_h(px(40.))
                            .min_w(px(40.))
                            .focus_visible(move |s| s.bg(p.selected).text_color(p.accent))
                            .cursor_pointer()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .flex_1()
                                    .child(div().font_weight(FontWeight::BOLD).child(name.clone()))
                                    .child(
                                        div()
                                            .text_size(px(13.))
                                            .text_color(p.text_muted)
                                            .child(description.clone()),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(12.))
                                            .text_color(if pkg.blocked {
                                                p.warn
                                            } else {
                                                p.text_muted
                                            })
                                            .child(format!("{} · {}", pkg.size, pkg.risk)),
                                    ),
                            )
                            .child(if open { "▴" } else { "▾" })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.package_detail =
                                    if open { String::new() } else { toggle.clone() };
                                cx.notify();
                            })),
                    )
                    .when(open, |d| {
                        d.child(div().text_size(px(12.)).child(metadata.clone()))
                            .when(!pkg.blocked, |d| {
                                d.child(
                                    div()
                                        .id(("remove-package", idx))
                                        .tab_index(0)
                                        .min_h(px(40.))
                                        .min_w(px(40.))
                                        .focus_visible(move |s| {
                                            s.bg(p.selected).text_color(p.accent)
                                        })
                                        .cursor_pointer()
                                        .text_color(p.danger)
                                        .child("Revisar desinstalação no terminal…")
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            if let Err(e) =
                                                crate::packages::confirm_remove(&package)
                                            {
                                                this.show_toast(e, false, cx);
                                            }
                                        })),
                                )
                            })
                    }),
            );
        }
        list
    }
    // =========================================================================
    // OVERLAYS: TOOL REPORT MODAL & SAFE NETWORK PROFILE EDITOR
    // =========================================================================

    fn render_report_modal(&self, report: &ToolReport, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        let copy_payload = report.output.clone();

        let mut pills = div().flex().flex_wrap().gap(px(6.0));
        for (k, v) in &report.summary_pills {
            pills = pills.child(
                div()
                    .px(px(8.0))
                    .py(px(4.0))
                    .bg(p.surface)
                    .border_1()
                    .border_color(p.border_subtle)
                    .flex()
                    .items_center()
                    .gap(px(5.0))
                    .child(
                        div()
                            .text_size(okami_ui::typeface::text_px(9.5))
                            .font_weight(FontWeight::BOLD)
                            .text_color(p.text_muted)
                            .child(k.clone()),
                    )
                    .child(
                        div()
                            .text_size(okami_ui::typeface::text_px(11.0))
                            .font_weight(FontWeight::BOLD)
                            .child(v.clone()),
                    ),
            );
        }

        div()
            .id("modal-report-backdrop")
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    this.report_modal = None;
                    window.focus(&this.focus_handle, cx);
                    cx.notify();
                }),
            )
            .absolute()
            .inset_0()
            .bg(gpui::rgba(0x14141466))
            .flex()
            .items_center()
            .justify_center()
            .p(px(24.0))
            .child(
                div()
                    .id("modal-report-card")
                    .occlude()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, window, cx| {
                            window.focus(&this.focus_handle, cx);
                            cx.stop_propagation();
                        }),
                    )
                    .w(px(740.0))
                    .max_h(px(540.0))
                    .overflow_hidden()
                    .bg(p.bg)
                    .border_1()
                    .border_color(p.border)
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .flex_shrink_0()
                            .px(px(14.0))
                            .py(px(11.0))
                            .bg(p.surface)
                            .border_b_1()
                            .border_color(p.border_subtle)
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.0))
                                    .child(
                                        div()
                                            .text_size(okami_ui::typeface::text_px(13.0))
                                            .font_weight(FontWeight::BOLD)
                                            .child(report.title.clone()),
                                    )
                                    .child(
                                        div()
                                            .text_size(okami_ui::typeface::text_px(10.5))
                                            .text_color(p.text_muted)
                                            .child(report.subtitle.clone()),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(
                                        div()
                                            .px(px(8.0))
                                            .py(px(3.0))
                                            .bg(if report.ok { p.bg } else { p.danger_bg })
                                            .border_1()
                                            .border_color(if report.ok { p.ok } else { p.danger })
                                            .text_color(if report.ok { p.ok } else { p.danger })
                                            .text_size(okami_ui::typeface::text_px(10.0))
                                            .font_weight(FontWeight::BOLD)
                                            .child(if report.ok {
                                                "✓ Concluído"
                                            } else {
                                                "⚠ Atenção"
                                            }),
                                    )
                                    .child(
                                        div()
                                            .id("modal-close-report-x")
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.report_modal = None;
                                                window.focus(&this.focus_handle, cx);
                                                cx.notify();
                                            }))
                                            .tab_index(0)
                                            .min_h(px(40.))
                                            .min_w(px(40.))
                                            .focus_visible(move |s| {
                                                s.bg(p.selected).text_color(p.accent)
                                            })
                                            .cursor_pointer()
                                            .px(px(8.0))
                                            .py(px(3.0))
                                            .border_1()
                                            .border_color(p.border_subtle)
                                            .bg(p.bg)
                                            .hover(move |s| {
                                                s.bg(p.hover)
                                                    .border_color(p.border)
                                                    .text_color(p.text)
                                            })
                                            .text_size(okami_ui::typeface::text_px(11.0))
                                            .text_color(p.text_muted)
                                            .child("✕"),
                                    ),
                            ),
                    )
                    .when(!report.summary_pills.is_empty(), |el| {
                        el.child(
                            div()
                                .flex_shrink_0()
                                .px(px(14.0))
                                .py(px(9.0))
                                .border_b_1()
                                .border_color(p.border_subtle)
                                .child(pills),
                        )
                    })
                    .child(
                        div()
                            .id("report-output-scroll")
                            .track_scroll(&self.report_scroll)
                            .w_full()
                            .h(px(300.0))
                            .overflow_y_scroll()
                            .p(px(14.0))
                            .bg(p.surface_alt)
                            .text_size(okami_ui::typeface::text_px(11.0))
                            .child(report.output.clone()),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .px(px(14.0))
                            .py(px(10.0))
                            .border_t_1()
                            .border_color(p.border_subtle)
                            .flex()
                            .items_center()
                            .justify_end()
                            .gap(px(8.0))
                            .child(self.tool_btn(
                                "modal-copy-report",
                                "󰆏 Copiar relatório",
                                cx.listener(move |this, _, _, cx| {
                                    if copy_to_clipboard(&copy_payload) {
                                        this.show_toast(
                                            "✓ Relatório copiado para a área de transferência",
                                            true,
                                            cx,
                                        );
                                    } else {
                                        this.show_toast("Falha ao copiar com wl-copy", false, cx);
                                    }
                                }),
                            ))
                            .child(
                                div()
                                    .id("modal-close-report")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.report_modal = None;
                                        window.focus(&this.focus_handle, cx);
                                        cx.notify();
                                    }))
                                    .tab_index(0)
                                    .min_h(px(40.))
                                    .min_w(px(40.))
                                    .focus_visible(move |s| s.bg(p.selected).text_color(p.accent))
                                    .cursor_pointer()
                                    .px(px(12.0))
                                    .py(px(5.0))
                                    .bg(p.accent)
                                    .text_color(p.accent_fg)
                                    .text_size(okami_ui::typeface::text_px(11.0))
                                    .font_weight(FontWeight::BOLD)
                                    .child("Fechar (Esc)"),
                            ),
                    ),
            )
    }

    fn profile_fields(&self, ed: &NetProfileEditor, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        let is_manual = ed.ipv4_method == "manual";

        div()
            .w_full()
            .flex()
            .flex_col()
            .child(
                div()
                    .px(px(14.0))
                    .py(px(11.0))
                    .bg(p.surface)
                    .border_b_1()
                    .border_color(p.border_subtle)
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .text_size(okami_ui::typeface::text_px(13.0))
                                    .font_weight(FontWeight::BOLD)
                                    .child(format!("Editar perfil · {}", ed.profile_name)),
                            )
                            .child(
                                div()
                                    .text_size(okami_ui::typeface::text_px(10.0))
                                    .text_color(p.ok)
                                    .child("✓ Protegido: nunca altera auto-negotiate, EEE ou DCB"),
                            ),
                    )
                    .child(
                        div()
                            .id("net-ed-close-x")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.net_editor = None;
                                window.focus(&this.focus_handle, cx);
                                cx.notify();
                            }))
                            .tab_index(0)
                            .min_h(px(40.))
                            .min_w(px(40.))
                            .focus_visible(move |s| s.bg(p.selected).text_color(p.accent))
                            .cursor_pointer()
                            .px(px(8.0))
                            .py(px(3.0))
                            .border_1()
                            .border_color(p.border_subtle)
                            .bg(p.bg)
                            .hover(move |s| s.bg(p.hover).border_color(p.border).text_color(p.text))
                            .text_size(okami_ui::typeface::text_px(11.0))
                            .text_color(p.text_muted)
                            .child("✕"),
                    ),
            )
            .child(
                div()
                    .p(px(14.0))
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .id("net-ed-auto")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        if let Some(e) = this.net_editor.as_mut() {
                                            e.ipv4_method = "auto".into();
                                            e.focused_field = NetEditField::Dns;
                                            cx.notify();
                                        }
                                    }))
                                    .tab_index(0)
                                    .min_h(px(40.))
                                    .min_w(px(40.))
                                    .focus_visible(move |s| s.bg(p.selected).text_color(p.accent))
                                    .cursor_pointer()
                                    .px(px(10.0))
                                    .py(px(6.0))
                                    .border_1()
                                    .border_color(if !is_manual {
                                        p.accent
                                    } else {
                                        p.border_subtle
                                    })
                                    .bg(if !is_manual { p.accent } else { p.bg })
                                    .text_color(if !is_manual { p.accent_fg } else { p.text })
                                    .text_size(okami_ui::typeface::text_px(11.0))
                                    .child("DHCP (Automático)"),
                            )
                            .child(
                                div()
                                    .id("net-ed-manual")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        if let Some(e) = this.net_editor.as_mut() {
                                            e.ipv4_method = "manual".into();
                                            e.focused_field = NetEditField::Ipv4Addr;
                                            cx.notify();
                                        }
                                    }))
                                    .tab_index(0)
                                    .min_h(px(40.))
                                    .min_w(px(40.))
                                    .focus_visible(move |s| s.bg(p.selected).text_color(p.accent))
                                    .cursor_pointer()
                                    .px(px(10.0))
                                    .py(px(6.0))
                                    .border_1()
                                    .border_color(if is_manual {
                                        p.accent
                                    } else {
                                        p.border_subtle
                                    })
                                    .bg(if is_manual { p.accent } else { p.bg })
                                    .text_color(if is_manual { p.accent_fg } else { p.text })
                                    .text_size(okami_ui::typeface::text_px(11.0))
                                    .child("IP Manual"),
                            ),
                    )
                    .when(is_manual, |el| {
                        el.child(self.input_box(
                            "net-field-ip",
                            "Endereço IPv4 / máscara (ex: 192.168.1.52/24)",
                            &ed.ipv4_addr,
                            ed.focused_field == NetEditField::Ipv4Addr,
                            cx.listener(|this, _, _, cx| {
                                if let Some(e) = this.net_editor.as_mut() {
                                    e.focused_field = NetEditField::Ipv4Addr;
                                    cx.notify();
                                }
                            }),
                        ))
                        .child(self.input_box(
                            "net-field-gw",
                            "Gateway (ex: 192.168.1.1)",
                            &ed.ipv4_gw,
                            ed.focused_field == NetEditField::Ipv4Gw,
                            cx.listener(|this, _, _, cx| {
                                if let Some(e) = this.net_editor.as_mut() {
                                    e.focused_field = NetEditField::Ipv4Gw;
                                    cx.notify();
                                }
                            }),
                        ))
                    })
                    .child(self.input_box(
                        "net-field-dns",
                        "DNS customizado (vazio = automático · ex: 1.1.1.1, 8.8.8.8)",
                        &ed.dns,
                        ed.focused_field == NetEditField::Dns,
                        cx.listener(|this, _, _, cx| {
                            if let Some(e) = this.net_editor.as_mut() {
                                e.focused_field = NetEditField::Dns;
                                cx.notify();
                            }
                        }),
                    ))
                    .children(crate::network::EXTRA_FIELDS.iter().enumerate().map(
                        |(i, (_, title))| {
                            self.input_box(
                                [
                                    "ipv6-address",
                                    "ipv6-gateway",
                                    "ipv6-dns",
                                    "routes4",
                                    "routes6",
                                ][i],
                                title,
                                &ed.advanced[i],
                                ed.focused_field == NetEditField::Extra(i),
                                cx.listener(move |this, _, _, cx| {
                                    if let Some(e) = this.net_editor.as_mut() {
                                        e.focused_field = NetEditField::Extra(i);
                                        cx.notify();
                                    }
                                }),
                            )
                        },
                    ))
                    .when(
                        matches!(
                            ed.original.security.as_str(),
                            "wpa-psk" | "wpa-eap" | "sae" | "owe" | "wpa-eap-suite-b-192"
                        ),
                        |d| {
                            d.child(format!(
                                "Wi-Fi · {} · desligado mantém a política atual",
                                ed.original.security
                            ))
                            .child(self.toggle_pill(
                                "net-pmf",
                                "Exigir proteção dos quadros de gerenciamento (PMF)",
                                ed.require_pmf,
                                cx.listener(|v, _, _, cx| {
                                    if let Some(editor) = v.net_editor.as_mut() {
                                        editor.require_pmf = !editor.require_pmf;
                                        cx.notify();
                                    }
                                }),
                            ))
                        },
                    )
                    .child(self.toggle_pill(
                        "net-ed-autoconn",
                        "Conectar automaticamente ao ligar",
                        ed.autoconnect,
                        cx.listener(|this, _, _, cx| {
                            if let Some(e) = this.net_editor.as_mut() {
                                e.autoconnect = !e.autoconnect;
                                cx.notify();
                            }
                        }),
                    ))
                    .child(
                        div()
                            .text_size(okami_ui::typeface::text_px(10.0))
                            .text_color(p.text_muted)
                            .child("Tab troca campo · Ctrl+U limpa · Ctrl+V cola · Enter salva"),
                    ),
            )
            .child(
                div()
                    .px(px(14.0))
                    .py(px(10.0))
                    .border_t_1()
                    .border_color(p.border_subtle)
                    .flex()
                    .items_center()
                    .justify_end()
                    .gap(px(8.0))
                    .child(self.tool_btn(
                        "net-ed-cancel",
                        "Cancelar",
                        cx.listener(|this, _, _, cx| {
                            this.net_editor = None;
                            cx.notify();
                        }),
                    ))
                    .child(
                        div()
                            .id("net-ed-save")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.save_net_editor(cx);
                            }))
                            .tab_index(0)
                            .min_h(px(40.))
                            .min_w(px(40.))
                            .focus_visible(move |s| s.bg(p.selected).text_color(p.accent))
                            .cursor_pointer()
                            .px(px(12.0))
                            .py(px(5.0))
                            .bg(p.accent)
                            .text_color(p.accent_fg)
                            .text_size(okami_ui::typeface::text_px(11.0))
                            .font_weight(FontWeight::BOLD)
                            .child("Salvar e aplicar agora"),
                    ),
            )
    }

    // =========================================================================
    // REUSABLE PRIMITIVES
    // =========================================================================

    fn section_heading(&self, title: &str, count: usize) -> impl IntoElement {
        let p = self.palette;
        div()
            .w_full()
            .flex()
            .items_center()
            .justify_between()
            .border_b_1()
            .border_color(p.border_subtle)
            .pb(px(4.0))
            .child(
                div()
                    .text_size(okami_ui::typeface::text_px(10.5))
                    .font_weight(FontWeight::BOLD)
                    .text_color(p.text_muted)
                    .child(title.to_string()),
            )
            .child(
                div()
                    .text_size(okami_ui::typeface::text_px(10.0))
                    .text_color(p.text_muted)
                    .child(format!("{count}")),
            )
    }

    fn badge_muted(&self, text: String) -> impl IntoElement {
        let p = self.palette;
        div()
            .px(px(8.0))
            .py(px(2.0))
            .rounded(px(99.0))
            .bg(p.bg)
            .border_1()
            .border_color(p.border_subtle)
            .text_size(okami_ui::typeface::text_px(10.0))
            .text_color(p.text_muted)
            .child(text)
    }

    fn kv_pair(&self, key: &str, val: &str) -> impl IntoElement {
        let p = self.palette;
        div()
            .flex_1()
            .min_w(px(120.0))
            .flex()
            .flex_col()
            .gap(px(1.0))
            .child(
                div()
                    .text_size(okami_ui::typeface::text_px(9.5))
                    .text_color(p.text_muted)
                    .child(key.to_uppercase()),
            )
            .child(
                div()
                    .text_size(okami_ui::typeface::text_px(11.5))
                    .font_weight(FontWeight::MEDIUM)
                    .child(val.to_string()),
            )
    }

    fn tool_btn(
        &self,
        id: impl Into<gpui::ElementId>,
        label: &'static str,
        on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static,
    ) -> impl IntoElement {
        let p = self.palette;
        div()
            .id(id)
            .tab_index(0)
            .h(px(30.))
            .px(px(10.0))
            .flex()
            .items_center()
            .justify_center()
            .focus_visible(move |s| s.border_color(p.accent))
            .on_click(on_click)
            .cursor_pointer()
            .rounded(px(p.raw.radius_sm))
            .border_1()
            .border_color(p.border_subtle)
            .bg(p.bg)
            .hover(move |s| s.bg(p.hover).border_color(p.border))
            .text_size(okami_ui::typeface::text_px(11.5))
            .text_color(p.text)
            .child(label)
    }

    fn toggle_pill(
        &self,
        id: &'static str,
        label: &'static str,
        on: bool,
        on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static,
    ) -> impl IntoElement {
        let p = self.palette;
        div()
            .id(id)
            .tab_index(0)
            .min_h(px(40.))
            .min_w(px(40.))
            .focus_visible(move |s| s.border_color(p.accent))
            .on_click(on_click)
            .cursor_pointer()
            .px(px(11.0))
            .py(px(5.0))
            .rounded(px(99.0))
            .border_1()
            .border_color(if on { p.accent } else { p.border_subtle })
            .bg(if on { p.accent } else { p.bg })
            .text_color(if on { p.accent_fg } else { p.text_muted })
            .text_size(okami_ui::typeface::text_px(11.0))
            .when(!on, |el| {
                el.hover(move |s| s.bg(p.hover).border_color(p.border))
            })
            .child(format!("{} {}", if on { "✓" } else { "○" }, label))
    }

    fn input_box(
        &self,
        id: &'static str,
        label: &'static str,
        value: &str,
        focused: bool,
        on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static,
    ) -> impl IntoElement {
        let p = self.palette;
        let display = if value.is_empty() && !focused {
            "(vazio)".to_string()
        } else if focused {
            format!("{value}▌")
        } else {
            value.to_string()
        };

        div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .child(
                div()
                    .text_size(okami_ui::typeface::text_px(10.5))
                    .text_color(p.text_muted)
                    .child(label),
            )
            .child(
                div()
                    .id(id)
                    .on_click(on_click)
                    .cursor_text()
                    .px(px(10.0))
                    .py(px(7.0))
                    .border_1()
                    .border_color(if focused { p.border } else { p.border_subtle })
                    .bg(if focused { p.bg } else { p.surface_alt })
                    .text_size(okami_ui::typeface::text_px(12.0))
                    .text_color(if value.is_empty() && !focused {
                        p.text_muted
                    } else {
                        p.text
                    })
                    .child(display),
            )
    }
}

impl Render for ChoView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.palette = self.preview_palette();
        let p = self.palette;

        div()
            .id("cho-root")
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::handle_key_down))
            .relative()
            .w_full()
            .h_full()
            .bg(p.bg)
            .text_color(p.text)
            .font_family(p.font_family)
            .overflow_hidden()
            .flex()
            .child(
                // Moldura única para a bancada.
                div().flex_1().min_w_0().h_full().p(px(4.0)).flex().child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .rounded(px(p.card_radius))
                        .bg(p.bg)
                        .border_1()
                        .border_color(p.border_subtle)
                        .overflow_hidden()
                        .flex()
                        .flex_col()
                        .child(self.board_header(_window.viewport_size().width < px(700.), cx))
                        .child(self.groups(cx))
                        .child(self.board_body(_window.viewport_size().width.into(), cx))
                        .child(self.footer(cx)),
                ),
            )
            // Handles de redimensionamento livre nas 4 bordas e 4 cantos
            .child(
                div()
                    .id("cho-rsz-n")
                    .absolute()
                    .top_0()
                    .left(px(10.0))
                    .right(px(10.0))
                    .h(px(5.0))
                    .cursor_ns_resize()
                    .on_mouse_down(MouseButton::Left, |_, w, _| {
                        w.start_window_resize(ResizeEdge::Top)
                    }),
            )
            .child(
                div()
                    .id("cho-rsz-s")
                    .absolute()
                    .bottom_0()
                    .left(px(10.0))
                    .right(px(10.0))
                    .h(px(5.0))
                    .cursor_ns_resize()
                    .on_mouse_down(MouseButton::Left, |_, w, _| {
                        w.start_window_resize(ResizeEdge::Bottom)
                    }),
            )
            .child(
                div()
                    .id("cho-rsz-w")
                    .absolute()
                    .left_0()
                    .top(px(10.0))
                    .bottom(px(10.0))
                    .w(px(5.0))
                    .cursor_ew_resize()
                    .on_mouse_down(MouseButton::Left, |_, w, _| {
                        w.start_window_resize(ResizeEdge::Left)
                    }),
            )
            .child(
                div()
                    .id("cho-rsz-e")
                    .absolute()
                    .right_0()
                    .top(px(10.0))
                    .bottom(px(10.0))
                    .w(px(5.0))
                    .cursor_ew_resize()
                    .on_mouse_down(MouseButton::Left, |_, w, _| {
                        w.start_window_resize(ResizeEdge::Right)
                    }),
            )
            .child(
                div()
                    .id("cho-rsz-nw")
                    .absolute()
                    .top_0()
                    .left_0()
                    .w(px(10.0))
                    .h(px(10.0))
                    .cursor_nwse_resize()
                    .on_mouse_down(MouseButton::Left, |_, w, _| {
                        w.start_window_resize(ResizeEdge::TopLeft)
                    }),
            )
            .child(
                div()
                    .id("cho-rsz-ne")
                    .absolute()
                    .top_0()
                    .right_0()
                    .w(px(10.0))
                    .h(px(10.0))
                    .cursor_nesw_resize()
                    .on_mouse_down(MouseButton::Left, |_, w, _| {
                        w.start_window_resize(ResizeEdge::TopRight)
                    }),
            )
            .child(
                div()
                    .id("cho-rsz-sw")
                    .absolute()
                    .bottom_0()
                    .left_0()
                    .w(px(10.0))
                    .h(px(10.0))
                    .cursor_nesw_resize()
                    .on_mouse_down(MouseButton::Left, |_, w, _| {
                        w.start_window_resize(ResizeEdge::BottomLeft)
                    }),
            )
            .child(
                div()
                    .id("cho-rsz-se")
                    .absolute()
                    .bottom_0()
                    .right_0()
                    .w(px(10.0))
                    .h(px(10.0))
                    .cursor_nwse_resize()
                    .on_mouse_down(MouseButton::Left, |_, w, _| {
                        w.start_window_resize(ResizeEdge::BottomRight)
                    }),
            )
            .when_some(self.report_modal.clone(), |el, rep| {
                el.child(self.render_report_modal(&rep, cx))
            })
            .when_some(self.toast.clone(), |el, (msg, ok)| {
                el.child(
                    div()
                        .absolute()
                        .bottom(px(18.0))
                        .right(px(20.0))
                        .px(px(13.0))
                        .py(px(8.0))
                        .rounded(px(p.radius))
                        .bg(if ok { p.accent } else { p.danger_bg })
                        .border_1()
                        .border_color(if ok { p.accent } else { p.danger })
                        .text_color(if ok { p.accent_fg } else { p.danger })
                        .text_size(okami_ui::typeface::text_px(11.0))
                        .font_weight(FontWeight::BOLD)
                        .child(msg),
                )
            })
    }
}

// =============================================================================
// HELPERS & SINGLE-INSTANCE PID GUARD
// =============================================================================

fn copy_to_clipboard(text: &str) -> bool {
    let Ok(mut child) = Command::new("wl-copy")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        return false;
    };
    if let Some(mut stdin) = child.stdin.take() {
        use std::io::Write;
        let _ = stdin.write_all(text.as_bytes());
    }
    child.wait().map(|s| s.success()).unwrap_or(false)
}

fn capitalize(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    let count = s.chars().count();
    if count <= max_chars {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max_chars.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

fn mode_matches(mode: &str, w: u32, h: u32, hz: f32) -> bool {
    let Some((res, rate_s)) = mode.split_once('@') else {
        return false;
    };
    let Some((ws, hs)) = res.split_once('x') else {
        return false;
    };
    let Ok(mw) = ws.parse::<u32>() else {
        return false;
    };
    let Ok(mh) = hs.parse::<u32>() else {
        return false;
    };
    let Ok(mr) = rate_s.parse::<f32>() else {
        return false;
    };
    mw == w && mh == h && (mr - hz).abs() < 0.05
}

struct PidGuard(PathBuf);

impl PidGuard {
    fn acquire(tab_tag: &str) -> Self {
        let path = runtime_pid_file("cho");
        let _ = write_atomic_str(&path, &format!("{}:{tab_tag}\n", std::process::id()));
        Self(path)
    }
}

impl Drop for PidGuard {
    fn drop(&mut self) {
        if let Ok(raw) = fs::read_to_string(&self.0) {
            if raw.trim().starts_with(&format!("{}:", std::process::id())) {
                let _ = fs::remove_file(&self.0);
            }
        }
    }
}

fn handle_existing_instance(want_tab: &str, toggle: bool) -> bool {
    let path = runtime_pid_file("cho");
    let Ok(raw) = fs::read_to_string(&path) else {
        return false;
    };
    let trimmed = raw.trim();
    let (pid_s, prev_tab) = trimmed.split_once(':').unwrap_or((trimmed, ""));
    let Ok(pid) = pid_s.parse::<i32>() else {
        let _ = fs::remove_file(&path);
        return false;
    };
    if pid <= 1 {
        let _ = fs::remove_file(&path);
        return false;
    }
    if stop_previous_for(pid, "cho") {
        let _ = fs::remove_file(&path);
        return toggle && prev_tab == want_tab;
    }
    let _ = fs::remove_file(&path);
    false
}

fn parse_cli_args() -> (ChoTab, bool) {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|a| a == "cho") {
        args.remove(0);
    }
    let toggle = args.iter().any(|a| a == "--toggle" || a == "-t");
    let mut tab = ChoTab::User;

    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        if a == "--tab" && i + 1 < args.len() {
            if let Some(t) = ChoTab::from_arg(&args[i + 1]) {
                tab = t;
            }
            i += 2;
            continue;
        }
        if let Some(rest) = a.strip_prefix("--tab=") {
            if let Some(t) = ChoTab::from_arg(rest) {
                tab = t;
            }
        } else if !a.starts_with('-') {
            if let Some(t) = ChoTab::from_arg(a) {
                tab = t;
            }
        }
        i += 1;
    }
    (tab, toggle)
}

pub fn run() {
    if std::env::args().any(|a| a == "--restore-wallpaper") {
        crate::helpers::restore();
        return;
    }
    if std::env::args().any(|a| a == "--keyboard-popup") {
        crate::keyboard::run();
        return;
    }
    if std::env::args().any(|a| a == "--keyboard") {
        if let Err(e) = crate::helpers::keyboard() {
            eprintln!("{e}");
            let _ = Command::new("notify-send").args(["Cho", &e]).status();
        }
        return;
    }
    let (initial_tab, toggle) = parse_cli_args();
    if handle_existing_instance(initial_tab.tag(), toggle) {
        return;
    }

    let _guard = PidGuard::acquire(initial_tab.tag());

    application().run(move |cx: &mut App| {
        cx.on_window_closed(|cx, _id| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();

        let bounds = Bounds::centered(None, size(px(WIN_W), px(WIN_H)), cx);
        let opts = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_decorations: Some(WindowDecorations::Client),
            window_background: WindowBackgroundAppearance::Opaque,
            app_id: Some("cho".into()),
            titlebar: None,
            focus: true,
            show: true,
            ..Default::default()
        };

        cx.open_window(opts, move |window, cx| {
            window.set_window_title("cho — Configurações Okami");
            cx.activate(true);
            cx.new(|cx| ChoView::new(initial_tab, window, cx))
        })
        .detach_and_log_err(cx);
    });
}
