use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use gpui::{
    App, Bounds, Context, FontWeight, MouseButton, Render, ScrollDelta, ScrollEvent, Window,
    WindowBackgroundAppearance, WindowBounds, WindowDecorations, WindowKind, WindowOptions, div,
    img,
    layer_shell::{Anchor, KeyboardInteractivity, Layer, LayerShellOptions},
    point,
    prelude::*,
    px, rgba, size,
};
use gpui_platform::application;
use okami_core::atomic::write_atomic_str;
use okami_core::config_watch::{ConfigWatchGuard, watch_config};
use okami_core::instance::{runtime_pid_file, stop_previous_for};
use okami_theme::AppId;
use okami_ui::{
    UiPalette, app_brand_compact, translucent_bg, translucent_border, translucent_surface,
};

use crate::hypr::{
    HyprSnapshot, focus_window, focus_workspace, focus_workspace_rel, listen_events,
    primary_monitor_logical_width, query_snapshot, toggle_special_magic,
};
use crate::services::{
    AudioState, SuzuStatus, adjust_volume, format_clock_pt_br, spawn_detached, start_audio_watcher,
    start_suzu_watcher, toggle_mute,
};
use crate::tray::{TrayEntry, TrayHandle, start_tray_service};

const BAR_H: f32 = 30.0;
const MARGIN_TOP: f32 = 6.0;
const MARGIN_SIDE: f32 = 10.0;

enum BarEvent {
    Hypr(HyprSnapshot),
    Suzu(SuzuStatus),
    Audio(AudioState),
    Tray(Vec<TrayEntry>),
    Clock(String),
    ThemeChanged,
}

struct ObiView {
    hypr: HyprSnapshot,
    suzu: SuzuStatus,
    audio: AudioState,
    volume: std::sync::mpsc::Sender<Option<bool>>,
    tray: Vec<TrayEntry>,
    tray_handle: Arc<TrayHandle>,
    clock: String,
    palette: UiPalette,
    wave_t: f32,
    wave_task: Option<gpui::Task<()>>,
    _config_watch: Option<ConfigWatchGuard>,
}

