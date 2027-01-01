use std::fs::{self, File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::os::fd::AsRawFd;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc,
};
use std::time::Duration;

use gpui::{
    App, Bounds, Context, FontWeight, Hsla, Render, Window, WindowBackgroundAppearance,
    WindowBounds, WindowDecorations, WindowKind, WindowOptions, div,
    layer_shell::{Anchor, KeyboardInteractivity, Layer, LayerShellOptions},
    point, prelude::*, px, relative, rgba, size,
};
use gpui_platform::application;
use okami_theme::AppId;
use okami_ui::{
    UiPalette, app_brand_compact, translucent_border, translucent_surface,
    with_alpha,
};

const OSD_TIMEOUT: Duration = Duration::from_millis(1350);

#[derive(Clone, Debug, PartialEq, Eq)]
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
        icon: String,
        status: String,
        track: String,
    },
}

fn clamp_volume(pct: u32, max_pct: u32) -> u32 {
    pct.min(max_pct)
}

fn volume_display(pct: u32, muted: bool) -> (u32, &'static str, String) {
    let pct = clamp_volume(pct, 150);
    let title = if muted { "Volume · Mudo" } else { "Volume" };
    let val_txt = if muted {
        "OFF".to_string()
    } else {
        format!("{pct}%")
    };
    (pct, title, val_txt)
}

fn sanitize_ipc_field(s: &str, max_chars: usize) -> String {
    let cleaned: String = s
        .chars()
        .map(|c| if c == '\n' || c == '\r' || c == '\t' { ' ' } else { c })
        .collect();
    truncate_chars(cleaned.trim(), max_chars)
}

impl OsdPayload {
    fn encode_ipc(&self) -> String {
        match self {
            OsdPayload::Volume { pct, muted } => {
                format!("V\t{}\t{}\n", clamp_volume(*pct, 150), u8::from(*muted))
            }
            OsdPayload::Mic { pct, muted } => {
                format!("I\t{}\t{}\n", clamp_volume(*pct, 150), u8::from(*muted))
            }
            OsdPayload::Media {
                icon,
                status,
                track,
            } => format!(
                "M\t{}\t{}\t{}\n",
                sanitize_ipc_field(icon, 8),
                sanitize_ipc_field(status, 32),
                sanitize_ipc_field(track, 64),
            ),
        }
    }

    fn decode_ipc(line: &str) -> Option<Self> {
        let mut parts = line.trim_end_matches(['\r', '\n']).split('\t');
        match parts.next()? {
            "V" => {
                let pct = clamp_volume(parts.next()?.parse::<u32>().ok()?, 150);
                let muted = parts.next()? == "1";
                Some(OsdPayload::Volume { pct, muted })
            }
            "I" => {
                let pct = clamp_volume(parts.next()?.parse::<u32>().ok()?, 150);
                let muted = parts.next()? == "1";
                Some(OsdPayload::Mic { pct, muted })
            }
            "M" => {
                let icon = sanitize_ipc_field(parts.next()?, 8);
                let status = sanitize_ipc_field(parts.next()?, 32);
                let track = sanitize_ipc_field(parts.next().unwrap_or(""), 64);
                Some(OsdPayload::Media {
                    icon,
                    status,
                    track,
                })
            }
            _ => None,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct OsdTimerState {
    epoch: u64,
    visible: bool,
}

impl OsdTimerState {
    fn on_event(&mut self) -> u64 {
        self.epoch = self.epoch.wrapping_add(1);
        self.visible = true;
        self.epoch
    }

    fn on_expire(&mut self, token: u64) -> bool {
        if self.visible && self.epoch == token {
            self.visible = false;
            true
        } else {
            false
        }
    }
}

struct HibikiView {
    payload: OsdPayload,
    timer: OsdTimerState,
    palette: UiPalette,
    theme_sig: u64,
}

impl HibikiView {
    fn new(
        payload: OsdPayload,
        rx: mpsc::Receiver<OsdPayload>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut timer = OsdTimerState::default();
        let initial_gen = timer.on_event();
        let win_handle = window.window_handle();
        Self::schedule_hide(initial_gen, win_handle, cx);

        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(20))
                    .await;
                let mut latest = None;
                while let Ok(p) = rx.try_recv() {
                    latest = Some(p);
                }
                if let Some(p) = latest {
                    let ok = this
                        .update(cx, |view, cx| {
                            view.payload = p;
                            let epoch = view.timer.on_event();
                            Self::schedule_hide(epoch, win_handle, cx);
                            cx.notify();
                        })
                        .is_ok();
                    if !ok {
                        break;
                    }
                } else if this.upgrade().is_none() {
                    break;
                }
            }
        })
        .detach();

