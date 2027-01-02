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
use unicode_segmentation::UnicodeSegmentation;

fn store(path: &Path, body: &str) -> io::Result<()> {
    publish(path, body, true)
}

fn publish(path: &Path, body: &str, replace: bool) -> io::Result<()> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let tmp = path.with_file_name(format!(".fumi-{}-{}.tmp", std::process::id(), SEQ.fetch_add(1, Ordering::Relaxed)));
    let mut f = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&tmp)?;
    let result = (|| {
        f.write_all(body.as_bytes())?;
        f.sync_all()?;
        if replace {
            fs::rename(&tmp, path)?;
        } else {
            // Publish a complete import without replacing a concurrently created note.
            fs::hard_link(&tmp, path)?;
            fs::remove_file(&tmp)?;
        }
        fs::File::open(path.parent().unwrap_or(Path::new(".")))?.sync_all()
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
            let raw = okami_core::wm::default_backend()
                .query_json("activewindow")
                .ok()?;
            let data: serde_json::Value = serde_json::from_str(&raw).ok()?;
            Some(format!(
                "{} · {}",
                data["class"].as_str()?,
                data["workspace"]["name"].as_str()?
            ))
        })
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Geral".into())
}
#[path = "note_files.rs"]
mod note_files;
use note_files::filename;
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
            match publish(&dest, &fs::read_to_string(path)?, false) {
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                result => result?,
            }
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
fn formatted(body: String, p: &UiPalette) -> gpui::StyledText {
    let mut spans = vec![];
    let trimmed = body.trim_start();
    if trimmed.starts_with("# ") || trimmed.starts_with("## ") || trimmed.starts_with("### ") {
        spans.push((
            0..body.len(),
            gpui::HighlightStyle {
                font_weight: Some(FontWeight::BOLD),
                color: Some(p.accent.into()),
                ..Default::default()
            },
        ));
        return gpui::StyledText::new(body).with_highlights(spans);
    }
    if trimmed.starts_with("> ") {
        spans.push((
            0..body.len(),
            gpui::HighlightStyle {
                font_style: Some(gpui::FontStyle::Italic),
                color: Some(p.text_muted.into()),
                ..Default::default()
            },
        ));
        return gpui::StyledText::new(body).with_highlights(spans);
    }
    if trimmed.starts_with("- [x] ") || trimmed.starts_with("- [X] ") {
        spans.push((
            0..body.len(),
            gpui::HighlightStyle {
                color: Some(p.text_muted.into()),
                ..Default::default()
            },
        ));
        return gpui::StyledText::new(body).with_highlights(spans);
    }
    let mut pos = 0;
    while pos < body.len() {
        if body[pos..].starts_with('`') {
            let start = pos + 1;
            if let Some(n) = body[start..].find('`') {
                if n > 0 {
                    spans.push((
                        start..start + n,
                        gpui::HighlightStyle {
                            background_color: Some(p.surface.into()),
                            color: Some(p.accent.into()),
                            ..Default::default()
                        },
                    ));
                }
                pos = start + n + 1;
                continue;
            }
        }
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
            pos += body[pos..].chars().next().map_or(1, char::len_utf8);
        }
    }
    gpui::StyledText::new(body).with_highlights(spans)
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct TrashedNote {
    name: String,
    body: String,
    pos: usize,
    pinned: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EditKind {
    None,
    Insert,
    Delete,
    Other,
}

fn clamp_char_boundary(s: &str, pos: usize) -> usize {
    let mut p = pos.min(s.len());
    while p > 0 && !s.is_char_boundary(p) {
        p -= 1;
    }
    p
}

fn apply_mark(
    body: &mut String,
    pos: usize,
    anchor: Option<usize>,
    open: &str,
    close: &str,
) -> (usize, Option<usize>) {
    let (start, end, had_sel) = if let Some(r) = selection(anchor, pos) {
        (r.start, r.end, true)
    } else {
        let s = body[..pos]
            .char_indices()
            .rev()
            .find(|(_, c)| c.is_whitespace())
            .map_or(0, |(i, c)| i + c.len_utf8());
        let e = pos
            + body[pos..]
                .find(char::is_whitespace)
                .unwrap_or(body.len() - pos);
        (s, e, false)
    };

    // Toggle off if selection itself is wrapped by open..close
    let slice = &body[start..end];
    if slice.len() >= open.len() + close.len()
        && slice.starts_with(open)
        && slice.ends_with(close)
    {
        let inner = slice[open.len()..slice.len() - close.len()].to_string();
        let inner_len = inner.len();
        body.replace_range(start..end, &inner);
        return if had_sel {
            (start + inner_len, Some(start))
        } else {
            (start + inner_len, None)
        };
    }

    // Toggle off if immediately surrounded by open and close
    if start >= open.len()
        && end + close.len() <= body.len()
        && &body[start - open.len()..start] == open
        && &body[end..end + close.len()] == close
    {
        body.replace_range(end..end + close.len(), "");
        body.replace_range(start - open.len()..start, "");
        let new_start = start - open.len();
        let new_end = end - open.len();
        return if had_sel {
            (new_end, Some(new_start))
        } else {
            (new_end, None)
        };
    }

    body.insert_str(end, close);
    body.insert_str(start, open);
    if had_sel {
        (end + open.len() + close.len(), Some(start))
    } else {
        let new_pos = end + open.len() + if start == end { 0 } else { close.len() };
        (new_pos, None)
    }
}

fn enter_checklist(body: &mut String, pos: usize) -> Option<usize> {
    let line_start = body[..pos].rfind('\n').map_or(0, |i| i + 1);
    let line_end = body[pos..].find('\n').map_or(body.len(), |i| pos + i);
    let line = &body[line_start..line_end];
    let prefix = if line.starts_with("- [ ] ") || line.starts_with("- [x] ") || line.starts_with("- [X] ") {
        6
    } else {
        return None;
    };
    if line[prefix..].trim().is_empty() && pos == line_end {
        body.replace_range(line_start..line_end, "");
        Some(line_start)
    } else {
        let ins = "\n- [ ] ";
        body.insert_str(pos, ins);
        Some(pos + ins.len())
    }
}

fn toggle_checklist_at(body: &mut String, pos: usize) -> Option<usize> {
    let line_start = body[..pos].rfind('\n').map_or(0, |i| i + 1);
    let rest = &body[line_start..];
    if rest.starts_with("- [ ] ") {
        body.replace_range(line_start..line_start + 6, "- [x] ");
        Some(pos)
    } else if rest.starts_with("- [x] ") || rest.starts_with("- [X] ") {
        body.replace_range(line_start..line_start + 6, "- [ ] ");
        Some(pos)
    } else {
        None
    }
}

fn local_timestamp_stamp() -> String {
    Command::new("date")
        .arg("+[%H:%M] ")
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim_end_matches('\n').to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "[--:--] ".into())
}