impl ObiView {
    fn new(cx: &mut Context<Self>) -> Self {
        let initial_hypr = HyprSnapshot::default();
        let initial_audio = AudioState::default();
        let initial_clock = format_clock_pt_br();
        let palette = UiPalette::for_app(AppId::Obi);

        let (tx, rx) = smol::channel::unbounded::<BarEvent>();

        // 1. Hyprland live event stream (.socket2.sock)
        {
            let tx_h = tx.clone();
            let (wake, events) = std::sync::mpsc::sync_channel(1);
            std::thread::spawn(move || {
                listen_events(move || {
                    let _ = wake.try_send(());
                })
            });
            std::thread::spawn(move || {
                while events.recv().is_ok() {
                    std::thread::sleep(Duration::from_millis(20));
                    let _ = events.try_recv();
                    for attempt in 0..3 {
                        if let Some(snap) = query_snapshot() {
                            if tx_h.try_send(BarEvent::Hypr(snap)).is_err() {
                                return;
                            }
                            break;
                        }
                        std::thread::sleep(Duration::from_millis(100 << attempt));
                    }
                }
            });
        }

        // 2. suzu live status push (suzu.sock)
        {
            let tx_s = tx.clone();
            start_suzu_watcher(move |st| {
                let _ = tx_s.try_send(BarEvent::Suzu(st));
            });
        }

        let (volume, actions) = std::sync::mpsc::channel::<Option<bool>>();
        let updates = tx.clone();
        std::thread::spawn(move || {
            for action in actions {
                let audio = match action {
                    Some(up) => adjust_volume(up),
                    None => toggle_mute(),
                };
                if updates.try_send(BarEvent::Audio(audio)).is_err() {
                    break;
                }
            }
        });

        // 3. PipeWire audio live watcher
        {
            let tx_a = tx.clone();
            start_audio_watcher(move |au| {
                let _ = tx_a.try_send(BarEvent::Audio(au));
            });
        }

        // 4. Native SNI D-Bus Tray (org.kde.StatusNotifierWatcher)
        let tray_handle = {
            let tx_t = tx.clone();
            Arc::new(start_tray_service(move |items| {
                let _ = tx_t.try_send(BarEvent::Tray(items));
            }))
        };

        // 5. Live Okami Lua theme hot-reload via inotify (init.lua / overrides.lua)
        let config_watch = {
            let tx_w = tx.clone();
            watch_config(move || {
                let _ = tx_w.try_send(BarEvent::ThemeChanged);
            })
            .ok()
        };
        let poll_theme_fallback = config_watch.is_none();

        // 6. Clock aligned to exact second boundary
        {
            let tx_c = tx.clone();
            std::thread::spawn(move || {
                let mut last_clock = format_clock_pt_br();
                let mut last_sig = poll_theme_fallback.then(UiPalette::current_signature);
                loop {
                    let now_ms = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .unwrap_or_default()
                        .as_millis() as u64;
                    std::thread::sleep(next_clock_tick_delay(now_ms));
                    let now = format_clock_pt_br();
                    if now != last_clock {
                        last_clock = now.clone();
                        if tx_c.try_send(BarEvent::Clock(now)).is_err() {
                            break;
                        }
                    }
                    if let Some(prev_sig) = last_sig.as_mut() {
                        let sig = UiPalette::current_signature();
                        if sig != *prev_sig {
                            *prev_sig = sig;
                            if tx_c.try_send(BarEvent::ThemeChanged).is_err() {
                                break;
                            }
                        }
                    }
                }
            });
        }

        cx.spawn(async move |this, cx| {
            while let Ok(ev) = rx.recv().await {
                let ok = this.update(cx, |view, cx| {
                    match ev {
                        BarEvent::Hypr(s) => view.hypr = s,
                        BarEvent::Suzu(s) => view.suzu = s,
                        BarEvent::Audio(a) => {
                            let active = a.playing && !a.muted;
                            view.audio = a;
                            if active {
                                if view.wave_task.is_none() {
                                    view.wave_task = Some(cx.spawn(async move |this, cx| {
                                        loop {
                                            cx.background_executor()
                                                .timer(Duration::from_millis(33))
                                                .await;
                                            let keep = this.update(cx, |v, cx| {
                                                if v.audio.playing && !v.audio.muted {
                                                    v.wave_t += 0.14;
                                                    if v.wave_t > std::f32::consts::TAU * 16.0 {
                                                        v.wave_t -= std::f32::consts::TAU * 16.0;
                                                    }
                                                    cx.notify();
                                                    true
                                                } else {
                                                    v.wave_task = None;
                                                    false
                                                }
                                            });
                                            if !matches!(keep, Ok(true)) {
                                                break;
                                            }
                                        }
                                    }));
                                }
                            } else {
                                view.wave_task = None;
                            }
                        }
                        BarEvent::Tray(t) => view.tray = t,
                        BarEvent::Clock(c) => view.clock = c,
                        BarEvent::ThemeChanged => {
                            okami_core::lua_config::invalidate_cache();
                            view.palette = UiPalette::for_app(AppId::Obi);
                        }
                    }
                    cx.notify();
                });
                if ok.is_err() {
                    break;
                }
            }
        })
        .detach();

        Self {
            hypr: initial_hypr,
            suzu: SuzuStatus::default(),
            audio: initial_audio,
            volume,
            tray: Vec::new(),
            tray_handle,
            clock: initial_clock,
            palette,
            wave_t: 0.0,
            wave_task: None,
            _config_watch: config_watch,
        }
    }
}

