use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::os::fd::AsRawFd;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use gpui::{
    App, Bounds, Context, FocusHandle, FontWeight, Hsla, KeyDownEvent, MouseButton, Render,
    ScrollHandle, Task, Window, WindowBackgroundAppearance, WindowBounds, WindowDecorations,
    WindowHandle, WindowKind, WindowOptions, div, img,
    layer_shell::{Anchor, KeyboardInteractivity, Layer, LayerShellOptions},
    point, prelude::*, px, relative, rgba, size,
};
use gpui_platform::application;
use okami_theme::AppId;
use okami_ui::{
    UiPalette, app_brand_compact, translucent_bg, translucent_border,
    translucent_surface, with_alpha,
};

use crate::daemon::copy_to_clipboard;
use crate::protocol::{
    ClientCommand, DaemonMessage, NotifItem, UiSnapshot, Urgency, app_fallback_icon,
    format_relative_time, runtime_dir, socket_path, truncate_chars,
};

const TOAST_W: f32 = 312.0;
const MAX_VISIBLE_TOASTS: usize = 4;
const CENTER_W: f32 = 376.0;
const CENTER_H: f32 = 540.0;
const TOP_MARGIN: f32 = 8.0;
const RIGHT_MARGIN: f32 = 10.0;

#[derive(Clone)]
struct DaemonLink {
    writer: Arc<Mutex<UnixStream>>,
}

impl DaemonLink {
    fn send(&self, cmd: &ClientCommand) {
        if let Ok(mut line) = serde_json::to_string(cmd) {
            line.push('\n');
            if let Ok(mut w) = self.writer.lock() {
                let _ = w.write_all(line.as_bytes());
                let _ = w.flush();
            }
        }
    }
}

struct UiLockGuard {
    _file: File,
}

impl UiLockGuard {
    fn try_acquire() -> Option<Self> {
        let p = runtime_dir().join("suzu-ui.lock");
        let file = OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .truncate(false)
            .open(p)
            .ok()?;
        let rc = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) };
        if rc != 0 {
            return None;
        }
        Some(Self { _file: file })
    }
}

fn estimate_toast_height(n: &NotifItem) -> f32 {
    // Ardia card: header row (brand + app + close) + content row (icon + summary) + padding/borders
    let mut h: f32 = if n.timeout_ms > 0 { 72.0 } else { 64.0 };
    if !n.body.trim().is_empty() {
        let truncated = truncate_chars(n.body.trim(), 96);
        let explicit_lines = truncated.lines().count();
        let approx_wrapped: usize = truncated
            .lines()
            .map(|l| (l.chars().count().max(1) + 39) / 40)
            .sum();
        let lines = explicit_lines.max(approx_wrapped).clamp(1, 3);
        h += (lines as f32) * 14.0 + 4.0;
    }
    if n.progress.is_some() {
        h += 16.0;
    }
    let visible_actions = n.actions.iter().filter(|a| a.key != "default").count();
    if visible_actions > 0 || n.otp_code.is_some() {
        h += 28.0;
    }
    h
}

fn estimate_toasts_window_height(toasts: &[NotifItem]) -> f32 {
    let shown = toasts.len().min(MAX_VISIBLE_TOASTS);
    if shown == 0 {
        return 1.0;
    }
    let mut total = 0.0f32;
    for (i, item) in toasts.iter().take(shown).enumerate() {
        total += estimate_toast_height(item);
        if i + 1 < shown {
            total += 8.0;
        }
    }
    if toasts.len() > MAX_VISIBLE_TOASTS {
        total += 8.0 + 28.0;
    }
    total.clamp(64.0, 620.0)
}

fn render_icon_box(n: &NotifItem, compact: bool, p: &UiPalette) -> impl IntoElement {
    let sz = if compact { 24.0 } else { 26.0 };
    let r = (p.radius - 2.0).max(4.0);

    if let Some(ref icon_path) = n.icon_path {
        div()
            .w(px(sz))
            .h(px(sz))
            .flex_shrink_0()
            .rounded(px(r))
            .bg(translucent_surface(p))
            .border_1()
            .border_color(translucent_border(p))
            .flex()
            .items_center()
            .justify_center()
            .overflow_hidden()
            .child(
                img(PathBuf::from(icon_path))
                    .w(px(sz - 2.0))
                    .h(px(sz - 2.0)),
            )
            .into_any_element()
    } else {
        let badge_bg = if n.urgency == Urgency::Critical {
            p.danger
        } else {
            p.accent
        };
        div()
            .w(px(sz))
            .h(px(sz))
            .flex_shrink_0()
            .rounded(px(r))
            .bg(badge_bg)
            .text_color(p.accent_fg)
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(if compact { 12.0 } else { 13.0 }))
            .child(okami_ui::icons::glyph("notification",app_fallback_icon(&n.app_name)))
            .into_any_element()
    }
}

// =============================================================================
// TOASTS OVERLAY WINDOW (`suzu-toasts`)
// =============================================================================

struct ToastsView {
    snapshot: UiSnapshot,
    link: DaemonLink,
    palette: UiPalette,
    theme_sig: u64,
    hovered: Option<u32>,
    copied_id: Option<u32>,
    copied_gen: u64,
}

