use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};
use std::time::Duration;

use gpui::{
    App, Bounds, Context, FocusHandle, FontWeight, KeyDownEvent, MouseButton, Render, ScrollHandle,
    Window, WindowBackgroundAppearance, WindowBounds, WindowDecorations, WindowKind, WindowOptions,
    div,
    layer_shell::{Anchor, KeyboardInteractivity, Layer, LayerShellOptions},
    point, prelude::*, px, rgba, size,
};
use gpui_platform::application;

use crate::sensors::{
    BarStyle, DiskGroup, KomaConfig, KomaSettings, LiveMetrics, SensorReader, ServerProbe,
    TailscaleStatus, copy_text, current_ymd, days_in_month, fetch_public_ip, fetch_weather_cached,
    first_weekday_of_month, fmt_bytes, fmt_rate, month_name_pt, open_server_sftp_in_tana_at,
    probe_server, probe_tailscale, scan_disks, spawn_detached, toggle_coffee, udisks_action,
};
use crate::theme::Palette;

const PANEL_W: f32 = 372.0;
const PANEL_H: f32 = 684.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum KomaTab {
    System,
    Disks,
    Server,
    Volumes,
}

impl KomaTab {
    const ALL: [(KomaTab, &'static str); 4] = [
        (KomaTab::System, "Sistema"),
        (KomaTab::Disks, "Discos"),
        (KomaTab::Server, "Servidor"),
        (KomaTab::Volumes, "Volumes"),
    ];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ServerRoute {
    Tailscale,
    Lan,
}

struct KomaView {
    popup_size: okami_ui::PopupSize,
    focus_handle: FocusHandle,
    palette: Palette,
    config: KomaConfig,
    settings: KomaSettings,
    settings_open: bool,
    volume_generation: u64,
    volumes: okami_cho::audio::AudioSnapshot,
    active_tab: KomaTab,
    scroll: ScrollHandle,

    metrics: LiveMetrics,
    weather: String,

    cal_year: i32,
    cal_month: u32,
    today_ymd: (i32, u32, u32),

    net_ips_open: bool,
    server_ips_open: bool,
    pub_ip_shown: bool,
    pub_ip_val: Option<String>,
    pub_ip_loading: bool,

    disks: Vec<DiskGroup>,
    disks_loaded: bool,

    server_route: ServerRoute,
    server_probe: ServerProbe,
    tailscale_status: TailscaleStatus,
    server_probing: bool,

    toast: Option<(String, bool)>,
    toast_gen: u64,
    cancelled: Arc<AtomicBool>,
}

impl Drop for KomaView {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::SeqCst);
    }
}

impl KomaView {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus_handle = cx.focus_handle();
        focus_handle.focus(window, cx);

        let config = KomaConfig::load();
        let settings = KomaSettings::load();
        let palette = Palette::manga();
        let (y, m, d) = current_ymd();

        let default_route = if !config.server.tailscale_ip.is_empty() {
            ServerRoute::Tailscale
        } else {
            ServerRoute::Lan
        };

        let mut view = Self {
            focus_handle,
            popup_size: Default::default(),
            palette,
            config: config.clone(),
            settings,
            settings_open: false,
            volume_generation: 0,
            volumes: Default::default(),
            active_tab: if wants_volumes() { KomaTab::Volumes } else { KomaTab::System },
            scroll: ScrollHandle::new(),
            metrics: LiveMetrics::initial_fast(),
            weather: "󰖐 carregando clima...".into(),
            cal_year: y,
            cal_month: m,
            today_ymd: (y, m, d),
            net_ips_open: false,
            server_ips_open: false,
            pub_ip_shown: false,
            pub_ip_val: None,
            pub_ip_loading: false,
            disks: Vec::new(),
            disks_loaded: false,
            server_route: default_route,
            server_probe: ServerProbe::default(),
            tailscale_status: TailscaleStatus::default(),
            server_probing: false,
            toast: None,
            toast_gen: 0,
            cancelled: Arc::new(AtomicBool::new(false)),
        };
        if wants_volumes() { view.refresh_volumes(cx); }

        // Weather (cached 30 min, off-thread)
        let city = config.weather_city.clone();
        let cancel_weather = view.cancelled.clone();
        cx.spawn(async move |this, cx| {
            if cancel_weather.load(Ordering::SeqCst) {
                return;
            }
            let w = cx
                .background_executor()
                .spawn(async move { fetch_weather_cached(&city) })
                .await;
            if cancel_weather.load(Ordering::SeqCst) {
                return;
            }
            let _ = this.update(cx, |v, cx| {
                v.weather = w;
                cx.notify();
            });
        })
        .detach();