impl Render for ObiView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        let island_r = p.card_radius.clamp(6.0, 12.0);
        let pill_r = p.radius.clamp(4.0, 9.0);
        let cap_bg = translucent_bg(&p);
        let cap_surf = translucent_surface(&p);
        let cap_border = translucent_border(&p);
        let home = std::env::var("HOME").unwrap_or_else(|_| "/".into());
        let bin_dir = format!("{home}/.local/bin");

        // =====================================================================
        // LEFT: ARDIA CAPSULE · [obi] BRAND BADGE + WORKSPACES + MINI WINDOWS
        // =====================================================================
        let mado_brand_bin = format!("{bin_dir}/mado");
        let mut ws_island = div()
            .id("obi-workspaces")
            .overflow_hidden()
            .h_full()
            .px(px(5.0))
            .py(px(3.0))
            .bg(cap_bg)
            .border_1()
            .border_color(cap_border)
            .rounded(px(island_r))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(4.0))
            .on_scroll(cx.listener(|_, ev: &ScrollEvent, _, _| {
                let dy = match ev.delta {
                    ScrollDelta::Lines(pt) => pt.y,
                    ScrollDelta::Pixels(pt) => f32::from(pt.y),
                };
                if dy > 0.0 {
                    focus_workspace_rel("e-1");
                } else if dy < 0.0 {
                    focus_workspace_rel("e+1");
                }
            }))
            .child(
                div()
                    .id("obi-brand-btn")
                    .cursor_pointer()
                    .rounded(px(99.0))
                    .hover(move |s| s.bg(p.hover))
                    .on_click(cx.listener(move |_, _, _, _| {
                        spawn_detached(&mado_brand_bin, &["--toggle"]);
                    }))
                    .child(app_brand_compact(AppId::Obi, &p)),
            )
            .child(div().w(px(1.0)).h(px(14.0)).bg(p.border_subtle));

        for ws in &self.hypr.workspaces {
            let ws_id = ws.id;
            let active = ws.active;

            let mut btn = div()
                .id(("obi-ws", ws_id as usize))
                .h_full()
                .px(px(7.0))
                .rounded(px(pill_r))
                .bg(if active { p.selected } else { rgba(0x00000000) })
                .border_1()
                .border_color(if active { p.accent } else { rgba(0x00000000) })
                .flex()
                .flex_row()
                .items_center()
                .gap(px(4.0))
                .cursor_pointer()
                .hover(move |s| {
                    if active {
                        s
                    } else {
                        s.bg(p.hover).border_color(p.border_subtle)
                    }
                })
                .on_click(cx.listener(move |_, _, _, _| {
                    focus_workspace(ws_id);
                }))
                .child(
                    div()
                        .text_size(okami_ui::typeface::text_px(11.0))
                        .font_weight(if active {
                            FontWeight::BOLD
                        } else {
                            FontWeight::MEDIUM
                        })
                        .text_color(if active { p.accent } else { p.text_muted })
                        .child(ws.name.clone()),
                );

            for (wi, win) in ws.windows.iter().enumerate() {
                let addr = win.address.clone();
                let w_active = win.is_active;

                let icon_el = if let Some(ref icon_p) = win.icon_path {
                    img(PathBuf::from(icon_p))
                        .w(px(14.0))
                        .h(px(14.0))
                        .into_any_element()
                } else {
                    div()
                        .text_size(okami_ui::typeface::text_px(12.0))
                        .text_color(if w_active { p.text } else { p.text_muted })
                        .child(win.glyph)
                        .into_any_element()
                };

                btn = btn.child(
                    div()
                        .id(("obi-win", (ws_id as usize) * 100 + wi))
                        .h(px(20.0))
                        .px(px(3.0))
                        .rounded(px(4.0))
                        .border_b_2()
                        .border_color(if w_active { p.accent } else { rgba(0x00000000) })
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(move |s| s.bg(p.hover))
                        .on_click(cx.listener(move |_, _, _, cx| {
                            cx.stop_propagation();
                            focus_window(&addr);
                        }))
                        .child(icon_el),
                );
            }

            ws_island = ws_island.child(btn);
        }

        if self.hypr.special_count > 0 || self.hypr.special_open {
            let sp_open = self.hypr.special_open;
            let sp_n = self.hypr.special_count;
            ws_island = ws_island.child(
                div()
                    .id("obi-special-ws")
                    .h_full()
                    .px(px(7.0))
                    .rounded(px(pill_r))
                    .bg(if sp_open { p.accent } else { p.surface })
                    .border_1()
                    .border_color(if sp_open { p.accent } else { p.border_subtle })
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(3.0))
                    .text_size(okami_ui::typeface::text_px(10.5))
                    .font_weight(FontWeight::BOLD)
                    .text_color(if sp_open { p.accent_fg } else { p.text_muted })
                    .cursor_pointer()
                    .hover(move |s| {
                        if sp_open {
                            s
                        } else {
                            s.bg(p.hover).text_color(p.text)
                        }
                    })
                    .on_click(cx.listener(|_, _, _, _| {
                        toggle_special_magic();
                    }))
                    .child(format!("󰀻 {sp_n}")),
            );
        }

        // =====================================================================
        // CENTER: CLOCK CAPSULE (click toggles koma panel + calendar)
        // =====================================================================
        let koma_bin = format!("{bin_dir}/koma");
        let clock_island = div()
            .id("obi-clock")
            .h_full()
            .px(px(13.0))
            .rounded(px(island_r))
            .bg(cap_bg)
            .border_1()
            .border_color(cap_border)
            .flex()
            .items_center()
            .justify_center()
            .gap(px(6.0))
            .text_size(okami_ui::typeface::text_px(11.5))
            .font_weight(FontWeight::BOLD)
            .text_color(p.text)
            .cursor_pointer()
            .hover(move |s| s.bg(p.hover).border_color(p.accent))
            .on_click(cx.listener(move |_, _, _, _| {
                spawn_detached(&koma_bin, &["--toggle"]);
            }))
            .child(div().w(px(6.0)).h(px(6.0)).rounded(px(99.0)).bg(p.accent))
            .child(self.clock.clone());

        // =====================================================================
        // RIGHT: TRAY + SUZU + AUDIO + POWER (Ardia capsules)
        // =====================================================================
        let mut right_group = div().h_full().flex().flex_row().items_center().gap(px(6.0));

        // 1. Tray island (auto-hides when empty)
        if !self.tray.is_empty() {
            let mut tray_island = div()
                .h_full()
                .px(px(7.0))
                .rounded(px(island_r))
                .bg(cap_bg)
                .border_1()
                .border_color(cap_border)
                .flex()
                .flex_row()
                .items_center()
                .gap(px(5.0));

            for (ti, item) in self.tray.iter().enumerate() {
                let bus_l = item.bus_name.clone();
                let path_l = item.object_path.clone();
                let bus_r = item.bus_name.clone();
                let path_r = item.object_path.clone();
                let h_l = self.tray_handle.clone();
                let h_r = self.tray_handle.clone();
                let h_m = h_r.clone();
                let bus_m = bus_r.clone();
                let path_m = path_r.clone();

                let icon_el = if let Some(ref icon_p) = item.icon_path {
                    img(PathBuf::from(icon_p))
                        .w(px(15.0))
                        .h(px(15.0))
                        .into_any_element()
                } else {
                    div()
                        .text_size(okami_ui::typeface::text_px(11.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(p.text)
                        .child(
                            item.title
                                .chars()
                                .next()
                                .unwrap_or('•')
                                .to_ascii_uppercase()
                                .to_string(),
                        )
                        .into_any_element()
                };

                tray_island = tray_island.child(
                    div()
                        .id(("obi-tray-item", ti))
                        .w(px(20.0))
                        .h(px(20.0))
                        .rounded(px(5.0))
                        .bg(if item.attention {
                            p.selected
                        } else {
                            rgba(0x00000000)
                        })
                        .border_1()
                        .border_color(if item.attention {
                            p.accent
                        } else {
                            rgba(0x00000000)
                        })
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(move |s| s.bg(p.hover))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |_, _, _, _| {
                                h_l.activate(bus_l.clone(), path_l.clone());
                            }),
                        )
                        .on_mouse_down(
                            MouseButton::Right,
                            cx.listener(move |_, ev: &gpui::MouseDownEvent, window, _| {
                                h_r.context(
                                    bus_r.clone(),
                                    path_r.clone(),
                                    f32::from(ev.position.x) as i32,
                                    f32::from(window.viewport_size().width) as i32,
                                );
                            }),
                        )
                        .on_mouse_down(
                            MouseButton::Middle,
                            cx.listener(move |_, _, _, _| {
                                h_m.secondary_activate(bus_m.clone(), path_m.clone());
                            }),
                        )
                        .child(icon_el),
                );
            }

            right_group = right_group.child(tray_island);
        }

        // 2. suzu notifications capsule
        let suzu_dnd = self.suzu.dnd;
        let suzu_open = self.suzu.center_open;
        let suzu_count = self.suzu.count;
        let suzu_label=if suzu_dnd{"󰂛"}else{"󰂚"};
        let suzu_bg=if suzu_open{p.selected.into()}else{cap_bg};
        let suzu_fg=if suzu_dnd{p.danger}else if suzu_count>0||suzu_open{p.accent}else{p.text_muted};
        let suzu_bin_r = format!("{bin_dir}/suzu");
        let suzu_bin_l = suzu_bin_r.clone();
        right_group = right_group.child(
            div()
                .id("obi-suzu")
                .h_full()
                .px(px(9.0))
                .rounded(px(island_r))
                .bg(suzu_bg)
                .border_1()
                .border_color(cap_border).gap_1()
                .flex()
                .items_center()
                .justify_center()
                .text_size(okami_ui::typeface::text_px(11.5))
                .font_weight(if suzu_count > 0 || suzu_dnd || suzu_open {
                    FontWeight::BOLD
                } else {
                    FontWeight::MEDIUM
                })
                .text_color(suzu_fg)
                .cursor_pointer()
                .hover(move |s| if suzu_open { s } else { s.bg(p.hover).border_color(p.accent) })
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |_, _, _, _| {
                        spawn_detached(&suzu_bin_r, &["--dnd"]);
                    }),
                )
                .on_click(cx.listener(move |_, _, _, _| {
                    spawn_detached(&suzu_bin_l, &["--toggle"]);
                }))
                .child(suzu_label)
                .when(suzu_count>0,|el|el.child(div().rounded_full().px(px(5.)).text_size(px(10.)).bg(if suzu_dnd{p.danger_bg}else{p.selected}).child(if suzu_count>99{"99+".into()}else{suzu_count.to_string()}))),
        );

        // 3. PipeWire audio capsule (somente ícone; quando tocando música, exibe waveform animada)
        let audio_icon = format_audio_capsule(&self.audio);
        let audio_playing = self.audio.playing && !self.audio.muted;
        let audio_visual = if audio_playing {
            let heights = wave_bar_heights(self.wave_t);
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_center()
                .gap(px(1.5))
                .h(px(15.0))
                .children(heights.into_iter().enumerate().map(|(i, h)| {
                    let color = if i == 0 || i == 4 {
                        okami_ui::with_alpha(p.accent, 0.72)
                    } else {
                        p.accent.into()
                    };
                    div()
                        .w(px(2.0))
                        .h(px(h))
                        .rounded_full()
                        .bg(color)
                }))
                .into_any_element()
        } else {
            div().child(audio_icon).into_any_element()
        };
        let volumes_bin = format!("{bin_dir}/koma");
        right_group = right_group.child(
            div()
                .id("obi-audio")
                .h_full()
                .w(px(30.0))
                .rounded(px(island_r))
                .bg(if self.audio.muted { cap_surf } else { cap_bg })
                .border_1()
                .border_color(cap_border)
                .flex()
                .items_center()
                .justify_center()
                .text_size(okami_ui::typeface::text_px(12.5))
                .font_weight(FontWeight::MEDIUM)
                .text_color(if self.audio.muted { p.text_muted } else { p.text })
                .cursor_pointer()
                .hover(move |s| s.bg(p.hover).border_color(p.accent))
                .on_scroll(cx.listener(|this, ev: &ScrollEvent, _, _| {
                    let dy = match ev.delta {
                        ScrollDelta::Lines(pt) => pt.y,
                        ScrollDelta::Pixels(pt) => f32::from(pt.y),
                    };
                    if dy > 0.0 {
                        let _ = this.volume.send(Some(true));
                    } else if dy < 0.0 {
                        let _ = this.volume.send(Some(false));
                    }
                }))
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(|this, _, _, _| {
                        let _ = this.volume.send(None);
                    }),
                )
                .on_click(cx.listener(move |_, _, _, _| {
                    spawn_detached(&volumes_bin, &["--toggle", "--tab", "volumes"]);
                }))
                .child(audio_visual),
        );

        // 4. Power menu capsule
        let mado_pwr_bin = format!("{bin_dir}/mado");
        right_group = right_group.child(
            div()
                .id("obi-power")
                .h_full()
                .px(px(10.0))
                .rounded(px(island_r))
                .bg(cap_bg)
                .border_1()
                .border_color(cap_border)
                .flex()
                .items_center()
                .justify_center()
                .text_size(okami_ui::typeface::text_px(12.0))
                .font_weight(FontWeight::BOLD)
                .text_color(p.text)
                .cursor_pointer()
                .hover(move |s| s.bg(p.accent).border_color(p.accent).text_color(p.accent_fg))
                .on_click(cx.listener(move |_, _, _, _| {
                    spawn_detached(&mado_pwr_bin, &["--toggle", "--power"]);
                }))
                .child("⏻"),
        );

        // =====================================================================
        // ROOT BAR LAYOUT (transparent canvas, exact 3-column true-center flex)
        // =====================================================================
        div()
            .id("obi-root")
            .size_full()
            .bg(rgba(0x00000000))
            .font_family(p.font_family)
            .flex()
            .flex_row()
            .items_center()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_start()
                    .child(ws_island),
            )
            .child(div().flex_shrink_0().h_full().child(clock_island))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_end()
                    .child(right_group),
            )
    }
}