impl ToastsView {
    fn new(snapshot: UiSnapshot, link: DaemonLink, cx: &mut Context<Self>) -> Self {
        let palette = UiPalette::for_app(AppId::Suzu);
        let theme_sig = UiPalette::current_signature();

        // Live-reload do tema mesmo quando os toasts estão pausados (hover) ou fixos (timeout = 0)
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(350))
                    .await;
                let sig = UiPalette::current_signature();
                let keep_alive = this.update(cx, |v, cx| {
                    if v.theme_sig != sig {
                        v.theme_sig = sig;
                        v.palette = UiPalette::for_app(AppId::Suzu);
                        cx.notify();
                    }
                });
                if keep_alive.is_err() {
                    break;
                }
            }
        })
        .detach();

        Self {
            snapshot,
            link,
            palette,
            theme_sig,
            hovered: None,
            copied_id: None,
            copied_gen: 0,
        }
    }

    fn sync_palette(&mut self) {
        let sig = UiPalette::current_signature();
        if sig != self.theme_sig {
            self.theme_sig = sig;
            self.palette = UiPalette::for_app(AppId::Suzu);
        }
    }

    fn set_hover(&mut self, hovered: Option<u32>) {
        if self.hovered != hovered {
            self.hovered = hovered;
            self.link.send(&ClientCommand::PauseTimers { id: hovered });
        }
    }

    fn flash_copied(&mut self, id: u32, cx: &mut Context<Self>) {
        self.copied_gen = self.copied_gen.wrapping_add(1);
        let gen_id = self.copied_gen;
        self.copied_id = Some(id);
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(1600))
                .await;
            let _ = this.update(cx, |v, cx| {
                if v.copied_gen == gen_id {
                    v.copied_id = None;
                    cx.notify();
                }
            });
        })
        .detach();
    }
}

impl Drop for ToastsView {
    fn drop(&mut self) {
        self.set_hover(None);
    }
}

