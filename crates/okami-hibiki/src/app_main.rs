use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use gpui::{
    App, Bounds, Context, FontWeight, Hsla, Render, Window, WindowBackgroundAppearance,
    WindowBounds, WindowDecorations, WindowKind, WindowOptions, div,
    layer_shell::{Anchor, KeyboardInteractivity, Layer, LayerShellOptions},
    point, prelude::*, px, relative, rgba, size,
};
use gpui_platform::application;
use okami_core::instance::{runtime_pid_file, stop_previous_for};
use okami_theme::AppId;
use okami_ui::{
    UiPalette, app_brand_compact, translucent_border, translucent_surface,
    with_alpha,
};

#[derive(Clone, Debug)]
enum OsdPayload {
    Volume {
        pct: u32,
        muted: bool,
    },
    Mic {
        pct: u32,
        muted: bool,
    },
    Media {
        icon: &'static str,
        status: String,
        track: String,
    },
}

struct HibikiView {
    payload: OsdPayload,
    palette: UiPalette,
    theme_sig: u64,
}

impl HibikiView {
    fn new(payload: OsdPayload, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let win_handle = window.window_handle();
        let entity_id = cx.entity_id();
        cx.spawn(async move |_this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(1350))
                .await;
            let _ = cx.update(|cx| {
                let _ = win_handle.update(cx, |_, window, cx| {
                    window.remove_window();
                    cx.notify(entity_id);
                });
            });
        })
        .detach();

        Self {
            payload,
            palette: UiPalette::for_app(AppId::Hibiki),
            theme_sig: UiPalette::current_signature(),
        }
    }

    fn sync_palette(&mut self) {
        let sig = UiPalette::current_signature();
        if sig != self.theme_sig {
            self.theme_sig = sig;
            self.palette = UiPalette::for_app(AppId::Hibiki);
        }
    }
}

impl Render for HibikiView {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_palette();
        let p = self.palette;