fn rename_note_files(dir: &Path, old_name: &str, new_name: &str) -> io::Result<()> {
    let old_md = dir.join(filename(old_name));
    let new_md = dir.join(filename(new_name));
    if new_name.trim().is_empty() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "Nome vazio"));
    }
    if old_md != new_md && new_md.exists() {
        return Err(io::Error::new(io::ErrorKind::AlreadyExists, "Já existe uma nota com esse nome"));
    }
    if old_md.is_file() && old_md != new_md {
        fs::rename(&old_md, &new_md)?;
    }
    store(&new_md.with_extension("name"), new_name)?;
    if old_md != new_md {
        let _ = fs::remove_file(old_md.with_extension("name"));
        for ext in ["pin", "cursor"] {
            let src = old_md.with_extension(ext);
            let dst = new_md.with_extension(ext);
            if src.is_file() {
                let _ = fs::rename(src, dst);
            }
        }
    }
    Ok(())
}

#[path = "autosave.rs"]
mod autosave;

struct Notes {
    writer: autosave::Writer,
    pending: Option<gpui::Task<()>>,
    dirty: bool,
    popup_size: okami_ui::PopupSize,
    sidebar: bool,
    settings: bool,
    creating: Option<String>,
    renaming: Option<String>,
    ruled: bool,
    serif: bool,
    focus: FocusHandle,
    dir: PathBuf,
    names: Vec<String>,
    index: usize,
    body: String,
    pos: usize,
    anchor: Option<usize>,
    error: String,
    scroll: ScrollHandle,
    search: Option<String>,
    undo: Vec<(String, usize)>,
    redo: Vec<(String, usize)>,
    last_edit_at: Option<std::time::Instant>,
    last_edit_kind: EditKind,
    trashed_stack: Vec<TrashedNote>,
    pinned: bool,
}
impl Notes {
    fn snapshot(&self) -> autosave::Snapshot {
        autosave::Snapshot {
            path: self.path(),
            content: self.dirty.then(|| (self.names[self.index].clone(), self.body.clone())),
            cursor: self.pos,
        }
    }