impl Render for ToastsView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_palette();
        let p = self.palette;
        let ctrl_r = (p.radius - 1.0).max(4.0);

        let toasts = &self.snapshot.toasts;
        let overflow_count = toasts.len().saturating_sub(MAX_VISIBLE_TOASTS);


        let mut stack = div()
            .id("suzu-toasts-root")

            .size_full()
            .bg(rgba(0x00000000))
            .font_family(p.font_family)
            .flex()
            .flex_col()
            .gap(px(8.0));

        for item in toasts.iter().take(MAX_VISIBLE_TOASTS) {
            let id = item.id;
            let is_crit = item.urgency == Urgency::Critical;
            let stripe_col = match item.urgency {
                Urgency::Critical => p.danger,
                Urgency::Normal => p.accent,
                Urgency::Low => p.border,
            };

            let has_default = item.actions.iter().any(|a| a.key == "default");
            let visible_actions: Vec<_> = item
                .actions
                .iter()
                .filter(|a| a.key != "default")
                .take(3)
                .cloned()
                .collect();

            let show_app = !item.app_name.is_empty()
                && !item.app_name.eq_ignore_ascii_case("notify-send");

            let summary_txt = truncate_chars(&item.summary, 32);
            let body_txt = if item.body.trim().is_empty() {
                None
            } else {
                Some(truncate_chars(item.body.trim(), 96))
            };

            let timer_ratio = if item.timeout_ms > 0 {
                (item.remaining_ms as f32 / item.timeout_ms as f32).clamp(0.0, 1.0)
            } else {
                0.0
            };

            let paused = self.snapshot.timers_paused && self.hovered==Some(id);
            let mut card = div()
                .id(("toast-card", id as usize))
                .on_hover(cx.listener(move|this,hover:&bool,_,cx|{
                    if *hover{this.set_hover(Some(id));}else if this.hovered==Some(id){this.set_hover(None);}
                    cx.notify();
                }))
                .relative()
                .w_full()
                .flex_shrink_0()
                .bg(rgba(0x00000000))
                .shadow_sm()
                .rounded(px(p.card_radius))
                .overflow_hidden()
                .cursor_pointer()
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(|this, _, _, _| {
                        this.link.send(&ClientCommand::DismissAllToasts);
                    }),
                )
                .on_click(cx.listener(move |this, _, _, _| {
                    if has_default {
                        this.link.send(&ClientCommand::InvokeAction {
                            id,
                            key: "default".into(),
                        });
                    } else {
                        this.link.send(&ClientCommand::DismissToast { id });
                    }
                }))
                .when(is_crit, |d| {
                    d.child(
                        div()
                            .absolute()
                            .inset_0()
                            .bg(with_alpha(p.danger_bg, 0.35)),
                    )
                });



            let mut content_col = div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(
                    div()
                        .w_full()
                        .text_size(okami_ui::typeface::text_px(11.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(if is_crit { p.danger } else { p.text })
                        .whitespace_nowrap()
                        .overflow_x_hidden()
                        .child(summary_txt),
                );

            if let Some(body) = body_txt {
                content_col = content_col.child(
                    div()
                        .w_full()
                        .text_size(okami_ui::typeface::text_px(10.0))
                        .line_height(px(13.5))
                        .text_color(p.text_muted)
                        .child(body),
                );
            }

            if let Some(pct) = item.progress {
                let ratio = (pct as f32 / 100.0).clamp(0.0, 1.0);
                content_col = content_col.child(
                    div()
                        .w_full()
                        .pt(px(3.0))
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(6.0))
                        .child(
                            div()
                                .flex_1()
                                .h(px(5.0))
                                .rounded(px(99.0))
                                .bg(p.bar_track)
                                .overflow_hidden()
                                .child(
                                    div()
                                        .h_full()
                                        .w(relative(ratio))
                                        .rounded(px(99.0))
                                        .bg(stripe_col),
                                ),
                        )
                        .child(
                            div()
                                .text_size(okami_ui::typeface::text_px(9.0))
                                .font_weight(FontWeight::BOLD)
                                .text_color(p.text_muted)
                                .child(format!("{pct}%")),
                        ),
                );
            }

            if !visible_actions.is_empty() || item.otp_code.is_some() {
                let mut act_row = div()
                    .w_full()
                    .pt(px(4.0))
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap(px(4.0));

                if let Some(ref otp) = item.otp_code {
                    let otp_c = otp.clone();
                    let is_copied = self.copied_id == Some(id);
                    act_row = act_row.child(
                        div()
                            .id(("toast-otp", id as usize))
                            .px(px(8.0))
                            .py(px(2.0))
                            .rounded(px(99.0))
                            .bg(p.accent)
                            .text_color(p.accent_fg)
                            .text_size(okami_ui::typeface::text_px(9.5))
                            .font_weight(FontWeight::BOLD)
                            .cursor_pointer()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    copy_to_clipboard(&otp_c);
                                    this.flash_copied(id, cx);
                                }),
                            )
                            .child(if is_copied {
                                format!("✓ {otp} copiado")
                            } else {
                                format!("󰆏 Copiar {otp}")
                            }),
                    );
                }

                for (ai, act) in visible_actions.into_iter().enumerate() {
                    let akey = act.key.clone();
                    act_row = act_row.child(
                        div()
                            .id(("toast-act", (id as usize) * 16 + ai))
                            .px(px(7.0))
                            .py(px(2.0))
                            .rounded(px(ctrl_r))
                            .bg(translucent_surface(&p))
                            .border_1()
                            .border_color(translucent_border(&p))
                            .text_size(okami_ui::typeface::text_px(9.5))
                            .font_weight(FontWeight::BOLD)
                            .text_color(p.text)
                            .cursor_pointer()
                            .hover(move |s| s.bg(p.hover).border_color(p.border))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.link.send(&ClientCommand::InvokeAction {
                                        id,
                                        key: akey.clone(),
                                    });
                                }),
                            )
                            .child(truncate_chars(&act.label, 18)),
                    );
                }

                content_col = content_col.child(act_row);
            }

            let mut card_body = div()
                .flex_1()
                .min_w_0()
                .px(px(9.0))
                .py(px(7.0))
                .flex()
                .flex_col()
                .gap(px(5.0))
                // Top row: Okami brand badge at top-left + app name + close
                .child(
                    div()
                        .w_full()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .gap(px(6.0))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(6.0))
                                .overflow_x_hidden()
                                .child(app_brand_compact(AppId::Suzu, &p))
                                .when(show_app, |d| {
                                    d.child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .text_size(okami_ui::typeface::text_px(9.0))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(p.text_muted)
                                            .whitespace_nowrap()
                                            .overflow_x_hidden()
                                            .child(truncate_chars(&item.app_name, 16)),
                                    )
                                }),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .flex_shrink_0()
                                .items_center()
                                .gap(px(4.0))
                                .when(paused && item.timeout_ms > 0, |d| {
                                    d.child(
                                        div()
                                            .text_size(okami_ui::typeface::text_px(9.0))
                                            .text_color(p.accent)
                                            .child("󰏤"),
                                    )
                                })
                                .child(
                                    div()
                                        .id(("toast-close", id as usize))
                                        .w(px(18.0))
                                        .h(px(18.0))
                                        .rounded(px(ctrl_r))
                                        .flex_shrink_0()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .text_size(okami_ui::typeface::text_px(10.5))
                                        .text_color(p.text_muted)
                                        .hover(move |s| s.bg(p.hover).text_color(p.text))
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(move |this, _, _, cx| {
                                                cx.stop_propagation();
                                                this.link
                                                    .send(&ClientCommand::DismissToast { id });
                                            }),
                                        )
                                        .child("×"),
                                ),
                        ),
                )
                // Main notification content row
                .child(
                    div()
                        .w_full()
                        .flex()
                        .flex_row()
                        .items_start()
                        .gap(px(8.0))
                        .child(render_icon_box(item, true, &p))
                        .child(content_col),
                );

            // Sleek rounded countdown progress bar at bottom of card
            if item.timeout_ms > 0 {
                card_body = card_body.child(
                    div()
                        .w_full()
                        .h(px(3.0))
                        .rounded(px(99.0))
                        .bg(p.bar_track)
                        .overflow_hidden()
                        .child(
                            div()
                                .h_full()
                                .w(relative(timer_ratio))
                                .rounded(px(99.0))
                                .bg(if paused { p.text_muted } else { stripe_col }),
                        ),
                );
            }

            card = card.child(
                div()
                    .relative()
                    .w_full()
                    .flex()
                    .flex_row()
                    .child(div().w(px(3.0)).flex_shrink_0().bg(stripe_col))
                    .child(card_body),
            );

            stack = stack.child(card);
        }

        if overflow_count > 0 {
            stack = stack.child(
                div()
                    .id("toast-overflow-pill")
                    .w_full()
                    .px(px(10.0))
                    .py(px(5.0))
                    .rounded(px(p.radius))
                    .bg(translucent_bg(&p))
                    .border_1()
                    .border_color(translucent_border(&p))
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .text_size(okami_ui::typeface::text_px(9.5))
                    .text_color(p.text_muted)
                    .cursor_pointer()
                    .hover(move |s| s.bg(p.hover).border_color(p.accent).text_color(p.text))
                    .on_click(cx.listener(|this, _, _, _| {
                        this.link.send(&ClientCommand::OpenCenter);
                    }))
                    .child(format!("+{overflow_count} na central"))
                    .child("Super+N"),
            );
        }

        stack
    }
}

