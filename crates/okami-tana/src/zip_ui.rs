use super::*;
use crate::archive_browser::{ZipDisplayEntry, ZipEntry, list_zip_level, read_zip};

pub(super) struct ZipPaneState {
    archive_path: PathBuf,
    prefix: String,
    entries: Vec<ZipEntry>,
    pub(super) visible: Vec<ZipDisplayEntry>,
    cursor: usize,
    scroll: UniformListScrollHandle,
}
impl ZipPaneState {
    fn reload(&mut self) {
        self.visible = list_zip_level(&self.entries, &self.prefix);
        self.cursor = 0;
        self.scroll.scroll_to_item(0, ScrollStrategy::Top);
    }
}
pub(super) struct ArchiveDonePopup {
    title: &'static str,
    target: PathBuf,
    folder: bool,
    start: Instant,
    _timer: gpui::Task<()>,
}
const LIFETIME: Duration = Duration::from_millis(3500);
impl TanaView {
    pub(super) fn open_zip_or_file(&mut self, i: usize, path: PathBuf, cx: &mut Context<Self>) {
        if !path
            .extension()
            .is_some_and(|s| s.eq_ignore_ascii_case(std::ffi::OsStr::new("zip")))
        {
            self.open_file_and_record(&path);
            return;
        }
        let request = Arc::new(());
        self.panes[i].zip_request = Some(request.clone());
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let entries = read_zip(&path)?;
                    let visible = list_zip_level(&entries, "");
                    Ok::<_, std::io::Error>((path, entries, visible))
                })
                .await;
            let _ = this.update(cx, |v, cx| {
                let Some(pane) = v.panes.groups[i].tabs.iter_mut().find(|p| {
                    p.zip_request
                        .as_ref()
                        .is_some_and(|r| Arc::ptr_eq(r, &request))
                }) else {
                    return;
                };
                pane.zip_request = None;
                match result {
                    Ok((archive_path, entries, visible)) => {
                        pane.clear_selection();
                        pane.zip_view = Some(ZipPaneState {
                            archive_path,
                            entries,
                            visible,
                            prefix: String::new(),
                            cursor: 0,
                            scroll: UniformListScrollHandle::new(),
                        });
                    }
                    Err(e) => v.set_toast(format!("Erro ao abrir ZIP: {e}"), true),
                }
                cx.notify();
            });
        })
        .detach();
    }
    pub(super) fn zip_up(&mut self, i: usize, cx: &mut Context<Self>) -> bool {
        let Some(z) = self.panes[i].zip_view.as_mut() else {
            return false;
        };
        if z.prefix.is_empty() {
            self.panes[i].zip_view = None;
        } else {
            z.prefix.pop();
            z.prefix.truncate(z.prefix.rfind('/').map_or(0, |n| n + 1));
            z.reload();
        }
        cx.notify();
        true
    }
    fn zip_enter(&mut self, i: usize, index: usize, cx: &mut Context<Self>) {
        let Some(z) = self.panes[i].zip_view.as_mut() else {
            return;
        };
        let Some(item) = z.visible.get(index) else {
            return;
        };
        if item.dir {
            z.prefix.push_str(&item.name);
            z.prefix.push('/');
            z.reload();
        } else {
            z.cursor = index;
            self.set_toast("Extraia o ZIP para abrir este arquivo", false);
        }
        cx.notify();
    }
    pub(super) fn zip_key(
        &mut self,
        i: usize,
        key: &str,
        alt: bool,
        ctrl: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(z) = self.panes[i].zip_view.as_mut() else {
            return false;
        };
        match key {
            "l" if ctrl => return false,
            "delete" | "d" | "f2" | "n" | "v" | "x" | "p" | "r" => {
                self.set_toast("ZIP somente leitura · extraia o conteúdo para editar", true);
            }
            "backspace" | "left" | "h" => {
                self.zip_up(i, cx);
            }
            "up" if alt => {
                self.zip_up(i, cx);
            }
            "enter" | "kp_enter" | "right" | "l" => {
                let index = z.cursor;
                self.zip_enter(i, index, cx);
            }
            "up" | "down" | "j" | "k" if !z.visible.is_empty() => {
                z.cursor = if matches!(key, "up" | "k") {
                    z.cursor.saturating_sub(1)
                } else {
                    (z.cursor + 1).min(z.visible.len() - 1)
                };
                z.scroll.scroll_to_item(z.cursor, ScrollStrategy::Nearest);
            }
            "tab" | "f3" | "f5" => return false,
            _ => return true,
        }
        cx.notify();
        true
    }
    pub(super) fn render_zip(
        &self,
        i: usize,
        z: &ZipPaneState,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let p = self.palette;
        let path = z.archive_path.clone();
        let title = format!(
            "Arquivo .zip (somente leitura) · {}/{}",
            path.file_name().unwrap_or_default().to_string_lossy(),
            z.prefix
        );
        let bar = div()
            .flex()
            .items_center()
            .gap_2()
            .px_2()
            .py_1()
            .bg(p.surface_alt)
            .text_sm()
            .text_color(p.text_muted)
            .child(div().flex_1().min_w_0().truncate().child(title))
            .child(
                div()
                    .id(("zip-back", i))
                    .cursor_pointer()
                    .text_color(p.accent)
                    .child("Voltar")
                    .on_click(cx.listener(move |v, _, _, cx| {
                        v.zip_up(i, cx);
                    })),
            )
            .child(
                div()
                    .id(("zip-extract", i))
                    .cursor_pointer()
                    .text_color(p.accent)
                    .child("Extrair aqui")
                    .on_click(cx.listener(move |v, _, _, cx| {
                        if let Some(dir) = path.parent() {
                            v.run_extract_archive(path.clone(), dir.to_owned(), false, cx);
                        }
                    })),
            );
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .child(bar)
            .when(z.visible.is_empty(), |d| {
                d.child(div().p_2().child("Pasta vazia"))
            })
            .child(
                uniform_list(
                    ("zip-list", i),
                    z.visible.len(),
                    cx.processor(move |v, range: Range<usize>, _, cx| {
                        let Some(z) = v.panes[i].zip_view.as_ref() else {
                            return Vec::new();
                        };
                        range
                            .filter_map(|idx| {
                                let item = z.visible.get(idx)?;
                                Some(
                                    div()
                                        .id(("zip-row", idx))
                                        .flex()
                                        .items_center()
                                        .h(px(28.))
                                        .px_2()
                                        .text_sm()
                                        .text_color(p.text)
                                        .when(idx == z.cursor, |d| d.bg(p.surface_alt))
                                        .hover(|s| s.bg(p.hover))
                                        .cursor_pointer()
                                        .child(div().flex_1().truncate().child(format!(
                                            "{}{}",
                                            item.name,
                                            if item.dir { "/" } else { "" }
                                        )))
                                        .when(!item.dir, |d| d.child(format!("{} B", item.size)))
                                        .on_click(
                                            cx.listener(move |v, _, _, cx| v.zip_enter(i, idx, cx)),
                                        ),
                                )
                            })
                            .collect::<Vec<_>>()
                    }),
                )
                .track_scroll(&z.scroll)
                .flex_1(),
            )
    }
    pub(super) fn archive_done(&mut self, target: PathBuf, folder: bool, cx: &mut Context<Self>) {
        let start = Instant::now();
        let timer = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(16))
                    .await;
                let expired = start.elapsed() >= LIFETIME;
                if this
                    .update(cx, |v, cx| {
                        if expired {
                            v.archive_popup = None;
                        }
                        cx.notify();
                    })
                    .is_err()
                    || expired
                {
                    break;
                }
            }
        });
        self.archive_popup = Some(ArchiveDonePopup {
            target,
            folder,
            start,
            _timer: timer,
            title: if folder {
                "✓ Extração concluída"
            } else {
                "✓ Compactação concluída"
            },
        });
    }
    pub(super) fn render_archive_done(
        &self,
        a: &ArchiveDonePopup,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let p = self.palette;
        let target = a.target.clone();
        let folder = a.folder;
        let remaining = 1. - (a.start.elapsed().as_secs_f32() / LIFETIME.as_secs_f32()).min(1.);
        div()
            .absolute()
            .right(px(16.))
            .bottom(px(36.))
            .w(px(310.))
            .bg(p.surface)
            .border_1()
            .border_color(p.border_subtle)
            .rounded(px(p.radius))
            .shadow_lg()
            .overflow_hidden()
            .text_sm()
            .text_color(p.text)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px_3()
                    .pt_2()
                    .text_color(p.ok)
                    .child(a.title)
                    .child(
                        div()
                            .id("archive-close")
                            .cursor_pointer()
                            .text_color(p.text)
                            .child("×")
                            .on_click(cx.listener(|v, _, _, cx| {
                                v.archive_popup = None;
                                cx.notify();
                            })),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_3()
                    .py_2()
                    .child(
                        div()
                            .flex_1()
                            .truncate()
                            .child(self.format_pretty_path(&target)),
                    )
                    .child(
                        div()
                            .id("archive-show")
                            .cursor_pointer()
                            .text_color(p.accent)
                            .child("Mostrar")
                            .on_click(cx.listener(move |v, _, _, cx| {
                                v.archive_popup = None;
                                let i = v.active_pane;
                                let dir = if folder {
                                    target.as_path()
                                } else {
                                    target.parent().unwrap_or(&target)
                                };
                                v.panes[i].filter.clear();
                                v.navigate_pane(i, PaneLocation::Dir(dir.to_owned()), cx);
                                if !folder {
                                    v.panes[i].reveal = Some(target.clone());
                                }
                                cx.notify();
                            })),
                    ),
            )
            .child(div().h(px(2.)).w(relative(remaining)).bg(p.ok))
    }
}