struct PidGuard(PathBuf);

impl PidGuard {
    fn replace_existing() -> Self {
        let p = runtime_pid_file("obi");
        if let Ok(raw) = fs::read_to_string(&p) {
            if let Ok(pid) = raw.trim().parse::<i32>() {
                if stop_previous_for(pid, "obi") {
                    std::thread::sleep(Duration::from_millis(80));
                }
            }
        }
        let _ = write_atomic_str(&p, &format!("{}\n", std::process::id()));
        Self(p)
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

pub fn run() {
    let _guard = PidGuard::replace_existing();
    if okami_core::lua_config::config_dir().join("animated-wallpaper").is_file(){
        if let Some(exe)=crate::services::resolve_okami_exe(){
            spawn_detached(&exe,&["cho","--restore-wallpaper"]);
        }
    }
    let bar_w = (primary_monitor_logical_width() - MARGIN_SIDE * 2.0).max(640.0);

    application().run(move |cx: &mut App| {
        cx.on_window_closed(|cx, _id| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();

        let opts = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                point(px(0.0), px(0.0)),
                size(px(bar_w), px(BAR_H)),
            ))),
            window_decorations: Some(WindowDecorations::Client),
            window_background: WindowBackgroundAppearance::Transparent,
            kind: WindowKind::LayerShell(LayerShellOptions {
                namespace: "obi".into(),
                layer: Layer::Top,
                anchor: Anchor::TOP | Anchor::LEFT | Anchor::RIGHT,
                exclusive_zone: Some(px(BAR_H + 2.0)),
                exclusive_edge: Some(Anchor::TOP),
                margin: Some((px(MARGIN_TOP), px(MARGIN_SIDE), px(0.0), px(MARGIN_SIDE))),
                keyboard_interactivity: KeyboardInteractivity::None,
            }),
            app_id: Some("obi".into()),
            titlebar: None,
            focus: false,
            show: true,
            ..Default::default()
        };

        cx.open_window(opts, move |window, cx| {
            window.set_window_title("obi");
            cx.new(ObiView::new)
        })
        .detach_and_log_err(cx);
    });
}