        Self {
            payload,
            timer,
            palette: UiPalette::for_app(AppId::Hibiki),
            theme_sig: UiPalette::current_signature(),
        }
    }

    fn schedule_hide(epoch: u64, win_handle: gpui::AnyWindowHandle, cx: &mut Context<Self>) {
        let entity_id = cx.entity_id();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(OSD_TIMEOUT).await;
            let should_close = this
                .update(cx, |view, _| view.timer.on_expire(epoch))
                .unwrap_or(false);
            if should_close {
                let _ = cx.update(|cx| {
                    let _ = win_handle.update(cx, |_, window, cx| {
                        window.remove_window();
                        cx.notify(entity_id);
                    });
                });
            }
        })
        .detach();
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
                let (pct, title, val_txt) = volume_display(*pct, *muted);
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
                                        .child(icon.clone())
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
        icon: icon.to_string(),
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

fn runtime_dir() -> PathBuf {
    if let Ok(rt) = std::env::var("XDG_RUNTIME_DIR") {
        if !rt.is_empty() {
            return PathBuf::from(rt);
        }
    }
    let uid = unsafe { libc::geteuid() };
    PathBuf::from(format!("/run/user/{uid}"))
}

fn send_ipc_payload(sock_path: &Path, payload: &OsdPayload) -> bool {
    let Ok(mut stream) = UnixStream::connect(sock_path) else {
        return false;
    };
    let _ = stream.set_write_timeout(Some(Duration::from_millis(120)));
    let _ = stream.set_read_timeout(Some(Duration::from_millis(120)));
    if stream.write_all(payload.encode_ipc().as_bytes()).is_err() {
        return false;
    }
    let _ = stream.flush();
    let mut ack = String::new();
    let mut reader = BufReader::new(stream);
    reader.read_line(&mut ack).is_ok() && ack.trim() == "ok"
}

struct InstanceLock {
    _lock_file: File,
    sock_path: PathBuf,
    stop: Arc<AtomicBool>,
}

impl InstanceLock {
    fn try_acquire(lock_path: &Path, sock_path: &Path) -> Option<Self> {
        let lock_file = OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .open(lock_path)
            .ok()?;
        let rc = unsafe { libc::flock(lock_file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) };
        if rc != 0 {
            return None;
        }
        let _ = fs::remove_file(sock_path);
        Some(Self {
            _lock_file: lock_file,
            sock_path: sock_path.to_path_buf(),
            stop: Arc::new(AtomicBool::new(false)),
        })
    }

    fn start_listener(&self) -> mpsc::Receiver<OsdPayload> {
        let (tx, rx) = mpsc::channel();
        let sock_path = self.sock_path.clone();
        let stop = self.stop.clone();
        if let Ok(listener) = UnixListener::bind(&sock_path) {
            let _ = listener.set_nonblocking(true);
            std::thread::spawn(move || {
                while !stop.load(Ordering::Relaxed) {
                    match listener.accept() {
                        Ok((mut stream, _)) => {
                            let _ = stream.set_read_timeout(Some(Duration::from_millis(150)));
                            let _ = stream.set_write_timeout(Some(Duration::from_millis(150)));
                            let mut line = String::new();
                            let mut reader = BufReader::new(stream.try_clone().unwrap_or_else(|_| {
                                // fallback handled below
                                unreachable!()
                            }));
                            if reader.read_line(&mut line).is_ok() {
                                if let Some(payload) = OsdPayload::decode_ipc(&line) {
                                    if tx.send(payload).is_ok() {
                                        let _ = stream.write_all(b"ok\n");
                                    }
                                }
                            }
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                            std::thread::sleep(Duration::from_millis(15));
                        }
                        Err(_) => break,
                    }
                }
            });
        }
        rx
    }
}

impl Drop for InstanceLock {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        let _ = fs::remove_file(&self.sock_path);
    }
}