        match &self.payload {
            OsdPayload::Volume { pct, muted } => {
                let pct = (*pct).min(150);
                let icon = if *muted || pct == 0 {
                    "󰝟"
                } else if pct < 35 {
                    "󰕿"
                } else if pct < 70 {
                    "󰖀"
                } else {
                    "󰕾"
                };
                let ratio = (pct.min(100) as f32 / 100.0).clamp(0.0, 1.0);
                let fill_col = if *muted {
                    p.text_muted
                } else if pct > 100 {
                    p.warn
                } else {
                    p.accent
                };
                let title = if *muted { "Volume · Mudo" } else { "Volume" };
                let val_txt = if *muted {
                    "OFF".to_string()
                } else {
                    format!("{pct}%")
                };

                let border_col: Hsla = if *muted {
                    with_alpha(p.danger, 0.85)
                } else {
                    translucent_border(&p)
                };

                div()
                    .relative()
                    .size_full()
                    .bg(rgba(0x00000000))
                    .rounded(px(p.card_radius))
                    .overflow_hidden()
                    .child(
                        div()
                            .relative()
                            .size_full()
                            .border_1()
                            .border_color(border_col)
                            .rounded(px(p.card_radius))
                            .overflow_hidden()
                            .font_family(p.font_family)
                            .px(px(12.0))
                            .py(px(9.0))
                            .flex()
                            .flex_col()
                            .justify_between()
                            .gap(px(7.0))
                            .child(
                                div()
                                    .w_full()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .justify_between()
                                    .gap(px(8.0))
                                    .child(
                                        div()
                                            .flex()
                                            .flex_row()
                                            .items_center()
                                            .gap(px(7.0))
                                            .min_w_0()
                                            .child(app_brand_compact(AppId::Hibiki, &p))
                                            .child(
                                                div()
                                                    .flex()
                                                    .flex_row()
                                                    .items_center()
                                                    .gap(px(5.0))
                                                    .text_size(okami_ui::typeface::text_px(11.0))
                                                    .font_weight(FontWeight::BOLD)
                                                    .text_color(if *muted { p.danger } else { p.text })
                                                    .whitespace_nowrap()
                                                    .child(icon)
                                                    .child(title),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .flex_shrink_0()
                                            .text_size(okami_ui::typeface::text_px(11.5))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(if *muted { p.danger } else { fill_col })
                                            .child(val_txt),
                                    ),
                            )
                            .child(
                                div()
                                    .w_full()
                                    .h(px(7.0))
                                    .rounded(px(99.0))
                                    .bg(translucent_surface(&p))
                                    .border_1()
                                    .border_color(translucent_border(&p))
                                    .overflow_hidden()
                                    .child(
                                        div()
                                            .h_full()
                                            .w(relative(ratio))
                                            .rounded(px(99.0))
                                            .bg(fill_col),
                                    ),
                            ),
                    )
            }
            OsdPayload::Mic { pct, muted } => {
                let pct = (*pct).min(100);
                let icon = if *muted { "󰍭" } else { "󰍬" };
                let ratio = (pct as f32 / 100.0).clamp(0.0, 1.0);
                let fill_col = if *muted { p.text_muted } else { p.accent };
                let title = if *muted {
                    "Microfone · Mudo"
                } else {
                    "Microfone"
                };
                let val_txt = if *muted {
                    "OFF".to_string()
                } else {
                    format!("{pct}%")
                };

                let border_col: Hsla = if *muted {
                    with_alpha(p.danger, 0.85)
                } else {
                    translucent_border(&p)
                };

                div()
                    .relative()
                    .size_full()
                    .bg(rgba(0x00000000))
                    .rounded(px(p.card_radius))
                    .overflow_hidden()
                    .child(
                        div()
                            .relative()
                            .size_full()
                            .border_1()
                            .border_color(border_col)
                            .rounded(px(p.card_radius))
                            .overflow_hidden()
                            .font_family(p.font_family)
                            .px(px(12.0))
                            .py(px(9.0))
                            .flex()
                            .flex_col()
                            .justify_between()
                            .gap(px(7.0))
                            .child(
                                div()
                                    .w_full()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .justify_between()
                                    .gap(px(8.0))
                                    .child(
                                        div()
                                            .flex()
                                            .flex_row()
                                            .items_center()
                                            .gap(px(7.0))
                                            .min_w_0()
                                            .child(app_brand_compact(AppId::Hibiki, &p))
                                            .child(
                                                div()
                                                    .flex()
                                                    .flex_row()
                                                    .items_center()
                                                    .gap(px(5.0))
                                                    .text_size(okami_ui::typeface::text_px(11.0))
                                                    .font_weight(FontWeight::BOLD)
                                                    .text_color(if *muted { p.danger } else { p.text })
                                                    .whitespace_nowrap()
                                                    .child(icon)
                                                    .child(title),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .flex_shrink_0()
                                            .text_size(okami_ui::typeface::text_px(11.5))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(if *muted { p.danger } else { p.accent })
                                            .child(val_txt),
                                    ),
                            )
                            .child(
                                div()
                                    .w_full()
                                    .h(px(7.0))
                                    .rounded(px(99.0))
                                    .bg(translucent_surface(&p))
                                    .border_1()
                                    .border_color(translucent_border(&p))
                                    .overflow_hidden()
                                    .child(
                                        div()
                                            .h_full()
                                            .w(relative(ratio))
                                            .rounded(px(99.0))
                                            .bg(fill_col),
                                    ),
                            ),
                    )
            }
            OsdPayload::Media {
                icon,
                status,
                track,
            } => div()
                .relative()
                .size_full()
                .bg(rgba(0x00000000))
                .rounded(px(p.card_radius))
                .overflow_hidden()
                .child(
                    div()
                        .relative()
                        .size_full()
                        .border_1()
                        .border_color(translucent_border(&p))
                        .rounded(px(p.card_radius))
                        .overflow_hidden()
                        .font_family(p.font_family)
                        .px(px(12.0))
                        .py(px(8.0))
                        .flex()
                        .flex_col()
                        .justify_between()
                        .gap(px(6.0))
                        .child(
                            div()
                                .w_full()
                                .flex()
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .gap(px(8.0))
                                .child(app_brand_compact(AppId::Hibiki, &p))
                                .child(
                                    div()
                                        .flex()
                                        .flex_row()
                                        .items_center()
                                        .gap(px(5.0))
                                        .text_size(okami_ui::typeface::text_px(10.0))
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(p.accent)
                                        .child(*icon)
                                        .child(status.clone()),
                                ),
                        )
                        .child(
                            div()
                                .w_full()
                                .px(px(8.0))
                                .py(px(3.5))
                                .rounded(px(p.radius))
                                .bg(translucent_surface(&p))
                                .border_1()
                                .border_color(translucent_border(&p))
                                .text_size(okami_ui::typeface::text_px(11.0))
                                .font_weight(FontWeight::BOLD)
                                .text_color(p.text)
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .child(track.clone()),
                        ),
                ),
        }
    }
}

fn parse_wpctl_volume_output(txt: &str) -> (u32, bool) {
    let muted = txt.contains("MUTED");
    let pct = txt
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse::<f32>().ok())
        .map(|v| (v * 100.0).round().max(0.0) as u32)
        .unwrap_or(0);
    (pct, muted)
}

