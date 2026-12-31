use gpui::{
    App, Bounds, Context, FocusHandle, FontWeight, KeyDownEvent, Render, ScrollHandle, Window,
    WindowBackgroundAppearance, WindowBounds, WindowDecorations, WindowKind, WindowOptions, div,
    layer_shell::{Anchor, KeyboardInteractivity, Layer, LayerShellOptions},
    point,
    prelude::*,
    px, size,
};
use gpui_platform::application;
use okami_theme::AppId;
use okami_ui::UiPalette;
use std::fs;
use std::io::{self, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

fn store(path: &Path, body: &str) -> io::Result<()> {
    let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
    let mut f = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&tmp)?;
    let result = (|| {
        f.write_all(body.as_bytes())?;
        f.sync_all()?;
        fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}
fn context() -> String {
    let args: Vec<_> = std::env::args().collect();
    let custom = args
        .windows(2)
        .find(|a| a[0] == "--note")
        .map(|a| a[1].clone());
    custom
        .or_else(|| {
            let output = Command::new("hyprctl")
                .args(["-j", "activewindow"])
                .output()
                .ok()?;
            let data: serde_json::Value = serde_json::from_slice(&output.stdout).ok()?;
            Some(format!(
                "{} · {}",
                data["class"].as_str()?,
                data["workspace"]["name"].as_str()?
            ))
        })
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Geral".into())
}
fn filename(name: &str) -> String {
    let mut key = String::new();
    for b in name.bytes().take(76) {
        if b.is_ascii_alphanumeric() || b == b'-' {
            key.push(b as char)
        } else {
            key.push_str(&format!("_{b:02x}"))
        }
    }
    if name.len() > 76 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        name.hash(&mut h);
        key.push_str(&format!("-{:016x}", h.finish()));
    }
    format!("{key}.md")
}
fn migrate(source: &Path, target: &Path) -> io::Result<()> {
    fs::create_dir_all(target)?;
    let marker = target.join(".imported-v1");
    if marker.exists() || !source.is_dir() {
        return Ok(());
    }
    for item in fs::read_dir(source)? {
        let item = item?;
        if !item.file_type()?.is_file() {
            continue;
        }
        let path = item.path();
        if !matches!(
            path.extension().and_then(|e| e.to_str()),
            Some("md" | "pin" | "cursor" | "name")
        ) {
            continue;
        }
        let dest = target.join(item.file_name());
        if !dest.exists() {
            store(&dest, &fs::read_to_string(path)?)?;
        }
    }
    store(&marker, "1")
}
const MARKS: [(&str, &str); 4] = [
    ("**", "**"),
    ("_", "_"),
    ("<mark>", "</mark>"),
    ("<span style=\"color:#db485c\">", "</span>"),
];
fn formatted(body: String) -> gpui::StyledText {
    let mut spans = vec![];
    let mut pos = 0;
    while pos < body.len() {
        let mut found = false;
        for (i, (a, b)) in MARKS.iter().enumerate() {
            if !body[pos..].starts_with(a) {
                continue;
            }
            let start = pos + a.len();
            if let Some(n) = body[start..].find(b) {
                let mut h = gpui::HighlightStyle::default();
                match i {
                    0 => h.font_weight = Some(FontWeight::BOLD),
                    1 => h.font_style = Some(gpui::FontStyle::Italic),
                    2 => {
                        h.background_color = Some(gpui::rgb(0xffda68).into());
                        h.color = Some(gpui::rgb(0x161311).into())
                    }
                    _ => h.color = Some(gpui::rgb(0xdb485c).into()),
                }
                if n > 0 {
                    spans.push((start..start + n, h));
                }
                pos = start + n + b.len();
                found = true;
                break;
            }
        }
        if !found {
            pos += body[pos..].chars().next().unwrap().len_utf8();
        }
    }
    gpui::StyledText::new(body).with_highlights(spans)
}
struct Notes {
    sidebar: bool,
    settings: bool,
    creating: Option<String>,
    ruled: bool,
    serif: bool,
    focus: FocusHandle,
    dir: PathBuf,
    names: Vec<String>,
    index: usize,
    body: String,
    pos: usize,
    error: String,
    scroll: ScrollHandle,
    search: Option<String>,
    undo: Vec<(String, usize)>,
    pinned: bool,
}
impl Notes {
    fn path(&self) -> PathBuf {
        self.dir.join(filename(&self.names[self.index]))
    }
    fn load(&mut self) -> io::Result<()> {
        let path = self.path();
        self.body = match fs::read_to_string(&path) {
            Ok(t) => t,
            Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
            Err(e) => return Err(e),
        };
        self.pinned = path.with_extension("pin").exists();
        self.undo.clear();
        self.scroll.set_offset(point(px(0.), px(0.)));
        self.pos = fs::read_to_string(path.with_extension("cursor"))
            .ok()
            .and_then(|s| s.parse().ok())
            .filter(|&i| self.body.is_char_boundary(i))
            .unwrap_or(self.body.len());
        Ok(())
    }
    fn select(&mut self, i: usize) {
        if !self.error.is_empty() {
            return;
        }
        let old = self.index;
        self.index = i;
        if let Err(e) = self.load() {
            self.index = old;
            self.error = e.to_string();
        }
    }
    fn trash(&mut self) {
        if !self.error.is_empty() {
            return;
        }
        let path = self.path();
        if !path.is_file() {
            return;
        }
        if !Command::new("gio")
            .arg("trash")
            .arg(&path)
            .status()
            .is_ok_and(|s| s.success())
        {
            self.error = "Não foi possível mover à lixeira".into();
            return;
        }
        for ext in ["name", "pin", "cursor"] {
            let _ = fs::remove_file(path.with_extension(ext));
        }
        self.names.remove(self.index);
        if self.names.is_empty() {
            self.names.push("Geral".into());
        }
        self.index = 0;
        self.body.clear();
        self.pos = 0;
        self.select(0);
    }
    fn mark(&mut self, i: usize) {
        let (a, b) = MARKS[i];
        let start = self.body[..self.pos]
            .char_indices()
            .rev()
            .find(|(_, c)| c.is_whitespace())
            .map_or(0, |(i, c)| i + c.len_utf8());
        let end = self.pos
            + self.body[self.pos..]
                .find(char::is_whitespace)
                .unwrap_or(self.body.len() - self.pos);
        if self.undo.len() >= 50 {
            self.undo.remove(0);
        }
        self.undo.push((self.body.clone(), self.pos));
        self.body.insert_str(end, b);
        self.body.insert_str(start, a);
        self.pos = end + a.len() + if start == end { 0 } else { b.len() };
        self.error = store(&self.path(), &self.body)
            .and_then(|_| store(&self.path().with_extension("name"), &self.names[self.index]))
            .err()
            .map(|e| e.to_string())
            .unwrap_or_default();
    }
    fn key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let k = e.keystroke.key.as_str();
        let ctrl = e.keystroke.modifiers.control;
        if let Some(title) = &mut self.creating {
            match k {
                "escape" => self.creating = None,
                "backspace" => {
                    title.pop();
                }
                "enter" => {
                    let name = title.trim().to_string();
                    if !name.is_empty() {
                        let path = self.dir.join(filename(&name));
                        if let Some(idx) = self.names.iter().position(|n| n == &name) {
                            self.select(idx);
                        } else if !path.exists()
                            && store(&path, "")
                                .and_then(|_| store(&path.with_extension("name"), &name))
                                .is_ok()
                        {
                            self.names.push(name);
                            self.select(self.names.len() - 1);
                        }
                        self.creating = None;
                        self.sidebar = false;
                    }
                }
                _ => {
                    if let Some(t) = &e.keystroke.key_char {
                        title.push_str(t)
                    }
                }
            }
            cx.notify();
            return;
        }
        if self.search.is_none() {
            match k {
                "escape" if self.settings || self.sidebar => {
                    self.settings = false;
                    self.sidebar = false;
                    cx.notify();
                    return;
                }
                "tab" if ctrl => {
                    self.sidebar = !self.sidebar;
                    cx.notify();
                    return;
                }
                "n" | "e" if ctrl => {
                    self.creating = Some(String::new());
                    cx.notify();
                    return;
                }
                "w" if ctrl => {
                    self.trash();
                    cx.notify();
                    return;
                }
                "delete" if self.sidebar => {
                    self.trash();
                    cx.notify();
                    return;
                }
                "up" | "down" if self.sidebar => {
                    let len = self.names.len();
                    self.select((self.index + if k == "up" { len - 1 } else { 1 }) % len);
                    cx.notify();
                    return;
                }
                "b" | "i" if ctrl => {
                    self.mark(usize::from(k == "i"));
                    cx.notify();
                    return;
                }
                _ => {}
            }
        }
        if let Some(query) = &mut self.search {
            match k {
                "escape" => self.search = None,
                "backspace" => {
                    query.pop();
                }
                "enter" => {
                    let q = query.to_lowercase();
                    for step in 1..=self.names.len() {
                        let i = (self.index + step) % self.names.len();
                        let path = self.dir.join(filename(&self.names[i]));
                        if self.names[i].to_lowercase().contains(&q)
                            || fs::read_to_string(path)
                                .unwrap_or_default()
                                .to_lowercase()
                                .contains(&q)
                        {
                            let old = self.index;
                            self.index = i;
                            if let Err(e) = self.load() {
                                self.index = old;
                                self.error = e.to_string();
                            }
                            break;
                        }
                    }
                    self.search = None;
                }
                _ => {
                    if let Some(t) = &e.keystroke.key_char {
                        query.push_str(t)
                    }
                }
            }
            cx.notify();
            return;
        }
        if ctrl && k == "f" && self.error.is_empty() {
            self.search = Some(String::new());
            cx.notify();
            return;
        }
        if ctrl && k == "p" {
            let path = self.path().with_extension("pin");
            let result = if self.pinned {
                fs::remove_file(path)
            } else {
                store(&path, &self.names[self.index])
            };
            if result.is_ok() {
                self.pinned = !self.pinned;
            }
            cx.notify();
            return;
        }
        let before = self.body[..self.pos]
            .char_indices()
            .next_back()
            .map_or(0, |(i, _)| i);
        let after = self.pos
            + self.body[self.pos..]
                .chars()
                .next()
                .map_or(0, char::len_utf8);
        let mut insert = String::new();
        let previous_pos = self.pos;
        let old = if matches!(k, "backspace" | "delete" | "enter" | "space")
            || ctrl && matches!(k, "v" | "l")
            || (!ctrl && e.keystroke.key_char.is_some())
        {
            Some(self.body.clone())
        } else {
            None
        };
        match k {
            "z" if ctrl => {
                if let Some((body, pos)) = self.undo.pop() {
                    self.body = body;
                    self.pos = pos;
                } else {
                    return;
                }
            }
            "escape" if self.error.is_empty() => {
                w.remove_window();
                return;
            }
            "tab" if self.error.is_empty() => {
                let prev = self.index;
                self.index = (prev + 1) % self.names.len();
                if let Err(e) = self.load() {
                    self.index = prev;
                    self.error = e.to_string();
                }
                cx.notify();
                return;
            }
            "left" => self.pos = before,
            "right" => self.pos = after,
            "home" => self.pos = self.body[..self.pos].rfind('\n').map_or(0, |i| i + 1),
            "end" => {
                self.pos += self.body[self.pos..]
                    .find('\n')
                    .unwrap_or(self.body.len() - self.pos)
            }
            "up" | "down" => {
                let start = self.body[..self.pos].rfind('\n').map_or(0, |i| i + 1);
                let col = self.body[start..self.pos].chars().count();
                let next = if k == "up" {
                    if start == 0 {
                        return;
                    }
                    self.body[..start - 1].rfind('\n').map_or(0, |i| i + 1)
                } else {
                    let Some(end) = self.body[self.pos..].find('\n') else {
                        return;
                    };
                    self.pos + end + 1
                };
                self.pos = next
                    + self.body[next..]
                        .chars()
                        .take_while(|c| *c != '\n')
                        .take(col)
                        .map(char::len_utf8)
                        .sum::<usize>();
            }
            "backspace" => {
                self.body.replace_range(before..self.pos, "");
                self.pos = before
            }
            "delete" => self.body.replace_range(self.pos..after, ""),
            "enter" => insert.push('\n'),
            "space" => insert.push(' '),
            "v" if ctrl => {
                insert = cx
                    .read_from_clipboard()
                    .and_then(|c| c.text())
                    .unwrap_or_default()
            }
            "c" if ctrl => {
                cx.write_to_clipboard(gpui::ClipboardItem::new_string(self.body.clone()));
                return;
            }
            "l" if ctrl => insert.push_str("- [ ] "),
            "s" if ctrl => {}
            _ if !ctrl && !e.keystroke.modifiers.alt && !e.keystroke.modifiers.platform => {
                if let Some(t) = &e.keystroke.key_char {
                    insert.push_str(t)
                } else {
                    return;
                }
            }
            _ => return,
        }
        self.body.insert_str(self.pos, &insert);
        self.pos += insert.len();
        if let Some(old) = old.filter(|s| *s != self.body) {
            if self.undo.len() >= 50 {
                self.undo.remove(0);
            }
            self.undo.push((old, previous_pos));
        }
        if !matches!(k, "left" | "right" | "home" | "end" | "up" | "down") {
            self.error = store(&self.path(), &self.body)
                .err()
                .map(|e| e.to_string())
                .unwrap_or_default();
            if self.error.is_empty() {
                let _ = store(&self.path().with_extension("name"), &self.names[self.index]);
            }
        }
        let _ = store(&self.path().with_extension("cursor"), &self.pos.to_string());
        cx.notify();
    }
}
impl Render for Notes {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = UiPalette::for_app(AppId::Fumi);
        let mut body = self.body.clone();
        body.insert(self.pos, '│');
        div()
            .size_full()
            .rounded(px(15.))
            .bg(okami_ui::with_alpha(p.bg, 0.94))
            .p_4()
            .flex()
            .flex_col()
            .gap_3()
            .font_family(p.font_family)
            .text_color(p.text)
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .child(
                div()
                    .font_weight(FontWeight::BOLD)
                    .text_color(p.accent)
                    .child(format!(
                        "FUMI  {}  /  {}",
                        if self.pinned { "★" } else { "" },
                        self.names[self.index]
                    )),
            )
            .child({
                let mut bar = div().flex().items_center().gap_1();
                for (i, label) in ["☰", "+", "B", "𝑰", "Realce", "Cor", "⚙"]
                    .into_iter()
                    .enumerate()
                {
                    bar = bar.child(
                        div()
                            .id(("tool", i))
                            .px_2()
                            .py_1()
                            .rounded_md()
                            .cursor_pointer()
                            .hover(move |d| d.bg(p.hover))
                            .child(label)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                match i {
                                    0 => this.sidebar = !this.sidebar,
                                    1 => this.creating = Some(String::new()),
                                    6 => this.settings = !this.settings,
                                    _ => this.mark(i - 2),
                                }
                                cx.notify();
                            })),
                    );
                }
                bar
            })
            .when(self.settings, |d| {
                d.child(
                    div().flex().gap_3().text_size(px(13.)).children(
                        ["Serifada", "Pauta"]
                            .into_iter()
                            .enumerate()
                            .map(|(i, label)| {
                                let active = if i == 0 { self.serif } else { self.ruled };
                                div()
                                    .id(("option", i))
                                    .cursor_pointer()
                                    .child(format!("{} {}", if active { "●" } else { "○" }, label))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if i == 0 {
                                            this.serif = !this.serif
                                        } else {
                                            this.ruled = !this.ruled
                                        }
                                        let _ = store(
                                            &this.dir.join(".settings"),
                                            &format!(
                                                "{} {}",
                                                if this.serif { "serif" } else { "" },
                                                if this.ruled { "ruled" } else { "" }
                                            ),
                                        );
                                        cx.notify();
                                    }))
                            }),
                    ),
                )
                .child(
                    div().text_size(px(11.)).child(
                        "Ctrl+Tab  Notas   Ctrl+N  Criar   Ctrl+W  Lixeira   Ctrl+F  Buscar",
                    ),
                )
            })
            .when_some(self.creating.as_ref(), |d, q| {
                d.child(format!("Título  /  {q}│"))
            })
            .when_some(self.search.as_ref(), |d, q| {
                d.child(format!("Busca  /  {q}│"))
            })
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .gap_2()
                    .when(self.sidebar, |d| {
                        d.child(
                            div()
                                .id("notes")
                                .overflow_y_scroll()
                                .w(px(142.))
                                .text_size(px(13.))
                                .children(self.names.iter().enumerate().map(|(i, name)| {
                                    div()
                                        .id(("note", i))
                                        .cursor_pointer()
                                        .py_2()
                                        .text_color(if i == self.index {
                                            p.accent
                                        } else {
                                            p.text_muted
                                        })
                                        .child(name.clone())
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.select(i);
                                            cx.notify();
                                        }))
                                })),
                        )
                    })
                    .child(
                        div()
                            .id("editor")
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .overflow_y_scroll()
                            .track_scroll(&self.scroll)
                            .font_family(if self.serif {
                                "DejaVu Serif"
                            } else {
                                p.font_family
                            })
                            .text_size(okami_ui::typeface::text_px(15.))
                            .children(body.split('\n').map(|line| {
                                div()
                                    .min_h(px(24.))
                                    .when(self.ruled, |d| {
                                        d.border_b_1().border_color(p.border_subtle)
                                    })
                                    .child(formatted(line.to_string()))
                            })),
                    ),
            )
            .child(
                div()
                    .text_size(okami_ui::typeface::text_px(12.))
                    .text_color(if self.error.is_empty() {
                        p.text_muted
                    } else {
                        p.danger
                    })
                    .child(if self.error.is_empty() {
                        "Markdown   ·   Salvamento automático".to_string()
                    } else {
                        format!(
                            "Erro: {} · Ctrl+S para tentar novamente",
                            self.error.clone()
                        )
                    }),
            )
    }
}
fn pid_file_path() -> PathBuf {
    okami_core::instance::runtime_pid_file("fumi")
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
    if okami_core::instance::stop_previous_for(pid, "fumi") {
        let _ = fs::remove_file(&path);
        return toggle;
    }
    let _ = fs::remove_file(&path);
    false
}