    fn flush(&mut self) -> bool {
        if self.pending.is_none() && !self.dirty { return self.error.is_empty(); }
        let generation = self.writer.advance();
        self.pending = None;
        match self.writer.save(generation, self.snapshot()) {
            Ok(()) => {
                self.dirty = false;
                self.error.clear();
                true
            }
            Err(e) => {
                self.error = e.to_string();
                false
            }
        }
    }

    fn schedule(&mut self, cx: &mut Context<Self>) {
        let writer = self.writer.clone();
        let generation = writer.advance();
        self.pending = Some(cx.spawn(async move |this, cx| {
            smol::Timer::after(std::time::Duration::from_millis(350)).await;
            let Ok(snapshot) = this.update(cx, |note, _| note.snapshot()) else { return };
            let result = smol::unblock(move || writer.save(generation, snapshot)).await;
            let _ = this.update(cx, |note, cx| {
                if note.writer.current(generation) {
                    note.pending = None;
                    match result {
                        Ok(()) => { note.dirty = false; note.error.clear(); }
                        Err(e) => note.error = e.to_string(),
                    }
                    cx.notify();
                }
            });
        }));
    }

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
        self.redo.clear();
        self.last_edit_at = None;
        self.last_edit_kind = EditKind::None;
        self.anchor = None;
        self.scroll.set_offset(point(px(0.), px(0.)));
        self.pos = fs::read_to_string(path.with_extension("cursor"))
            .ok()
            .and_then(|s| s.parse().ok())
            .filter(|&i| self.body.is_char_boundary(i))
            .unwrap_or(self.body.len());
        Ok(())
    }
    fn select(&mut self, i: usize) {
        if !self.flush() {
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
        if !self.flush() {
            return;
        }
        let path = self.path();
        // An explicit --note can open a blank draft next to existing notes.
        // Discard only a truly absent, untouched draft, never a failed read.
        if matches!(path.try_exists(), Ok(false)) && self.body.is_empty() {
            if self.names.len() > 1 {
                self.names.remove(self.index);
                self.index = 0;
                self.select(0);
            }
            return;
        }
        if !path.is_file() {
            self.error = "Não foi possível acessar a nota".into();
            return;
        }
        let trashed_name = self.names[self.index].clone();
        let trashed_body = self.body.clone();
        let trashed_pos = self.pos;
        let trashed_pinned = self.pinned;
        let moved=note_files::trash(&path);
        okami_core::diagnostics::record(okami_core::diagnostics::Event::NoteTrash,(!moved).then_some(-1));
        if !moved {
            self.error = "Não foi possível mover à lixeira".into();
            return;
        }
        if self.trashed_stack.len() >= 5 {
            self.trashed_stack.remove(0);
        }
        self.trashed_stack.push(TrashedNote {
            name: trashed_name,
            body: trashed_body,
            pos: trashed_pos,
            pinned: trashed_pinned,
        });
        self.names.remove(self.index);
        if self.names.is_empty() {
            self.names.push(context());
        }
        self.index = 0;
        self.body.clear();
        self.pos = 0;
        self.select(0);
    }
    fn open_current_md(&mut self) {
        if !self.flush() {
            return;
        }
        let path = self.path();
        if !path.is_file() {
            if store(&path, &self.body).is_err()
                || store(&path.with_extension("name"), &self.names[self.index]).is_err()
            {
                self.error = "Não foi possível gravar a nota antes de abrir".into();
                return;
            }
        }
        let mut cmd = Command::new("xdg-open");
        cmd.arg(&path)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        if let Err(e) = cmd.spawn() {
            self.error = format!("Falha ao abrir .md: {e}");
        }
    }
    fn ensure_cursor_visible(&self) {
        let line_idx = self.body[..self.pos.min(self.body.len())]
            .bytes()
            .filter(|&b| b == b'\n')
            .count();
        let cursor_y = (line_idx as f32) * 24.0;
        let cur_offset = self.scroll.offset();
        let view_top = (-cur_offset.y).max(px(0.));
        let view_h = px(260.);
        if px(cursor_y) < view_top {
            self.scroll.set_offset(point(px(0.), px(-cursor_y)));
        } else if px(cursor_y + 24.0) > view_top + view_h {
            let target = (cursor_y + 24.0 - 260.0).max(0.0);
            self.scroll.set_offset(point(px(0.), px(-target)));
        }
    }
    fn record_undo(&mut self, old: String, prev_pos: usize, kind: EditKind, force_break: bool) {
        let now = std::time::Instant::now();
        let same_burst = !force_break
            && kind == self.last_edit_kind
            && matches!(kind, EditKind::Insert | EditKind::Delete)
            && self
                .last_edit_at
                .is_some_and(|t| now.duration_since(t) < std::time::Duration::from_millis(500));
        self.last_edit_at = Some(now);
        self.last_edit_kind = kind;
        self.redo.clear();
        if !same_burst {
            if self.undo.len() >= 50 {
                self.undo.remove(0);
            }
            self.undo.push((old, prev_pos));
        }
    }
    fn mark(&mut self, i: usize, cx: &mut Context<Self>) {
        let (a, b) = MARKS[i];
        let old = self.body.clone();
        let prev_pos = self.pos;
        let (new_pos, new_anchor) = apply_mark(&mut self.body, self.pos, self.anchor, a, b);
        self.pos = new_pos;
        self.anchor = new_anchor;
        if old != self.body {
            self.record_undo(old, prev_pos, EditKind::Other, true);
            self.dirty = true;
            self.schedule(cx);
        }
    }
    fn key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let k = e.keystroke.key.as_str();
        let ctrl = e.keystroke.modifiers.control;
        if (k == "enter" && (self.creating.is_some() || self.renaming.is_some() || self.search.is_some())
            || ctrl && k == "p") && !self.flush() {
            cx.notify();
            return;
        }
        if let Some(title) = &mut self.renaming {
            match k {
                "escape" => self.renaming = None,
                "backspace" => {
                    let len = title.len();
                    okami_core::text_edit::backspace_grapheme(title, len);
                }
                "enter" => {
                    let new_name = title.trim().to_string();
                    let old_name = self.names[self.index].clone();
                    if !new_name.is_empty() && new_name != old_name {
                        match rename_note_files(&self.dir, &old_name, &new_name) {
                            Ok(()) => {
                                self.names[self.index] = new_name;
                                self.error.clear();
                            }
                            Err(e) => self.error = e.to_string(),
                        }
                    }
                    self.renaming = None;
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
                    self.mark(usize::from(k == "i"), cx);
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
                    let len = query.len();
                    okami_core::text_edit::backspace_grapheme(query, len);
                }
                "enter" => {
                    let q = query.to_lowercase();
                    if !q.is_empty() {
                        // 1. Try next match in current note after cursor
                        let cur_lower = self.body.to_lowercase();
                        let search_from = clamp_char_boundary(&cur_lower, self.pos);
                        let found_here = cur_lower[search_from..]
                            .find(&q)
                            .map(|off| search_from + off)
                            .or_else(|| cur_lower.find(&q));
                        if let Some(start) = found_here {
                            let end = clamp_char_boundary(&self.body, start + q.len());
                            let start = clamp_char_boundary(&self.body, start);
                            self.anchor = Some(start);
                            self.pos = end;
                            self.ensure_cursor_visible();
                            cx.notify();
                            return;
                        }
                        // 2. Otherwise search across other notes
                        for step in 1..=self.names.len() {
                            let i = (self.index + step) % self.names.len();
                            let path = self.dir.join(filename(&self.names[i]));
                            let content = fs::read_to_string(path).unwrap_or_default();
                            if self.names[i].to_lowercase().contains(&q)
                                || content.to_lowercase().contains(&q)
                            {
                                let old = self.index;
                                self.index = i;
                                if let Err(e) = self.load() {
                                    self.index = old;
                                    self.error = e.to_string();
                                } else if let Some(off) = self.body.to_lowercase().find(&q) {
                                    self.anchor = Some(clamp_char_boundary(&self.body, off));
                                    self.pos = clamp_char_boundary(&self.body, off + q.len());
                                    self.ensure_cursor_visible();
                                }
                                break;
                            }
                        }
                    }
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
        if k == "f2" && self.error.is_empty() {
            self.renaming = Some(self.names[self.index].clone());
            cx.notify();
            return;
        }
        if ctrl && k == "f" && self.error.is_empty() {
            self.search = Some(String::new());
            cx.notify();
            return;
        }
        if ctrl && k == "p" {
            if !self.path().is_file() { return; }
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
        if ctrl && k == "a" {
            self.anchor = Some(0);
            self.pos = self.body.len();
            cx.notify();
            return;
        }
        let selected = selection(self.anchor, self.pos);
        if ctrl && matches!(k, "c" | "x") {
            let range = selected.clone().unwrap_or(0..self.body.len());
            cx.write_to_clipboard(gpui::ClipboardItem::new_string(self.body[range].to_owned()));
            if k == "c" || selected.is_none() {
                return;
            }
        }
        let shift = e.keystroke.modifiers.shift;
        let motion = matches!(k, "left" | "right" | "up" | "down" | "home" | "end");
        if motion {
            if shift {
                self.anchor.get_or_insert(self.pos);
            } else {
                self.anchor = None;
            }
        }
        let before = self.body[..self.pos]
            .grapheme_indices(true)
            .next_back()
            .map_or(0, |(i, _)| i);
        let after = self.pos
            + self.body[self.pos..]
                .graphemes(true)
                .next()
                .map_or(0, str::len);
        let mut insert = String::new();
        let previous_pos = self.pos;
        let old = if matches!(k, "backspace" | "delete" | "enter" | "space")
            || ctrl && matches!(k, "v" | "l" | "x" | "d")
            || (!ctrl && e.keystroke.key_char.is_some())
        {
            Some(self.body.clone())
        } else {
            None
        };
        let mut edit_kind = EditKind::Insert;
        let mut force_undo_break = false;
        match k {
            "z" if ctrl && shift => {
                if let Some((body, pos)) = self.redo.pop() {
                    self.undo.push((self.body.clone(), self.pos));
                    self.anchor = None;
                    self.body = body;
                    self.pos = clamp_char_boundary(&self.body, pos);
                    self.last_edit_kind = EditKind::None;
                    self.dirty = true;
                    self.schedule(cx);
                    self.ensure_cursor_visible();
                    cx.notify();
                }
                return;
            }
            "y" if ctrl => {
                if let Some((body, pos)) = self.redo.pop() {
                    self.undo.push((self.body.clone(), self.pos));
                    self.anchor = None;
                    self.body = body;
                    self.pos = clamp_char_boundary(&self.body, pos);
                    self.last_edit_kind = EditKind::None;
                    self.dirty = true;
                    self.schedule(cx);
                    self.ensure_cursor_visible();
                    cx.notify();
                }
                return;
            }
            "z" if ctrl => {
                if let Some((body, pos)) = self.undo.pop() {
                    self.redo.push((self.body.clone(), self.pos));
                    self.anchor = None;
                    self.body = body;
                    self.pos = clamp_char_boundary(&self.body, pos);
                    self.last_edit_kind = EditKind::None;
                    self.dirty = true;
                    self.schedule(cx);
                    self.ensure_cursor_visible();
                    cx.notify();
                } else if let Some(trashed) = self.trashed_stack.pop() {
                    let restore_path = self.dir.join(note_files::filename(&trashed.name));
                    if store(&restore_path, &trashed.body).is_ok() {
                        let _ = store(&restore_path.with_extension("name"), &trashed.name);
                        if trashed.pinned {
                            let _ = store(&restore_path.with_extension("pin"), &trashed.name);
                        }
                        if !self.names.contains(&trashed.name) {
                            self.names.insert(0, trashed.name.clone());
                        }
                        if let Some(i) = self.names.iter().position(|n| n == &trashed.name) {
                            self.index = i;
                        }
                        self.anchor = None;
                        self.body = trashed.body;
                        self.pos = clamp_char_boundary(&self.body, trashed.pos);
                        self.pinned = trashed.pinned;
                        self.dirty = false;
                        self.error.clear();
                        self.ensure_cursor_visible();
                        cx.notify();
                    }
                }
                return;
            }
            "escape" if self.error.is_empty() => {
                if self.flush() { w.remove_window(); } else { cx.notify(); }
                return;
            }
            "tab" if self.error.is_empty() => {
                self.select((self.index + 1) % self.names.len());
                cx.notify();
                return;
            }
            "left" if !shift && selected.is_some() => {
                self.pos = selected.as_ref().map_or(before, |r| r.start)
            }
            "right" if !shift && selected.is_some() => {
                self.pos = selected.as_ref().map_or(after, |r| r.end)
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
                let col = self.body[start..self.pos].graphemes(true).count();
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
                        .graphemes(true)
                        .take_while(|c| *c != "\n")
                        .take(col)
                        .map(str::len)
                        .sum::<usize>();
            }
            "delete" | "backspace" if selected.is_some() => {
                edit_kind = EditKind::Delete;
                force_undo_break = true;
            }
            "x" if ctrl => {
                edit_kind = EditKind::Delete;
                force_undo_break = true;
            }
            "backspace" => {
                edit_kind = EditKind::Delete;
                self.body.replace_range(before..self.pos, "");
                self.pos = before
            }
            "delete" => {
                edit_kind = EditKind::Delete;
                self.body.replace_range(self.pos..after, "");
            }
            "enter" => {
                force_undo_break = true;
                if selected.is_none() {
                    if let Some(next_pos) = enter_checklist(&mut self.body, self.pos) {
                        self.pos = next_pos;
                    } else {
                        insert.push('\n');
                    }
                } else {
                    insert.push('\n');
                }
            }
            "space" if ctrl => {
                edit_kind = EditKind::Other;
                force_undo_break = true;
                if let Some(next_pos) = toggle_checklist_at(&mut self.body, self.pos) {
                    self.pos = next_pos;
                } else {
                    return;
                }
            }
            "space" => {
                force_undo_break = true;
                insert.push(' ');
            }
            "d" if ctrl => {
                edit_kind = EditKind::Other;
                force_undo_break = true;
                insert.push_str(&local_timestamp_stamp());
            }
            "v" if ctrl => {
                edit_kind = EditKind::Other;
                force_undo_break = true;
                insert = cx
                    .read_from_clipboard()
                    .and_then(|c| c.text())
                    .unwrap_or_default()
            }
            "l" if ctrl => {
                edit_kind = EditKind::Other;
                force_undo_break = true;
                insert.push_str("- [ ] ");
            }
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
        if !motion
            && (!insert.is_empty() || matches!(k, "delete" | "backspace") || ctrl && k == "x")
        {
            if let Some(range) = selected {
                self.pos = range.start;
                self.body.replace_range(range, "");
            }
            self.anchor = None;
        }
        self.body.insert_str(self.pos, &insert);
        self.pos += insert.len();
        if let Some(old) = old.filter(|s| *s != self.body) {
            self.record_undo(old, previous_pos, edit_kind, force_undo_break);
        }
        self.dirty |= !motion;
        self.ensure_cursor_visible();
        if ctrl && k == "s" { self.flush(); } else { self.schedule(cx); }
        cx.notify();
    }
}
impl Render for Notes {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.popup_size.fit(window, cx, (490.,480.), (20.,32.));
        let p = UiPalette::for_app(AppId::Fumi);
        let mut body = self.body.clone();
        let selected = selection(self.anchor, self.pos);
        if selected.is_none() {
            body.insert(self.pos, '│');
        }
        let mut offset = 0;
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
                        if self.path().exists() {
                            self.names[self.index].as_str()
                        } else {
                            "Nova nota"
                        }
                    )),
            )
            .child({
                let mut bar = div().flex().flex_wrap().items_center().gap_1();
                for (i, label) in ["☰", "+", "B", "𝑰", "Realce", "Cor", "⚙", "MD", "Lixeira"]
                    .into_iter()
                    .enumerate()
                {
                    let label = if i == 8 && !self.path().is_file() {
                        if self.names.len() == 1 { continue; }
                        "Descartar"
                    } else { label };
                    bar = bar.child(
                        div()
                            .id(("tool", i)).min_w(px(36.)).min_h(px(36.)).flex().items_center().justify_center()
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
                                    7 => this.open_current_md(),
                                    8 => this.trash(),
                                    _ => this.mark(i - 2, cx),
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
            .when_some(self.renaming.as_ref(), |d, q| {
                d.child(format!("Renomear  /  {q}│"))
            })
            .when_some(self.search.as_ref(), |d, q| {
                d.child(format!("Busca (Enter próx. · Esc)  /  {q}│"))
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
                                .children(
                                    self.names
                                        .iter()
                                        .enumerate()
                                        .filter(|(_, n)| self.dir.join(filename(n)).is_file())
                                        .map(|(i, name)| {
                                            let is_pin = self.dir.join(filename(name)).with_extension("pin").exists();
                                            let label = if is_pin { format!("★ {name}") } else { name.clone() };
                                            div()
                                                .id(("note", i))
                                                .cursor_pointer()
                                                .py_2()
                                                .text_color(if i == self.index {
                                                    p.accent
                                                } else {
                                                    p.text_muted
                                                })
                                                .child(label)
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.select(i);
                                                    cx.notify();
                                                }))
                                        }),
                                ),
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
                            .children(body.split('\n').enumerate().map(|(line_i, line)| {
                                let start = offset;
                                offset += line.len() + 1;
                                let raw_line_end = self
                                    .body
                                    .split('\n')
                                    .take(line_i + 1)
                                    .enumerate()
                                    .map(|(k, l)| l.len() + usize::from(k > 0))
                                    .sum::<usize>();
                                let raw_line_start = self
                                    .body
                                    .split('\n')
                                    .take(line_i)
                                    .map(|l| l.len() + 1)
                                    .sum::<usize>();
                                let highlight = selected
                                    .as_ref()
                                    .map(|r| {
                                        r.start.saturating_sub(start).min(line.len())
                                            ..r.end.saturating_sub(start).min(line.len())
                                    })
                                    .filter(|r| !r.is_empty());
                                div()
                                    .id(("line", line_i))
                                    .min_h(px(24.))
                                    .cursor_text()
                                    .when(self.ruled, |d| {
                                        d.border_b_1().border_color(p.border_subtle)
                                    })
                                    .on_mouse_down(
                                        gpui::MouseButton::Left,
                                        cx.listener(move |this, _, _, cx| {
                                            this.anchor = None;
                                            let target = clamp_char_boundary(&this.body, raw_line_start);
                                            if toggle_checklist_at(&mut this.body, target).is_some() {
                                                this.pos = clamp_char_boundary(&this.body, raw_line_end);
                                                this.dirty = true;
                                                this.schedule(cx);
                                            } else {
                                                this.pos = clamp_char_boundary(&this.body, raw_line_end);
                                            }
                                            cx.notify();
                                        }),
                                    )
                                    .child(if let Some(r) = highlight {
                                        gpui::StyledText::new(line.to_owned()).with_highlights([(
                                            r,
                                            gpui::HighlightStyle {
                                                background_color: Some(p.accent.into()),
                                                color: Some(p.accent_fg.into()),
                                                ..Default::default()
                                            },
                                        )])
                                    } else {
                                        formatted(line.to_string(), &p)
                                    })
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
                        if self.dirty { "Salvando…".to_string() } else { "Markdown   ·   Salvamento automático".to_string() }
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

fn instance_lock(path: &Path) -> io::Result<fs::File> {
    let file = fs::OpenOptions::new().write(true).create(true).truncate(false).mode(0o600).open(path)?;
    file.try_lock().map_err(io::Error::from)?;
    Ok(file)
}

pub fn run() {
    if !std::env::args().any(|a| a == "--migrate")
        && handle_existing_instance(!std::env::args().any(|a| a == "--settings"))
    {
        return;
    }
    // Settings may have just signalled the old instance. Allow its lock to drain.
    let lock_path = pid_file_path().with_extension("lock");
    let mut lock = instance_lock(&lock_path);
    if std::env::args().any(|a| a == "--settings") {
        for _ in 0..25 {
            if !matches!(&lock, Err(e) if e.kind() == io::ErrorKind::WouldBlock) { break; }
            std::thread::sleep(std::time::Duration::from_millis(10));
            lock = instance_lock(&lock_path);
        }
    }
    let _lock = match lock {
        Ok(lock) => lock,
        Err(e) => {
            eprintln!("Fumi: {e}");
            return;
        }
    };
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
    let current = context();
    let mut names = note_files::list(&dir, &current);
    if names.is_empty() || (std::env::args().any(|a| a == "--note") && !names.contains(&current)) {
        names.insert(0, current);
    }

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
                let weak = cx.weak_entity();
                window.on_window_should_close(cx, move |_, cx| {
                    weak.update(cx, |note: &mut Notes, cx| {
                        let ok = note.flush();
                        cx.notify();
                        ok
                    }).unwrap_or(true)
                });
                if let Ok(mut signals) = async_signal::Signals::new([async_signal::Signal::Term]) {
                    cx.spawn_in(window, async move |this, cx| {
                        use smol::stream::StreamExt;
                        while signals.next().await.is_some() {
                            if this.update_in(cx, |note, window, cx| {
                                if note.flush() { window.remove_window(); true }
                                else { cx.notify(); false }
                            }).unwrap_or(true) { break; }
                        }
                    }).detach();
                }
                let mut n = Notes {
                    writer: Default::default(),
                    pending: None,
                    dirty: false,
                    popup_size: Default::default(),
                    focus,
                    dir,
                    names,
                    index: 0,
                    body: String::new(),
                    pos: 0,
                    anchor: None,
                    error: String::new(),
                    scroll: ScrollHandle::new(),
                    search: None,
                    undo: vec![],
                    redo: vec![],
                    last_edit_at: None,
                    last_edit_kind: EditKind::None,
                    trashed_stack: vec![],
                    pinned: false,
                    sidebar: false,
                    settings: std::env::args().any(|a| a == "--settings"),
                    creating: None,
                    renaming: None,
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
    let root = std::env::temp_dir().join(format!("fumi-import-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let dest = root.join("Fumi");
    fs::create_dir(&dest).unwrap();
    fs::write(root.join("a.md"), "antiga").unwrap();
    fs::write(dest.join("a.md"), "nova").unwrap();
    fs::write(root.join("b.md"), "文 · coração").unwrap();
    migrate(&root, &dest).unwrap();
    assert_eq!(fs::read_to_string(dest.join("a.md")).unwrap(), "nova");
    assert_eq!(
        fs::read_to_string(dest.join("b.md")).unwrap(),
        "文 · coração"
    );
    fs::remove_file(dest.join("b.md")).unwrap();
    migrate(&root, &dest).unwrap();
    assert!(!dest.join("b.md").exists());
    fs::remove_dir_all(root).unwrap();
}

fn selection(anchor: Option<usize>, pos: usize) -> Option<std::ops::Range<usize>> {
    anchor.filter(|&a| a != pos).map(|a| a.min(pos)..a.max(pos))
}
#[test]
fn selection_works_in_both_directions() {
    let s = "ação\n👨‍👩‍👧";
    assert_eq!(selection(Some(0), s.len()), selection(Some(s.len()), 0));
    assert_eq!(selection(Some(1), 1), None);
}

#[test]
fn lock_and_no_clobber_import() {
    let dir = std::env::temp_dir().join(format!("fumi-lock-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let path = dir.join("test.lock");
    let guard = instance_lock(&path).unwrap();
    assert!(instance_lock(&path).is_err());
    drop(guard);
    drop(instance_lock(&path).unwrap());
    let note = dir.join("a.md");
    publish(&note, "nova", false).unwrap();
    assert_eq!(publish(&note, "antiga", false).unwrap_err().kind(), io::ErrorKind::AlreadyExists);
    assert_eq!(fs::read_to_string(note).unwrap(), "nova");
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 2);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn store_atomic_permissions_and_no_leftover_tmp() {
    use std::os::unix::fs::PermissionsExt;
    let dir = std::env::temp_dir().join(format!("fumi-test-store-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let note = dir.join("nota.md");
    store(&note, "conteúdo seguro").unwrap();
    assert_eq!(fs::read_to_string(&note).unwrap(), "conteúdo seguro");
    let mode = fs::metadata(&note).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600);
    let entries: Vec<_> = fs::read_dir(&dir).unwrap().flatten().collect();
    assert_eq!(entries.len(), 1);
    assert!(!entries[0].file_name().to_string_lossy().ends_with(".tmp"));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn mark_wraps_selection_and_toggles_off_cleanly() {
    let mut body = "olá mundo bonito".to_string();
    // Wrap selection "mundo bonito"
    let len = body.len();
    let (pos, anchor) = apply_mark(&mut body, len, Some(5), "**", "**");
    assert_eq!(body, "olá **mundo bonito**");
    assert_eq!(anchor, Some(5));
    // Applying again toggles off instead of duplicating
    let (pos2, _) = apply_mark(&mut body, pos, anchor, "**", "**");
    assert_eq!(body, "olá mundo bonito");
    assert_eq!(pos2, body.len());
}

#[test]
fn checklist_enter_and_toggle_work() {
    let mut body = "- [ ] tarefa 1".to_string();
    let len = body.len();
    let p = enter_checklist(&mut body, len).unwrap();
    assert_eq!(body, "- [ ] tarefa 1\n- [ ] ");
    assert_eq!(p, body.len());
    // Enter on empty checklist removes prefix
    let p2 = enter_checklist(&mut body, p).unwrap();
    assert_eq!(body, "- [ ] tarefa 1\n");
    assert_eq!(p2, body.len());
    // Toggle first line
    toggle_checklist_at(&mut body, 0).unwrap();
    assert_eq!(body, "- [x] tarefa 1\n");
    toggle_checklist_at(&mut body, 0).unwrap();
    assert_eq!(body, "- [ ] tarefa 1\n");
}

#[test]
fn rename_note_files_moves_metadata_and_blocks_collision() {
    let dir = std::env::temp_dir().join(format!("fumi-rename-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let a = dir.join(filename("Origem"));
    let b = dir.join(filename("Ocupado"));
    store(&a, "corpo").unwrap();
    store(&a.with_extension("name"), "Origem").unwrap();
    store(&a.with_extension("pin"), "Origem").unwrap();
    store(&b, "outro").unwrap();

    assert!(rename_note_files(&dir, "Origem", "Ocupado").is_err());
    rename_note_files(&dir, "Origem", "Destino").unwrap();
    let dst = dir.join(filename("Destino"));
    assert_eq!(fs::read_to_string(&dst).unwrap(), "corpo");
    assert!(dst.with_extension("pin").is_file());
    assert!(!a.exists());
    let _ = fs::remove_dir_all(&dir);
}