        // Live 1-second sensor loop (first sample runs immediately off-thread so window maps in ~120ms!)
        let cancel_sensors = view.cancelled.clone();
        cx.spawn(async move |this, cx| {
            if cancel_sensors.load(Ordering::SeqCst) {
                return;
            }
            let reader_bg = Arc::new(Mutex::new(
                cx.background_executor()
                    .spawn(async move { SensorReader::new() })
                    .await,
            ));
            loop {
                if cancel_sensors.load(Ordering::SeqCst) {
                    break;
                }
                let r = reader_bg.clone();
                let c_bg = cancel_sensors.clone();
                let next = cx
                    .background_executor()
                    .spawn(async move {
                        if c_bg.load(Ordering::SeqCst) {
                            return None;
                        }
                        let mut guard = r.lock().unwrap_or_else(|e| e.into_inner());
                        Some(guard.sample())
                    })
                    .await;
                let Some(next) = next else {
                    break;
                };
                if cancel_sensors.load(Ordering::SeqCst) {
                    break;
                }
                let ok = this
                    .update(cx, |v, cx| {
                        v.metrics = next;
                        if v.active_tab == KomaTab::Volumes { v.refresh_volumes(cx); }
                        cx.notify();
                    })
                    .is_ok();
                if !ok || cancel_sensors.load(Ordering::SeqCst) {
                    break;
                }
                cx.background_executor()
                    .timer(Duration::from_secs(1))
                    .await;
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
                .timer(Duration::from_millis(2800))
                .await;
            let _ = this.update(cx, |v, cx| {
                if v.toast_gen == gen_id {
                    v.toast = None;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn switch_tab(&mut self, tab: KomaTab, cx: &mut Context<Self>) {
        self.active_tab = tab;
        self.scroll.set_offset(point(px(0.0), px(0.0)));
        cx.notify();
        match tab {
            KomaTab::Volumes => self.refresh_volumes(cx),
            KomaTab::Disks => self.refresh_disks(cx),
            KomaTab::Server if !self.server_probe.checked => self.run_server_probe(cx),
            _ => {}
        }
    }

    fn refresh_disks(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let ds = cx
                .background_executor()
                .spawn(async move { scan_disks() })
                .await;
            let _ = this.update(cx, |v, cx| {
                v.disks = ds;
                v.disks_loaded = true;
                cx.notify();
            });
        })
        .detach();
    }

    fn active_server_ip(&self) -> String {
        match self.server_route {
            ServerRoute::Tailscale if !self.config.server.tailscale_ip.is_empty() => {
                self.config.server.tailscale_ip.clone()
            }
            _ => self.config.server.ip.clone(),
        }
    }

    fn set_server_route(&mut self, route: ServerRoute, cx: &mut Context<Self>) {
        if self.server_route == route {
            return;
        }
        self.server_route = route;
        self.server_probing = false;
        self.server_probe = ServerProbe::default();
        self.run_server_probe(cx);
    }

    fn run_server_probe(&mut self, cx: &mut Context<Self>) {
        if self.server_probing {
            return;
        }
        self.server_probing = true;
        let ip = self.active_server_ip();
        cx.notify();
        cx.spawn(async move |this, cx| {
            let (res, ts) = cx
                .background_executor()
                .spawn(async move { (probe_server(&ip), probe_tailscale()) })
                .await;
            let _ = this.update(cx, |v, cx| {
                v.server_probe = res;
                v.tailscale_status = ts;
                v.server_probing = false;
                cx.notify();
            });
        })
        .detach();
    }

    fn toggle_public_ip(&mut self, cx: &mut Context<Self>) {
        if self.pub_ip_shown {
            self.pub_ip_shown = false;
            cx.notify();
            return;
        }
        self.pub_ip_shown = true;
        if self.pub_ip_val.is_some() || self.pub_ip_loading {
            cx.notify();
            return;
        }
        self.pub_ip_loading = true;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let ip = cx
                .background_executor()
                .spawn(async move { fetch_public_ip() })
                .await;
            let _ = this.update(cx, |v, cx| {
                v.pub_ip_val = Some(ip);
                v.pub_ip_loading = false;
                cx.notify();
            });
        })
        .detach();
    }

    fn handle_key_down(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = ev.keystroke.key.as_str();
        let ctrl = ev.keystroke.modifiers.control;
        match key {
            "escape" => window.remove_window(),
            "q" if ctrl => window.remove_window(),
            "tab" if ev.keystroke.modifiers.shift => window.focus_prev(cx),
            "tab" => window.focus_next(cx),
            "1" => self.switch_tab(KomaTab::System, cx),
            "2" => self.switch_tab(KomaTab::Disks, cx),
            "4" => self.switch_tab(KomaTab::Volumes, cx),
            "3" => self.switch_tab(KomaTab::Server, cx),
            "f5" => match self.active_tab {
                KomaTab::Volumes => self.refresh_volumes(cx),
                KomaTab::Disks => self.refresh_disks(cx),
                KomaTab::Server => self.run_server_probe(cx),
                KomaTab::System => {}
            },
            _ => {}
        }
    }

    // =========================================================================
    // TOP NAVIGATION BAR (Ardia chrome on p.rail + top-left brand badge)
    // =========================================================================

    fn render_nav(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        let surf_bg = okami_ui::translucent_surface(&p);
        let border_c = okami_ui::translucent_border(&p);
        let home = std::env::var("HOME").unwrap_or_else(|_| "/".into());
        let suzu_toggle = format!("{home}/.local/bin/suzu");
        let suzu_dnd = suzu_toggle.clone();

        let notif_lbl = if self.metrics.dnd_active {
            "󰂛".to_string()
        } else if self.metrics.notif_count > 0 {
            format!("󰂚 {}", self.metrics.notif_count)
        } else {
            "󰂚".to_string()
        };

        let header_row = div()
            .w_full()
            .px(px(4.0))
            .flex()
            .items_center()
            .justify_between()
            .child(okami_ui::app_brand_badge(okami_theme::AppId::Koma, &p))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(5.0))
                    .child(
                        div()
                            .id("koma-notif")
                            .on_click(cx.listener(move |_, _, window, _| {
                                let _ = spawn_detached(&suzu_toggle, &["--toggle"]);
                                window.remove_window();
                            }))
                            .on_mouse_down(
                                MouseButton::Right,
                                cx.listener(move |this, _, _, cx| {
                                    let _ = spawn_detached(&suzu_dnd, &["--dnd"]);
                                    this.metrics.dnd_active = !this.metrics.dnd_active;
                                    this.show_toast(
                                        if this.metrics.dnd_active {
                                            "󰂛 Não Perturbe ativado"
                                        } else {
                                            "󰂚 Não Perturbe desativado"
                                        },
                                        true,
                                        cx,
                                    );
                                }),
                            )
                            .cursor_pointer()
                            .px(px(8.0))
                            .py(px(3.0))
                            .rounded(px(99.0))
                            .border_1()
                            .border_color(if self.metrics.dnd_active {
                                p.danger.into()
                            } else {
                                border_c
                            })
                            .bg(if self.metrics.dnd_active {
                                p.danger_bg.into()
                            } else {
                                surf_bg
                            })
                            .text_color(if self.metrics.dnd_active {
                                p.danger
                            } else {
                                p.text
                            })
                            .hover(move |s| s.bg(p.hover).border_color(p.border))
                            .text_size(okami_ui::typeface::text_px(11.0))
                            .child(notif_lbl),
                    )
                    .child(
                        div()
                            .id("koma-coffee")
                            .on_click(cx.listener(|this, _, _, cx| {
                                let active = toggle_coffee();
                                this.metrics.coffee_active = active;
                                this.show_toast(
                                    if active {
                                        "󰅶 Modo Café ativado (sem bloqueio)"
                                    } else {
                                        "󰅶 Modo Café desativado"
                                    },
                                    true,
                                    cx,
                                );
                            }))
                            .cursor_pointer()
                            .px(px(8.0))
                            .py(px(3.0))
                            .rounded(px(99.0))
                            .border_1()
                            .border_color(if self.metrics.coffee_active {
                                p.accent.into()
                            } else {
                                border_c
                            })
                            .bg(if self.metrics.coffee_active {
                                p.accent.into()
                            } else {
                                surf_bg
                            })
                            .text_color(if self.metrics.coffee_active {
                                p.accent_fg
                            } else {
                                p.text_muted
                            })
                            .when(!self.metrics.coffee_active, |el| {
                                el.hover(move |s| {
                                    s.bg(p.hover).border_color(p.border).text_color(p.text)
                                })
                            })
                            .text_size(okami_ui::typeface::text_px(11.0))
                            .child("󰅶"),
                    )
                    .child(
                        div()
                            .id("koma-settings-btn")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.settings_open = !this.settings_open;
                                cx.notify();
                            }))
                            .cursor_pointer()
                            .px(px(8.0))
                            .py(px(3.0))
                            .rounded(px(99.0))
                            .border_1()
                            .border_color(if self.settings_open {
                                p.accent.into()
                            } else {
                                border_c
                            })
                            .bg(if self.settings_open {
                                p.accent.into()
                            } else {
                                surf_bg
                            })
                            .text_color(if self.settings_open {
                                p.accent_fg
                            } else {
                                p.text_muted
                            })
                            .when(!self.settings_open, |el| {
                                el.hover(move |s| {
                                    s.bg(p.hover).border_color(p.border).text_color(p.text)
                                })
                            })
                            .text_size(okami_ui::typeface::text_px(11.0))
                            .child("⚙"),
                    )
                    .child(
                        div()
                            .id("koma-close")
                            .on_click(cx.listener(|_, _, window, _| {
                                window.remove_window();
                            }))
                            .cursor_pointer()
                            .px(px(8.0))
                            .py(px(3.0))
                            .rounded(px(99.0))
                            .border_1()
                            .border_color(border_c)
                            .bg(surf_bg)
                            .hover(move |s| s.bg(p.hover).border_color(p.border).text_color(p.text))
                            .text_size(okami_ui::typeface::text_px(11.0))
                            .text_color(p.text_muted)
                            .child("✕"),
                    ),
            );

        let mut tabs = div()
            .w_full()
            .p(px(3.0))
            .bg(surf_bg)
            .border_1()
            .border_color(border_c)
            .rounded(px(99.0))
            .flex()
            .items_center()
            .gap(px(3.0));
        for (tab, label) in KomaTab::ALL {
            let active = self.active_tab == tab;
            tabs = tabs.child(
                div()
                    .id(format!("koma-tab-{label}"))
                    .tab_index(0).min_h(px(40.)).border_1().border_color(rgba(0))
                    .focus_visible(move |s|s.border_color(if active {p.accent_fg}else{p.accent}))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.switch_tab(tab, cx);
                    }))
                    .cursor_pointer()
                    .flex_1()
                    .py(px(4.5))
                    .rounded(px(99.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(if active {
                        p.accent
                    } else {
                        rgba(0x00000000)
                    })
                    .text_color(if active { p.accent_fg } else { p.text_muted })
                    .text_size(okami_ui::typeface::text_px(11.0))
                    .font_weight(if active {
                        FontWeight::BOLD
                    } else {
                        FontWeight::MEDIUM
                    })
                    .when(!active, |el| {
                        el.hover(move |s| s.bg(p.hover).text_color(p.text))
                    })
                    .child(label),
            );
        }

        div()
            .w_full()
            .flex_shrink_0()
            .flex()
            .flex_col()
            .gap(px(7.0))
            .child(header_row)
            .child(tabs)
    }

    fn render_settings_panel(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        let card_bg = okami_ui::translucent_bg(&p);
        let surf_bg = okami_ui::translucent_surface(&p);
        let border_c = okami_ui::translucent_border(&p);

        let mut opts = div().flex().items_center().gap(px(4.0));
        for style in BarStyle::ALL {
            let active = self.settings.bar_style == style;
            opts = opts.child(
                div()
                    .id(format!("koma-bar-style-{}", style.as_str()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.settings.bar_style = style;
                        if let Err(e) = this.settings.save() {
                            this.show_toast(format!("Erro ao salvar config: {e}"), false, cx);
                        } else {
                            this.show_toast(
                                format!("✓ Estilo das barras: {}", style.label()),
                                true,
                                cx,
                            );
                        }
                    }))
                    .cursor_pointer()
                    .flex_1()
                    .py(px(4.0))
                    .px(px(8.0))
                    .rounded(px(99.0))
                    .border_1()
                    .border_color(if active { p.accent.into() } else { border_c })
                    .bg(if active { p.accent.into() } else { surf_bg })
                    .text_color(if active { p.accent_fg } else { p.text_muted })
                    .when(!active, |el| {
                        el.hover(move |s| s.bg(p.hover).border_color(p.border).text_color(p.text))
                    })
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(okami_ui::typeface::text_px(10.5))
                    .font_weight(if active {
                        FontWeight::BOLD
                    } else {
                        FontWeight::MEDIUM
                    })
                    .child(style.label()),
            );
        }

        div()
            .w_full()
            .flex_shrink_0()
            .p(px(9.0))
            .bg(card_bg)
            .border_1()
            .border_color(border_c)
            .rounded(px(p.card_radius))
            .flex()
            .flex_col()
            .gap(px(6.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(okami_ui::typeface::text_px(10.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(p.text_muted)
                            .child("⚙ ESTILO DAS BARRAS"),
                    )
                    .child(
                        div()
                            .text_size(okami_ui::typeface::text_px(9.5))
                            .text_color(p.text_muted)
                            .child(self.settings.bar_style.label()),
                    ),
            )
            .child(opts)
    }

    // =========================================================================
    // TAB 1: SISTEMA
    // =========================================================================

    fn render_system_tab(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        let card_bg = okami_ui::translucent_bg(&p);
        let surf_bg = okami_ui::translucent_surface(&p);
        let border_c = okami_ui::translucent_border(&p);
        let m = &self.metrics;

        // 1. Clock + Uptime + Date + Weather + Mini Calendar (floating Ardia card)
        let cal_card = self.render_calendar(cx);
        let clock_cal_card = div()
            .w_full()
            .p(px(11.0))
            .bg(card_bg)
            .border_1()
            .border_color(border_c)
            .rounded(px(p.card_radius))
            .flex()
            .flex_col()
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
                            .justify_between()
                            .child(
                                div()
                                    .text_size(okami_ui::typeface::text_px(24.0))
                                    .font_weight(FontWeight::BOLD)
                                    .child(m.time_str.clone()),
                            )
                            .child(
                                div()
                                    .px(px(8.0))
                                    .py(px(2.5))
                                    .rounded(px(99.0))
                                    .bg(surf_bg)
                                    .border_1()
                                    .border_color(border_c)
                                    .text_size(okami_ui::typeface::text_px(10.0))
                                    .text_color(p.text_muted)
                                    .child(format!("󰅐 {}", m.uptime_str)),
                            ),
                    )
                    .child(
                        div()
                            .text_size(okami_ui::typeface::text_px(11.5))
                            .font_weight(FontWeight::MEDIUM)
                            .child(m.date_str.clone()),
                    )
                    .child(
                        div()
                            .text_size(okami_ui::typeface::text_px(10.5))
                            .text_color(p.text_muted)
                            .child(self.weather.clone()),
                    ),
            )
            .child(cal_card);

        // 2. Hardware Meters (floating Ardia card)
        let cpu_right = match m.cpu_temp {
            Some(t) => format!("{:.0}% · {:.0}°C", m.cpu_pct, t),
            None => format!("{:.0}%", m.cpu_pct),
        };
        let mut gpu_parts = vec![format!("{:.0}%", m.gpu_pct)];
        if let Some(t) = m.gpu_temp {
            gpu_parts.push(format!("{t:.0}°C"));
        }
        if let Some(w) = m.gpu_watts {
            gpu_parts.push(format!("{w:.0}W"));
        }
        if let Some(r) = m.gpu_rpm {
            if r > 0 {
                gpu_parts.push(format!("{r}rpm"));
            }
        }
        let vram_pct = if m.vram_total_gib > 0.0 {
            (m.vram_used_gib / m.vram_total_gib) * 100.0
        } else {
            0.0
        };

        let meters = div()
            .w_full()
            .p(px(11.0))
            .bg(card_bg)
            .border_1()
            .border_color(border_c)
            .rounded(px(p.card_radius))
            .flex()
            .flex_col()
            .gap(px(7.0))
            .child(self.metric_bar("CPU", cpu_right, m.cpu_pct))
            .child(self.metric_bar(&m.gpu_name, gpu_parts.join(" · "), m.gpu_pct))
            .child(self.metric_bar(
                "VRAM",
                format!("{:.2} / {:.1} GiB", m.vram_used_gib, m.vram_total_gib),
                vram_pct,
            ))
            .child(self.metric_bar(
                "RAM",
                format!("{:.2} / {:.1} GiB", m.ram_used_gib, m.ram_total_gib),
                m.ram_pct,
            ))
            .child(
                div()
                    .text_size(okami_ui::typeface::text_px(10.0))
                    .text_color(p.text_muted)
                    .child(format!(
                        "zram: {:.2} / {:.1} GiB",
                        m.swap_used_gib, m.swap_total_gib
                    )),
            );

        // 3. Compact Network & Collapsible IPs Accordion (floating Ardia card)
        let local_ip = m.local_ip.clone();
        let gw_ip = m.gateway_ip.clone();
        let pub_display = if !self.pub_ip_shown {
            "•••.•••.•••.•••".to_string()
        } else if self.pub_ip_loading {
            "buscando...".to_string()
        } else {
            self.pub_ip_val
                .clone()
                .unwrap_or_else(|| "—".to_string())
        };
        let pub_for_copy = self.pub_ip_val.clone().unwrap_or_default();

        let net_box = div()
            .w_full()
            .p(px(11.0))
            .bg(card_bg)
            .border_1()
            .border_color(border_c)
            .rounded(px(p.card_radius))
            .flex()
            .flex_col()
            .gap(px(6.0))
            .child(
                div()
                    .px(px(10.0))
                    .py(px(6.0))
                    .bg(surf_bg)
                    .border_1()
                    .border_color(border_c)
                    .rounded(px(p.radius))
                    .flex()
                    .items_center()
                    .justify_between()
                    .text_size(okami_ui::typeface::text_px(11.0))
                    .font_weight(FontWeight::BOLD)
                    .child(format!("↓ {}", fmt_rate(m.net_rx_bps)))
                    .child(div().text_color(p.text_muted).child("│"))
                    .child(format!("↑ {}", fmt_rate(m.net_tx_bps))),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(6.0))
                    .child(
                        div()
                            .text_size(okami_ui::typeface::text_px(10.0))
                            .text_color(p.text_muted)
                            .child(format!("Link: {}", m.net_link)),
                    )
                    .child(
                        div()
                            .id("koma-net-ips-toggle")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.net_ips_open = !this.net_ips_open;
                                cx.notify();
                            }))
                            .cursor_pointer()
                            .px(px(8.0))
                            .py(px(2.0))
                            .rounded(px(99.0))
                            .bg(surf_bg)
                            .border_1()
                            .border_color(border_c)
                            .hover(move |s| s.bg(p.hover).border_color(p.border).text_color(p.text))
                            .text_size(okami_ui::typeface::text_px(9.5))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.text_muted)
                            .child(if self.net_ips_open {
                                "󰈈 IPs ▾"
                            } else {
                                "󰈉 IPs ▸"
                            }),
                    ),
            )
            .when(self.net_ips_open, |el| {
                el.child(
                    div()
                        .pt(px(4.0))
                        .border_t_1()
                        .border_color(border_c)
                        .flex()
                        .flex_col()
                        .gap(px(5.0))
                        .child(self.ip_copy_row(
                            "IP Local",
                            &m.local_ip,
                            "copy-ip-local",
                            move |this, cx| {
                                copy_text(&local_ip);
                                this.show_toast("✓ IP Local copiado", true, cx);
                            },
                            cx,
                        ))
                        .child(self.ip_copy_row(
                            "Gateway",
                            &m.gateway_ip,
                            "copy-ip-gw",
                            move |this, cx| {
                                copy_text(&gw_ip);
                                this.show_toast("✓ Gateway copiado", true, cx);
                            },
                            cx,
                        ))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(px(6.0))
                                .text_size(okami_ui::typeface::text_px(10.5))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(6.0))
                                        .child(div().text_color(p.text_muted).child("IP Público:"))
                                        .child(
                                            div()
                                                .font_weight(FontWeight::MEDIUM)
                                                .child(pub_display),
                                        ),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .gap(px(4.0))
                                        .child(
                                            div()
                                                .id("btn-pub-toggle")
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.toggle_public_ip(cx);
                                                }))
                                                .cursor_pointer()
                                                .px(px(8.0))
                                                .py(px(2.0))
                                                .rounded(px(99.0))
                                                .bg(surf_bg)
                                                .border_1()
                                                .border_color(border_c)
                                                .hover(move |s| {
                                                    s.bg(p.hover).border_color(p.border)
                                                })
                                                .text_size(okami_ui::typeface::text_px(9.5))
                                                .child(if self.pub_ip_shown {
                                                    "Ocultar"
                                                } else {
                                                    "Ver"
                                                }),
                                        )
                                        .when(
                                            self.pub_ip_shown && !pub_for_copy.is_empty(),
                                            |el| {
                                                el.child(
                                                    div()
                                                        .id("btn-pub-copy")
                                                        .on_click(cx.listener(
                                                            move |this, _, _, cx| {
                                                                copy_text(&pub_for_copy);
                                                                this.show_toast(
                                                                    "✓ IP Público copiado",
                                                                    true,
                                                                    cx,
                                                                );
                                                            },
                                                        ))
                                                        .cursor_pointer()
                                                        .px(px(8.0))
                                                        .py(px(2.0))
                                                        .rounded(px(99.0))
                                                        .bg(surf_bg)
                                                        .border_1()
                                                        .border_color(border_c)
                                                        .hover(move |s| {
                                                            s.bg(p.hover).border_color(p.border)
                                                        })
                                                        .text_size(okami_ui::typeface::text_px(9.5))
                                                        .child("Copiar"),
                                                )
                                            },
                                        ),
                                ),
                        ),
                )
            });

        // 4. Quick Suite Footer
        let home = std::env::var("HOME").unwrap_or_else(|_| "/".into());
        let myaku = format!("{home}/.local/bin/myaku");
        let cho = format!("{home}/.local/bin/cho");
        let tana = format!("{home}/.local/bin/tana");

        let quick_links = div()
            .flex()
            .gap(px(6.0))
            .child(self.suite_btn("koma-go-myaku", "󰍛 myaku", move |window| {
                let _ = spawn_detached(&myaku, &[]);
                window.remove_window();
            }))
            .child(self.suite_btn("koma-go-cho", "󰒓 cho", move |window| {
                let _ = spawn_detached(&cho, &[]);
                window.remove_window();
            }))
            .child(self.suite_btn("koma-go-tana", "󰉋 tana", move |window| {
                let _ = spawn_detached(&tana, &[]);
                window.remove_window();
            }));

        div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(clock_cal_card)
            .child(meters)
            .child(net_box)
            .child(quick_links)
    }

    fn render_calendar(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let p = self.palette;
        let surf_bg = okami_ui::translucent_surface(&p);
        let border_c = okami_ui::translucent_border(&p);
        let first_wd = first_weekday_of_month(self.cal_year, self.cal_month);
        let n_days = days_in_month(self.cal_year, self.cal_month);

        let mut header_days = div().flex().w_full();
        for wd in ["D", "S", "T", "Q", "Q", "S", "S"] {
            header_days = header_days.child(
                div()
                    .flex_1()
                    .flex()
                    .justify_center()
                    .text_size(okami_ui::typeface::text_px(9.5))
                    .font_weight(FontWeight::BOLD)
                    .text_color(p.text_muted)
                    .child(wd),
            );
        }

        let mut cells: Vec<Option<u32>> = vec![None; first_wd];
        for d in 1..=n_days {
            cells.push(Some(d));
        }
        while cells.len() % 7 != 0 {
            cells.push(None);
        }

        let mut weeks = div().flex().flex_col().gap(px(2.0));
        for week in cells.chunks(7) {
            let mut row = div().flex().w_full();
            for cell in week {
                let is_today = cell.is_some_and(|d| {
                    (self.cal_year, self.cal_month, d) == self.today_ymd
                });
                row = row.child(
                    div()
                        .flex_1()
                        .h(px(20.0))
                        .rounded(px(99.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(if is_today {
                            p.accent
                        } else {
                            rgba(0x00000000)
                        })
                        .text_color(if is_today { p.accent_fg } else { p.text })
                        .text_size(okami_ui::typeface::text_px(10.0))
                        .font_weight(if is_today {
                            FontWeight::BOLD
                        } else {
                            FontWeight::NORMAL
                        })
                        .child(cell.map(|d| d.to_string()).unwrap_or_default()),
                );
            }
            weeks = weeks.child(row);
        }

        div()
            .w_full()
            .p(px(8.0))
            .bg(surf_bg)
            .border_1()
            .border_color(border_c)
            .rounded(px(p.radius))
            .flex()
            .flex_col()
            .gap(px(4.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .id("cal-prev")
                            .on_click(cx.listener(|this, _, _, cx| {
                                if this.cal_month == 1 {
                                    this.cal_month = 12;
                                    this.cal_year -= 1;
                                } else {
                                    this.cal_month -= 1;
                                }
                                cx.notify();
                            }))
                            .cursor_pointer()
                            .px(px(7.0))
                            .py(px(1.5))
                            .rounded(px(99.0))
                            .hover(move |s| s.bg(p.hover))
                            .text_size(okami_ui::typeface::text_px(11.0))
                            .child("‹"),
                    )
                    .child(
                        div()
                            .id("cal-title")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.cal_year = this.today_ymd.0;
                                this.cal_month = this.today_ymd.1;
                                cx.notify();
                            }))
                            .cursor_pointer()
                            .text_size(okami_ui::typeface::text_px(10.5))
                            .font_weight(FontWeight::BOLD)
                            .child(format!("{} {}", month_name_pt(self.cal_month), self.cal_year)),
                    )
                    .child(
                        div()
                            .id("cal-next")
                            .on_click(cx.listener(|this, _, _, cx| {
                                if this.cal_month == 12 {
                                    this.cal_month = 1;
                                    this.cal_year += 1;
                                } else {
                                    this.cal_month += 1;
                                }
                                cx.notify();
                            }))
                            .cursor_pointer()
                            .px(px(7.0))
                            .py(px(1.5))
                            .rounded(px(99.0))
                            .hover(move |s| s.bg(p.hover))
                            .text_size(okami_ui::typeface::text_px(11.0))
                            .child("›"),
                    ),
            )
            .child(header_days)
            .child(weeks)
    }

    // =========================================================================
    // TAB 2: DISCOS (integrado ao tana!)
    // =========================================================================

    fn render_disks_tab(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        let card_bg = okami_ui::translucent_bg(&p);
        let border_c = okami_ui::translucent_border(&p);
        let home = std::env::var("HOME").unwrap_or_else(|_| "/".into());
        let tana_bin = format!("{home}/.local/bin/tana");

        let mut col = div().flex().flex_col().gap(px(8.0)).child(
            div()
                .px(px(4.0))
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_size(okami_ui::typeface::text_px(10.5))
                        .font_weight(FontWeight::BOLD)
                        .text_color(p.text_muted)
                        .child("ARMAZENAMENTO CONECTADO"),
                )
                .child(
                    div()
                        .id("koma-disks-refresh")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.refresh_disks(cx);
                        }))
                        .cursor_pointer()
                        .px(px(9.0))
                        .py(px(3.0))
                        .rounded(px(99.0))
                        .bg(card_bg)
                        .border_1()
                        .border_color(border_c)
                        .hover(move |s| s.bg(p.hover).border_color(p.border))
                        .text_size(okami_ui::typeface::text_px(10.0))
                        .child("󰑐 Atualizar"),
                ),
        );

        if !self.disks_loaded {
            col = col.child(
                div()
                    .w_full()
                    .p(px(12.0))
                    .bg(card_bg)
                    .border_1()
                    .border_color(border_c)
                    .rounded(px(p.card_radius))
                    .text_size(okami_ui::typeface::text_px(11.0))
                    .text_color(p.text_muted)
                    .child("Escaneando discos..."),
            );
        } else {
            for disk in &self.disks {
                col = col.child(self.render_disk_card(disk, &tana_bin, cx));
            }
        }

        let tana_home = tana_bin.clone();
        let home_dir = home.clone();
        col = col.child(self.suite_btn(
            "koma-disks-open-home",
            "󰋜 Abrir Home no tana",
            move |window| {
                let _ = spawn_detached(&tana_home, &[&home_dir]);
                window.remove_window();
            },
        ));

        col
    }

    fn render_disk_card(
        &self,
        disk: &DiskGroup,
        tana_bin: &str,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let p = self.palette;
        let card_bg = okami_ui::translucent_bg(&p);
        let surf_bg = okami_ui::translucent_surface(&p);
        let border_c = okami_ui::translucent_border(&p);
        let icon = if disk.removable { "󱊟" } else { "󰋊" };

        let mut parts_col = div().flex().flex_col().gap(px(6.0));
        for (idx, part) in disk.parts.iter().enumerate() {
            let pct = if part.size_bytes > 0 && part.mountpoint.is_some() {
                (part.used_bytes as f32 / part.size_bytes as f32).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let tana_c = tana_bin.to_string();
            // Only offer direct open in Tana for external/non-system partitions mounted outside / and /boot
            let ext_mp = part
                .mountpoint
                .as_ref()
                .filter(|mp| {
                    !part.is_system
                        && mp.as_str() != "/"
                        && mp.as_str() != "/boot"
                        && mp.as_str() != "/boot/efi"
                })
                .cloned();
            let has_actions = ext_mp.is_some() || part.mountpoint.is_none() || part.removable;
            let dev_m = part.dev.clone();
            let dev_u = part.dev.clone();
            let dev_p = part.dev.clone();
            let dev_e = disk.dev.clone();

            parts_col = parts_col.child(
                div()
                    .p(px(9.0))
                    .bg(surf_bg)
                    .border_1()
                    .border_color(border_c)
                    .rounded(px(p.radius))
                    .flex()
                    .flex_col()
                    .gap(px(5.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(okami_ui::typeface::text_px(11.0))
                                    .font_weight(FontWeight::BOLD)
                                    .child(part.label.clone()),
                            )
                            .child(
                                div()
                                    .text_size(okami_ui::typeface::text_px(9.5))
                                    .text_color(p.text_muted)
                                    .child(format!("{} · {}", part.dev.trim_start_matches("/dev/"), part.fstype)),
                            ),
                    )
                    .when(part.mountpoint.is_some(), |el| {
                        el.child(self.render_progress_bar(pct))
                            .child(
                                div()
                                    .flex()
                                    .justify_between()
                                    .text_size(okami_ui::typeface::text_px(9.5))
                                    .text_color(p.text_muted)
                                    .child(format!("{} livres", fmt_bytes(part.avail_bytes)))
                                    .child(format!("Total {}", fmt_bytes(part.size_bytes))),
                            )
                    })
                    .when(has_actions, |el| {
                        el.child(
                            div()
                                .flex()
                                .flex_wrap()
                                .gap(px(5.0))
                                .when_some(ext_mp, |el, mp| {
                                    let t_bin = tana_c.clone();
                                    el.child(
                                        div()
                                            .id(format!("kdisk-open-{}-{idx}", disk.dev))
                                            .on_click(move |_, window, _| {
                                                let _ = spawn_detached(&t_bin, &[&mp]);
                                                window.remove_window();
                                            })
                                            .cursor_pointer()
                                            .px(px(9.0))
                                            .py(px(3.5))
                                            .rounded(px(99.0))
                                            .bg(p.accent)
                                            .text_color(p.accent_fg)
                                            .text_size(okami_ui::typeface::text_px(10.0))
                                            .font_weight(FontWeight::BOLD)
                                            .child("Abrir no tana"),
                                    )
                                })
                                .when(part.mountpoint.is_none(), |el| {
                                    el.child(
                                        div()
                                            .id(format!("kdisk-mnt-{}-{idx}", disk.dev))
                                            .on_click(cx.listener(move |_this, _, _, cx| {
                                                let d = dev_m.clone();
                                                cx.spawn(async move |this, cx| {
                                                    let res = cx
                                                        .background_executor()
                                                        .spawn(async move {
                                                            udisks_action("mount", &d)
                                                        })
                                                        .await;
                                                    let _ = this.update(cx, |v, cx| match res {
                                                        Ok(_) => {
                                                            v.show_toast(
                                                                "✓ Partição montada",
                                                                true,
                                                                cx,
                                                            );
                                                            v.refresh_disks(cx);
                                                        }
                                                        Err(e) => v.show_toast(e, false, cx),
                                                    });
                                                })
                                                .detach();
                                            }))
                                            .cursor_pointer()
                                            .px(px(9.0))
                                            .py(px(3.5))
                                            .rounded(px(99.0))
                                            .border_1()
                                            .border_color(p.border)
                                            .bg(card_bg)
                                            .hover(move |s| s.bg(p.hover))
                                            .text_size(okami_ui::typeface::text_px(10.0))
                                            .child("Montar"),
                                    )
                                })
                                .when(part.mountpoint.is_some() && !part.is_system, |el| {
                                    el.child(
                                        div()
                                            .id(format!("kdisk-umnt-{}-{idx}", disk.dev))
                                            .on_click(cx.listener(move |_this, _, _, cx| {
                                                let d = dev_u.clone();
                                                cx.spawn(async move |this, cx| {
                                                    let res = cx
                                                        .background_executor()
                                                        .spawn(async move {
                                                            udisks_action("unmount", &d)
                                                        })
                                                        .await;
                                                    let _ = this.update(cx, |v, cx| match res {
                                                        Ok(_) => {
                                                            v.show_toast(
                                                                "✓ Desmontado com segurança",
                                                                true,
                                                                cx,
                                                            );
                                                            v.refresh_disks(cx);
                                                        }
                                                        Err(e) => v.show_toast(e, false, cx),
                                                    });
                                                })
                                                .detach();
                                            }))
                                            .cursor_pointer()
                                            .px(px(8.0))
                                            .py(px(3.5))
                                            .rounded(px(99.0))
                                            .bg(card_bg)
                                            .border_1()
                                            .border_color(border_c)
                                            .hover(move |s| {
                                                s.bg(p.hover).border_color(p.border)
                                            })
                                            .text_size(okami_ui::typeface::text_px(10.0))
                                            .child("Desmontar"),
                                    )
                                })
                                .when(part.removable, |el| {
                                    el.child(
                                        div()
                                            .id(format!("kdisk-ej-{}-{idx}", disk.dev))
                                            .on_click(cx.listener(move |_this, _, _, cx| {
                                                let d = dev_e.clone();
                                                let pdev = dev_p.clone();
                                                cx.spawn(async move |this, cx| {
                                                    let res = cx
                                                        .background_executor()
                                                        .spawn(async move {
                                                            let _ =
                                                                udisks_action("unmount", &pdev);
                                                            udisks_action("power-off", &d)
                                                        })
                                                        .await;
                                                    let _ = this.update(cx, |v, cx| match res {
                                                        Ok(_) => {
                                                            v.show_toast(
                                                                "✓ Seguro para remover",
                                                                true,
                                                                cx,
                                                            );
                                                            v.refresh_disks(cx);
                                                        }
                                                        Err(e) => v.show_toast(e, false, cx),
                                                    });
                                                })
                                                .detach();
                                            }))
                                            .cursor_pointer()
                                            .px(px(8.0))
                                            .py(px(3.5))
                                            .rounded(px(99.0))
                                            .bg(card_bg)
                                            .border_1()
                                            .border_color(border_c)
                                            .hover(move |s| {
                                                s.bg(p.hover).border_color(p.border)
                                            })
                                            .text_size(okami_ui::typeface::text_px(10.0))
                                            .child("󰜥 Ejetar"),
                                    )
                                }),
                        )
                    }),
            );
        }

        div()
            .w_full()
            .p(px(10.0))
            .bg(card_bg)
            .border_1()
            .border_color(border_c)
            .rounded(px(p.card_radius))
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
                            .gap(px(6.0))
                            .child(div().text_size(okami_ui::typeface::text_px(13.0)).child(icon))
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .child(
                                        div()
                                            .text_size(okami_ui::typeface::text_px(11.5))
                                            .font_weight(FontWeight::BOLD)
                                            .child(disk.model.clone()),
                                    )
                                    .child(
                                        div()
                                            .text_size(okami_ui::typeface::text_px(9.5))
                                            .text_color(p.text_muted)
                                            .child(format!("{} · {}", disk.dev, fmt_bytes(disk.size_bytes))),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(4.0))
                            .when_some(disk.temp_c, |el, t| {
                                el.child(
                                    div()
                                        .px(px(7.0))
                                        .py(px(2.0))
                                        .rounded(px(99.0))
                                        .bg(surf_bg)
                                        .border_1()
                                        .border_color(border_c)
                                        .text_size(okami_ui::typeface::text_px(9.5))
                                        .child(format!("{t:.0}°C")),
                                )
                            })
                            .child(
                                div()
                                    .px(px(7.0))
                                    .py(px(2.0))
                                    .rounded(px(99.0))
                                    .bg(p.accent)
                                    .text_color(p.accent_fg)
                                    .text_size(okami_ui::typeface::text_px(9.0))
                                    .font_weight(FontWeight::BOLD)
                                    .child(disk.tran.clone()),
                            ),
                    ),
            )
            .child(parts_col)
    }

    // =========================================================================
    // TAB 3: SERVIDOR (servidor — Tailscale + LAN · SFTP no tana + CasaOS + SSH)
    // =========================================================================

    fn render_server_tab(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        let card_bg = okami_ui::translucent_bg(&p);
        let surf_bg = okami_ui::translucent_surface(&p);
        let border_c = okami_ui::translucent_border(&p);
        let srv = &self.config.server;
        let pr = &self.server_probe;
        let ts = &self.tailscale_status;
        let has_ts = !srv.tailscale_ip.is_empty();
        let active_ip = self.active_server_ip();
        let using_ts = self.server_route == ServerRoute::Tailscale && has_ts;

        let status_txt = if self.server_probing {
            "Verificando portas e latência...".to_string()
        } else if !pr.checked {
            "Aguardando teste...".to_string()
        } else if pr.online {
            let via = if using_ts { "Tailscale" } else { "LAN" };
            match pr.ping_ms {
                Some(ms) => format!("Online via {via} · {ms:.1} ms"),
                None => format!("Online via {via} (TCP ativo)"),
            }
        } else {
            "Offline / sem resposta".to_string()
        };

        let port_pill = |label: &'static str, open: bool| {
            div()
                .flex_1()
                .py(px(5.0))
                .rounded(px(p.radius))
                .border_1()
                .border_color(if open { p.ok.into() } else { border_c })
                .bg(surf_bg)
                .flex()
                .flex_col()
                .items_center()
                .child(
                    div()
                        .text_size(okami_ui::typeface::text_px(9.5))
                        .text_color(p.text_muted)
                        .child(label),
                )
                .child(
                    div()
                        .text_size(okami_ui::typeface::text_px(10.5))
                        .font_weight(FontWeight::BOLD)
                        .text_color(if open { p.ok } else { p.text_muted })
                        .child(if !pr.checked {
                            "—"
                        } else if open {
                            "ON"
                        } else {
                            "OFF"
                        }),
                )
        };

        let ip_copy = active_ip.clone();
        let srv_sftp = srv.clone();
        let ip_sftp = active_ip.clone();
        let casaos_url = format!("http://{active_ip}");
        let ssh_target = if srv.ssh_user.is_empty() {
            active_ip.clone()
        } else {
            format!("{}@{}", srv.ssh_user, active_ip)
        };
        let ssh_cmd_copy = format!("ssh {ssh_target}");
        let home = std::env::var("HOME").unwrap_or_else(|_| "/".into());
        let cho_bin = format!("{home}/.local/bin/cho");

        let route_btn = |id: &'static str, label: &'static str, selected: bool, route: ServerRoute| {
            div()
                .id(id)
                .flex_1()
                .py(px(4.5))
                .rounded(px(99.0))
                .bg(if selected {
                    p.accent
                } else {
                    rgba(0x00000000)
                })
                .text_color(if selected { p.accent_fg } else { p.text_muted })
                .cursor_pointer()
                .when(!selected, |el| {
                    el.hover(move |s| s.bg(p.hover).text_color(p.text))
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.set_server_route(route, cx);
                }))
                .flex()
                .items_center()
                .justify_center()
                .text_size(okami_ui::typeface::text_px(10.5))
                .font_weight(FontWeight::BOLD)
                .child(label)
        };

        let server_card = div()
            .w_full()
            .p(px(12.0))
            .bg(card_bg)
            .border_1()
            .border_color(border_c)
            .rounded(px(p.card_radius))
            .flex()
            .flex_col()
            .gap(px(9.0))
            .child(
                div()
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
                                    .text_size(okami_ui::typeface::text_px(14.0))
                                    .font_weight(FontWeight::BOLD)
                                    .child(format!("󰣀 {}", srv.name)),
                            )
                            .child(
                                div()
                                    .text_size(okami_ui::typeface::text_px(10.5))
                                    .text_color(if pr.checked && pr.online {
                                        p.ok
                                    } else {
                                        p.text_muted
                                    })
                                    .child(status_txt),
                            ),
                    )
                    .child(
                        div()
                            .id("koma-srv-probe")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.run_server_probe(cx);
                            }))
                            .cursor_pointer()
                            .px(px(9.0))
                            .py(px(4.0))
                            .rounded(px(99.0))
                            .border_1()
                            .border_color(border_c)
                            .bg(surf_bg)
                            .hover(move |s| s.bg(p.hover).border_color(p.border))
                            .text_size(okami_ui::typeface::text_px(10.5))
                            .child("󰑐 Testar"),
                    ),
            )
            .when(has_ts, |el| {
                el.child(
                    div()
                        .p(px(3.0))
                        .bg(surf_bg)
                        .border_1()
                        .border_color(border_c)
                        .rounded(px(99.0))
                        .flex()
                        .gap(px(4.0))
                        .child(route_btn(
                            "koma-route-ts",
                            "󰒄 Tailscale",
                            using_ts,
                            ServerRoute::Tailscale,
                        ))
                        .child(route_btn(
                            "koma-route-lan",
                            "󰈀 LAN Local",
                            !using_ts,
                            ServerRoute::Lan,
                        )),
                )
            })
            .child(
                div()
                    .px(px(10.0))
                    .py(px(6.0))
                    .bg(surf_bg)
                    .border_1()
                    .border_color(border_c)
                    .rounded(px(p.radius))
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .id("koma-srv-ips-toggle")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.server_ips_open = !this.server_ips_open;
                                cx.notify();
                            }))
                            .cursor_pointer()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(okami_ui::typeface::text_px(10.5))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(if self.server_ips_open {
                                        p.text
                                    } else {
                                        p.text_muted
                                    })
                                    .child(if self.server_ips_open {
                                        "󰈈 IPs ▾"
                                    } else {
                                        "󰈉 IPs ▸"
                                    }),
                            )
                            .child(
                                div()
                                    .text_size(okami_ui::typeface::text_px(9.5))
                                    .text_color(p.text_muted)
                                    .child(if self.server_ips_open {
                                        "ocultar"
                                    } else {
                                        "LAN / Tailscale"
                                    }),
                            ),
                    )
                    .when(self.server_ips_open, |el| {
                        el.child(
                            div()
                                .pt(px(5.0))
                                .border_t_1()
                                .border_color(border_c)
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(px(6.0))
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .child(
                                            div()
                                                .text_size(okami_ui::typeface::text_px(12.0))
                                                .font_weight(FontWeight::BOLD)
                                                .child(active_ip.clone()),
                                        )
                                        .when(using_ts && !srv.tailscale_host.is_empty(), |el| {
                                            el.child(
                                                div()
                                                    .text_size(okami_ui::typeface::text_px(9.5))
                                                    .text_color(p.text_muted)
                                                    .child(format!(
                                                        "{} · LAN {}",
                                                        srv.tailscale_host, srv.ip
                                                    )),
                                            )
                                        }),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .gap(px(4.0))
                                        .child(
                                            div()
                                                .id("koma-srv-copy-ssh")
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    copy_text(&ssh_cmd_copy);
                                                    this.show_toast(
                                                        "✓ Comando SSH copiado",
                                                        true,
                                                        cx,
                                                    );
                                                }))
                                                .cursor_pointer()
                                                .px(px(8.0))
                                                .py(px(2.5))
                                                .rounded(px(99.0))
                                                .bg(card_bg)
                                                .border_1()
                                                .border_color(border_c)
                                                .hover(move |s| {
                                                    s.bg(p.hover).border_color(p.border)
                                                })
                                                .text_size(okami_ui::typeface::text_px(10.0))
                                                .child("SSH"),
                                        )
                                        .child(
                                            div()
                                                .id("koma-srv-copy")
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    copy_text(&ip_copy);
                                                    this.show_toast(
                                                        "✓ IP do servidor copiado",
                                                        true,
                                                        cx,
                                                    );
                                                }))
                                                .cursor_pointer()
                                                .px(px(8.0))
                                                .py(px(2.5))
                                                .rounded(px(99.0))
                                                .bg(card_bg)
                                                .border_1()
                                                .border_color(border_c)
                                                .hover(move |s| {
                                                    s.bg(p.hover).border_color(p.border)
                                                })
                                                .text_size(okami_ui::typeface::text_px(10.0))
                                                .child("Copiar"),
                                        ),
                                ),
                        )
                    }),
            )
            .child(
                div()
                    .flex()
                    .gap(px(6.0))
                    .child(port_pill("SSH :22", pr.ssh_open))
                    .child(port_pill("HTTP :80", pr.http_open))
                    .child(port_pill("SMB :445", pr.smb_open)),
            )
            .child(
                div()
                    .pt(px(8.0))
                    .border_t_1()
                    .border_color(border_c)
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .flex()
                            .gap(px(6.0))
                            .child(self.suite_btn(
                                "srv-sftp-tana",
                                "󰉋 Arquivos (tana)",
                                move |window| {
                                    let cfg = srv_sftp.clone();
                                    let ip = ip_sftp.clone();
                                    std::thread::spawn(move || {
                                        open_server_sftp_in_tana_at(&cfg, &ip, &cfg.sftp_path);
                                    });
                                    window.remove_window();
                                },
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(px(6.0))
                            .child(self.suite_btn("srv-ssh", "󰆍 Terminal SSH", move |window| {
                                let _ = spawn_detached("kitty", &["-e", "ssh", &ssh_target]);
                                window.remove_window();
                            }))
                            .child(self.suite_btn("srv-casaos", "󰖟 CasaOS", move |window| {
                                let _ = spawn_detached("xdg-open", &[&casaos_url]);
                                window.remove_window();
                            })),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(px(6.0))
                            .child(self.suite_btn("srv-cho-net", "󰛳 Rede (cho)", move |window| {
                                let _ = spawn_detached(&cho_bin, &["--tab", "rede"]);
                                window.remove_window();
                            })),
                    ),
            );

        // Tailscale Mesh card
        let ts_badge_txt = if !ts.checked {
            "Verificando..."
        } else if !ts.installed {
            "Não instalado"
        } else if ts.online {
            "● Conectado"
        } else {
            "○ Offline"
        };

        let mut ts_peers_col = div().flex().flex_col().gap(px(5.0));
        if ts.online {
            for (idx, peer) in ts.peers.iter().filter(|n| n.online).enumerate() {
                let peer_ip = peer.ip.clone();
                let peer_name = peer.name.clone();
                let role_tag = if peer.is_self {
                    "este PC".to_string()
                } else {
                    peer.os.clone()
                };
                ts_peers_col = ts_peers_col.child(
                    div()
                        .id(("koma-ts-peer", idx))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            copy_text(&peer_ip);
                            this.show_toast(format!("✓ IP de {peer_name} copiado"), true, cx);
                        }))
                        .cursor_pointer()
                        .px(px(9.0))
                        .py(px(6.0))
                        .bg(surf_bg)
                        .border_1()
                        .border_color(if peer.is_self {
                            p.accent.into()
                        } else {
                            border_c
                        })
                        .rounded(px(p.radius))
                        .hover(move |s| s.bg(p.hover).border_color(p.border))
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .child(div().text_size(okami_ui::typeface::text_px(9.0)).text_color(p.ok).child("●"))
                                .child(
                                    div()
                                        .text_size(okami_ui::typeface::text_px(11.0))
                                        .font_weight(FontWeight::BOLD)
                                        .child(peer.name.clone()),
                                )
                                .child(
                                    div()
                                        .text_size(okami_ui::typeface::text_px(9.5))
                                        .text_color(p.text_muted)
                                        .child(role_tag),
                                ),
                        )
                        .when(self.server_ips_open, |el| {
                            el.child(
                                div()
                                    .text_size(okami_ui::typeface::text_px(10.5))
                                    .text_color(p.text_muted)
                                    .child(peer.ip.clone()),
                            )
                        }),
                );
            }
        } else if ts.checked {
            ts_peers_col = ts_peers_col.child(
                div()
                    .text_size(okami_ui::typeface::text_px(10.5))
                    .text_color(p.text_muted)
                    .child("Sem nós ativos no Tailscale."),
            );
        }

        let tailscale_card = div()
            .w_full()
            .p(px(11.0))
            .bg(card_bg)
            .border_1()
            .border_color(border_c)
            .rounded(px(p.card_radius))
            .flex()
            .flex_col()
            .gap(px(7.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(okami_ui::typeface::text_px(12.0))
                            .font_weight(FontWeight::BOLD)
                            .child("󰒄 Malha Tailscale"),
                    )
                    .child(
                        div()
                            .px(px(8.0))
                            .py(px(2.0))
                            .rounded(px(99.0))
                            .bg(surf_bg)
                            .border_1()
                            .border_color(if ts.online { p.ok.into() } else { border_c })
                            .text_size(okami_ui::typeface::text_px(9.5))
                            .font_weight(FontWeight::BOLD)
                            .text_color(if ts.online { p.ok } else { p.text_muted })
                            .child(ts_badge_txt),
                    ),
            )
            .child(ts_peers_col);

        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(server_card)
            .child(tailscale_card)
    }

    // =========================================================================
    // PRIMITIVES
    // =========================================================================

    fn render_progress_bar(&self, frac: f32) -> impl IntoElement {
        let p = self.palette;
        let f = frac.clamp(0.0, 1.0);
        match self.settings.bar_style {
            BarStyle::Capsula => div()
                .w_full()
                .h(px(6.0))
                .rounded(px(99.0))
                .overflow_hidden()
                .bg(p.bar_track)
                .child(
                    div()
                        .h_full()
                        .w(gpui::relative(f))
                        .rounded(px(99.0))
                        .bg(p.bar_fill),
                )
                .into_any_element(),
            BarStyle::Fios => {
                let glow = okami_ui::with_alpha(p.accent, 0.35);
                div()
                    .relative()
                    .w_full()
                    .h(px(8.0))
                    .flex()
                    .items_center()
                    .child(
                        div()
                            .w_full()
                            .h(px(2.0))
                            .rounded(px(99.0))
                            .bg(okami_ui::with_alpha(p.bar_track, 0.75)),
                    )
                    .child(
                        div()
                            .absolute()
                            .left_0()
                            .top_0()
                            .bottom_0()
                            .w(gpui::relative(f.max(0.015)))
                            .flex()
                            .items_center()
                            .child(div().flex_1().h(px(2.0)).rounded(px(99.0)).bg(p.accent))
                            .child(
                                div()
                                    .w(px(7.0))
                                    .h(px(7.0))
                                    .flex_shrink_0()
                                    .rounded(px(99.0))
                                    .bg(glow)
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(
                                        div()
                                            .w(px(4.5))
                                            .h(px(4.5))
                                            .rounded(px(99.0))
                                            .bg(p.accent),
                                    ),
                            ),
                    )
                    .into_any_element()
            }
            BarStyle::Vida => {
                const SEGMENTS: usize = 16;
                let filled = if f <= 0.005 {
                    0
                } else {
                    ((f * SEGMENTS as f32).round() as usize).clamp(1, SEGMENTS)
                };
                let fill_col = if f >= 0.90 {
                    p.danger
                } else if f >= 0.75 {
                    p.warn
                } else {
                    p.bar_fill
                };
                div()
                    .w_full()
                    .h(px(7.0))
                    .flex()
                    .flex_row()
                    .gap(px(2.0))
                    .children((0..SEGMENTS).map(|i| {
                        div()
                            .flex_1()
                            .h_full()
                            .rounded(px(2.0))
                            .bg(if i < filled { fill_col } else { p.bar_track })
                    }))
                    .into_any_element()
            }
        }
    }

    fn metric_bar(&self, label: &str, right: String, pct: f32) -> impl IntoElement {
        let p = self.palette;
        let frac = (pct / 100.0).clamp(0.0, 1.0);
        div()
            .flex()
            .flex_col()
            .gap(px(3.5))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .text_size(okami_ui::typeface::text_px(10.5))
                    .child(div().font_weight(FontWeight::BOLD).child(label.to_string()))
                    .child(div().text_color(p.text_muted).child(right)),
            )
            .child(self.render_progress_bar(frac))
    }

    fn ip_copy_row(
        &self,
        label: &'static str,
        val: &str,
        id: &'static str,
        on_copy: impl Fn(&mut Self, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let p = self.palette;
        let surf_bg = okami_ui::translucent_surface(&p);
        let border_c = okami_ui::translucent_border(&p);
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(6.0))
            .text_size(okami_ui::typeface::text_px(10.5))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(div().text_color(p.text_muted).child(format!("{label}:")))
                    .child(div().font_weight(FontWeight::MEDIUM).child(val.to_string())),
            )
            .child(
                div()
                    .id(id)
                    .on_click(cx.listener(move |this, _, _, cx| on_copy(this, cx)))
                    .cursor_pointer()
                    .px(px(8.0))
                    .py(px(2.0))
                    .rounded(px(99.0))
                    .bg(surf_bg)
                    .border_1()
                    .border_color(border_c)
                    .hover(move |s| s.bg(p.hover).border_color(p.border))
                    .text_size(okami_ui::typeface::text_px(9.5))
                    .child("Copiar"),
            )
    }

    fn suite_btn(
        &self,
        id: &'static str,
        label: &'static str,
        action: impl Fn(&mut Window) + 'static,
    ) -> impl IntoElement {
        let p = self.palette;
        let surf_bg = okami_ui::translucent_surface(&p);
        let border_c = okami_ui::translucent_border(&p);
        div()
            .id(id)
            .on_click(move |_, window, _| action(window))
            .cursor_pointer()
            .flex_1()
            .py(px(6.5))
            .px(px(9.0))
            .bg(surf_bg)
            .border_1()
            .border_color(border_c)
            .rounded(px(p.radius))
            .hover(move |s| s.bg(p.accent).text_color(p.accent_fg).border_color(p.accent))
            .flex()
            .items_center()
            .justify_center()
            .text_size(okami_ui::typeface::text_px(10.5))
            .font_weight(FontWeight::MEDIUM)
            .child(label)
    }
}