// =============================================================================
// NOTIFICATION CENTER WINDOW (`suzu-center`, Super+N)
// =============================================================================

struct CenterView {
    popup_size: okami_ui::PopupSize,
    focus_handle: FocusHandle,
    snapshot: UiSnapshot,
    link: DaemonLink,
    palette: UiPalette,
    theme_sig: u64,
    scroll: ScrollHandle,
    flash_msg: Option<String>,
    flash_gen: u64,
    closed_by_daemon: Arc<AtomicBool>,
}

impl Drop for CenterView {
    fn drop(&mut self) {
        if !self.closed_by_daemon.load(Ordering::Relaxed) {
            self.link.send(&ClientCommand::CloseCenter);
        }
    }
}

impl CenterView {
    fn new(
        snapshot: UiSnapshot,
        link: DaemonLink,
        closed_by_daemon: Arc<AtomicBool>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus_handle = cx.focus_handle();
        focus_handle.focus(window, cx);
        let palette = UiPalette::for_app(AppId::Suzu);
        let theme_sig = UiPalette::current_signature();

        // Live-reload automático do tema enquanto a central está aberta
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(350))
                    .await;
                let sig = UiPalette::current_signature();
                let keep_alive = this.update(cx, |v, cx| {
                    if v.theme_sig != sig {
                        v.theme_sig = sig;
                        v.palette = UiPalette::for_app(AppId::Suzu);
                        cx.notify();
                    }
                });
                if keep_alive.is_err() {
                    break;
                }
            }
        })
        .detach();

        Self {
            focus_handle,
            popup_size: Default::default(),
            snapshot,
            link,
            palette,
            theme_sig,
            scroll: ScrollHandle::new(),
            flash_msg: None,
            flash_gen: 0,
            closed_by_daemon,
        }
    }

    fn sync_palette(&mut self) {
        let sig = UiPalette::current_signature();
        if sig != self.theme_sig {
            self.theme_sig = sig;
            self.palette = UiPalette::for_app(AppId::Suzu);
        }
    }

    fn flash(&mut self, msg: String, cx: &mut Context<Self>) {
        self.flash_gen = self.flash_gen.wrapping_add(1);
        let g = self.flash_gen;
        self.flash_msg = Some(msg);
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(1800))
                .await;
            let _ = this.update(cx, |v, cx| {
                if v.flash_gen == g {
                    v.flash_msg = None;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn handle_key_down(
        &mut self,
        ev: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = ev.keystroke.key.to_lowercase();
        match key.as_str() {
            "tab" if ev.keystroke.modifiers.shift => window.focus_prev(cx),
            "tab" => window.focus_next(cx),
            "escape" | "q" => {
                self.link.send(&ClientCommand::CloseCenter);
            }
            "d" => {
                self.link.send(&ClientCommand::ToggleDnd);
            }
            "c" => {
                self.link.send(&ClientCommand::ClearHistory);
                self.flash("Histórico limpo".into(), cx);
            }
            _ => {}
        }
    }
}

impl Render for CenterView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.popup_size.fit(window, cx, (CENTER_W,CENTER_H), (20.,16.));
        self.sync_palette();
        let p = self.palette;
        let ctrl_r = (p.radius - 1.0).max(4.0);

        let dnd = self.snapshot.dnd;
        let cur_timeout = self.snapshot.timeout_normal_ms;
        let now_ms = self.snapshot.now_unix_ms;
        let hist_count = self.snapshot.history.len();

        let mut list = div()
            .id("suzu-center-scroll")
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .p(px(8.0))
            .flex()
            .flex_col()
            .gap(px(6.0));

        if self.snapshot.history.is_empty() {
            list = list.child(
                div()
                    .flex_1()
                    .w_full()
                    .py(px(64.0))
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(px(6.0))
                    .child(
                        div()
                            .text_size(okami_ui::typeface::text_px(22.0))
                            .text_color(p.border)
                            .child(if dnd { "󰂛" } else { "󰂜" }),
                    )
                    .child(
                        div()
                            .text_size(okami_ui::typeface::text_px(11.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(p.text_muted)
                            .child("Sem notificações"),
                    )
                    .when(dnd, |d| {
                        d.child(
                            div()
                                .text_size(okami_ui::typeface::text_px(9.5))
                                .text_color(p.danger)
                                .child("Modo Não Perturbe ativo"),
                        )
                    }),
            );
        } else {
            for item in &self.snapshot.history {
                let id = item.id;
                let is_crit = item.urgency == Urgency::Critical;
                let rel = format_relative_time(item.created_unix_ms, now_ms);
                let visible_actions: Vec<_> = item
                    .actions
                    .iter()
                    .filter(|a| a.key != "default")
                    .take(3)
                    .cloned()
                    .collect();

                let mut row_content = div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .gap(px(4.0))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_size(okami_ui::typeface::text_px(9.0))
                                    .text_color(p.text_muted)
                                    .whitespace_nowrap()
                                    .overflow_x_hidden()
                                    .child(format!("{} · {}", item.app_name, rel)),
                            )
                            .child(
                                div()
                                    .id(("hist-del", id as usize)).tab_index(0).min_w(px(40.)).min_h(px(40.)).flex().items_center().justify_center().focus_visible(move |s| s.bg(p.selected).text_color(p.accent))
                                    .w(px(40.0))
                                    .h(px(40.0))
                                    .rounded(px(ctrl_r))
                                    .flex_shrink_0()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_size(okami_ui::typeface::text_px(10.5))
                                    .text_color(p.text_muted)
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(p.hover).text_color(p.text))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        cx.stop_propagation();
                                        this.link.send(&ClientCommand::RemoveHistory { id });
                                    }))
                                    .child("×"),
                            ),
                    )
                    .child(
                        div()
                            .w_full()
                            .text_size(okami_ui::typeface::text_px(11.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(if is_crit { p.danger } else { p.text })
                            .child(truncate_chars(&item.summary, 64)),
                    );

                if !item.body.trim().is_empty() {
                    row_content = row_content.child(
                        div()
                            .w_full()
                            .text_size(okami_ui::typeface::text_px(10.0))
                            .line_height(px(13.5))
                            .text_color(p.text_muted)
                            .child(truncate_chars(item.body.trim(), 220)),
                    );
                }

                if !visible_actions.is_empty() || item.otp_code.is_some() {
                    let mut act_row = div()
                        .w_full()
                        .pt(px(4.0))
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .gap(px(4.0));

                    if let Some(ref otp) = item.otp_code {
                        let otp_c = otp.clone();
                        act_row = act_row.child(
                            div()
                                .id(("hist-otp", id as usize)).tab_index(0).min_w(px(40.)).min_h(px(40.)).flex().items_center().justify_center().focus_visible(move |s| s.bg(p.selected).text_color(p.accent))
                                .px(px(8.0))
                                .py(px(2.0))
                                .rounded(px(99.0))
                                .bg(p.accent)
                                .text_color(p.accent_fg)
                                .text_size(okami_ui::typeface::text_px(9.5))
                                .font_weight(FontWeight::BOLD)
                                .cursor_pointer()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    copy_to_clipboard(&otp_c);
                                    this.flash(format!("✓ Código {otp_c} copiado"), cx);
                                }))
                                .child(format!("󰆏 Copiar {otp}")),
                        );
                    }

                    for (ai, act) in visible_actions.into_iter().enumerate() {
                        let akey = act.key.clone();
                        act_row = act_row.child(
                            div()
                                .id(("hist-act", (id as usize) * 16 + ai)).tab_index(0).min_w(px(40.)).min_h(px(40.)).flex().items_center().justify_center().focus_visible(move |s| s.bg(p.selected).text_color(p.accent))
                                .px(px(7.0))
                                .py(px(2.0))
                                .rounded(px(ctrl_r))
                                .bg(translucent_bg(&p))
                                .border_1()
                                .border_color(translucent_border(&p))
                                .text_size(okami_ui::typeface::text_px(9.5))
                                .font_weight(FontWeight::BOLD)
                                .text_color(p.text)
                                .cursor_pointer()
                                .hover(move |s| s.bg(p.hover).border_color(p.border))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.link.send(&ClientCommand::InvokeAction {
                                        id,
                                        key: akey.clone(),
                                    });
                                }))
                                .child(truncate_chars(&act.label, 20)),
                        );
                    }

                    row_content = row_content.child(act_row);
                }

                let item_bg: Hsla = if is_crit {
                    with_alpha(p.danger_bg, 0.78)
                } else {
                    with_alpha(p.surface, 0.98)
                };
                let item_border: Hsla = if is_crit {
                    with_alpha(p.danger, 0.85)
                } else {
                    translucent_border(&p)
                };

                list = list.child(
                    div()
                        .w_full().flex_shrink_0()
                        .rounded(px(p.radius))
                        .bg(item_bg)
                        .border_1()
                        .border_color(item_border)
                        .overflow_hidden()
                        .flex()
                        .flex_row()
                        .child(div().w(px(3.0)).flex_shrink_0().bg(if is_crit {
                            p.danger
                        } else {
                            p.accent
                        }))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .px(px(8.0))
                                .py(px(7.0))
                                .flex()
                                .flex_row()
                                .items_start()
                                .gap(px(8.0))
                                .child(render_icon_box(item, false, &p))
                                .child(row_content),
                        ),
                );
            }
        }

        // Ardia 3-layer shell com fundo transparente + fade-out do centro até as bordas
        div()
            .id("suzu-center-root")
            .relative()
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::handle_key_down))
            .size_full()
            .bg(with_alpha(p.bg,0.96))
            .border_1()
            .border_color(translucent_border(&p))
            .rounded(px(p.card_radius))
            .overflow_hidden()
            .font_family(p.font_family)
            .child(
                div()
                    .relative()
                    .size_full()
                    .p(px(8.0))
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    // Top bar: Okami brand badge at top-left + title + count + close
                    .child(
                        div()
                            .w_full()
                            .flex_shrink_0()
                            .px(px(2.0))
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(7.0))
                                    .child(app_brand_compact(AppId::Suzu, &p))
                                    .child(
                                        div()
                                            .flex()
                                            .flex_row()
                                            .items_center()
                                            .gap(px(5.0))
                                            .text_size(okami_ui::typeface::text_px(11.0))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(p.text)
                                            .child(if dnd { "󰂛" } else { "󰂚" })
                                            .child("Notificações"),
                                    )
                                    .child(
                                        div()
                                            .px(px(6.0))
                                            .py(px(1.0))
                                            .rounded(px(99.0))
                                            .bg(if hist_count > 0 {
                                                Hsla::from(p.selected)
                                            } else {
                                                translucent_surface(&p)
                                            })
                                            .border_1()
                                            .border_color(if hist_count > 0 {
                                                Hsla::from(p.accent)
                                            } else {
                                                translucent_border(&p)
                                            })
                                            .text_size(okami_ui::typeface::text_px(9.5))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(if hist_count > 0 {
                                                p.accent
                                            } else {
                                                p.text_muted
                                            })
                                            .child(format!("{hist_count}")),
                                    ),
                            )
                            .child(
                                div()
                                    .id("center-close-btn").tab_index(0).min_w(px(40.)).min_h(px(40.)).flex().items_center().justify_center().focus_visible(move |s| s.bg(p.selected).text_color(p.accent))
                                    .w(px(24.0))
                                    .h(px(24.0))
                                    .rounded(px(p.radius))
                                    .bg(translucent_surface(&p))
                                    .border_1()
                                    .border_color(translucent_border(&p))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_size(okami_ui::typeface::text_px(11.5))
                                    .text_color(p.text_muted)
                                    .cursor_pointer()
                                    .hover(move |s| {
                                        s.bg(p.hover).border_color(p.border).text_color(p.text)
                                    })
                                    .on_click(cx.listener(|this, _, _, _| {
                                        this.link.send(&ClientCommand::CloseCenter);
                                    }))
                                    .child("✕"),
                            ),
                    )
                    // Main floating translucent card
                    .child(
                        div()
                            .bg(translucent_bg(&p))
                            .border_1()
                            .border_color(translucent_border(&p))
                            .rounded(px(p.card_radius))
                            .overflow_hidden()
                            .flex_1()
                            .min_h_0()
                            .w_full()
                            .flex()
                            .flex_col()
                            // Compact DND + Clear bar
                            .child(
                                div()
                                    .w_full()
                                    .flex_shrink_0()
                                    .px(px(8.0))
                                    .py(px(7.0))
                                    .bg(translucent_surface(&p))
                                    .border_b_1()
                                    .border_color(translucent_border(&p))
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .justify_between()
                                    .gap(px(6.0))
                                    .child(
                                        div()
                                            .id("center-dnd-btn").tab_index(0).min_w(px(40.)).min_h(px(40.)).flex().items_center().justify_center().focus_visible(move |s| s.bg(p.selected).text_color(p.accent))
                                            .px(px(9.0))
                                            .py(px(3.5))
                                            .rounded(px(p.radius))
                                            .bg(if dnd {
                                                Hsla::from(p.danger)
                                            } else {
                                                translucent_bg(&p)
                                            })
                                            .border_1()
                                            .border_color(if dnd {
                                                Hsla::from(p.danger)
                                            } else {
                                                translucent_border(&p)
                                            })
                                            .text_size(okami_ui::typeface::text_px(10.0))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(if dnd { p.accent_fg } else { p.text })
                                            .cursor_pointer()
                                            .hover(move |s| {
                                                if dnd {
                                                    s
                                                } else {
                                                    s.bg(p.hover).border_color(p.border)
                                                }
                                            })
                                            .on_click(cx.listener(|this, _, _, _| {
                                                this.link.send(&ClientCommand::ToggleDnd);
                                            }))
                                            .child(if dnd {
                                                "󰂛 Não Perturbe: ON"
                                            } else {
                                                "󰂚 Não Perturbe: OFF"
                                            }),
                                    )
                                    .child(
                                        div()
                                            .id("center-clear-btn").tab_index(0).min_w(px(40.)).min_h(px(40.)).flex().items_center().justify_center().focus_visible(move |s| s.bg(p.selected).text_color(p.accent))
                                            .px(px(9.0))
                                            .py(px(3.5))
                                            .rounded(px(p.radius))
                                            .bg(translucent_bg(&p))
                                            .border_1()
                                            .border_color(translucent_border(&p))
                                            .text_size(okami_ui::typeface::text_px(10.0))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(if hist_count > 0 {
                                                p.text
                                            } else {
                                                p.text_muted
                                            })
                                            .cursor_pointer()
                                            .hover(move |s| {
                                                s.bg(p.hover)
                                                    .border_color(p.border)
                                                    .text_color(p.text)
                                            })
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.link.send(&ClientCommand::ClearHistory);
                                                this.flash("Histórico limpo".into(), cx);
                                            }))
                                            .child("Limpar tudo"),
                                    ),
                            )
                            // Configurable popup duration selector (2s / 4s / 6s / 10s / ∞)
                            .child(
                                div()
                                    .w_full()
                                    .flex_shrink_0()
                                    .px(px(8.0))
                                    .py(px(6.0))
                                    .bg(translucent_bg(&p))
                                    .border_b_1()
                                    .border_color(translucent_border(&p))
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .justify_between()
                                    .gap(px(6.0))
                                    .child(
                                        div()
                                            .text_size(okami_ui::typeface::text_px(9.5))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(p.text_muted)
                                            .child("󰔟 Tempo popup"),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .flex_row()
                                            .items_center()
                                            .gap(px(3.0))
                                            .children(
                                                [
                                                    (2000u64, "2s"),
                                                    (4000u64, "4s"),
                                                    (6000u64, "6s"),
                                                    (10000u64, "10s"),
                                                    (0u64, "∞"),
                                                ]
                                                .into_iter()
                                                .map(|(ms, label)| {
                                                    let active = cur_timeout == ms;
                                                    div()
                                                        .id(("center-timeout", ms as usize)).tab_index(0).min_w(px(40.)).min_h(px(40.)).flex().items_center().justify_center().focus_visible(move |s| s.bg(p.selected).text_color(p.accent))
                                                        .px(px(7.0))
                                                        .py(px(2.0))
                                                        .rounded(px(99.0))
                                                        .bg(if active {
                                                            Hsla::from(p.accent)
                                                        } else {
                                                            translucent_surface(&p)
                                                        })
                                                        .border_1()
                                                        .border_color(if active {
                                                            Hsla::from(p.accent)
                                                        } else {
                                                            translucent_border(&p)
                                                        })
                                                        .text_size(okami_ui::typeface::text_px(9.5))
                                                        .font_weight(FontWeight::BOLD)
                                                        .text_color(if active {
                                                            p.accent_fg
                                                        } else {
                                                            p.text_muted
                                                        })
                                                        .cursor_pointer()
                                                        .hover(move |s| {
                                                            if active {
                                                                s
                                                            } else {
                                                                s.bg(p.hover)
                                                                    .border_color(p.border)
                                                                    .text_color(p.text)
                                                            }
                                                        })
                                                        .on_click(cx.listener(move |this, _, _, cx| {
                                                            this.link.send(
                                                                &ClientCommand::SetTimeout {
                                                                    normal_ms: ms,
                                                                },
                                                            );
                                                            let note = if ms == 0 {
                                                                "Popups fixos até clicar"
                                                                    .to_string()
                                                            } else {
                                                                format!(
                                                                    "Tempo dos popups: {label}"
                                                                )
                                                            };
                                                            this.flash(note, cx);
                                                        }))
                                                        .child(label)
                                                }),
                                            ),
                                    ),
                            )
                            .child(list)
                            // Thin footer
                            .child(
                                div()
                                    .w_full()
                                    .flex_shrink_0()
                                    .h(px(24.0))
                                    .px(px(9.0))
                                    .bg(translucent_surface(&p))
                                    .border_t_1()
                                    .border_color(translucent_border(&p))
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .justify_between()
                                    .text_size(okami_ui::typeface::text_px(9.0))
                                    .text_color(p.text_muted)
                                    .child(self.flash_msg.clone().unwrap_or_else(|| {
                                        "Esc fechar · D silencioso · C limpar".into()
                                    }))
                                    .child("okami · suzu"),
                            ),
                    ),
            )
    }
}