/// Calcula alturas fluidas (~30 FPS) para 5 barras de waveform com envelope de sino
/// e sobreposição de duas harmônicas senoidais (movimento orgânico sem saltos).
fn wave_bar_heights(t: f32) -> [f32; 5] {
    const ENVELOPE: [f32; 5] = [0.58, 0.86, 1.0, 0.86, 0.58];
    const PHASE: [f32; 5] = [0.0, 1.15, 2.35, 3.55, 4.75];
    const FREQ2: [f32; 5] = [1.7, 2.1, 1.45, 2.35, 1.85];
    let mut out = [3.0f32; 5];
    for i in 0..5 {
        let w1 = 0.5 + 0.5 * (t + PHASE[i]).sin();
        let w2 = 0.5 + 0.5 * (t * FREQ2[i] + PHASE[i] * 0.7).cos();
        let energy = (0.62 * w1 + 0.38 * w2) * ENVELOPE[i];
        out[i] = 3.0 + energy * 11.5;
    }
    out
}

fn format_audio_capsule(audio: &AudioState) -> &'static str {
    if audio.muted || audio.pct == 0 {
        "󰝟"
    } else if audio.pct < 35 {
        "󰕿"
    } else if audio.pct < 70 {
        "󰖀"
    } else {
        "󰕾"
    }
}

