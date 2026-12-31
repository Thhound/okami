use gpui::AnimationExt as _;
use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::Duration;

use gpui::{
    App, Bounds, Context, FocusHandle, FontWeight, KeyDownEvent, MouseButton, ObjectFit, Render,
    ResizeEdge, ScrollHandle, Window, WindowBackgroundAppearance, WindowBounds, WindowDecorations,
    WindowOptions, div, img, prelude::*, px, rgb, rgba, size,
};
use gpui_platform::application;
use okami_core::atomic::write_atomic_str;
use okami_core::hypr::sync_hypr_theme_borders;
use okami_core::instance::{runtime_pid_file, stop_previous_for};
use okami_core::lua_config::{load_theme_registry, save_theme_overrides};
use okami_theme::{AppId, ThemePolarity, ThemeRegistry, ThemeSpec};
use okami_ui::previews::render_app_theme_preview;
use okami_ui::{
    app_brand_badge, translucent_bg, translucent_border, translucent_surface,
};

use crate::audio::{
    AudioCard, AudioDevice, AudioSnapshot, AudioStream, move_stream_to_sink, play_speaker_test,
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
    NetInterface, NetworkSnapshot, NmProfile, fmt_bytes, reconnect_profile, run_dns_diagnostics,
    run_ethtool_readonly, run_flush_dns, run_ping_diagnostics, run_ufw_status, save_safe_profile,
    scan_network,
};
use crate::system_input::{
    InputSettings, ServiceStatus, restart_session_service, scan_session_services,
};
use crate::theme::{Palette, ToolReport};

const WIN_W: f32 = 1040.0;
const WIN_H: f32 = 680.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ChoTab {
    User, Tail, About, Packages, Suite, Mixer,
    Themes,
    Visual,
    Display,
    Audio,
    Network,
    Apps,
    System,
}

impl ChoTab {
    const ALL: [ChoTab; 13] = [
        ChoTab::User,
        ChoTab::Themes,
        ChoTab::Visual,
        ChoTab::Display,
        ChoTab::Audio,
        ChoTab::Mixer,
        ChoTab::Suite,
        ChoTab::Network,
        ChoTab::Tail,
        ChoTab::Apps,
        ChoTab::System,
        ChoTab::Packages,
        ChoTab::About,
    ];