// =============================================================================
// UI ORCHESTRATOR (`suzu --ui`)
// =============================================================================

fn open_toasts_window(
    snap: UiSnapshot,
    link: DaemonLink,
    cx: &mut App,
) -> Task<gpui::Result<WindowHandle<ToastsView>>> {
    let h = estimate_toasts_window_height(&snap.toasts);
    let opts = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(
            point(px(0.0), px(0.0)),
            size(px(TOAST_W), px(h)),
        ))),
        window_decorations: Some(WindowDecorations::Client),
        window_background: WindowBackgroundAppearance::Transparent,
        kind: WindowKind::LayerShell(LayerShellOptions {
            namespace: "suzu-toasts".into(),
            layer: Layer::Overlay,
            anchor: Anchor::TOP | Anchor::RIGHT,
            exclusive_zone: Some(px(0.0)),
            exclusive_edge: None,
            margin: Some((px(TOP_MARGIN), px(RIGHT_MARGIN), px(0.0), px(0.0))),
            keyboard_interactivity: KeyboardInteractivity::None,
        }),
        app_id: Some("suzu-toasts".into()),
        titlebar: None,
        focus: false,
        show: true,
        ..Default::default()
    };

    cx.open_window(opts, move |window, cx| {
        window.set_window_title("suzu-toasts");
        cx.new(|cx| ToastsView::new(snap, link, cx))
    })
}