pub fn run() {
    if !std::env::args().any(|a| a == "--migrate") && handle_existing_instance(!std::env::args().any(|a|a=="--settings")) {
        return;
    }
    let dir = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").expect("HOME")).join(".local/share")
        })
        .join("okami/fumi");
    let source = dir;
    let dir = Command::new("xdg-user-dir")
        .arg("DOCUMENTS")
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| PathBuf::from(String::from_utf8_lossy(&o.stdout).trim()))
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap()).join("Documents"))
        .join("Fumi");
    if let Err(e) = migrate(&source, &dir) {
        eprintln!("{e}");
        return;
    }
    if std::env::args().any(|a| a == "--migrate") {
        return;
    }
    let prefs = fs::read_to_string(dir.join(".settings")).unwrap_or_default();
    let _guard = PidGuard::acquire();
    let mut names = vec![context(), "Geral".into()];
    names.dedup();
    let mut extra = Vec::new();
    for entry in fs::read_dir(&dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("name") {
            continue;
        }
        if let Ok(label) = fs::read_to_string(&path) {
            if !names.contains(&label) && dir.join(filename(&label)).with_extension("name") == path
            {
                extra.push((!path.with_extension("pin").exists(), label));
            }
        }
    }
    extra.sort();
    names.extend(extra.into_iter().map(|(_, n)| n));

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
                size(px(490.0), px(480.0)),
            ))),
            window_background: WindowBackgroundAppearance::Transparent,
            window_decorations: Some(WindowDecorations::Client),
            kind: WindowKind::LayerShell(LayerShellOptions {
                namespace: "fumi".into(),
                layer: Layer::Overlay,
                anchor: Anchor::BOTTOM | Anchor::RIGHT,
                exclusive_zone: Some(px(0.0)),
                exclusive_edge: None,
                margin: Some((px(8.0), px(10.0), px(22.0), px(0.0))),
                keyboard_interactivity: KeyboardInteractivity::Exclusive,
            }),
            app_id: Some("fumi".into()),
            titlebar: None,
            focus: true,
            show: true,
            ..Default::default()
        };

        cx.open_window(opts, move |window, cx| {
            window.set_window_title("fumi");
            cx.activate(true);
            cx.new(|cx| {
                let focus = cx.focus_handle();
                focus.focus(window, cx);
                let mut n = Notes {
                    focus,
                    dir,
                    names,
                    index: 0,
                    body: String::new(),
                    pos: 0,
                    error: String::new(),
                    scroll: ScrollHandle::new(),
                    search: None,
                    undo: vec![],
                    pinned: false,
                    sidebar: false,
                    settings: std::env::args().any(|a| a == "--settings"),
                    creating: None,
                    ruled: prefs.contains("ruled"),
                    serif: prefs.contains("serif"),
                };
                if let Err(e) = n.load() {
                    eprintln!("{e}");
                    cx.quit();
                }
                n
            })
        })
        .detach_and_log_err(cx);
    });
}