impl Render for KomaView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.popup_size.fit(window, cx, (PANEL_W,if self.active_tab==KomaTab::Volumes {538.}else{PANEL_H}), (20.,24.));
        self.palette = Palette::manga();
        let p = self.palette;
        let body = match self.active_tab {
            KomaTab::Volumes => self.volume_panel(cx).into_any_element(),
            KomaTab::System => self.render_system_tab(cx).into_any_element(),
            KomaTab::Disks => self.render_disks_tab(cx).into_any_element(),
            KomaTab::Server => self.render_server_tab(cx).into_any_element(),
        };

        div()
            .id("koma-root")
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::handle_key_down))
            .relative()
            .w_full()
            .h_full()
            .p(px(9.0))
            .bg(rgba(0x00000000))
            .text_color(p.text)
            .font_family(p.font_family)
            .rounded(px(p.card_radius))
            .overflow_hidden()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(self.render_nav(cx))
            .when(self.settings_open, |el| {
                el.child(self.render_settings_panel(cx))
            })
            .child(
                div()
                    .id("koma-body-scroll")
                    .track_scroll(&self.scroll)
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(body),
            )
            .when_some(self.toast.clone(), |el, (msg, ok)| {
                el.child(
                    div()
                        .absolute()
                        .bottom(px(10.0))
                        .left(px(12.0))
                        .right(px(12.0))
                        .px(px(11.0))
                        .py(px(7.0))
                        .rounded(px(p.radius))
                        .bg(if ok { p.accent } else { p.danger_bg })
                        .border_1()
                        .border_color(if ok { p.accent } else { p.danger })
                        .text_color(if ok { p.accent_fg } else { p.danger })
                        .text_size(okami_ui::typeface::text_px(10.5))
                        .font_weight(FontWeight::MEDIUM)
                        .child(msg),
                )
            })
    }
}