fn open_center_window(
    snap: UiSnapshot,
    link: DaemonLink,
    closed_by_daemon: Arc<AtomicBool>,
    cx: &mut App,
) -> Task<gpui::Result<WindowHandle<CenterView>>> {
    let opts = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(
            point(px(0.0), px(0.0)),
            size(px(CENTER_W), px(CENTER_H)),
        ))),
        window_decorations: Some(WindowDecorations::Client),
        window_background: WindowBackgroundAppearance::Transparent,
        kind: WindowKind::LayerShell(LayerShellOptions {
            namespace: "suzu-center".into(),
            layer: Layer::Overlay,
            anchor: Anchor::TOP | Anchor::RIGHT,
            exclusive_zone: Some(px(0.0)),
            exclusive_edge: None,
            margin: Some((px(TOP_MARGIN), px(RIGHT_MARGIN), px(0.0), px(0.0))),
            keyboard_interactivity: KeyboardInteractivity::Exclusive,
        }),
        app_id: Some("suzu-center".into()),
        titlebar: None,
        focus: true,
        show: true,
        ..Default::default()
    };

    cx.open_window(opts, move |window, cx| {
        window.set_window_title("suzu — Notificações");
        cx.activate(true);
        cx.new(|cx| CenterView::new(snap, link, closed_by_daemon, window, cx))
    })
}