    fn key_num(self) -> &'static str {
        match self {
            Self::Suite => "O", Self::Mixer => "M",
            Self::Packages => "P",
            Self::User => "0",
            Self::Tail => "8",
            Self::About => "9",
            Self::Themes => "1",
            Self::Visual => "2",
            Self::Display => "3",
            Self::Audio => "4",
            Self::Network => "5",
            Self::Apps => "6",
            Self::System => "7",
        }
    }

    fn tag(self) -> &'static str {
        match self {
            Self::Suite => "okami", Self::Mixer => "mixer",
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

    fn icon(self) -> &'static str {
        match self {
            Self::Suite => "○", Self::Mixer => "♫",
            Self::Packages => "◇",
            Self::User => "◉",
            Self::Tail => "⌁",
            Self::About => "ⓘ",
            Self::Themes => "󰏘",
            Self::Visual => "󰸉",
            Self::Display => "󰍹",
            Self::Audio => "󰕾",
            Self::Network => "󰛳",
            Self::Apps => "󰀻",
            Self::System => "󰒓",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Suite => "Okami", Self::Mixer => "Mixer",
            Self::Packages => "Pacotes",
            Self::User => "Usuário",
            Self::Tail => "Tailscale",
            Self::About => "Sobre",
            Self::Themes => "Temas",
            Self::Visual => "Visual & Wall",
            Self::Display => "Tela",
            Self::Audio => "Áudio",
            Self::Network => "Rede",
            Self::Apps => "Apps Padrão",
            Self::System => "Sistema",
        }
    }

    fn subtitle(self) -> &'static str {
        match self {
            Self::Suite => "Preferências dos aplicativos", Self::Mixer => "Volume e saída por aplicativo",
            Self::Packages => "Pacotes instalados · digite para pesquisar",
            Self::User => "Conta local e sessão",
            Self::Tail => "Estado e dispositivos da rede privada",
            Self::About => "Informações do sistema e da suíte",
            Self::Themes => "11 temas Okami (6 escuros + 5 claros), prévia real por aplicativo e overrides Lua independentes",
            Self::Visual => "Layout Hyprland, geometria salva automaticamente e galeria de wallpapers",
            Self::Display => "Monitores Hyprland com proteção automática de reversão em 10 segundos",
            Self::Audio => "Mixer PipeWire, saídas/entradas, roteamento por aplicativo e estabilidade",
            Self::Network => "Interfaces ativas, perfis NetworkManager e ferramentas seguras de diagnóstico",
            Self::Apps => "Associações padrão XDG MIME para vídeos, arquivos, navegador e documentos",
            Self::System => "Mouse, teclado (salvamento imediato) e serviços da sessão Wayland",
        }
    }

    fn from_arg(arg: &str) -> Option<Self> {
        match arg.trim().to_lowercase().as_str() {
            "okami" => Some(Self::Suite), "mixer" => Some(Self::Mixer),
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
    Ipv4Addr,
    Ipv4Gw,
    Dns,
}

#[derive(Clone, Debug)]
struct NetProfileEditor {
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

struct ChoView {
    packages:Vec<(String,String,String)>,
    package_query:String, package_page:usize,
    font_menu:Option<usize>,
    package_detail:String,
    details: String,
    focus_handle: FocusHandle,
    palette: Palette,
    active_tab: ChoTab,
    content_scroll: ScrollHandle,
    report_scroll: ScrollHandle,

    // Estúdio de Temas Okami (independente por app + prévia ao vivo)
    theme_reg: ThemeRegistry,
    theme_target_app: Option<AppId>,
    theme_preview_app: AppId,
    theme_preview_id: String,

    net: NetworkSnapshot,
    net_loaded: bool,
    net_editor: Option<NetProfileEditor>,

    audio: AudioSnapshot,
    audio_loaded: bool,
    expanded_audio_cards: HashSet<u32>,

    monitors: Vec<MonitorInfo>,
    monitors_loaded: bool,
    monitor_boot_saved: bool,
    display_guard:Option<std::process::Child>,
    pending_revert: Option<PendingDisplayRevert>,
    revert_gen: u64,

    visual: VisualSettings,
    wallpapers: Vec<PathBuf>,
    wall_page: usize,
    playing: Option<PathBuf>,
    visual_loaded: bool,
    visual_dirty: bool,

    display_menu: String,
    open_mime: Option<usize>,
    meters: std::collections::HashMap<(u32,u32),crate::meter::Meter>,
    meter_style:usize,
    auto_route:bool,
    show_outputs:bool,
    boost: bool,
    mime_rows: Vec<MimeCategoryRow>,
    apps_loaded: bool,

    services: Vec<ServiceStatus>,
    services_loaded: bool,
    input_cfg: InputSettings,
    input_dirty: bool,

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
        let initial_preview_id = theme_reg.global.clone();

        let mut view = Self {
            focus_handle,
            palette: Palette::okami(),
            active_tab: initial_tab,
            packages:vec![],package_query:String::new(),package_page:0,
            font_menu:None,package_detail:String::new(),details: String::new(),
            content_scroll: ScrollHandle::new(),
            report_scroll: ScrollHandle::new(),

            theme_reg,
            theme_target_app: None,
            theme_preview_app: AppId::Obi,
            theme_preview_id: initial_preview_id,

            net: NetworkSnapshot::default(),
            net_loaded: false,
            net_editor: None,

            audio: AudioSnapshot::default(),
            audio_loaded: false,
            expanded_audio_cards: HashSet::new(),

            monitors: Vec::new(),
            monitors_loaded: false,
            monitor_boot_saved: has_monitor_override(),
            display_guard:None,
            pending_revert: None,
            revert_gen: 0,

            visual: VisualSettings::load(),
            wallpapers: Vec::new(),
            wall_page: 0,
            playing: None,
            visual_loaded: false,
            visual_dirty: false,

            display_menu: String::new(),
            open_mime: None,
            meters:Default::default(),
            meter_style:crate::meter::style(),
            auto_route:okami_core::auto_route(),
            show_outputs:false,
            boost: std::fs::read_to_string(runtime_pid_file("okami-audio").with_extension("boost")).as_deref().ok()==Some("1"),
            mime_rows: Vec::new(),
            apps_loaded: false,

            services: Vec::new(),
            services_loaded: false,
            input_cfg: InputSettings::load(),
            input_dirty: false,

            report_modal: None,
            busy_label: None,
            toast: None,
            toast_gen: 0,
        };

        view.refresh_tab(initial_tab, cx);
        cx.spawn(async move|this,cx|{
            let mut delay=250;
            loop{
                cx.background_executor().timer(Duration::from_millis(delay)).await;
                let Ok(ms)=this.update(cx,|v,cx|{
                    if v.active_tab!=ChoTab::Mixer{v.meters.clear();return 250;}
                    let mut changed=false;
                    for m in v.meters.values_mut(){changed|=m.tick();}
                    if changed{cx.notify();}
                    66
                })else{break};
                delay=ms;
            }
        }).detach();
        cx.spawn(async move |this,cx|{
            loop {
                cx.background_executor().timer(Duration::from_secs(2)).await;
                if this.update(cx,|view,cx|{
                    if view.active_tab==ChoTab::Mixer {view.refresh_tab(ChoTab::Mixer,cx);}
                }).is_err(){break;}
            }
        }).detach();
        view
    }

    fn persist_visual(&mut self, cx: &mut Context<Self>) {
        match self.visual.save_and_apply() {
            Ok(msg) => {
                self.visual_dirty = false;
                self.show_toast(msg, true, cx);
            }
            Err(e) => {
                self.visual_dirty = true;
                self.show_toast(e, false, cx);
            }
        }
    }

    fn persist_input(&mut self, cx: &mut Context<Self>) {
        match self.input_cfg.save_and_apply() {
            Ok(msg) => {
                self.input_dirty = false;
                self.show_toast(msg, true, cx);
            }
            Err(e) => {
                self.input_dirty = true;
                self.show_toast(e, false, cx);
            }
        }
    }

    fn select_theme_target(&mut self, target: Option<AppId>, cx: &mut Context<Self>) {
        self.theme_target_app = target;
        if let Some(app) = target {
            self.theme_preview_app = app;
            self.theme_preview_id = self.theme_reg.theme_id_for(app).to_string();
        } else {
            self.theme_preview_id = self.theme_reg.global.clone();
        }
        cx.notify();
    }

    fn apply_theme_to_target(&mut self, force_global: bool, cx: &mut Context<Self>) {
        let mut global = self.theme_reg.global.clone();
        let mut overrides = self.theme_reg.overrides.clone();
        let chosen = self.theme_preview_id.clone();

        let target_label = if force_global || self.theme_target_app.is_none() {
            global = chosen.clone();
            "toda a suíte Okami".to_string()
        } else if let Some(app) = self.theme_target_app {
            overrides.insert(app.key().to_string(), chosen.clone());
            format!("{} ({})", app.display_name(), app.role_pt())
        } else {
            "toda a suíte Okami".to_string()
        };

        match save_theme_overrides(&global, &overrides) {
            Ok(()) => {
                self.theme_reg = load_theme_registry();
                self.palette = Palette::okami();
                let global_spec = self
                    .theme_reg
                    .find(&self.theme_reg.global)
                    .unwrap_or_else(|| self.theme_reg.resolve_for(AppId::Cho));
                sync_hypr_theme_borders(&global_spec);
                let _ = self.visual.save_and_apply();
                let theme_name = self
                    .theme_reg
                    .find(&chosen)
                    .map(|t| t.name)
                    .unwrap_or(chosen);
                self.show_toast(
                    format!("✓ Tema {theme_name} aplicado em {target_label}"),
                    true,
                    cx,
                );
            }
            Err(e) => self.show_toast(e, false, cx),
        }
    }

    fn reset_target_to_global(&mut self, app: AppId, cx: &mut Context<Self>) {
        let global = self.theme_reg.global.clone();
        let mut overrides = self.theme_reg.overrides.clone();
        overrides.remove(app.key());
        match save_theme_overrides(&global, &overrides) {
            Ok(()) => {
                self.theme_reg = load_theme_registry();
                self.theme_preview_id = self.theme_reg.global.clone();
                self.palette = Palette::okami();
                self.show_toast(
                    format!("✓ {} agora segue o tema global", app.display_name()),
                    true,
                    cx,
                );
            }
            Err(e) => self.show_toast(e, false, cx),
        }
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

    fn switch_tab(&mut self, tab: ChoTab, cx: &mut Context<Self>) {
        if self.active_tab != tab {
            self.active_tab = tab;
            self.content_scroll.set_offset(gpui::point(px(0.0), px(0.0)));
            let _ = write_atomic_str(
                &runtime_pid_file("cho"),
                &format!("{}:{}\n", std::process::id(), tab.tag()),
            );
            cx.notify();
        }
        self.refresh_tab(tab, cx);
    }

    fn close_window(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(pending) = self.pending_revert.take() {
            self.cancel_guard();
            self.revert_gen = self.revert_gen.wrapping_add(1);
            let _ = apply_monitor_spec(&pending.prev_spec);
        }
        window.remove_window();
        cx.notify();
    }

    fn refresh_tab(&mut self, tab: ChoTab, cx: &mut Context<Self>) {
        match tab {
            ChoTab::Packages => {
                cx.spawn(async move |this,cx|{
                    let list=cx.background_executor().spawn(async{crate::packages::installed()}).await;
                    let _=this.update(cx,|view,cx|{view.packages=list;cx.notify();});
                }).detach();
            }
            ChoTab::User | ChoTab::Tail | ChoTab::About => {
                self.details="Consultando…".into();
                cx.spawn(async move |this,cx|{
                    let report=cx.background_executor().spawn(async move {
                        let read=|cmd:&str,args:&[&str]| Command::new(cmd).args(args).output().ok()
                            .filter(|out|out.status.success()).map(|out|String::from_utf8_lossy(&out.stdout).trim().to_string()).unwrap_or_else(||"Indisponível".into());
                        let env=|key:&str|std::env::var(key).unwrap_or_else(|_|"—".into());
                        match tab {
                            ChoTab::User=>format!("{}  ·  {}\n\nPasta pessoal    {}\nSessão    {}\nShell    {}\n\nGrupos    {}",env("USER"),read("uname",&["-n"]),env("HOME"),env("XDG_CURRENT_DESKTOP"),env("SHELL"),read("id",&["-Gn"])),
                            ChoTab::Tail=>format!("IPv4    {}\n\n{}",read("tailscale",&["ip","-4"]),read("tailscale",&["status"])),
                            _=>format!("Okami   {}\nRust  ·  GPUI  ·  Lua 5.4\n\n{}\n{}\n\n{}\n\nObrigado por usar e ajudar a melhorar o Okami.",env!("CARGO_PKG_VERSION"),read("uname",&["-srm"]),read("uname",&["-n"]),read("uptime",&["-p"])),
                        }
                    }).await;
                    let _=this.update(cx,|view,cx|if view.active_tab==tab{view.details=report;cx.notify();});
                }).detach();
            }
            ChoTab::Themes => {
                okami_core::lua_config::invalidate_cache();
                self.theme_reg = load_theme_registry();
                if let Some(app) = self.theme_target_app {
                    self.theme_preview_id = self.theme_reg.theme_id_for(app).to_string();
                } else {
                    self.theme_preview_id = self.theme_reg.global.clone();
                }
                cx.notify();
            }
            ChoTab::Network => {
                cx.spawn(async move |this, cx| {
                    let snap = cx.background_executor().spawn(async move { scan_network() }).await;
                    let _ = this.update(cx, |view, cx| {
                        view.net = snap;
                        view.net_loaded = true;
                        cx.notify();
                    });
                })
                .detach();
            }
            ChoTab::Suite => {},
            ChoTab::Audio | ChoTab::Mixer => {
                cx.spawn(async move |this, cx| {
                    let snap = cx.background_executor().spawn(async move { scan_audio() }).await;
                    let _ = this.update(cx, |view, cx| {
                        if view.active_tab==ChoTab::Mixer {
                            view.meters.retain(|key,_|snap.streams.iter().any(|s|(s.id,s.sink_id)==*key));
                            for st in &snap.streams{
                                if let Some(sink)=snap.sinks.iter().find(|d|d.id==st.sink_id){
                                    if let std::collections::hash_map::Entry::Vacant(slot)=view.meters.entry((st.id,st.sink_id)){
                                        if let Some(m)=crate::meter::Meter::new(st.id,&sink.name){slot.insert(m);}
                                    }
                                }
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
            ChoTab::Visual => {
                let keep_dirty = self.visual_dirty;
                cx.spawn(async move |this, cx| {
                    let (vis, walls, playing) = cx
                        .background_executor()
                        .spawn(async move { (VisualSettings::load(), scan_wallpapers(), crate::helpers::playing()) })
                        .await;
                    let _ = this.update(cx, |view, cx| {
                        if !keep_dirty {
                            view.visual = vis;
                        }
                        view.wallpapers = walls;
                        view.playing = playing;
                        view.visual_loaded = true;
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
                        view.apps_loaded = true;
                        cx.notify();
                    });
                })
                .detach();
            }
            ChoTab::System => {
                let keep_dirty = self.input_dirty;
                cx.spawn(async move |this, cx| {
                    let (svcs, inp) = cx
                        .background_executor()
                        .spawn(async move { (scan_session_services(), InputSettings::load()) })
                        .await;
                    let _ = this.update(cx, |view, cx| {
                        view.services = svcs;
                        if !keep_dirty {
                            view.input_cfg = inp;
                        }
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

    fn cancel_guard(&mut self){
        use std::io::Write;
        if let Some(mut child)=self.display_guard.take(){
            if let Some(mut pipe)=child.stdin.take(){let _=pipe.write_all(b"keep\n");}
            std::thread::spawn(move||{let _=child.wait();});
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

        if self.pending_revert.is_some(){self.show_toast("Confirme ou reverta a mudança anterior",false,cx);return}
        match crate::display_visual::guard_display(&prev_spec){
            Ok(child)=>self.display_guard=Some(child),
            Err(e)=>{self.show_toast(e,false,cx);return;}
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
                            if let Some(mut child)=view.display_guard.take(){std::thread::spawn(move||{let _=child.wait();});}
                            view.show_toast(
                                "↩ Configuração de tela revertida automaticamente",
                                false,
                                cx,
                            );
                            view.refresh_tab(ChoTab::Display, cx);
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
                    self.refresh_tab(ChoTab::Display, cx);
                }
                Err(e) => self.show_toast(format!("Erro ao reverter: {e}"), false, cx),
            }
        }
    }

    fn open_net_editor(&mut self, prof: &NmProfile, cx: &mut Context<Self>) {
        self.net_editor = Some(NetProfileEditor {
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
                        &ed.profile_name,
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
                        view.refresh_tab(ChoTab::Network, cx);
                    }
                    Err(err) => {
                        view.show_toast(err, false, cx);
                    }
                }
            });
        })
        .detach();
    }

    fn handle_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        let ctrl = event.keystroke.modifiers.control;

        // 1. Report modal active
        if self.report_modal.is_some() {
            if key == "escape" || key == "enter" {
                self.report_modal = None;
                cx.notify();
            }
            return;
        }

        // 2. Network profile editor modal active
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
                        ("manual", NetEditField::Dns) => NetEditField::Ipv4Addr,
                        (_, _) => NetEditField::Dns,
                    };
                    cx.notify();
                }
                "backspace" => {
                    let target = match ed.focused_field {
                        NetEditField::Ipv4Addr => &mut ed.ipv4_addr,
                        NetEditField::Ipv4Gw => &mut ed.ipv4_gw,
                        NetEditField::Dns => &mut ed.dns,
                    };
                    target.pop();
                    cx.notify();
                }
                "u" if ctrl => {
                    let target = match ed.focused_field {
                        NetEditField::Ipv4Addr => &mut ed.ipv4_addr,
                        NetEditField::Ipv4Gw => &mut ed.ipv4_gw,
                        NetEditField::Dns => &mut ed.dns,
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

        if self.active_tab==ChoTab::Packages && !ctrl {
            self.package_page=0;
            match key {
                "backspace"=>{self.package_query.pop();},
                "escape" if !self.package_query.is_empty()=>self.package_query.clear(),
                _=>if let Some(t)=&event.keystroke.key_char{self.package_query.push_str(t)}else{
                    if key=="escape"{self.close_window(window,cx);}
                    if key=="f5"{self.refresh_tab(ChoTab::Packages,cx);}
                    return;
                }
            }
            self.content_scroll.set_offset(gpui::point(px(0.),px(0.)));
            cx.notify();return;
        }
        if key=="p" && !ctrl {self.switch_tab(ChoTab::Packages,cx);return;}
        // 3. Global keyboard shortcuts
        match key {
            "q" if ctrl => {
                self.close_window(window, cx);
            }
            "escape" => {
                if self.pending_revert.is_some() {
                    self.revert_display_now(cx);
                } else {
                    self.close_window(window, cx);
                }
            }
            "f5" => {
                self.refresh_tab(self.active_tab, cx);
                self.show_toast(format!("Atualizando {}...", self.active_tab.label()), true, cx);
            }
            "1" => self.switch_tab(ChoTab::Themes, cx),
            "2" => self.switch_tab(ChoTab::Visual, cx),
            "3" => self.switch_tab(ChoTab::Display, cx),
            "o" => self.switch_tab(ChoTab::Suite,cx),
            "m" => self.switch_tab(ChoTab::Mixer,cx),
            "4" => self.switch_tab(ChoTab::Audio, cx),
            "5" => self.switch_tab(ChoTab::Network, cx),
            "6" => self.switch_tab(ChoTab::Apps, cx),
            "0" => self.switch_tab(ChoTab::User, cx),
            "8" => self.switch_tab(ChoTab::Tail, cx),
            "9" => self.switch_tab(ChoTab::About, cx),
            "7" => self.switch_tab(ChoTab::System, cx),
            "r" if ctrl => {
                self.refresh_tab(self.active_tab, cx);
            }
            _ => {}
        }
    }

    // =========================================================================
    // ARDIA SIDEBAR & CHROME (canto superior esquerdo sempre com selo `cho`)
    // =========================================================================

    fn render_sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        let active_theme_name = self
            .theme_reg
            .find(self.theme_reg.theme_id_for(AppId::Cho))
            .map(|t| t.name)
            .unwrap_or_else(|| self.theme_reg.global.clone());

        let mut nav = div().id("cho-nav-scroll").max_h(px(380.)).overflow_y_scroll().flex().flex_col().gap(px(4.0)).px(px(10.0)).pt(px(12.0));
        for tab in ChoTab::ALL {
            let active = self.active_tab == tab;
            nav = nav.child(
                div()
                    .id(format!("nav-tab-{}", tab.tag())).flex_shrink_0()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.switch_tab(tab, cx);
                    }))
                    .cursor_pointer()
                    .px(px(11.0))
                    .py(px(8.0))
                    .rounded(px(p.radius))
                    .flex()
                    .items_center()
                    .justify_between()
                    .border_l_2().border_color(if active{p.accent}else{p.rail})
                    .bg(if active{p.bg}else{p.rail})
                    .text_color(if active { p.accent } else { p.text })
                    .when(!active, |el| {
                        el.hover(move |s| s.bg(p.hover).border_color(p.border_subtle))
                    })
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(9.0))
                            .child(div().text_size(okami_ui::typeface::text_px(13.0)).child(tab.icon()))
                            .child(
                                div()
                                    .text_size(okami_ui::typeface::text_px(12.0))
                                    .font_weight(if active {
                                        FontWeight::BOLD
                                    } else {
                                        FontWeight::MEDIUM
                                    })
                                    .child(tab.label()),
                            ),
                    )
                    .child(
                        div()
                            .text_size(okami_ui::typeface::text_px(9.5))
                            .px(px(5.0))
                            .py(px(1.0))
                            .rounded(px(5.0))
                            .bg(if active { p.accent } else { p.surface })
                            .text_color(if active { p.accent_fg } else { p.text_muted })
                            .child(tab.key_num()),
                    ),
            );
        }

        div()
            .w(px(208.0))
            .flex_shrink_0()
            .h_full()
            .bg(rgba(0x00000000))
            .flex()
            .flex_col()
            .justify_between()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .px(px(14.0))
                            .pt(px(14.0))
                            .pb(px(12.0))
                            .border_b_1()
                            .border_color(p.border_subtle)
                            .flex()
                            .flex_col()
                            .gap(px(4.0))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .child(app_brand_badge(AppId::Cho, &p.raw))
                                    .child(
                                        div()
                                            .px(px(6.0))
                                            .py(px(1.5))
                                            .rounded(px(99.0))
                                            .bg(p.surface)
                                            .border_1()
                                            .border_color(p.border_subtle)
                                            .text_size(okami_ui::typeface::text_px(9.0))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(p.text_muted)
                                            .child("okami"),
                                    ),
                            )
                            .child(
                                div()
                                    .text_size(okami_ui::typeface::text_px(10.0))
                                    .text_color(p.text_muted)
                                    .child(format!("Tema: {active_theme_name}")),
                            ),
                    )
                    .child(nav),
            )
            .child(
                div()
                    .p(px(10.0))
                    .border_t_1()
                    .border_color(p.border_subtle)
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .id("btn-refresh-active")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.refresh_tab(this.active_tab, cx);
                                this.show_toast("Dados atualizados", true, cx);
                            }))
                            .cursor_pointer()
                            .px(px(10.0))
                            .py(px(6.0))
                            .rounded(px(p.radius))
                            .border_1()
                            .border_color(p.border_subtle)
                            .bg(p.bg)
                            .hover(move |s| s.bg(p.hover).border_color(p.accent))
                            .flex()
                            .items_center()
                            .justify_between()
                            .text_size(okami_ui::typeface::text_px(11.0))
                            .child("󰑐 Atualizar")
                            .child(div().text_size(okami_ui::typeface::text_px(10.0)).text_color(p.text_muted).child("F5")),
                    )
                    .child(
                        div()
                            .px(px(2.0))
                            .text_size(okami_ui::typeface::text_px(10.0))
                            .text_color(p.text_muted)
                            .child("Esc  ·  Fechar"),
                    ),
            )
    }

    fn render_header(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        let tab = self.active_tab;

        div()
            .id("cho-drag-header")
            .w_full()
            .px(px(20.0))
            .py(px(13.0))
            .bg(rgba(0x00000000))
            .border_b_1()
            .border_color(translucent_border(&p.raw))
            .cursor_grab()
            .on_mouse_down(MouseButton::Left, |_, window, _| {
                window.start_window_move();
            })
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
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(div().text_size(px(12.)).text_color(p.accent).child(format!("{}　/",tab.key_num())))
                            .child(div().text_size(okami_ui::typeface::text_px(24.)).font_weight(FontWeight::MEDIUM).child(tab.label())
                                .with_animation(format!("title-{}",tab.tag()),gpui::Animation::new(Duration::from_millis(210)),|d,t|d.opacity(0.4+0.6*t).pl(px(18.*(1.-t)*(1.-t))))),
                    )
                    .child(
                        div()
                            .text_size(okami_ui::typeface::text_px(11.0))
                            .text_color(p.text_muted)
                            .child(tab.subtitle()),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .when_some(self.busy_label.clone(), |el, msg| {
                        el.child(
                            div()
                                .px(px(9.0))
                                .py(px(4.0))
                                .rounded(px(99.0))
                                .bg(translucent_surface(&p.raw))
                                .border_1()
                                .border_color(translucent_border(&p.raw))
                                .text_size(okami_ui::typeface::text_px(10.5))
                                .child(format!("󰔟 {msg}")),
                        )
                    })
                    .child(
                        div()
                            .id("btn-close-window")
                            .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                cx.stop_propagation();
                            })
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.close_window(window, cx);
                            }))
                            .cursor_pointer()
                            .px(px(10.0))
                            .py(px(5.0))
                            .rounded(px(99.0))
                            .border_1()
                            .border_color(translucent_border(&p.raw))
                            .bg(translucent_surface(&p.raw))
                            .hover(move |s| s.bg(p.hover).border_color(p.border).text_color(p.text))
                            .text_size(okami_ui::typeface::text_px(12.0))
                            .text_color(p.text_muted)
                            .child("✕"),
                    ),
            )
    }

    // =========================================================================
    // TAB 1: ESTÚDIO DE TEMAS OKAMI (10 temas + por app independente + prévia)
    // =========================================================================

    fn render_themes_tab(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        let all_themes = self.theme_reg.all_themes();
        let staged_spec: ThemeSpec = self
            .theme_reg
            .find(&self.theme_preview_id)
            .unwrap_or_else(|| self.theme_reg.resolve_for(self.theme_preview_app));

        let saved_id_for_target = match self.theme_target_app {
            Some(app) => self.theme_reg.theme_id_for(app).to_string(),
            None => self.theme_reg.global.clone(),
        };
        let is_same_as_saved = saved_id_for_target.eq_ignore_ascii_case(&staged_spec.id);
        let has_override = self
            .theme_target_app
            .is_some_and(|a| self.theme_reg.has_override(a));

        // 1. Seletor de Alvo: Global ou cada um dos 9 apps independentemente
        let is_global = self.theme_target_app.is_none();
        let mut target_strip = div()
            .flex()
            .flex_wrap()
            .gap(px(6.0))
            .child(
                div()
                    .id("theme-target-global")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.select_theme_target(None, cx);
                    }))
                    .cursor_pointer()
                    .px(px(10.0))
                    .py(px(5.0))
                    .rounded(px(99.0))
                    .border_1()
                    .border_color(if is_global { p.accent } else { p.border_subtle })
                    .bg(if is_global { p.accent } else { p.surface })
                    .text_color(if is_global { p.accent_fg } else { p.text })
                    .text_size(okami_ui::typeface::text_px(11.0))
                    .font_weight(FontWeight::BOLD)
                    .child("✦ Global (Suíte)"),
            );

        for app in AppId::ALL {
            let active = self.theme_target_app == Some(app);
            let app_spec = self.theme_reg.resolve_for(app);
            let app_has_ov = self.theme_reg.has_override(app);
            let dot_col = rgb(app_spec.accent);

            target_strip = target_strip.child(
                div()
                    .id(format!("theme-target-{}", app.key()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.select_theme_target(Some(app), cx);
                    }))
                    .cursor_pointer()
                    .px(px(9.0))
                    .py(px(5.0))
                    .rounded(px(99.0))
                    .border_1()
                    .border_color(if active { p.accent } else { p.border_subtle })
                    .bg(if active { p.selected } else { p.surface })
                    .text_color(if active { p.accent } else { p.text })
                    .hover(move |s| if active { s } else { s.bg(p.hover).border_color(p.border) })
                    .flex()
                    .items_center()
                    .gap(px(5.0))
                    .child(div().w(px(7.0)).h(px(7.0)).rounded(px(99.0)).bg(dot_col))
                    .child(
                        div()
                            .text_size(okami_ui::typeface::text_px(10.5))
                            .font_weight(if active { FontWeight::BOLD } else { FontWeight::MEDIUM })
                            .child(if app_has_ov {
                                format!("{}*", app.display_name())
                            } else {
                                app.display_name().to_string()
                            }),
                    ),
            );
        }

        // 2. Palco de Prévia ao Vivo (layout real do aplicativo antes de trocar!)
        let preview_app = self.theme_target_app.unwrap_or(self.theme_preview_app);
        let preview_widget = render_app_theme_preview(preview_app, &staged_spec);

        let mut preview_app_switcher = div().flex().flex_wrap().items_center().gap(px(4.0));
        if self.theme_target_app.is_none() {
            preview_app_switcher = preview_app_switcher.child(
                div()
                    .text_size(okami_ui::typeface::text_px(9.5))
                    .text_color(p.text_muted)
                    .mr(px(4.0))
                    .child("Prévia do app:"),
            );
            for app in AppId::ALL {
                let sel = self.theme_preview_app == app;
                preview_app_switcher = preview_app_switcher.child(
                    div()
                        .id(format!("theme-prev-app-{}", app.key()))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.theme_preview_app = app;
                            cx.notify();
                        }))
                        .cursor_pointer()
                        .px(px(6.0))
                        .py(px(2.0))
                        .rounded(px(6.0))
                        .bg(if sel { p.accent } else { p.surface })
                        .text_color(if sel { p.accent_fg } else { p.text_muted })
                        .text_size(okami_ui::typeface::text_px(9.5))
                        .font_weight(if sel { FontWeight::BOLD } else { FontWeight::NORMAL })
                        .child(app.display_name()),
                );
            }
        }

        let polarity_tag = match staged_spec.polarity {
            ThemePolarity::Dark => "Escuro",
            ThemePolarity::Light => "Claro",
        };
        let target_desc = match self.theme_target_app {
            Some(app) => format!("{} · {}", app.display_name(), app.role_pt()),
            None => "Toda a suíte Okami (Global)".to_string(),
        };

        let swatches_row = div()
            .flex()
            .items_center()
            .gap(px(5.0))
            .children(
                [
                    ("Rail", staged_spec.rail),
                    ("Card", staged_spec.bg),
                    ("Surf", staged_spec.surface),
                    ("Acento", staged_spec.accent),
                    ("Texto", staged_spec.text),
                ]
                .into_iter()
                .map(|(lbl, hex)| {
                    div()
                        .flex()
                        .items_center()
                        .gap(px(4.0))
                        .px(px(6.0))
                        .py(px(2.5))
                        .rounded(px(6.0))
                        .bg(p.bg)
                        .border_1()
                        .border_color(p.border_subtle)
                        .child(
                            div()
                                .w(px(10.0))
                                .h(px(10.0))
                                .rounded(px(99.0))
                                .bg(rgb(hex))
                                .border_1()
                                .border_color(p.border_subtle),
                        )
                        .child(div().text_size(okami_ui::typeface::text_px(9.0)).text_color(p.text_muted).child(lbl))
                }),
            );

        let mut action_btns = div().flex().flex_wrap().items_center().gap(px(8.0));
        if let Some(app) = self.theme_target_app {
            action_btns = action_btns
                .child(
                    div()
                        .id("theme-apply-app")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.apply_theme_to_target(false, cx);
                        }))
                        .cursor_pointer()
                        .px(px(12.0))
                        .py(px(6.0))
                        .rounded(px(p.radius))
                        .bg(p.accent)
                        .text_color(p.accent_fg)
                        .text_size(okami_ui::typeface::text_px(11.0))
                        .font_weight(FontWeight::BOLD)
                        .child(format!("✓ Aplicar só no {}", app.display_name())),
                )
                .child(
                    div()
                        .id("theme-apply-all-from-app")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.apply_theme_to_target(true, cx);
                        }))
                        .cursor_pointer()
                        .px(px(10.0))
                        .py(px(6.0))
                        .rounded(px(p.radius))
                        .bg(p.bg)
                        .border_1()
                        .border_color(p.border_subtle)
                        .hover(move |s| s.bg(p.hover).border_color(p.accent))
                        .text_size(okami_ui::typeface::text_px(10.5))
                        .child("Aplicar na suíte inteira"),
                );
            if has_override {
                action_btns = action_btns.child(
                    div()
                        .id("theme-reset-app-global")
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.reset_target_to_global(app, cx);
                        }))
                        .cursor_pointer()
                        .px(px(10.0))
                        .py(px(6.0))
                        .rounded(px(p.radius))
                        .bg(p.bg)
                        .border_1()
                        .border_color(p.border_subtle)
                        .hover(move |s| s.bg(p.hover).border_color(p.border))
                        .text_size(okami_ui::typeface::text_px(10.5))
                        .text_color(p.text_muted)
                        .child("↺ Seguir global"),
                );
            }
        } else {
            action_btns = action_btns.child(
                div()
                    .id("theme-apply-global")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.apply_theme_to_target(true, cx);
                    }))
                    .cursor_pointer()
                    .px(px(14.0))
                    .py(px(6.0))
                    .rounded(px(p.radius))
                    .bg(p.accent)
                    .text_color(p.accent_fg)
                    .text_size(okami_ui::typeface::text_px(11.0))
                    .font_weight(FontWeight::BOLD)
                    .child(if is_same_as_saved {
                        "✓ Tema global ativo (Reaplicar bordas)"
                    } else {
                        "✓ Aplicar em toda a suíte"
                    }),
            );
        }

        let stage_card = div()
            .w_full()
            .p(px(14.0))
            .rounded(px(p.card_radius))
            .bg(p.surface)
            .border_1()
            .border_color(p.border_subtle)
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(
                div()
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
                                    .text_size(okami_ui::typeface::text_px(13.0))
                                    .font_weight(FontWeight::BOLD)
                                    .child(format!("{} — {}", staged_spec.name, target_desc)),
                            )
                            .child(
                                div()
                                    .px(px(7.0))
                                    .py(px(1.5))
                                    .rounded(px(99.0))
                                    .bg(p.bg)
                                    .border_1()
                                    .border_color(p.border_subtle)
                                    .text_size(okami_ui::typeface::text_px(9.5))
                                    .text_color(p.text_muted)
                                    .child(polarity_tag),
                            ),
                    )
                    .child(
                        div()
                            .px(px(8.0))
                            .py(px(2.0))
                            .rounded(px(99.0))
                            .bg(if is_same_as_saved { p.selected } else { p.bg })
                            .border_1()
                            .border_color(if is_same_as_saved { p.ok } else { p.accent })
                            .text_size(okami_ui::typeface::text_px(9.5))
                            .font_weight(FontWeight::BOLD)
                            .text_color(if is_same_as_saved { p.ok } else { p.accent })
                            .child(if is_same_as_saved {
                                "✓ ATIVO"
                            } else {
                                "PRÉVIA · NÃO APLICADO"
                            }),
                    ),
            )
            .child(preview_widget)
            .when(self.theme_target_app.is_none(), |el| el.child(preview_app_switcher))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .child(swatches_row)
                    .child(action_btns),
            );

        // 3. Catálogo dos 10 temas (5 Escuros + 5 Claros) + Customizados Lua
        let render_theme_card = |spec: &ThemeSpec, cx: &mut Context<Self>| {
            let tid = spec.id.clone();
            let is_staged = self.theme_preview_id.eq_ignore_ascii_case(&spec.id);
            let is_saved = saved_id_for_target.eq_ignore_ascii_case(&spec.id);
            let rail_c = rgb(spec.rail);
            let bg_c = rgb(spec.bg);
            let surf_c = rgb(spec.surface);
            let acc_c = rgb(spec.accent);

            div()
                .id(format!("theme-card-{}", spec.id))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.theme_preview_id = tid.clone();
                    cx.notify();
                }))
                .cursor_pointer()
                .w(px(134.0))
                .p(px(8.0))
                .rounded(px(p.radius))
                .bg(if is_staged { p.selected } else { p.bg })
                .border_1()
                .border_color(if is_staged { p.accent } else { p.border_subtle })
                .hover(move |s| if is_staged { s } else { s.bg(p.hover).border_color(p.border) })
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(
                    // Mini 4-layer color strip
                    div()
                        .w_full()
                        .h(px(22.0))
                        .rounded(px(6.0))
                        .overflow_hidden()
                        .border_1()
                        .border_color(p.border_subtle)
                        .flex()
                        .child(div().flex_1().h_full().bg(rail_c))
                        .child(div().flex_1().h_full().bg(bg_c))
                        .child(div().flex_1().h_full().bg(surf_c))
                        .child(div().w(px(24.0)).h_full().bg(acc_c)),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(4.0))
                        .child(
                            div()
                                .text_size(okami_ui::typeface::text_px(11.0))
                                .font_weight(FontWeight::BOLD)
                                .text_color(if is_staged { p.accent } else { p.text })
                                .child(spec.name.clone()),
                        )
                        .when(is_saved, |el| {
                            el.child(
                                div()
                                    .text_size(okami_ui::typeface::text_px(9.0))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(p.ok)
                                    .child("●"),
                            )
                        }),
                )
                .child(
                    div()
                        .text_size(okami_ui::typeface::text_px(9.5))
                        .text_color(p.text_muted)
                        .overflow_x_hidden()
                        .whitespace_nowrap()
                        .child(spec.subtitle.clone()),
                )
        };

        let dark_themes: Vec<&ThemeSpec> = all_themes
            .iter()
            .filter(|t| t.polarity == ThemePolarity::Dark)
            .collect();
        let light_themes: Vec<&ThemeSpec> = all_themes
            .iter()
            .filter(|t| t.polarity == ThemePolarity::Light)
            .collect();

        let mut dark_grid = div().flex().flex_wrap().gap(px(8.0));
        for spec in &dark_themes {
            dark_grid = dark_grid.child(render_theme_card(spec, cx));
        }

        let mut light_grid = div().flex().flex_wrap().gap(px(8.0));
        for spec in &light_themes {
            light_grid = light_grid.child(render_theme_card(spec, cx));
        }

        div()
            .flex()
            .flex_col()
            .gap(px(14.0))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .text_size(okami_ui::typeface::text_px(10.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(p.text_muted)
                            .child("SELECIONE O ALVO (GLOBAL OU CADA APP INDEPENDENTE · * = TEMA PRÓPRIO)"),
                    )
                    .child(target_strip),
            )
            .child({
                let prefs=okami_ui::typeface::Typography::current();
                let mut row=div().flex().flex_wrap().gap_4();
                for (group,(title,choices)) in [("Fonte",["Mono","Sans","Serifada","Typewriter"]),("Tamanho",["100%","110%","120%","130%"]),("Cor do texto",["Tema","Branco","Preto","Creme"])].into_iter().enumerate(){
                    let index=[prefs.font,prefs.size,prefs.color][group];
                    let mut field=div().w(px(164.)).flex().flex_col().gap_1().child(div().text_size(px(11.)).text_color(p.text_muted).child(title))
                        .child(div().id(("type-select",group)).cursor_pointer().py_1().border_b_1().border_color(p.border_subtle).child(format!("{}    ▾",choices[index])).on_click(cx.listener(move|this,_,_,cx|{this.font_menu=if this.font_menu==Some(group){None}else{Some(group)};cx.notify();})));
                    if self.font_menu==Some(group){
                        for (idx,label) in choices.into_iter().enumerate(){
                            field=field.child(div().id(("font-item",group*4+idx)).cursor_pointer().p_1().hover(move|s|s.bg(p.hover)).child(label).on_click(cx.listener(move|this,_,_,cx|{
                                let mut next=prefs;
                                match group{0=>next.font=idx,1=>next.size=idx,_=>next.color=idx}
                                this.font_menu=None;
                                if let Err(e)=next.save(){this.show_toast(e.to_string(),false,cx)}
                                cx.notify();
                            })));
                        }
                    }
                    row=row.child(field);
                }
                row
            })
            .child(stage_card)
            .child(self.section_heading("TEMAS ESCUROS", dark_themes.len()))
            .child(dark_grid)
            .child(self.section_heading("TEMAS CLAROS", light_themes.len()))
            .child(light_grid)
            .child(
                div()
                    .px(px(12.0))
                    .py(px(8.0))
                    .rounded(px(p.radius))
                    .bg(p.surface)
                    .border_1()
                    .border_color(p.border_subtle)
                    .text_size(okami_ui::typeface::text_px(10.0))
                    .text_color(p.text_muted)
                    .child("Motor Lua 5.4: escolhas salvas atomicamente em ~/.config/okami/overrides.lua · crie temas próprios em ~/.config/okami/init.lua"),
            )
    }

    // =========================================================================
    // TAB 1: REDE
    // =========================================================================

    fn render_network_tab(&self, cx: &mut Context<Self>) -> impl IntoElement {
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
            .p(px(12.0))
            .bg(p.surface)
            .border_1()
            .border_color(p.border_subtle)
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(okami_ui::typeface::text_px(11.0))
                            .font_weight(FontWeight::BOLD)
                            .child("󰒓 FERRAMENTAS DE DIAGNÓSTICO SEGURO"),
                    )
                    .child(
                        div()
                            .text_size(okami_ui::typeface::text_px(10.0))
                            .text_color(p.ok)
                            .child("✓ Guardrail ativo (sem EEE / auto-neg destrutivo)"),
                    ),
            )
            .child(
                div()
                    .flex()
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
                    .p(px(12.0))
                    .border_1()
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
        for prof in &self.net.profiles {
            prof_list = prof_list.child(self.render_nm_profile_row(prof, cx));
        }
        if self.net.profiles.is_empty() {
            prof_list = prof_list.child(
                div()
                    .p(px(10.0))
                    .border_1()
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
            .child(self.tool_btn("edit-network","Criar, editar ou excluir conexões…",cx.listener(|this,_,_,cx|{
                if let Err(e)=Command::new("nm-connection-editor").spawn(){this.show_toast(e.to_string(),false,cx);}
            })))
            .child(prof_list)
            .when(!self.net.bluetooth.is_empty(),|d|{
                let mut list=div().flex().flex_col().gap_3().child("Bluetooth");
                for (i,dev) in self.net.bluetooth.iter().enumerate(){
                    let device=dev.clone();
                    let action=match (dev.adapter,dev.connected){(true,true)=>"Desligar",(true,false)=>"Ligar",(false,true)=>"Desconectar",_=>"Conectar"};
                    list=list.child(div().flex().justify_between().child(dev.label.clone()).child(self.tool_btn(("bt",i),action,cx.listener(move|_,_,_,cx|{
                        let target=device.clone();
                        cx.spawn(async move|this,cx|{
                            let result=cx.background_executor().spawn(async move{crate::bluetooth::toggle(target)}).await;
                            let _=this.update(cx,|view,cx|{
                                if let Err(e)=result{view.show_toast(e,false,cx);}
                                view.refresh_tab(ChoTab::Network,cx);
                            });
                        }).detach();
                    }))));
                }
                d.child(list).child(self.tool_btn("edit-bt","Bluetooth · dispositivos e pareamento",cx.listener(|this,_,_,cx|{
                if let Err(e)=Command::new("blueman-manager").spawn(){this.show_toast(format!("Instale o Blueman para parear dispositivos. {e}"),false,cx);}
            })))})
    }

    fn render_interface_card(&self, iface: &NetInterface, cx: &mut Context<Self>) -> impl IntoElement {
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
            .border_color(if iface.is_up { p.border } else { p.border_subtle })
            .bg(p.bg)
            .flex()
            .flex_col()
            .child(
                div()
                    .px(px(12.0))
                    .py(px(9.0))
                    .bg(if iface.is_up { p.surface } else { p.surface_alt })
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
                            .child(div().text_size(okami_ui::typeface::text_px(14.0)).child(icon))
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
                                                view.refresh_tab(ChoTab::Network, cx);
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
            .border_color(if prof.active { p.border } else { p.border_subtle })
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
                                            view.refresh_tab(ChoTab::Network, cx);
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

    // =========================================================================
    // TAB 2: ÁUDIO
    // =========================================================================

    fn render_audio_tab(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;

        if !self.audio_loaded {
            return div()
                .text_size(okami_ui::typeface::text_px(12.0))
                .text_color(p.text_muted)
                .child("Consultando PipeWire e dispositivos de áudio...");
        }

        // 1. PipeWire Tools & Anti-Stutter Quantum Bar
        let cur_min_q = self.audio.min_quantum.as_str();
        let mut quantum_row = div().flex().items_center().gap(px(5.0));
        for (val, label) in [(32u32, "32 Padrão"), (512u32, "512 Estável"), (1024u32, "1024 Anti-Stutter")] {
            let active = cur_min_q == val.to_string();
            quantum_row = quantum_row.child(
                div()
                    .id(format!("pw-minq-{val}"))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        match set_pipewire_min_quantum(val) {
                            Ok(m) => {
                                this.audio.min_quantum = val.to_string();
                                this.show_toast(m, true, cx);
                            }
                            Err(e) => this.show_toast(e, false, cx),
                        }
                    }))
                    .cursor_pointer()
                    .px(px(10.0))
                    .py(px(4.0))
                    .rounded(px(99.0))
                    .border_1()
                    .border_color(if active { p.accent } else { p.border_subtle })
                    .bg(if active { p.accent } else { p.bg })
                    .text_color(if active { p.accent_fg } else { p.text })
                    .text_size(okami_ui::typeface::text_px(10.5))
                    .font_weight(if active { FontWeight::BOLD } else { FontWeight::NORMAL })
                    .when(!active, |el| el.hover(move |s| s.bg(p.hover).border_color(p.border)))
                    .child(label),
            );
        }

        let pw_tools = div()
            .w_full()
            .p(px(13.0))
            .rounded(px(p.card_radius))
            .bg(translucent_surface(&p.raw))
            .border_1()
            .border_color(translucent_border(&p.raw))
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(okami_ui::typeface::text_px(11.0))
                            .font_weight(FontWeight::BOLD)
                            .child("󰒓 FERRAMENTAS & ESTABILIDADE PIPEWIRE"),
                    )
                    .child(
                        div()
                            .flex()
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
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex()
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
                                                    view.refresh_tab(ChoTab::Audio, cx);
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

        // 2. Output Sinks
        let mut sinks_col = div().flex().flex_col().gap(px(8.0));
        for (idx, dev) in self.audio.sinks.iter().enumerate() {
            if self.show_outputs || dev.is_default || self.audio.streams.iter().any(|st|st.sink_id==dev.id){
                sinks_col = sinks_col.child(self.render_audio_device_card(dev, idx, false, cx));
            }
        }

        // 3. Per-App Streams
        let mut streams_col = div().flex().flex_col().gap(px(6.0));
        if self.audio.streams.is_empty() {
            streams_col = streams_col.child(
                div()
                    .px(px(12.0))
                    .py(px(10.0))
                    .border_1()
                    .border_color(p.border_subtle)
                    .bg(p.surface_alt)
                    .text_size(okami_ui::typeface::text_px(11.0))
                    .text_color(p.text_muted)
                    .child("Nenhum aplicativo reproduzindo áudio neste momento (abra música, vídeo ou Discord e aperte F5)."),
            );
        } else {
            for (idx, st) in self.audio.streams.iter().enumerate() {
                streams_col = streams_col.child(self.render_audio_stream_row(st, idx, cx));
            }
        }

        // 4. Input Sources
        if self.active_tab == ChoTab::Mixer {
            return div().flex().flex_col().gap_3().child(streams_col)
                .child(self.tool_btn("audio-settings","Configurar áudio",cx.listener(|this,_,_,cx|this.switch_tab(ChoTab::Audio,cx))));
        }
        let mut sources_col = div().flex().flex_col().gap(px(8.0));
        for (idx, dev) in self.audio.sources.iter().enumerate() {
            sources_col = sources_col.child(self.render_audio_device_card(dev, idx, true, cx));
        }

        // 5. Sound Card Profiles
        let mut cards_col = div().flex().flex_col().gap(px(8.0));
        for card in &self.audio.cards {
            if !card.profiles.is_empty() {
                cards_col = cards_col.child(self.render_audio_card_profiles(card, cx));
            }
        }

        div()
            .flex()
            .flex_col()
            .gap(px(14.0))
            .child(div().id("auto-route").cursor_pointer().text_color(p.accent)
                .child(if self.auto_route{"☑ Permitir troca automática ao desconectar"}else{"☐ Permitir troca automática ao desconectar"})
                .on_click(cx.listener(|this,_,_,cx|{
                    if write_atomic_str(&okami_core::lua_config::config_dir().join("auto-route"),if this.auto_route{"0"}else{"1"}).is_ok(){this.auto_route=!this.auto_route;cx.notify();}
                    else{this.show_toast("Falha ao salvar preferência",false,cx);}
                })))
            .child({
                let mut row=div().flex().flex_wrap().gap_3().child("Medidor");
                for (i,label) in crate::meter::STYLES.into_iter().enumerate(){
                    row=row.child(div().id(("meter",i)).cursor_pointer().text_color(if i==self.meter_style{p.accent}else{p.text_muted}).child(label)
                        .on_click(cx.listener(move|this,_,_,cx|{
                            if write_atomic_str(&crate::meter::path(),label).is_ok(){this.meter_style=i;cx.notify();}
                            else{this.show_toast("Falha ao salvar medidor",false,cx);}
                        })));
                }
                row
            })
            .child(div().id("audio-boost").cursor_pointer().text_color(p.accent)
                .on_click(cx.listener(|this,_,_,cx|{let next=!this.boost;
                    if write_atomic_str(&runtime_pid_file("okami-audio").with_extension("boost"),if next{"1"}else{"0"}).is_ok(){this.boost=next;}else{this.show_toast("Não foi possível salvar a amplificação",false,cx);}
                    cx.notify();}))
                .child(if self.boost{"☑ Amplificação até 200% · risco de distorção"}else{"☐ Permitir amplificação até 200% nesta sessão"}))
            .child(self.tool_btn("follow-default","Mover reproduções atuais para a saída padrão",cx.listener(|this,_,_,cx|{
                if let Some(sink)=this.audio.sinks.iter().find(|s|s.is_default){
                    let failed=this.audio.streams.iter().filter(|st|st.sink_id!=sink.id && move_stream_to_sink(st.id,&sink.name).is_err()).count();
                    this.show_toast(if failed==0{"Roteamento atualizado"}else{"Alguns aplicativos recusaram a mudança"},failed==0,cx);
                    this.refresh_tab(ChoTab::Audio,cx);
                }
            })))
            .child(self.section_heading("SAÍDAS DE ÁUDIO (FONES / CAIXAS)", self.audio.sinks.len()))
            .child(sinks_col)
            .child(self.tool_btn("more-outputs",if self.show_outputs{"Mostrar apenas as saídas em uso"}else{"+ Adicionar saída · ver dispositivos disponíveis"},cx.listener(|this,_,_,cx|{
                this.show_outputs=!this.show_outputs;
                this.refresh_tab(ChoTab::Audio,cx);cx.notify();
            })))
            .child(self.section_heading("MIXER POR APLICATIVO", self.audio.streams.len()))
            .child(streams_col)
            .child(self.section_heading("ENTRADAS / MICROFONES", self.audio.sources.len()))
            .child(sources_col)
            .child(self.section_heading("PERFIS DE PLACA DE SOM", self.audio.cards.len()))
            .child(cards_col)
            .child(pw_tools)
    }

    fn render_audio_device_card(
        &self,
        dev: &AudioDevice,
        idx: usize,
        is_source: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let p = self.palette;
        let kind_tag = if is_source { "src" } else { "snk" };
        let icon = if is_source {
            if dev.muted { "󰍭" } else { "󰍬" }
        } else if dev.muted {
            "󰝟"
        } else {
            "󰕾"
        };

        let limit=if self.boost && !is_source {200}else{100};
        let clamped_pct = dev.volume_pct.min(limit);
        let name_def = dev.name.clone();
        let name_mute = dev.name.clone();
        let name_dn = dev.name.clone();
        let name_up = dev.name.clone();
        let cur_vol = clamped_pct;

        div()
            .w_full()
            .p(px(12.0))
            .rounded(px(p.card_radius))
            .border_1()
            .border_color(if dev.is_default { p.accent } else { p.border_subtle })
            .bg(translucent_surface(&p.raw))
            .flex()
            .flex_col()
            .gap(px(9.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child({let name=dev.name.clone();div().id(format!("mute-icon-{kind_tag}-{idx}")).cursor_pointer().text_size(okami_ui::typeface::text_px(16.)).child(icon).on_click(cx.listener(move |this,_,_,cx|{
                                let result=if is_source{toggle_source_mute(&name)}else{toggle_sink_mute(&name)};
                                match result{Ok(())=>this.refresh_tab(ChoTab::Audio,cx),Err(e)=>this.show_toast(e,false,cx)}
                            }))})
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .child(
                                        div()
                                            .text_size(okami_ui::typeface::text_px(12.5))
                                            .font_weight(FontWeight::BOLD)
                                            .child(dev.description.clone()),
                                    )
                                    .child(
                                        div()
                                            .text_size(okami_ui::typeface::text_px(10.0))
                                            .text_color(p.text_muted)
                                            .child(format!("#{} · {}", dev.id, dev.state)),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .id(format!("aud-{kind_tag}-{idx}-mute"))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        let res = if is_source {
                                            toggle_source_mute(&name_mute)
                                        } else {
                                            toggle_sink_mute(&name_mute)
                                        };
                                        if let Err(e) = res {
                                            this.show_toast(e, false, cx);
                                        } else {
                                            let list = if is_source {
                                                &mut this.audio.sources
                                            } else {
                                                &mut this.audio.sinks
                                            };
                                            if let Some(d) = list.iter_mut().find(|d| d.name == name_mute) {
                                                d.muted = !d.muted;
                                            }
                                            cx.notify();
                                        }
                                    }))
                                    .cursor_pointer()
                                    .px(px(8.0))
                                    .py(px(4.0))
                                    .border_1()
                                    .border_color(if dev.muted { p.danger } else { p.border_subtle })
                                    .bg(if dev.muted { p.danger_bg } else { p.bg })
                                    .text_color(if dev.muted { p.danger } else { p.text })
                                    .hover(move |s| s.bg(p.hover))
                                    .text_size(okami_ui::typeface::text_px(10.5))
                                    .child(if dev.muted { "Mudo" } else { "Silenciar" }),
                            )
                            .child(if dev.is_default {
                                div()
                                    .px(px(8.0))
                                    .py(px(4.0))
                                    .bg(p.accent)
                                    .text_color(p.accent_fg)
                                    .text_size(okami_ui::typeface::text_px(10.5))
                                    .font_weight(FontWeight::BOLD)
                                    .child("✓ PADRÃO")
                                    .into_any_element()
                            } else {
                                div()
                                    .id(format!("aud-{kind_tag}-{idx}-def"))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        let res = if is_source {
                                            set_default_source(&name_def)
                                        } else {
                                            set_default_sink(&name_def)
                                        };
                                        match res {
                                            Ok(()) => {
                                                this.show_toast("✓ Dispositivo padrão alterado", true, cx);
                                                this.refresh_tab(ChoTab::Audio, cx);
                                            }
                                            Err(e) => this.show_toast(e, false, cx),
                                        }
                                    }))
                                    .cursor_pointer()
                                    .px(px(8.0))
                                    .py(px(4.0))
                                    .border_1()
                                    .border_color(p.border_subtle)
                                    .bg(p.bg)
                                    .hover(move |s| s.bg(p.hover).border_color(p.border))
                                    .text_size(okami_ui::typeface::text_px(10.5))
                                    .child("Definir padrão")
                                    .into_any_element()
                            }),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        div()
                            .id(format!("aud-{kind_tag}-{idx}-dn"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let next = cur_vol.saturating_sub(5);
                                let res = if is_source {
                                    set_source_volume(&name_dn, next)
                                } else {
                                    set_sink_volume(&name_dn, next)
                                };
                                if let Err(e) = res {
                                    this.show_toast(e, false, cx);
                                } else {
                                    let list = if is_source {
                                        &mut this.audio.sources
                                    } else {
                                        &mut this.audio.sinks
                                    };
                                    if let Some(d) = list.iter_mut().find(|d| d.name == name_dn) {
                                        d.volume_pct = next;
                                    }
                                    cx.notify();
                                }
                            }))
                            .cursor_pointer()
                            .px(px(7.0))
                            .py(px(3.0))
                            .border_1()
                            .border_color(p.border_subtle)
                            .hover(move |s| s.bg(p.hover).border_color(p.border))
                            .text_size(okami_ui::typeface::text_px(11.0))
                            .child("-5%"),
                    )
                    .child({
                        let mut segs = div()
                            .flex_1()
                            .h(px(14.0))
                            .border_1()
                            .border_color(p.border_subtle)
                            .bg(p.bar_track)
                            .flex()
                            .items_center();
                        for step in 0..=limit/5 {
                            let pct = step * 5;
                            let filled = clamped_pct >= pct;
                            let n = dev.name.clone();
                            let drag_name=n.clone();
                            segs = segs.child(
                                div()
                                    .id(format!("aud-{kind_tag}-{idx}-seg-{pct}"))
                                    .on_mouse_move(cx.listener(move|this,ev:&gpui::MouseMoveEvent,_,cx|{
                                        if ev.pressed_button!=Some(MouseButton::Left){return;}
                                        let list=if is_source{&mut this.audio.sources}else{&mut this.audio.sinks};
                                        if let Some(d)=list.iter_mut().find(|d|d.name==drag_name && d.volume_pct!=pct){
                                            let res=if is_source{set_source_volume(&drag_name,pct)}else{set_sink_volume(&drag_name,pct)};
                                            if res.is_ok(){d.volume_pct=pct;cx.notify();}
                                        }
                                    }))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        let res = if is_source {
                                            set_source_volume(&n, pct)
                                        } else {
                                            set_sink_volume(&n, pct)
                                        };
                                        if let Err(e) = res {
                                            this.show_toast(e, false, cx);
                                        } else {
                                            let list = if is_source {
                                                &mut this.audio.sources
                                            } else {
                                                &mut this.audio.sinks
                                            };
                                            if let Some(d) = list.iter_mut().find(|d| d.name == n) {
                                                d.volume_pct = pct;
                                            }
                                            cx.notify();
                                        }
                                    }))
                                    .cursor_pointer()
                                    .flex_1()
                                    .h_full()
                                    .bg(if filled {
                                        if dev.muted { p.text_muted } else { p.bar_fill }
                                    } else {
                                        p.bar_track
                                    })
                                    .hover(move |s| {
                                        s.bg(if filled { p.border } else { p.selected })
                                    }),
                            );
                        }
                        segs
                    })
                    .child(
                        div()
                            .w(px(38.0))
                            .text_size(okami_ui::typeface::text_px(11.5))
                            .font_weight(FontWeight::BOLD)
                            .text_color(if dev.muted { p.text_muted } else { p.text })
                            .child(format!("{clamped_pct}%")),
                    )
                    .child(
                        div()
                            .id(format!("aud-{kind_tag}-{idx}-up"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let next = (cur_vol + 5).min(limit);
                                let res = if is_source {
                                    set_source_volume(&name_up, next)
                                } else {
                                    set_sink_volume(&name_up, next)
                                };
                                if let Err(e) = res {
                                    this.show_toast(e, false, cx);
                                } else {
                                    let list = if is_source {
                                        &mut this.audio.sources
                                    } else {
                                        &mut this.audio.sinks
                                    };
                                    if let Some(d) = list.iter_mut().find(|d| d.name == name_up) {
                                        d.volume_pct = next;
                                    }
                                    cx.notify();
                                }
                            }))
                            .cursor_pointer()
                            .px(px(7.0))
                            .py(px(3.0))
                            .border_1()
                            .border_color(p.border_subtle)
                            .hover(move |s| s.bg(p.hover).border_color(p.border))
                            .text_size(okami_ui::typeface::text_px(11.0))
                            .child("+5%"),
                    )
                    ,
            )
    }

    fn adjust_stream(&mut self,id:u32,pct:u32,cx:&mut Context<Self>){
        let value=pct.min(if self.boost {200}else{100});
        if let Some(st)=self.audio.streams.iter_mut().find(|s|s.id==id && s.volume_pct!=value){
            match set_stream_volume(id,value){
                Ok(())=>{st.volume_pct=value;cx.notify();}
                Err(e)=>self.show_toast(e,false,cx)
            }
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
        let limit=if self.boost {200}else{100};
        let vol = st.volume_pct.min(limit);

        let mut sink_pills = div().flex().flex_wrap().items_center().gap(px(4.0));
        for sink in &self.audio.sinks {
            let active = sink.id == st.sink_id;
            let sink_name = sink.name.clone();
            let short_desc = truncate_chars(&sink.description, 24);
            sink_pills = sink_pills.child(
                div()
                    .id(format!("st-{idx}-mv-{}", sink.id))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        match move_stream_to_sink(stream_id, &sink_name) {
                            Ok(()) => {
                                this.show_toast("✓ Saída do app alterada", true, cx);
                                this.refresh_tab(ChoTab::Audio, cx);
                            }
                            Err(e) => this.show_toast(e, false, cx),
                        }
                    }))
                    .cursor_pointer()
                    .px(px(7.0))
                    .py(px(2.0))
                    .border_1()
                    .border_color(if active { p.accent } else { p.border_subtle })
                    .bg(if active { p.accent } else { p.bg })
                    .text_color(if active { p.accent_fg } else { p.text_muted })
                    .text_size(okami_ui::typeface::text_px(10.0))
                    .when(!active, |el| el.hover(move |s| s.bg(p.hover).border_color(p.border)))
                    .child(short_desc),
            );
        }

        div()
            .w_full()
            .p(px(10.0))
            .border_1()
            .border_color(p.border_subtle)
            .bg(p.bg)
            .flex()
            .flex_col()
            .gap(px(7.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .text_size(okami_ui::typeface::text_px(12.0))
                                    .font_weight(FontWeight::BOLD)
                                    .child(st.app_name.clone()),
                            )
                            .when(!st.media_name.is_empty(), |el| {
                                el.child(
                                    div()
                                        .text_size(okami_ui::typeface::text_px(10.5))
                                        .text_color(p.text_muted)
                                        .child(format!("— {}", truncate_chars(&st.media_name, 42))),
                                )
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(5.0))
                            .child(
                                div()
                                    .id(format!("st-{idx}-dn"))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        let next = vol.saturating_sub(10);
                                        match set_stream_volume(stream_id, next) {
                                            Ok(()) => {
                                                if let Some(s) = this.audio.streams.iter_mut().find(|s| s.id == stream_id) {
                                                    s.volume_pct = next;
                                                }
                                                cx.notify();
                                            }
                                            Err(_) => this.refresh_tab(ChoTab::Audio, cx),
                                        }
                                    }))
                                    .cursor_pointer()
                                    .px(px(6.0))
                                    .py(px(2.0))
                                    .border_1()
                                    .border_color(p.border_subtle)
                                    .hover(move |s| s.bg(p.hover))
                                    .text_size(okami_ui::typeface::text_px(10.5))
                                    .child("-10%"),
                            )
                            .child(
                                div()
                                    .w(px(36.0))
                                    .text_size(okami_ui::typeface::text_px(11.0))
                                    .font_weight(FontWeight::BOLD)
                                    .child(format!("{vol}%")),
                            )
                            .child(
                                div()
                                    .id(format!("st-{idx}-up"))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        let next = (vol + 10).min(limit);
                                        match set_stream_volume(stream_id, next) {
                                            Ok(()) => {
                                                if let Some(s) = this.audio.streams.iter_mut().find(|s| s.id == stream_id) {
                                                    s.volume_pct = next;
                                                }
                                                cx.notify();
                                            }
                                            Err(_) => this.refresh_tab(ChoTab::Audio, cx),
                                        }
                                    }))
                                    .cursor_pointer()
                                    .px(px(6.0))
                                    .py(px(2.0))
                                    .border_1()
                                    .border_color(p.border_subtle)
                                    .hover(move |s| s.bg(p.hover))
                                    .text_size(okami_ui::typeface::text_px(10.5))
                                    .child("+10%"),
                            )
                            .child(
                                div()
                                    .id(format!("st-{idx}-mute"))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        match toggle_stream_mute(stream_id) {
                                            Ok(()) => {
                                                if let Some(s) = this.audio.streams.iter_mut().find(|s| s.id == stream_id) {
                                                    s.muted = !s.muted;
                                                }
                                                cx.notify();
                                            }
                                            Err(_) => this.refresh_tab(ChoTab::Audio, cx),
                                        }
                                    }))
                                    .cursor_pointer()
                                    .px(px(7.0))
                                    .py(px(2.0))
                                    .border_1()
                                    .border_color(if st.muted { p.danger } else { p.border_subtle })
                                    .bg(if st.muted { p.danger_bg } else { p.bg })
                                    .text_color(if st.muted { p.danger } else { p.text })
                                    .text_size(okami_ui::typeface::text_px(10.5))
                                    .child(if st.muted { "Mudo" } else { "󰕾" }),
                            ),
                    ),
            )
            .when_some(self.meters.get(&(stream_id,st.sink_id)),|d,m|{
                let mut signal=div().flex().items_center().h(px(16.)).w_full();
                for i in 0..40{
                    signal=signal.child(div().flex_1().h(px(crate::meter::height(self.meter_style,i)))
                        .when(self.meter_style>1,|d|d.mr(px(2.)))
                        .bg(if i*100 < m.level as usize*40{p.accent}else{p.bar_track}));
                }
                d.child(signal)
            })
            .child({
                let mut bar=div().flex().w_full().h(px(16.)).rounded_md().overflow_hidden();
                for n in 0..=limit/5 {
                    let value=n*5;
                    bar=bar.child(div().id(format!("stream-{stream_id}-{n}")).flex_1().h_full().cursor_pointer()
                        .bg(if vol==0||value>vol{p.bar_track}else if st.muted{p.text_muted}else if value>100{p.danger}else{p.bar_fill})
                        .on_mouse_down(MouseButton::Left,cx.listener(move|this,_,_,cx|this.adjust_stream(stream_id,value,cx)))
                        .on_mouse_move(cx.listener(move|this,e:&gpui::MouseMoveEvent,_,cx|{
                            if e.pressed_button==Some(MouseButton::Left){this.adjust_stream(stream_id,value,cx);}
                        })));
                }
                bar
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(
                        div()
                            .text_size(okami_ui::typeface::text_px(10.0))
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
        let shown=card.profiles.iter().enumerate().filter(|(_,profile)|expanded||profile.0==card.active_profile);
        let hidden_count=card.profiles.len();
        let mut pills=div().flex().flex_col().gap_1();
        for (p_idx, (pkey, pdesc)) in shown {
            let active = *pkey == card.active_profile;
            let cname = card.name.clone();
            let key_clone = pkey.clone();
            pills = pills.child(
                div()
                    .id(format!("card-{}-p{p_idx}", card.id))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        match set_card_profile(&cname, &key_clone) {
                            Ok(()) => {
                                this.show_toast("✓ Perfil da placa atualizado", true, cx);
                                this.refresh_tab(ChoTab::Audio, cx);
                            }
                            Err(e) => this.show_toast(e, false, cx),
                        }
                    }))
                    .cursor_pointer()
                    .px(px(10.0))
                    .py(px(5.0))
                    .rounded(px(99.0))
                    .border_1()
                    .border_color(if active { p.accent } else { p.border_subtle })
                    .bg(if active { p.accent } else { p.bg })
                    .text_color(if active { p.accent_fg } else { p.text })
                    .text_size(okami_ui::typeface::text_px(10.5))
                    .font_weight(if active { FontWeight::BOLD } else { FontWeight::NORMAL })
                    .when(!active, |el| el.hover(move |s| s.bg(p.hover).border_color(p.accent)))
                    .child(pdesc.clone())
                    .when(expanded,|d|d.child(div().text_size(px(11.)).child(
                        if pkey=="off"{"Desativa esta placa."}
                        else if pkey=="pro-audio"{"Disponibiliza canais individuais para produção de áudio."}
                        else if pkey.contains("input:")&&pkey.contains("output:"){"Duplex · reproduz e grava ao mesmo tempo."}
                        else if pkey.contains("input:"){"Entrada · captura áudio do microfone ou da linha."}
                        else if pkey.contains("hdmi"){"Saída digital para monitor ou TV."}
                        else{"Saída · reproduz áudio neste dispositivo."}))),
            );
        }

        let card_id = card.id;
        if hidden_count > 0 || expanded {
            pills = pills.child(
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
                    .cursor_pointer()
                    .px(px(9.0))
                    .py(px(5.0))
                    .rounded(px(99.0))
                    .border_1()
                    .border_color(p.border_subtle)
                    .bg(p.surface)
                    .hover(move |s| s.bg(p.hover).border_color(p.border))
                    .text_size(okami_ui::typeface::text_px(10.0))
                    .text_color(p.text_muted)
                    .child(if expanded {
                        "Menos ▴".to_string()
                    } else {
                        format!("Escolher perfil ({hidden_count}) ▾")
                    }),
            );
        }

        div()
            .w_full()
            .p(px(12.0))
            .rounded(px(p.card_radius))
            .border_1()
            .border_color(translucent_border(&p.raw))
            .bg(translucent_surface(&p.raw))
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(okami_ui::typeface::text_px(12.0))
                            .font_weight(FontWeight::BOLD)
                            .child(card.description.clone()),
                    )
                    .child(self.badge_muted(format!("Card #{}", card.id))),
            )
            .child(pills)
    }

    // =========================================================================
    // TAB 3: TELA
    // =========================================================================

    fn render_display_tab(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;

        if !self.monitors_loaded {
            return div()
                .text_size(okami_ui::typeface::text_px(12.0))
                .text_color(p.text_muted)
                .child("Consultando monitores via Hyprland...");
        }

        let mut root = div().flex().flex_col().gap(px(14.0));

        let mut icons=div().flex().flex_wrap().gap_2();
        for key in AppId::ALL.into_iter().map(|app|app.key()).chain(["folder","file","ext.pdf","ext.rs","ext.png","notification"]){
            let glyph=okami_ui::icons::glyph(key,"·");
            icons=icons.child(div().id(format!("glyph-{key}")).cursor_pointer().rounded_md().bg(p.surface).px_2().py_1()
                .child(format!("{glyph}  {key}"))
                .on_click(cx.listener(move|this,ev:&gpui::ClickEvent,_,cx|{
                    let symbol=if ev.modifiers().shift{cx.read_from_clipboard().and_then(|v|v.text()).unwrap_or_default()}else{
                        match okami_ui::icons::glyph(key,"").as_str(){""=>"◆","◆"=>"○","○"=>"✦",_=>""}.to_string()
                    };
                    match okami_ui::icons::set(key,symbol.trim()){Ok(())=>cx.notify(),Err(e)=>this.show_toast(e,false,cx)}
                })));
        }
        root=root.child("Ícones · clique para alternar, Shift + clique para colar um símbolo. Reabra os apps.").child(icons);
        // 10-Second Auto-Revert Safety Banner!
        if let Some(pending) = &self.pending_revert {
            root = root.child(
                div()
                    .w_full()
                    .p(px(12.0))
                    .bg(p.danger_bg)
                    .border_1()
                    .border_color(p.warn)
                    .flex()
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
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .id("btn-disp-revert-now")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.revert_display_now(cx);
                                    }))
                                    .cursor_pointer()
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
                                    .cursor_pointer()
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
                .p(px(12.0))
                .bg(p.surface)
                .border_1()
                .border_color(p.border_subtle)
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(
                    div()
                        .flex()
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
                        .flex()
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
                                        this.refresh_tab(ChoTab::Display, cx);
                                    }
                                    Err(e) => this.show_toast(e, false, cx),
                                }),
                            ))
                        })
                        .child(self.tool_btn(
                            "disp-tool-reload",
                            "󰑐 Restaurar hyprland.lua",
                            cx.listener(|this, _, _, cx| {
                                let _ = Command::new("hyprctl").arg("reload").output();
                                this.cancel_guard(); this.pending_revert = None;
                                this.revert_gen = this.revert_gen.wrapping_add(1);
                                this.show_toast(
                                    "✓ Config de monitor recarregada do hyprland.lua",
                                    true,
                                    cx,
                                );
                                this.refresh_tab(ChoTab::Display, cx);
                            }),
                        )),
                ),
        );

        for mon in &self.monitors {
            root = root.child(self.render_monitor_card(mon, cx));
        }

        root.child(div().flex().flex_wrap().gap_3()
            .child(self.tool_btn("screen-off","Apagar tela",cx.listener(|this,_,_,cx|{
                let script=r#"hl.config({misc={mouse_move_enables_dpms=true,key_press_enables_dpms=true}}); hl.dispatch(hl.dsp.dpms({action="off"}))"#;
                if !Command::new("hyprctl").args(["eval",script]).status().is_ok_and(|s|s.success()){this.show_toast("Não foi possível apagar a tela",false,cx);}
            })))
            .child(self.tool_btn("lock","Bloquear",cx.listener(|this,_,_,cx|{
                if let Err(e)=Command::new("hyprlock").spawn(){this.show_toast(e.to_string(),false,cx);}
            })))
            .child(self.tool_btn("power","Suspender, sair ou desligar…",cx.listener(|this,_,_,cx|{
                if let Err(e)=Command::new("mado").arg("--power").spawn(){this.show_toast(e.to_string(),false,cx);}
            })))
            .child(self.tool_btn("greeter","Trocar usuário",cx.listener(|this,_,_,cx|{
                if Command::new("dm-tool").arg("switch-to-greeter").spawn().is_err(){
                    this.show_toast("Troca direta indisponível. Salve seu trabalho e escolha Sair para mudar de conta.",false,cx);
                }
            }))))
    }

    fn render_monitor_card(&self, mon: &MonitorInfo, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;

        let menu=|key:&str,label:&str,cx:&mut Context<Self>|{
            let id=format!("{}-{key}",mon.name);
            let active=self.display_menu==id;
            div().id(id.clone()).cursor_pointer().text_color(p.accent).child(format!("{}  {}",label,if active{"▴"}else{"▾"}))
            .on_click(cx.listener(move|this,_,_,cx|{this.display_menu=if active{String::new()}else{id.clone()};cx.notify();}))
        };
        let mut modes_wrap = div().flex().flex_wrap().gap(px(6.0));
        for (m_idx, mode) in mon.available_modes.iter().enumerate() {
            let clean = mode.trim_end_matches("Hz");
            let Some((w,h))=clean.split('@').next().and_then(|m|m.split_once('x')).and_then(|(w,h)|Some((w.parse::<u32>().ok()?,h.parse::<u32>().ok()?))) else{continue};
            if w as f32/mon.scale<640. || h as f32/mon.scale<420. {continue}
            let different=w as u64*mon.height as u64!=h as u64*mon.width as u64;
            let is_cur = mode_matches(clean, mon.width, mon.height, mon.refresh);
            let mon_c = mon.clone();
            let mode_c = clean.to_string();

            modes_wrap = modes_wrap.child(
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
                    .cursor_pointer()
                    .px(px(9.0))
                    .py(px(5.0))
                    .rounded_md()
                    .border_color(if is_cur { p.accent } else { p.border_subtle })
                    .bg(if is_cur { p.accent } else { p.bg })
                    .text_color(if is_cur { p.accent_fg } else { p.text })
                    .text_size(okami_ui::typeface::text_px(11.0))
                    .font_weight(if is_cur { FontWeight::BOLD } else { FontWeight::NORMAL })
                    .when(!is_cur, |el| el.hover(move |s| s.bg(p.hover).border_color(p.border)))
                    .child(if different{format!("{mode} · proporção diferente")}else{mode.clone()}),
            );
        }

        // Scale pills
        let mut scale_row = div().flex().flex_wrap().gap(px(6.0));
        for sc in [1.0f32, 1.25, 1.5, 2.0] {
            if mon.width as f32/sc<640. || mon.height as f32/sc<420. {continue}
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
                    .cursor_pointer()
                    .px(px(10.0))
                    .py(px(5.0))
                    .rounded_md()
                    .border_color(if active { p.accent } else { p.border_subtle })
                    .bg(if active { p.accent } else { p.bg })
                    .text_color(if active { p.accent_fg } else { p.text })
                    .text_size(okami_ui::typeface::text_px(11.0))
                    .when(!active, |el| el.hover(move |s| s.bg(p.hover).border_color(p.border)))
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
                    .cursor_pointer()
                    .px(px(10.0))
                    .py(px(5.0))
                    .rounded_md()
                    .border_color(if active { p.accent } else { p.border_subtle })
                    .bg(if active { p.accent } else { p.bg })
                    .text_color(if active { p.accent_fg } else { p.text })
                    .text_size(okami_ui::typeface::text_px(11.0))
                    .when(!active, |el| el.hover(move |s| s.bg(p.hover).border_color(p.border)))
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
                            .child(div().text_size(okami_ui::typeface::text_px(15.0)).child("󰍹"))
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
            .child(
                div()
                    .p(px(12.0))
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .text_size(okami_ui::typeface::text_px(10.5))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(p.text_muted)
                                    .child(menu("mode","RESOLUÇÃO & TAXA DE ATUALIZAÇÃO",cx)),
                            )
                            .when(self.display_menu==format!("{}-mode",mon.name),|d|d.child(modes_wrap)),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(px(24.0))
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(6.0))
                                    .child(
                                        div()
                                            .text_size(okami_ui::typeface::text_px(10.5))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(p.text_muted)
                                            .child(menu("scale","ESCALA",cx)),
                                    )
                                    .when(self.display_menu==format!("{}-scale",mon.name),|d|d.child(scale_row)),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(6.0))
                                    .child(
                                        div()
                                            .text_size(okami_ui::typeface::text_px(10.5))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(p.text_muted)
                                            .child(menu("rot","ROTAÇÃO",cx)),
                                    )
                                    .when(self.display_menu==format!("{}-rot",mon.name),|d|d.child(rot_row)),
                            ),
                    ),
            )
    }

    // =========================================================================
    // TAB 4: VISUAL & WALLPAPERS (substitui hyprset!)
    // =========================================================================

    fn render_visual_tab(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;

        // 1. Hyprland Layout + Auto-saved Controls (bug de não salvar corrigido!)
        let mut layout_row = div().flex().gap(px(6.0));
        for (key, lbl) in [
            ("dwindle", "Dwindle (Padrão)"),
            ("master", "Master"),
            ("scrolling", "Scrolling"),
        ] {
            let active = self.visual.layout == key;
            layout_row = layout_row.child(
                div()
                    .id(format!("vis-layout-{key}"))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.visual.layout = key.to_string();
                        this.persist_visual(cx);
                    }))
                    .cursor_pointer()
                    .px(px(10.0))
                    .py(px(5.0))
                    .rounded(px(p.radius))
                    .border_1()
                    .border_color(if active { p.accent } else { p.border_subtle })
                    .bg(if active { p.accent } else { p.bg })
                    .text_color(if active { p.accent_fg } else { p.text })
                    .text_size(okami_ui::typeface::text_px(11.0))
                    .when(!active, |el| el.hover(move |s| s.bg(p.hover).border_color(p.border)))
                    .child(lbl),
            );
        }

        let geom_row = div()
            .flex()
            .flex_wrap()
            .gap(px(8.0))
            .child(self.stepper_card(
                "vis-gaps-in",
                "Gaps internos",
                format!("{} px", self.visual.gaps_in),
                cx.listener(|this, _, _, cx| {
                    this.visual.gaps_in = this.visual.gaps_in.saturating_sub(2);
                    this.persist_visual(cx);
                }),
                cx.listener(|this, _, _, cx| {
                    this.visual.gaps_in = (this.visual.gaps_in + 2).min(24);
                    this.persist_visual(cx);
                }),
            ))
            .child(self.stepper_card(
                "vis-gaps-out",
                "Gaps externos",
                format!("{} px", self.visual.gaps_out),
                cx.listener(|this, _, _, cx| {
                    this.visual.gaps_out = this.visual.gaps_out.saturating_sub(2);
                    this.persist_visual(cx);
                }),
                cx.listener(|this, _, _, cx| {
                    this.visual.gaps_out = (this.visual.gaps_out + 2).min(32);
                    this.persist_visual(cx);
                }),
            ))
            .child(self.stepper_card(
                "vis-border",
                "Borda",
                format!("{} px", self.visual.border_size),
                cx.listener(|this, _, _, cx| {
                    this.visual.border_size = this.visual.border_size.saturating_sub(1);
                    this.persist_visual(cx);
                }),
                cx.listener(|this, _, _, cx| {
                    this.visual.border_size = (this.visual.border_size + 1).min(5);
                    this.persist_visual(cx);
                }),
            ))
            .child(self.stepper_card(
                "vis-round",
                "Cantos",
                format!("{} px", self.visual.rounding),
                cx.listener(|this, _, _, cx| {
                    this.visual.rounding = this.visual.rounding.saturating_sub(2);
                    this.persist_visual(cx);
                }),
                cx.listener(|this, _, _, cx| {
                    this.visual.rounding = (this.visual.rounding + 2).min(16);
                    this.persist_visual(cx);
                }),
            ));

        let effects_row = div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap(px(8.0))
            .child(
                div()
                    .flex()
                    .gap(px(6.0))
                    .child(self.toggle_pill(
                        "vis-anim",
                        "Animações",
                        self.visual.animations,
                        cx.listener(|this, _, _, cx| {
                            this.visual.animations = !this.visual.animations;
                            this.persist_visual(cx);
                        }),
                    ))
                    .child(self.toggle_pill(
                        "vis-blur",
                        "Blur",
                        self.visual.blur,
                        cx.listener(|this, _, _, cx| {
                            this.visual.blur = !this.visual.blur;
                            this.persist_visual(cx);
                        }),
                    ))
                    .child(self.toggle_pill(
                        "vis-shadow",
                        "Sombra",
                        self.visual.shadow,
                        cx.listener(|this, _, _, cx| {
                            this.visual.shadow = !this.visual.shadow;
                            this.persist_visual(cx);
                        }),
                    )),
            )
            .child(
                div()
                    .flex()
                    .gap(px(6.0))
                    .child(self.tool_btn(
                        "vis-reset-okami",
                        "󰑐 Padrão Okami",
                        cx.listener(|this, _, _, cx| {
                            let cur_wp = this.visual.wallpaper.clone();
                            this.visual = VisualSettings::default();
                            if !cur_wp.is_empty() {
                                this.visual.wallpaper = cur_wp;
                            }
                            this.persist_visual(cx);
                        }),
                    ))
                    .child(
                        div()
                            .id("vis-save-apply")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.persist_visual(cx);
                            }))
                            .cursor_pointer()
                            .px(px(12.0))
                            .py(px(6.0))
                            .rounded(px(p.radius))
                            .bg(p.accent)
                            .text_color(p.accent_fg)
                            .text_size(okami_ui::typeface::text_px(11.0))
                            .font_weight(FontWeight::BOLD)
                            .child(if self.visual_dirty {
                                "✓ Reaplicar *"
                            } else {
                                "✓ Salvo automaticamente"
                            }),
                    ),
            );

        let hypr_box = div()
            .w_full()
            .p(px(14.0))
            .rounded(px(p.card_radius))
            .border_1()
            .border_color(p.border_subtle)
            .bg(p.surface)
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(okami_ui::typeface::text_px(11.0))
                            .font_weight(FontWeight::BOLD)
                            .child("HYPRLAND · LAYOUT & GEOMETRIA"),
                    )
                    .child(layout_row),
            )
            .child(geom_row)
            .child(effects_row);

        // 2. Wallpaper Gallery (GPU thumbnails via img())
        let pages = self.wallpapers.len().div_ceil(12).max(1);
        let page = self.wall_page.min(pages-1);
        let mut wall_grid = div().flex().flex_wrap().gap(px(10.0));
        if !self.visual_loaded {
            wall_grid = wall_grid.child(
                div()
                    .text_size(okami_ui::typeface::text_px(12.0))
                    .text_color(p.text_muted)
                    .child("Escaneando wallpapers..."),
            );
        } else if self.wallpapers.is_empty() {
            wall_grid = wall_grid.child(
                div()
                    .text_size(okami_ui::typeface::text_px(12.0))
                    .text_color(p.text_muted)
                    .child("Nenhum wallpaper encontrado em ~/.config/hypr ou ~/Pictures."),
            );
        } else {
            for (idx, wp_path) in self.wallpapers.iter().enumerate().skip(page*12).take(12) {
                let p_str = wp_path.to_string_lossy().to_string();
                let active = self.playing.as_ref().map_or(p_str == self.visual.wallpaper,|p|p==wp_path);
                let fname = wp_path
                    .file_name()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let click_path = wp_path.clone();

                wall_grid = wall_grid.child(
                    div()
                        .id(format!("wp-card-{idx}"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let target = click_path.clone();
                            let mut vis_snap = this.visual.clone();
                            vis_snap.wallpaper = target.to_string_lossy().into_owned();
                            this.busy_label = Some("Aplicando wallpaper...".into());
                            cx.notify();
                            cx.spawn(async move |this, cx| {
                                let t2 = target.clone();
                                let res = cx
                                    .background_executor()
                                    .spawn(async move {
                                        let msg = apply_wallpaper(&t2)?;
                                        if !crate::helpers::animated(&t2){vis_snap.save_and_apply()?;}
                                        Ok::<String, String>(msg)
                                    })
                                    .await;
                                let _ = this.update(cx, |view, cx| {
                                    view.busy_label = None;
                                    match res {
                                        Ok(m) => {
                                            if crate::helpers::animated(&target){view.playing=Some(target);}else{
                                                view.playing=None;
                                                view.visual.wallpaper=target.to_string_lossy().into_owned();
                                            }
                                            view.visual_dirty = false;
                                            view.show_toast(m, true, cx);
                                        }
                                        Err(e) => view.show_toast(e, false, cx),
                                    }
                                });
                            })
                            .detach();
                        }))
                        .cursor_pointer()
                        .w(px(236.0))
                        .border_1()
                        .border_color(if active { p.border } else { p.border_subtle })
                        .bg(p.bg)
                        .hover(move |s| s.border_color(p.border))
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .w_full()
                                .h(px(118.0))
                                .bg(p.surface)
                                .overflow_hidden()
                                .when_else(crate::helpers::animated(wp_path),
                                    |d|d.flex().items_center().justify_center().text_color(p.accent).child("▶   Loop silencioso"),
                                    |d|d.child(img(wp_path.clone()).w_full().h_full().object_fit(ObjectFit::Cover))),
                        )
                        .child(
                            div()
                                .px(px(8.0))
                                .py(px(6.0))
                                .bg(if active { p.accent } else { p.bg })
                                .text_color(if active { p.accent_fg } else { p.text })
                                .border_t_1()
                                .border_color(if active { p.accent } else { p.border_subtle })
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(px(4.0))
                                .child(
                                    div()
                                        .text_size(okami_ui::typeface::text_px(10.5))
                                        .font_weight(if active {
                                            FontWeight::BOLD
                                        } else {
                                            FontWeight::NORMAL
                                        })
                                        .child(truncate_chars(&fname, 24)),
                                )
                                .when(active, |el| {
                                    el.child(
                                        div()
                                            .text_size(okami_ui::typeface::text_px(9.5))
                                            .font_weight(FontWeight::BOLD)
                                            .child("ATIVO"),
                                    )
                                }),
                        ),
                );
            }
        }

        div()
            .flex()
            .flex_col()
            .gap(px(14.0))
            .child(hypr_box)
            .when(self.playing.is_some(),|d|d.child(self.tool_btn("stop-loop","Encerrar animação e mostrar fundo estático",cx.listener(|this,_,_,cx|{
                match crate::helpers::stop_wall(){Ok(())=>{this.playing=None;this.show_toast("Fundo estático",true,cx)},Err(e)=>this.show_toast(e,false,cx)}
            }))))
            .child({
                let mut row=div().flex().flex_wrap().items_center().gap(px(9.)).child("Cor sólida");
                for (i,color) in [0x090708,0xff1838,0x253b35,0x263a61,0xf4eee1,0x808080].into_iter().enumerate(){
                    row=row.child(div().id(("solid",i)).cursor_pointer().rounded_full().h(px(30.)).w(px(if i==5{110.}else{30.})).flex().items_center().justify_center().bg(rgb(if i==5{0xffffff}else{color})).text_color(rgb(0x333333)).text_size(px(12.)).child(if i==5{"#RRGGBB"}else{""})
                        .on_click(cx.listener(move|_this,_,_,cx|{
                            let hex=if i==5{cx.read_from_clipboard().and_then(|c|c.text()).unwrap_or_default()}else{format!("{color:06x}")};
                            cx.spawn(async move|this,cx|{
                                let r=cx.background_executor().spawn(async move{
                                    let path=crate::display_visual::solid_wallpaper(&hex)?;
                                    apply_wallpaper(&path)?;
                                    Ok::<_,String>(path)
                                }).await;
                                let _=this.update(cx,|view,cx|match r{
                                    Ok(path)=>{view.playing=None;view.visual.wallpaper=path.display().to_string();view.persist_visual(cx)},
                                    Err(e)=>view.show_toast(e,false,cx)
                                });
                            }).detach();
                        })));
                }
                row
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .child(self.section_heading("GALERIA DE WALLPAPERS", self.wallpapers.len()))
                    .child(self.tool_btn(
                        "vis-open-wall-dir",
                        "󰉋 Abrir pasta no Tana",
                        cx.listener(|this, _, _, cx| {
                            let dir = primary_wallpaper_dir();
                            let home = std::env::var("HOME").unwrap_or_else(|_| "/".into());
                            let tana = format!("{home}/.local/bin/tana");
                            let _ = Command::new(&tana)
                                .arg(&dir)
                                .stdin(Stdio::null())
                                .stdout(Stdio::null())
                                .stderr(Stdio::null())
                                .spawn();
                            this.show_toast(
                                format!("Abrindo {}", dir.to_string_lossy()),
                                true,
                                cx,
                            );
                        }),
                    )),
            )
            .child(
                div()
                    .text_size(okami_ui::typeface::text_px(10.0))
                    .text_color(p.text_muted)
                    .child("Pastas lidas: ~/.config/hypr · ~/Pictures/00 - Papéis de parede · ~/Pictures/01 - WallpaperBrowser"),
            )
            .when(pages>1,|d|d.child(div().flex().items_center().gap_3()
                .when(page>0,|r|r.child(self.tool_btn("wall-prev","Anterior",cx.listener(move|this,_,_,cx|{this.wall_page=page-1;cx.notify();}))))
                .child(format!("Página {} de {}",page+1,pages))
                .when(page+1<pages,|r|r.child(self.tool_btn("wall-next","Próxima",cx.listener(move|this,_,_,cx|{this.wall_page=page+1;cx.notify();}))))))
            .child(wall_grid)
    }

    // =========================================================================
    // TAB 5: APPS PADRÃO (XDG MIME)
    // =========================================================================

    fn render_apps_tab(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;

        if !self.apps_loaded {
            return div()
                .text_size(okami_ui::typeface::text_px(12.0))
                .text_color(p.text_muted)
                .child("Lendo associações padrão XDG MIME...");
        }

        let mut list = div().flex().flex_col().gap(px(8.0));
        for (r_idx, row) in self.mime_rows.iter().enumerate() {
            let mut pills = div().flex().flex_wrap().gap(px(6.0));
            for (c_idx, (desk_id, human)) in row.candidates.iter().enumerate() {
                let is_cur = *desk_id == row.current_desktop;
                let id_c = desk_id.clone();
                let mimes = row.all_mimes;
                let human_c = human.clone();

                pills = pills.child(
                    div()
                        .id(format!("mime-{r_idx}-{c_idx}"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            match set_default_for_mimes(&id_c, mimes) {
                                Ok(_) => {
                                    this.show_toast(
                                        format!("✓ Padrão atualizado para {human_c}"),
                                        true,
                                        cx,
                                    );
                                    this.open_mime=None; this.refresh_tab(ChoTab::Apps, cx);
                                }
                                Err(e) => this.show_toast(e, false, cx),
                            }
                        }))
                        .cursor_pointer()
                        .px(px(11.0))
                        .py(px(5.0))
                        .rounded(px(99.0))
                        .border_1()
                        .border_color(if is_cur { p.accent } else { p.border_subtle })
                        .bg(if is_cur { p.accent } else { p.bg })
                        .text_color(if is_cur { p.accent_fg } else { p.text })
                        .text_size(okami_ui::typeface::text_px(11.0))
                        .font_weight(if is_cur {
                            FontWeight::BOLD
                        } else {
                            FontWeight::NORMAL
                        })
                        .when(!is_cur, |el| el.hover(move |s| s.bg(p.hover).border_color(p.accent)))
                        .child(if is_cur {
                            format!("✓ {human}")
                        } else {
                            human.clone()
                        }),
                );
            }

            list = list.child(
                div()
                    .w_full()
                    .p(px(12.0))
                    .rounded(px(p.card_radius))
                    .border_1()
                    .border_color(translucent_border(&p.raw))
                    .bg(translucent_surface(&p.raw))
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(div().text_size(okami_ui::typeface::text_px(14.0)).child(row.icon))
                                    .child(
                                        div()
                                            .text_size(okami_ui::typeface::text_px(12.5))
                                            .font_weight(FontWeight::BOLD)
                                            .child(row.label),
                                    )
                                    .child(self.badge_muted(row.primary_mime.to_string())),
                            )
                            .child(
                                div()
                                    .text_size(okami_ui::typeface::text_px(11.0))
                                    .text_color(p.text_muted)
                                    .id(("mime-open",r_idx)).cursor_pointer()
                                    .on_click(cx.listener(move |this,_,_,cx|{this.open_mime=if this.open_mime==Some(r_idx){None}else{Some(r_idx)};cx.notify();}))
                                    .child(format!("{}  ▾", row.current_label)),
                            ),
                    )
                    .when(self.open_mime==Some(r_idx),|d|d.child(pills)),
            );
        }

        div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(
                div()
                    .px(px(12.0))
                    .py(px(9.0))
                    .bg(p.surface)
                    .border_1()
                    .border_color(p.border_subtle)
                    .text_size(okami_ui::typeface::text_px(11.0))
                    .text_color(p.text_muted)
                    .child("Abra a lista ao lado de cada categoria para escolher o aplicativo padrão."),
            )
            .child(list)
    }

    // =========================================================================
    // TAB 6: SISTEMA (Serviços da Sessão + Mouse & Teclado Hyprland)
    // =========================================================================

    fn render_system_tab(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;

        // 1. Mouse & Teclado (Hyprland input overrides)
        let sens_val = (self.input_cfg.sensitivity_tenths as f32) / 10.0;
        let sens_lbl = if self.input_cfg.sensitivity_tenths > 0 {
            format!("+{sens_val:.1}")
        } else {
            format!("{sens_val:.1}")
        };

        let mut accel_row = div().flex().gap(px(6.0));
        for (k, lbl) in [("adaptive", "Adaptativa"), ("flat", "Flat (Jogos)")] {
            let active = self.input_cfg.accel_profile == k;
            accel_row = accel_row.child(
                div()
                    .id(format!("sys-accel-{k}"))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.input_cfg.accel_profile = k.to_string();
                        this.persist_input(cx);
                    }))
                    .cursor_pointer()
                    .px(px(9.0))
                    .py(px(4.0))
                    .rounded(px(p.radius))
                    .border_1()
                    .border_color(if active { p.accent } else { p.border_subtle })
                    .bg(if active { p.accent } else { p.bg })
                    .text_color(if active { p.accent_fg } else { p.text })
                    .text_size(okami_ui::typeface::text_px(11.0))
                    .when(!active, |el| el.hover(move |s| s.bg(p.hover).border_color(p.border)))
                    .child(lbl),
            );
        }

        let mut kb_row = div().flex().gap(px(6.0));
        for (k, lbl) in [("br-abnt","ABNT"),("br", "ABNT2"), ("us", "US")] {
            let active = self.input_cfg.kb_layout == k;
            kb_row = kb_row.child(
                div()
                    .id(format!("sys-kb-{k}"))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.input_cfg.kb_layout = k.to_string();
                        this.persist_input(cx);
                    }))
                    .cursor_pointer()
                    .px(px(9.0))
                    .py(px(4.0))
                    .rounded(px(p.radius))
                    .border_1()
                    .border_color(if active { p.accent } else { p.border_subtle })
                    .bg(if active { p.accent } else { p.bg })
                    .text_color(if active { p.accent_fg } else { p.text })
                    .text_size(okami_ui::typeface::text_px(11.0))
                    .when(!active, |el| el.hover(move |s| s.bg(p.hover).border_color(p.border)))
                    .child(lbl),
            );
        }

        let input_box = div()
            .w_full()
            .p(px(14.0))
            .rounded(px(p.card_radius))
            .bg(p.surface)
            .border_1()
            .border_color(p.border_subtle)
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(okami_ui::typeface::text_px(11.0))
                            .font_weight(FontWeight::BOLD)
                            .child("MOUSE"),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(accel_row)
                            ,
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(8.0))
                    .child(self.stepper_card(
                        "sys-sens",
                        "Sensibilidade mouse",
                        sens_lbl,
                        cx.listener(|this, _, _, cx| {
                            this.input_cfg.sensitivity_tenths =
                                (this.input_cfg.sensitivity_tenths - 1).max(-10);
                            this.persist_input(cx);
                        }),
                        cx.listener(|this, _, _, cx| {
                            this.input_cfg.sensitivity_tenths =
                                (this.input_cfg.sensitivity_tenths + 1).min(10);
                            this.persist_input(cx);
                        }),
                    ))
            )
            .child(div().flex().items_center().justify_between().child("TECLADO").child(kb_row))
            .child(div().flex().flex_wrap().gap(px(8.))
                    .child(self.stepper_card(
                        "sys-delay",
                        "Atraso repetição",
                        format!("{} ms", self.input_cfg.repeat_delay),
                        cx.listener(|this, _, _, cx| {
                            this.input_cfg.repeat_delay =
                                this.input_cfg.repeat_delay.saturating_sub(50).max(200);
                            this.persist_input(cx);
                        }),
                        cx.listener(|this, _, _, cx| {
                            this.input_cfg.repeat_delay =
                                (this.input_cfg.repeat_delay + 50).min(600);
                            this.persist_input(cx);
                        }),
                    ))
                    .child(self.stepper_card(
                        "sys-rate",
                        "Taxa repetição",
                        format!("{} /s", self.input_cfg.repeat_rate),
                        cx.listener(|this, _, _, cx| {
                            this.input_cfg.repeat_rate =
                                this.input_cfg.repeat_rate.saturating_sub(5).max(15);
                            this.persist_input(cx);
                        }),
                        cx.listener(|this, _, _, cx| {
                            this.input_cfg.repeat_rate =
                                (this.input_cfg.repeat_rate + 5).min(60);
                            this.persist_input(cx);
                        }),
                    )),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .child(self.toggle_pill(
                        "sys-follow-mouse",
                        "Foco segue o cursor do mouse",
                        self.input_cfg.follow_mouse,
                        cx.listener(|this, _, _, cx| {
                            this.input_cfg.follow_mouse = !this.input_cfg.follow_mouse;
                            this.persist_input(cx);
                        }),
                    ))
                    .child(
                        div()
                            .flex()
                            .gap(px(6.0))
                            .child(self.tool_btn(
                                "sys-input-reset",
                                "󰑐 Padrão",
                                cx.listener(|this, _, _, cx| {
                                    this.input_cfg = InputSettings::default();
                                    this.persist_input(cx);
                                }),
                            ))
                            .child(
                                div()
                                    .id("sys-input-save")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.persist_input(cx);
                                    }))
                                    .cursor_pointer()
                                    .px(px(12.0))
                                    .py(px(6.0))
                                    .rounded(px(p.radius))
                                    .bg(p.accent)
                                    .text_color(p.accent_fg)
                                    .text_size(okami_ui::typeface::text_px(11.0))
                                    .font_weight(FontWeight::BOLD)
                                    .child(if self.input_dirty {
                                        "✓ Reaplicar *"
                                    } else {
                                        "✓ Salvo automaticamente"
                                    }),
                            ),
                    ),
            );

        // 2. Session Services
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
                                                .border_color(if svc.running { p.ok } else { p.danger })
                                                .bg(if svc.running { p.bg } else { p.danger_bg })
                                                .text_color(if svc.running { p.ok } else { p.danger })
                                                .text_size(okami_ui::typeface::text_px(9.5))
                                                .font_weight(FontWeight::BOLD)
                                                .child(if svc.running { "ATIVO" } else { "PARADO" }),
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
                            "󰑐 Reiniciar",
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
                                                view.refresh_tab(ChoTab::System, cx);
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

        div()
            .flex()
            .flex_col()
            .gap(px(14.0))
            .child(input_box)
            .child(self.tool_btn("shortcuts-editor","Editar atalhos do Okami…",cx.listener(|this,_,_,cx|{
                if let Err(e)=crate::packages::edit_config("okami-shortcuts"){this.show_toast(e,false,cx);}
            })))
            .when_some(crate::packages::terminal(),|d,term|d.child(div().flex().items_center().gap_3()
                .child(format!("Terminal · {term}"))
                .child(self.tool_btn("terminal-config","Editar configuração",cx.listener(move|this,_,_,cx|{
                    if let Err(e)=crate::packages::edit_config(term){this.show_toast(e,false,cx);}
                })))))

            .child(self.tool_btn("keyboard-toggle","Abrir ou fechar teclado virtual",cx.listener(|_,_,_,cx|{
                cx.spawn(async move|this,cx|{
                    let result=cx.background_executor().spawn(async{crate::helpers::keyboard()}).await;
                    let _=this.update(cx,|view,cx|match result{Ok(m)=>view.show_toast(m,true,cx),Err(e)=>view.show_toast(e,false,cx)});
                }).detach();
            })))
            .child(self.section_heading("SERVIÇOS EM SEGUNDO PLANO", self.services.len()))
            .child(svc_col)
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
            .on_mouse_down(MouseButton::Left, cx.listener(|this, _, window, cx| {
                this.report_modal = None;
                window.focus(&this.focus_handle, cx);
                cx.notify();
            }))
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
                    .on_mouse_down(MouseButton::Left, cx.listener(|this, _, window, cx| {
                        window.focus(&this.focus_handle, cx);
                        cx.stop_propagation();
                    }))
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
                                            .child(if report.ok { "✓ Concluído" } else { "⚠ Atenção" }),
                                    )
                                    .child(
                                        div()
                                            .id("modal-close-report-x")
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.report_modal = None;
                                                window.focus(&this.focus_handle, cx);
                                                cx.notify();
                                            }))
                                            .cursor_pointer()
                                            .px(px(8.0))
                                            .py(px(3.0))
                                            .border_1()
                                            .border_color(p.border_subtle)
                                            .bg(p.bg)
                                            .hover(move |s| {
                                                s.bg(p.hover).border_color(p.border).text_color(p.text)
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
                                        this.show_toast("✓ Relatório copiado para a área de transferência", true, cx);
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

    fn render_net_editor_modal(
        &self,
        ed: &NetProfileEditor,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let p = self.palette;
        let is_manual = ed.ipv4_method == "manual";

        div()
            .id("modal-net-backdrop")
            .occlude()
            .on_mouse_down(MouseButton::Left, cx.listener(|this, _, window, cx| {
                this.net_editor = None;
                window.focus(&this.focus_handle, cx);
                cx.notify();
            }))
            .absolute()
            .inset_0()
            .bg(gpui::rgba(0x14141466))
            .flex()
            .items_center()
            .justify_center()
            .p(px(24.0))
            .child(
                div()
                    .id("modal-net-card")
                    .occlude()
                    .on_mouse_down(MouseButton::Left, cx.listener(|this, _, window, cx| {
                        window.focus(&this.focus_handle, cx);
                        cx.stop_propagation();
                    }))
                    .w(px(520.0))
                    .overflow_hidden()
                    .bg(p.bg)
                    .border_1()
                    .border_color(p.border)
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
                                    .cursor_pointer()
                                    .px(px(8.0))
                                    .py(px(3.0))
                                    .border_1()
                                    .border_color(p.border_subtle)
                                    .bg(p.bg)
                                    .hover(move |s| {
                                        s.bg(p.hover).border_color(p.border).text_color(p.text)
                                    })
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
                            .gap(px(11.0))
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
                                            .cursor_pointer()
                                            .px(px(10.0))
                                            .py(px(6.0))
                                            .border_1()
                                            .border_color(if !is_manual { p.accent } else { p.border_subtle })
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
                                            .cursor_pointer()
                                            .px(px(10.0))
                                            .py(px(6.0))
                                            .border_1()
                                            .border_color(if is_manual { p.accent } else { p.border_subtle })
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
                                    .cursor_pointer()
                                    .px(px(12.0))
                                    .py(px(5.0))
                                    .bg(p.accent)
                                    .text_color(p.accent_fg)
                                    .text_size(okami_ui::typeface::text_px(11.0))
                                    .font_weight(FontWeight::BOLD)
                                    .child("Salvar & Aplicar"),
                            ),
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
            .on_click(on_click)
            .cursor_pointer()
            .px(px(10.0))
            .py(px(5.0))
            .rounded(px(p.radius))
            .border_1()
            .border_color(p.border_subtle)
            .bg(p.bg)
            .hover(move |s| s.bg(p.hover).border_color(p.accent))
            .text_size(okami_ui::typeface::text_px(11.0))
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
            .when(!on, |el| el.hover(move |s| s.bg(p.hover).border_color(p.border)))
            .child(format!("{} {}", if on { "✓" } else { "○" }, label))
    }

    fn stepper_card(
        &self,
        id_prefix: &'static str,
        label: &'static str,
        value: String,
        on_dec: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static,
        on_inc: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static,
    ) -> impl IntoElement {
        let p = self.palette;
        div()
            .flex_1()
            .min_w(px(155.0))
            .p(px(10.0))
            .rounded(px(p.radius))
            .border_1()
            .border_color(p.border_subtle)
            .bg(p.bg)
            .flex()
            .flex_col()
            .gap(px(6.0))
            .child(
                div()
                    .text_size(okami_ui::typeface::text_px(10.0))
                    .text_color(p.text_muted)
                    .child(label),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .id(format!("{id_prefix}-dec"))
                            .on_click(on_dec)
                            .cursor_pointer()
                            .px(px(9.0))
                            .py(px(3.0))
                            .rounded(px(6.0))
                            .border_1()
                            .border_color(p.border_subtle)
                            .hover(move |s| s.bg(p.hover).border_color(p.accent))
                            .text_size(okami_ui::typeface::text_px(12.0))
                            .child("−"),
                    )
                    .child(
                        div()
                            .text_size(okami_ui::typeface::text_px(12.0))
                            .font_weight(FontWeight::BOLD)
                            .child(value),
                    )
                    .child(
                        div()
                            .id(format!("{id_prefix}-inc"))
                            .on_click(on_inc)
                            .cursor_pointer()
                            .px(px(9.0))
                            .py(px(3.0))
                            .rounded(px(6.0))
                            .border_1()
                            .border_color(p.border_subtle)
                            .hover(move |s| s.bg(p.hover).border_color(p.accent))
                            .text_size(okami_ui::typeface::text_px(12.0))
                            .child("+"),
                    ),
            )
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
        self.palette = Palette::okami();
        let p = self.palette;

        let tab_body = match self.active_tab {
            ChoTab::Suite => {
                let mut list=div().flex().flex_col().gap_4().child("Fumi")
                    .child(self.tool_btn("fumi-settings","Fonte e pauta",cx.listener(|this,_,_,cx|{
                        if Command::new("fumi").arg("--settings").spawn().is_err(){this.show_toast("Fumi indisponível",false,cx);}
                    }))).child("Suzu   ·   Duração das notificações");
                for (seconds,label) in [("3","3 segundos"),("5","5 segundos"),("10","10 segundos"),("0","Até clicar")] {
                    list=list.child(self.tool_btn(format!("suzu-{seconds}"),label,cx.listener(move |this,_,_,cx|{
                        let ok=Command::new("suzu").args(["--timeout",seconds]).status().is_ok_and(|s|s.success());
                        this.show_toast(if ok{"Duração atualizada"}else{"Suzu indisponível"},ok,cx);
                    })));
                }
                list.into_any_element()
            }
            ChoTab::Packages=>{
                let q=self.package_query.to_lowercase();
                let matches=self.packages.iter().filter(|(n,d,_)|n.contains(&q)||d.to_lowercase().contains(&q));
                let total=matches.clone().count();
                let pages=total.div_ceil(60).max(1);
                let page=self.package_page.min(pages-1);
                let mut list=div().flex().flex_col().gap_3().child(format!("Pesquisar  ›  {}│   ·   {} resultados   ·   {} / {}",self.package_query,total,page+1,pages));
                if page>0 { list=list.child(self.tool_btn("prev-page","Anterior",cx.listener(move|this,_,_,cx|{this.package_page=page-1;cx.notify();}))); }
                if page+1<pages { list=list.child(self.tool_btn("next-page","Próxima",cx.listener(move|this,_,_,cx|{this.package_page=page+1;cx.notify();}))); }
                if self.packages.is_empty(){list=list.child("Aguardando o Pacman ou gerenciador indisponível.")}
                for (idx,(name,description,metadata)) in matches.skip(page*60).take(60).enumerate(){
                    let package=name.clone();
                    let toggle=package.clone();
                    let open=self.package_detail==*name;
                    list=list.child(div().flex().flex_col().py_2().gap_2().border_b_1().border_color(p.border_subtle)
                        .child(div().id(("package",idx)).cursor_pointer().flex().items_center().justify_between()
                            .child(div().flex_1().child(div().font_weight(FontWeight::BOLD).child(name.clone())).child(div().text_size(px(13.)).text_color(p.text_muted).child(description.clone())))
                            .child(if open{"▴"}else{"▾"}).on_click(cx.listener(move|this,_,_,cx|{this.package_detail=if open{String::new()}else{toggle.clone()};cx.notify();})))
                        .when(open,|d|d.child(div().text_size(px(12.)).child(metadata.clone()))
                            .child(div().id(("remove-package",idx)).cursor_pointer().text_color(p.danger).child("Revisar desinstalação no terminal…").on_click(cx.listener(move|this,_,_,cx|{
                                if let Err(e)=crate::packages::confirm_remove(&package){this.show_toast(e,false,cx);}
                            })))));
                }
                list.into_any_element()
            },
            ChoTab::User | ChoTab::About | ChoTab::Tail => {
                let mut lines=self.details.lines().filter(|s|!s.is_empty());
                let title=lines.next().unwrap_or("—");
                let mut page=div().px_3().py_2().flex().flex_col().gap_3()
                    .child(div().text_size(px(28.)).text_color(p.accent).font_family("DejaVu Serif").child(title.to_string()));
                for (i,line) in lines.enumerate(){
                    let (key,value)=if self.active_tab==ChoTab::About{
                        (["Tecnologias","Kernel","Computador","Em atividade",""].get(i).copied().unwrap_or(""),line)
                    }else{line.split_once("  ").unwrap_or(("",line))};
                    page=page.child(div().py_3().border_b_1().border_color(p.border_subtle).flex().flex_wrap().gap_3()
                        .child(div().w(px(145.)).text_size(px(13.)).text_color(p.text_muted).child(key.to_owned()))
                        .child(div().flex_1().text_size(okami_ui::typeface::text_px(15.)).child(value.trim().to_string())));
                }
                page.into_any_element()
            },
            ChoTab::Themes => self.render_themes_tab(cx).into_any_element(),
            ChoTab::Visual => self.render_visual_tab(cx).into_any_element(),
            ChoTab::Display => self.render_display_tab(cx).into_any_element(),
            ChoTab::Mixer | ChoTab::Audio => self.render_audio_tab(cx).into_any_element(),
            ChoTab::Network => self.render_network_tab(cx).into_any_element(),
            ChoTab::Apps => self.render_apps_tab(cx).into_any_element(),
            ChoTab::System => self.render_system_tab(cx).into_any_element(),
        };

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
            .child(self.render_sidebar(cx))
            .child(
                // Cartão principal flutuante estilo Ardia translúcido
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .py(px(8.0))
                    .pr(px(8.0))
                    .flex()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .rounded(px(p.card_radius))
                            .bg(translucent_bg(&p.raw))
                            .border_1()
                            .border_color(translucent_border(&p.raw))
                            .overflow_hidden()
                            .flex()
                            .flex_col()
                            .child(self.render_header(cx))
                            .child(
                                div()
                                    .id("cho-content-scroll")
                                    .track_scroll(&self.content_scroll)
                                    .flex_1()
                                    .min_h_0()
                                    .overflow_y_scroll()
                                    .p(px(20.0))
                                    .child(div().child(tab_body).with_animation(format!("page-{}",self.active_tab.tag()),gpui::Animation::new(Duration::from_millis(180)),|d,t|d.opacity(0.55+0.45*t).pt(px(8.*(1.-t))))),
                            ),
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
                    .on_mouse_down(MouseButton::Left, |_, w, _| w.start_window_resize(ResizeEdge::Top)),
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
                    .on_mouse_down(MouseButton::Left, |_, w, _| w.start_window_resize(ResizeEdge::Bottom)),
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
                    .on_mouse_down(MouseButton::Left, |_, w, _| w.start_window_resize(ResizeEdge::Left)),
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
                    .on_mouse_down(MouseButton::Left, |_, w, _| w.start_window_resize(ResizeEdge::Right)),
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
                    .on_mouse_down(MouseButton::Left, |_, w, _| w.start_window_resize(ResizeEdge::TopLeft)),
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
                    .on_mouse_down(MouseButton::Left, |_, w, _| w.start_window_resize(ResizeEdge::TopRight)),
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
                    .on_mouse_down(MouseButton::Left, |_, w, _| w.start_window_resize(ResizeEdge::BottomLeft)),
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
                    .on_mouse_down(MouseButton::Left, |_, w, _| w.start_window_resize(ResizeEdge::BottomRight)),
            )
            .when_some(self.net_editor.clone(), |el, ed| {
                el.child(self.render_net_editor_modal(&ed, cx))
            })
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
    if std::env::args().any(|a|a=="--restore-wallpaper"){crate::helpers::restore();return;}
    if std::env::args().any(|a|a=="--keyboard"){
        if let Err(e)=crate::helpers::keyboard(){
            eprintln!("{e}");
            let _=Command::new("notify-send").args(["Cho",&e]).status();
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