fn read_wpctl_volume(target: &str) -> (u32, bool) {
    let Ok(out) = Command::new("wpctl").args(["get-volume", target]).output() else {
        return (0, false);
    };
    parse_wpctl_volume_output(&String::from_utf8_lossy(&out.stdout))
}

fn read_media_state(action: &str) -> OsdPayload {
    std::thread::sleep(Duration::from_millis(75));
    let status_out = Command::new("playerctl")
        .arg("status")
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default();

    let meta_out = Command::new("playerctl")
        .args(["metadata", "--format", "{{artist}} — {{title}}"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default();

    let cleaned = meta_out
        .trim_start_matches(" — ")
        .trim_end_matches(" — ")
        .trim()
        .to_string();
    let track = if cleaned.is_empty() {
        "Nenhum player ativo".to_string()
    } else {
        truncate_chars(&cleaned, 36)
    };

    let (icon, status) = match action {
        "next" => ("󰒭", "PRÓXIMA FAIXA".to_string()),
        "previous" => ("󰒮", "FAIXA ANTERIOR".to_string()),
        _ => match status_out.as_str() {
            "Playing" => ("󰐊", "TOCANDO".to_string()),
            "Paused" => ("󰏤", "PAUSADO".to_string()),
            _ => ("󰎆", "MÍDIA".to_string()),
        },
    };

    OsdPayload::Media {
        icon,
        status,
        track,
    }
}

fn truncate_chars(s: &str, max: usize) -> String {
    let mut it = s.chars();
    let taken: String = it.by_ref().take(max).collect();
    if it.next().is_some() {
        format!("{taken}…")
    } else {
        taken
    }
}

/// Extrai os argumentos do app tanto via symlink (`hibiki ...`) quanto via multicall
/// (`okami hibiki ...` ou `okami --app hibiki ...`).
fn extract_app_args(raw: &[String]) -> &[String] {
    if raw.is_empty() {
        return &[];
    }
    let invoked = Path::new(&raw[0])
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    if invoked.eq_ignore_ascii_case("hibiki") {
        return &raw[1..];
    }
    if raw.get(1).is_some_and(|s| s == "--app")
        && raw.get(2).is_some_and(|s| s.eq_ignore_ascii_case("hibiki"))
    {
        return &raw[3..];
    }
    if raw.get(1).is_some_and(|s| s.eq_ignore_ascii_case("hibiki")) {
        return &raw[2..];
    }
    &raw[1..]
}

struct PidGuard(PathBuf);

impl PidGuard {
    fn replace_existing() -> Self {
        let p = runtime_pid_file("hibiki");
        if let Ok(raw) = fs::read_to_string(&p) {
            if let Ok(pid) = raw.trim().parse::<i32>() {
                if pid > 1 && pid != std::process::id() as i32 {
                    stop_previous_for(pid, "hibiki");
                }
            }
        }
        let _ = fs::write(&p, std::process::id().to_string());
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
    let raw_args: Vec<String> = std::env::args().collect();
    let args = extract_app_args(&raw_args);
    let cmd = args.first().map(|s| s.as_str()).unwrap_or("--show-vol");

    let payload = match cmd {
        "--vol-up" => {
            let _ = Command::new("wpctl")
                .args(["set-volume", "-l", okami_core::volume_limit(), "@DEFAULT_AUDIO_SINK@", "5%+"])
                .status();
            let (pct, muted) = read_wpctl_volume("@DEFAULT_AUDIO_SINK@");
            OsdPayload::Volume { pct, muted }
        }
        "--vol-down" => {
            let _ = Command::new("wpctl")
                .args(["set-volume", "@DEFAULT_AUDIO_SINK@", "5%-"])
                .status();
            let (pct, muted) = read_wpctl_volume("@DEFAULT_AUDIO_SINK@");
            OsdPayload::Volume { pct, muted }
        }
        "--vol-mute" => {
            let _ = Command::new("wpctl")
                .args(["set-mute", "@DEFAULT_AUDIO_SINK@", "toggle"])
                .status();
            let (pct, muted) = read_wpctl_volume("@DEFAULT_AUDIO_SINK@");
            OsdPayload::Volume { pct, muted }
        }
        "--mic-mute" => {
            let _ = Command::new("wpctl")
                .args(["set-mute", "@DEFAULT_AUDIO_SOURCE@", "toggle"])
                .status();
            let (pct, muted) = read_wpctl_volume("@DEFAULT_AUDIO_SOURCE@");
            OsdPayload::Mic { pct, muted }
        }
        "--media" => {
            let act = args.get(1).map(|s| s.as_str()).unwrap_or("play-pause");
            let _ = Command::new("playerctl").arg(act).status();
            read_media_state(act)
        }
        _ => {
            let (pct, muted) = read_wpctl_volume("@DEFAULT_AUDIO_SINK@");
            OsdPayload::Volume { pct, muted }
        }
    };

    let _guard = PidGuard::replace_existing();

    let (w, h) = match &payload {
        OsdPayload::Media { .. } => (368.0, 68.0),
        _ => (304.0, 62.0),
    };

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
                size(px(w), px(h)),
            ))),
            window_decorations: Some(WindowDecorations::Client),
            window_background: WindowBackgroundAppearance::Transparent,
            kind: WindowKind::LayerShell(LayerShellOptions {
                namespace: "hibiki".into(),
                layer: Layer::Overlay,
                anchor: Anchor::BOTTOM,
                exclusive_zone: Some(px(0.0)),
                exclusive_edge: None,
                margin: Some((px(0.0), px(0.0), px(54.0), px(0.0))),
                keyboard_interactivity: KeyboardInteractivity::None,
            }),
            app_id: Some("hibiki".into()),
            titlebar: None,
            focus: false,
            show: true,
            ..Default::default()
        };

        let p = payload.clone();
        cx.open_window(opts, move |window, cx| {
            window.set_window_title("hibiki");
            cx.new(|cx| HibikiView::new(p, window, cx))
        })
        .detach_and_log_err(cx);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_wpctl_normal_volume() {
        assert_eq!(parse_wpctl_volume_output("Volume: 0.75\n"), (75, false));
        assert_eq!(parse_wpctl_volume_output("Volume: 1.00"), (100, false));
    }

    #[test]
    fn parse_wpctl_muted_volume() {
        assert_eq!(parse_wpctl_volume_output("Volume: 0.45 [MUTED]\n"), (45, true));
    }

    #[test]
    fn parse_wpctl_malformed_returns_zero() {
        assert_eq!(parse_wpctl_volume_output(""), (0, false));
        assert_eq!(parse_wpctl_volume_output("Volume: ???"), (0, false));
    }

    #[test]
    fn truncate_chars_respects_unicode_boundaries() {
        assert_eq!(truncate_chars("Música Japonesa — 響", 10), "Música Jap…");
        assert_eq!(truncate_chars("curto", 34), "curto");
    }

    #[test]
    fn extract_app_args_handles_symlink_and_multicall() {
        let sym = vec!["/usr/local/bin/hibiki".into(), "--vol-up".into()];
        assert_eq!(extract_app_args(&sym), &["--vol-up"]);

        let sub = vec!["okami".into(), "hibiki".into(), "--media".into(), "next".into()];
        assert_eq!(extract_app_args(&sub), &["--media", "next"]);

        let flag = vec![
            "/usr/local/bin/okami".into(),
            "--app".into(),
            "hibiki".into(),
            "--mic-mute".into(),
        ];
        assert_eq!(extract_app_args(&flag), &["--mic-mute"]);

        let bare = vec!["okami".into(), "hibiki".into()];
        assert!(extract_app_args(&bare).is_empty());
    }
}