#[test]
fn note_paths_stay_local() {
    assert!(!filename("../a").contains('/'));
    assert_ne!(filename("a/b"), filename("a_b"));
}
#[test]
fn save_replaces_unicode_note() {
    let path = std::env::temp_dir().join(format!("okami-test-{}.md", std::process::id()));
    store(&path, "a").unwrap();
    store(&path, "ação 🐺").unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), "ação 🐺");
    fs::remove_file(path).unwrap();
}

#[test]
fn import_keeps_existing_notes_and_runs_once() {
    let root = std::env::temp_dir().join(format!("fumi-import-{}",std::process::id()));
    fs::create_dir(&root).unwrap();
    let dest=root.join("Fumi");
    fs::create_dir(&dest).unwrap();
    fs::write(root.join("a.md"),"antiga").unwrap();
    fs::write(dest.join("a.md"),"nova").unwrap();
    fs::write(root.join("b.md"),"文 · coração").unwrap();
    migrate(&root,&dest).unwrap();
    assert_eq!(fs::read_to_string(dest.join("a.md")).unwrap(),"nova");
    assert_eq!(fs::read_to_string(dest.join("b.md")).unwrap(),"文 · coração");
    fs::remove_file(dest.join("b.md")).unwrap();
    migrate(&root,&dest).unwrap();
    assert!(!dest.join("b.md").exists());
    fs::remove_dir_all(root).unwrap();
}