enum NextUiAction {
    None,
    Quit,
    OpenToasts(Task<gpui::Result<WindowHandle<ToastsView>>>),
    OpenCenter(Task<gpui::Result<WindowHandle<CenterView>>>),
}

pub fn run_ui() {
    let Some(_lock) = UiLockGuard::try_acquire() else {
        return;
    };

    let sock = socket_path();
    let Ok(mut stream) = UnixStream::connect(&sock) else {
        return;
    };

    let Ok(read_stream) = stream.try_clone() else {
        return;
    };

    // Subscribe immediately before starting GPUI so first snapshot is already buffered
    if let Ok(mut line) = serde_json::to_string(&ClientCommand::Subscribe) {
        line.push('\n');
        let _ = stream.write_all(line.as_bytes());
        let _ = stream.flush();
    }

    let link = DaemonLink {
        writer: Arc::new(Mutex::new(stream)),
    };

    let (tx, rx) = smol::channel::unbounded::<DaemonMessage>();
    thread::spawn(move || {
        let reader = BufReader::new(read_stream);
        for line in reader.lines().map_while(Result::ok) {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            if let Ok(msg) = serde_json::from_str::<DaemonMessage>(trimmed) {
                if tx.send_blocking(msg).is_err() {
                    break;
                }
            }
        }
        let _ = tx.send_blocking(DaemonMessage::ShutdownUi);
    });

    application().run(move |cx: &mut App| {
        let link = link.clone();
        cx.spawn(async move |cx| {
            let mut toasts_win: Option<WindowHandle<ToastsView>> = None;
            let mut center_win: Option<(WindowHandle<CenterView>, Arc<AtomicBool>)> = None;
            let mut last_toast_h: f32 = 0.0;

            while let Ok(msg) = rx.recv().await {
                let mut new_center_flag: Option<Arc<AtomicBool>> = None;
                let action = cx.update(|cx| match msg {
                    DaemonMessage::ShutdownUi => {
                        if let Some(w) = toasts_win.take() {
                            let _ = w.update(cx, |_, window, cx| {
                                window.remove_window();
                                cx.notify();
                            });
                        }
                        if let Some((w, flag)) = center_win.take() {
                            flag.store(true, Ordering::Relaxed);
                            let _ = w.update(cx, |_, window, cx| {
                                window.remove_window();
                                cx.notify();
                            });
                        }
                        cx.quit();
                        NextUiAction::Quit
                    }
                    DaemonMessage::Snapshot(snap) => {
                        if !snap.center_open && snap.toasts.is_empty() {
                            if let Some(w) = toasts_win.take() {
                                let _ = w.update(cx, |_, window, cx| {
                                    window.remove_window();
                                    cx.notify();
                                });
                            }
                            if let Some((w, flag)) = center_win.take() {
                                flag.store(true, Ordering::Relaxed);
                                let _ = w.update(cx, |_, window, cx| {
                                    window.remove_window();
                                    cx.notify();
                                });
                            }
                            cx.quit();
                            return NextUiAction::Quit;
                        }

                        if snap.center_open {
                            if let Some((ref w, _)) = center_win {
                                let ok = w.update(cx, |view, _, cx| {
                                    view.snapshot = snap.clone();
                                    view.sync_palette();
                                    cx.notify();
                                });
                                if ok.is_ok() {
                                    if let Some(tw) = toasts_win.take() {
                                        let _ = tw.update(cx, |_, window, cx| {
                                            window.remove_window();
                                            cx.notify();
                                        });
                                        last_toast_h = 0.0;
                                    }
                                    return NextUiAction::None;
                                }
                                center_win = None;
                            }
                            let flag = Arc::new(AtomicBool::new(false));
                            new_center_flag = Some(flag.clone());
                            NextUiAction::OpenCenter(open_center_window(
                                snap,
                                link.clone(),
                                flag,
                                cx,
                            ))
                        } else {
                            // Open or update+resize floating toasts window BEFORE removing center
                            let desired_h = estimate_toasts_window_height(&snap.toasts);
                            if let Some(ref w) = toasts_win {
                                let resize_needed = (desired_h - last_toast_h).abs() >= 2.0;
                                let ok = w.update(cx, |view, window, cx| {
                                    view.snapshot = snap.clone();
                                    view.sync_palette();
                                    if resize_needed {
                                        window.resize(size(px(TOAST_W), px(desired_h)));
                                    }
                                    cx.notify();
                                });
                                if ok.is_ok() {
                                    if resize_needed {
                                        last_toast_h = desired_h;
                                    }
                                    if let Some((cw, flag)) = center_win.take() {
                                        flag.store(true, Ordering::Relaxed);
                                        let _ = cw.update(cx, |_, window, cx| {
                                            window.remove_window();
                                            cx.notify();
                                        });
                                    }
                                    return NextUiAction::None;
                                }
                                toasts_win = None;
                            }
                            last_toast_h = desired_h;
                            NextUiAction::OpenToasts(open_toasts_window(snap, link.clone(), cx))
                        }
                    }
                });

                match action {
                    NextUiAction::Quit => break,
                    NextUiAction::None => {}
                    NextUiAction::OpenToasts(task) => {
                        if let Ok(handle) = task.await {
                            toasts_win = Some(handle);
                            if let Some((cw, flag)) = center_win.take() {
                                flag.store(true, Ordering::Relaxed);
                                cx.update(|cx| {
                                    let _ = cw.update(cx, |_, window, cx| {
                                        window.remove_window();
                                        cx.notify();
                                    });
                                });
                            }
                        }
                    }
                    NextUiAction::OpenCenter(task) => {
                        if let Ok(handle) = task.await {
                            if let Some(flag) = new_center_flag {
                                center_win = Some((handle, flag));
                            }
                            if let Some(tw) = toasts_win.take() {
                                last_toast_h = 0.0;
                                cx.update(|cx| {
                                    let _ = tw.update(cx, |_, window, cx| {
                                        window.remove_window();
                                        cx.notify();
                                    });
                                });
                            }
                        }
                    }
                }
            }
        })
        .detach();
    });
}