pub fn run() {
    let raw_args: Vec<String> = std::env::args().collect();
    let args = extract_app_args(&raw_args);
    let cmd = args.first().map(|s| s.as_str()).unwrap_or("--show-vol");

    let payload = match cmd {
        "--vol-up" => {
            let result = Command::new("wpctl")
                .args(["set-volume", "-l", okami_core::volume_limit(), "@DEFAULT_AUDIO_SINK@", "5%+"])
                .status();
            okami_core::diagnostics::record(okami_core::diagnostics::Event::VolumeChange,(!result.is_ok_and(|s|s.success())).then_some(-1));
            let (pct, muted) = read_wpctl_volume("@DEFAULT_AUDIO_SINK@");
            OsdPayload::Volume { pct, muted }
        }
        "--vol-down" => {
            let result = Command::new("wpctl")
                .args(["set-volume", "@DEFAULT_AUDIO_SINK@", "5%-"])
                .status();
            okami_core::diagnostics::record(okami_core::diagnostics::Event::VolumeChange,(!result.is_ok_and(|s|s.success())).then_some(-1));
            let (pct, muted) = read_wpctl_volume("@DEFAULT_AUDIO_SINK@");
            OsdPayload::Volume { pct, muted }
        }
        "--vol-mute" => {
            let result = Command::new("wpctl")
                .args(["set-mute", "@DEFAULT_AUDIO_SINK@", "toggle"])
                .status();
            okami_core::diagnostics::record(okami_core::diagnostics::Event::VolumeChange,(!result.is_ok_and(|s|s.success())).then_some(-1));
            let (pct, muted) = read_wpctl_volume("@DEFAULT_AUDIO_SINK@");
            OsdPayload::Volume { pct, muted }
        }
        "--mic-mute" => {
            let result = Command::new("wpctl")
                .args(["set-mute", "@DEFAULT_AUDIO_SOURCE@", "toggle"])
                .status();
            okami_core::diagnostics::record(okami_core::diagnostics::Event::VolumeChange,(!result.is_ok_and(|s|s.success())).then_some(-1));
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

    let rt = runtime_dir();
    let lock_path = rt.join("okami-hibiki.lock");
    let sock_path = rt.join("okami-hibiki.sock");

    if send_ipc_payload(&sock_path, &payload) {
        return;
    }

    let lock = match InstanceLock::try_acquire(&lock_path, &sock_path) {
        Some(l) => l,
        None => {
            for _ in 0..10 {
                std::thread::sleep(Duration::from_millis(25));
                if send_ipc_payload(&sock_path, &payload) {
                    return;
                }
            }
            return;
        }
    };
    let rx = lock.start_listener();
    let rx_slot = std::sync::Mutex::new(Some(rx));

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
        let Some(rx) = rx_slot.lock().unwrap_or_else(|e| e.into_inner()).take() else {
            return;
        };
        cx.open_window(opts, move |window, cx| {
            window.set_window_title("hibiki");
            cx.new(|cx| HibikiView::new(p, rx, window, cx))
        })
        .detach_and_log_err(cx);
    });
    drop(lock);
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

    #[test]
    fn volume_clamp_and_muted_distinct_from_zero() {
        assert_eq!(clamp_volume(200, 150), 150);
        let (pct_zero, title_zero, txt_zero) = volume_display(0, false);
        assert_eq!((pct_zero, title_zero, txt_zero.as_str()), (0, "Volume", "0%"));

        let (pct_muted, title_muted, txt_muted) = volume_display(0, true);
        assert_eq!(
            (pct_muted, title_muted, txt_muted.as_str()),
            (0, "Volume · Mudo", "OFF")
        );
    }

    #[test]
    fn twenty_rapid_events_reset_timer_and_hide_on_last_expiry() {
        let mut st = OsdTimerState::default();
        let mut tokens = Vec::new();
        for _ in 0..20 {
            tokens.push(st.on_event());
            assert!(st.visible);
        }
        // Expirations from the first 19 events must not hide the OSD
        for &tok in &tokens[..19] {
            assert!(!st.on_expire(tok));
            assert!(st.visible);
        }
        // Expiring the 20th transitions to Hidden
        assert!(st.on_expire(tokens[19]));
        assert!(!st.visible);
    }

    #[test]
    fn ipc_roundtrip_and_flock_delivery() {
        let dir = std::env::temp_dir().join(format!("okami-hibiki-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let lock_path = dir.join("hibiki.lock");
        let sock_path = dir.join("hibiki.sock");

        let lock = InstanceLock::try_acquire(&lock_path, &sock_path).expect("first flock");
        assert!(
            InstanceLock::try_acquire(&lock_path, &sock_path).is_none(),
            "second flock must fail while held"
        );
        let rx = lock.start_listener();

        for i in 1..=20u32 {
            let p = OsdPayload::Volume {
                pct: i * 5,
                muted: i == 20,
            };
            assert!(send_ipc_payload(&sock_path, &p));
        }
        let media = OsdPayload::Media {
            icon: "󰐊".into(),
            status: "Tocando\nAgora".into(),
            track: "Artista\tFaixa".into(),
        };
        assert!(send_ipc_payload(&sock_path, &media));

        let mut received = Vec::new();
        while let Ok(item) = rx.recv_timeout(Duration::from_millis(200)) {
            received.push(item);
            if received.len() == 21 {
                break;
            }
        }
        assert_eq!(received.len(), 21);
        assert_eq!(
            received[19],
            OsdPayload::Volume {
                pct: 100,
                muted: true
            }
        );
        assert_eq!(
            received[20],
            OsdPayload::Media {
                icon: "󰐊".into(),
                status: "Tocando Agora".into(),
                track: "Artista Faixa".into(),
            }
        );

        drop(lock);
        assert!(!sock_path.exists());
        let _ = fs::remove_dir_all(&dir);
    }
}