fn next_clock_tick_delay(now_ms: u64) -> Duration {
    let rem = 1000 - (now_ms % 1000);
    Duration::from_millis(rem.max(10))
}

#[cfg(test)]
mod clock_tests {
    use super::*;

    #[test]
    fn clock_tick_aligns_to_exact_second_boundary() {
        assert_eq!(next_clock_tick_delay(1_000), Duration::from_millis(1000));
        assert_eq!(next_clock_tick_delay(1_250), Duration::from_millis(750));
        assert_eq!(next_clock_tick_delay(1_999), Duration::from_millis(10));
    }

    #[test]
    fn audio_capsule_shows_only_icon() {
        for state in [
            AudioState { outputs: 2, pct: 90, muted: false, playing: false },
            AudioState { outputs: 3, pct: 150, muted: false, playing: true },
            AudioState { outputs: 1, pct: 0, muted: true, playing: false },
            AudioState { outputs: 2, pct: 50, muted: true, playing: true },
        ] {
            let text = format_audio_capsule(&state);
            assert_eq!(text.chars().count(), 1, "capsule must render only 1 icon glyph");
            assert!(!text.contains('%'));
            assert!(!text.contains("saídas"));
            assert!(!text.contains("mudo"));
        }
        let bars = wave_bar_heights(0.5);
        assert_eq!(bars.len(), 5);
        assert!(bars.iter().all(|&h| (3.0..=15.0).contains(&h)));
    }
}