// =============================================================================
// SINGLE-INSTANCE --toggle PID GUARD (0 MB RAM when closed!)
// =============================================================================

fn pid_file_path() -> PathBuf {
    okami_core::instance::runtime_pid_file("koma")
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

fn wants_volumes()->bool {std::env::args().any(|s|s=="volumes"||s=="--tab=volumes")}
fn handle_existing_instance(toggle: bool) -> bool {
    let path = pid_file_path();
    let Ok(raw) = fs::read_to_string(&path) else {
        return false;
    };
    let Ok(pid) = raw.trim().parse::<i32>() else {
        let _ = fs::remove_file(&path);
        return false;
    };
    if pid <= 1 {
        let _ = fs::remove_file(&path);
        return false;
    }
    let same = fs::read(format!("/proc/{pid}/cmdline")).unwrap_or_default().split(|b|*b==0).any(|a|a==b"volumes"||a==b"--tab=volumes");
    if okami_core::instance::stop_previous_for(pid, "koma") {
        let _ = fs::remove_file(&path);
        return toggle && (!wants_volumes() || same);
    }
    let _ = fs::remove_file(&path);
    false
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

pub fn run() {
    let raw_args: Vec<String> = std::env::args().collect();
    let args = extract_app_args(&raw_args, "koma");
    let toggle = args.iter().any(|a| a == "--toggle" || a == "-t");
    if handle_existing_instance(toggle) {
        return;
    }

    let _guard = PidGuard::acquire();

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
                size(px(PANEL_W), px(if wants_volumes(){538.}else{PANEL_H})),
            ))),
            window_background: WindowBackgroundAppearance::Transparent,
            window_decorations: Some(WindowDecorations::Client),
            kind: WindowKind::LayerShell(LayerShellOptions {
                namespace: "koma".into(),
                layer: Layer::Overlay,
                anchor: Anchor::TOP | Anchor::RIGHT,
                exclusive_zone: Some(px(0.0)),
                exclusive_edge: None,
                margin: Some((px(8.0), px(10.0), px(12.0), px(0.0))),
                keyboard_interactivity: KeyboardInteractivity::OnDemand,
            }),
            app_id: Some("koma".into()),
            titlebar: None,
            focus: true,
            show: true,
            ..Default::default()
        };

        cx.open_window(opts, move |window, cx| {
            window.set_window_title("koma");
            cx.activate(true);
            cx.new(|cx| KomaView::new(window, cx))
        })
        .detach_and_log_err(cx);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extract_app_args_supports_symlink_and_multicall() {
        let symlink: Vec<String> = vec!["/home/demo/.local/bin/koma".into(), "--toggle".into()];
        assert_eq!(extract_app_args(&symlink, "koma"), vec!["--toggle"]);

        let subcmd: Vec<String> = vec!["okami".into(), "koma".into(), "--toggle".into()];
        assert_eq!(extract_app_args(&subcmd, "koma"), vec!["--toggle"]);

        let flag_app: Vec<String> =
            vec!["/usr/bin/okami".into(), "--app".into(), "koma".into(), "-t".into()];
        assert_eq!(extract_app_args(&flag_app, "koma"), vec!["-t"]);
    }

    #[test]
    fn palette_resolves_for_koma() {
        let p = Palette::manga();
        assert!(p.card_radius > 0.0);
        assert!(p.radius >= 0.0);
    }
}

include!("volumes.rs");
