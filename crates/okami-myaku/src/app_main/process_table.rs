use super::*;

impl MyakuView {
    fn render_scrollbar(&self, handle: &UniformListScrollHandle) -> impl IntoElement {
        let p = self.palette;
        let max_y = handle.0.borrow().base_handle.max_offset().y;
        let cur_y = -handle.0.borrow().base_handle.offset().y;
        let view_h = handle.0.borrow().base_handle.bounds().size.height;

        if view_h <= px(1.0) || max_y <= px(1.0) {
            return div().w(px(0.0));
        }

        let total_h = view_h + max_y;
        let thumb_h = px((view_h.as_f32() * view_h.as_f32() / total_h.as_f32()).max(26.0));
        let ratio = (cur_y.as_f32() / max_y.as_f32()).clamp(0.0, 1.0);
        let top = px((view_h.as_f32() - thumb_h.as_f32()).max(0.0) * ratio);

        div()
            .w(px(6.0))
            .h_full()
            .bg(p.surface)
            .border_l_1()
            .border_color(p.border_subtle)
            .relative()
            .child(
                div()
                    .absolute()
                    .top(top)
                    .left(px(1.0))
                    .w(px(4.0))
                    .h(thumb_h)
                    .rounded(px(99.0))
                    .bg(p.text_muted),
            )
    }

    pub(super) fn render_process_table(
        &self,
        list_id: &'static str,
        for_ram: bool,
        name_col_label: &'static str,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let p = self.palette;
        let (sort_col, sort_desc) = if for_ram {
            (self.ram_sort_col, self.ram_sort_desc)
        } else {
            (self.cpu_sort_col, self.cpu_sort_desc)
        };
        let row_count = if for_ram {
            self.ram_rows.len()
        } else {
            self.cpu_rows.len()
        };
        let scroll_handle = if for_ram {
            &self.ram_scroll
        } else {
            &self.cpu_scroll
        };

        let col_lbl = |col: SortColumn, base: &str| -> String {
            if sort_col == col {
                format!("{} {}", base, if sort_desc { "▼" } else { "▲" })
            } else {
                base.to_string()
            }
        };

        div()
            .flex_1()
            .flex()
            .flex_col()
            .border_1()
            .border_color(p.border_subtle)
            .rounded(px(p.radius))
            .overflow_hidden()
            // Exact column order: PID | Processo | S | Memória | CPU
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .w_full()
                    .bg(p.surface)
                    .border_b_1()
                    .border_color(p.border_subtle)
                    .px(px(10.0))
                    .py(px(6.0))
                    .text_size(okami_ui::typeface::text_px(10.5))
                    .font_weight(FontWeight::BOLD)
                    .text_color(p.text_muted)
                    .child(
                        div()
                            .id((list_id, 1usize))
                            .w(px(74.0))
                            .cursor_pointer()
                            .hover(|s| s.text_color(p.text))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.toggle_sort(SortColumn::Pid);
                                cx.notify();
                            }))
                            .child(col_lbl(SortColumn::Pid, "PID")),
                    )
                    .child(
                        div()
                            .id((list_id, 2usize))
                            .flex_1()
                            .cursor_pointer()
                            .hover(|s| s.text_color(p.text))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.toggle_sort(SortColumn::Name);
                                cx.notify();
                            }))
                            .child(col_lbl(SortColumn::Name, name_col_label)),
                    )
                    .child(
                        div()
                            .id((list_id, 3usize))
                            .w(px(38.0))
                            .flex()
                            .justify_center()
                            .cursor_pointer()
                            .hover(|s| s.text_color(p.text))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.toggle_sort(SortColumn::State);
                                cx.notify();
                            }))
                            .child(col_lbl(SortColumn::State, "S")),
                    )
                    .child(
                        div()
                            .id((list_id, 4usize))
                            .w(px(136.0))
                            .flex()
                            .justify_end()
                            .cursor_pointer()
                            .hover(|s| s.text_color(p.text))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.toggle_sort(SortColumn::Memory);
                                cx.notify();
                            }))
                            .child(col_lbl(
                                SortColumn::Memory,
                                if for_ram && self.ram_subtab == RamSubTab::Apps {
                                    "MEMÓRIA (PSS)"
                                } else {
                                    "MEMÓRIA (RSS)"
                                },
                            )),
                    )
                    .child(
                        div()
                            .id((list_id, 5usize))
                            .w(px(86.0))
                            .flex()
                            .justify_end()
                            .cursor_pointer()
                            .hover(|s| s.text_color(p.text))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.toggle_sort(SortColumn::Cpu);
                                cx.notify();
                            }))
                            .child(col_lbl(SortColumn::Cpu, "CPU")),
                    )
                    .child(div().w(px(6.0))),
            )
            // Rows
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_row()
                    .overflow_hidden()
                    .child(
                        div()
                            .flex_1()
                            .h_full()
                            .overflow_hidden()
                            .child(if row_count == 0 {
                                div()
                                    .size_full()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_size(okami_ui::typeface::text_px(11.5))
                                    .text_color(p.text_muted)
                                    .child("Nenhum item encontrado.")
                                    .into_any_element()
                            } else {
                                uniform_list(
                                    list_id,
                                    row_count,
                                    cx.processor(move |this, range: Range<usize>, _, cx| {
                                        let p = this.palette;
                                        let sel_id = this.selected_id.clone();
                                        let rows = if for_ram {
                                            &this.ram_rows
                                        } else {
                                            &this.cpu_rows
                                        };
                                        let mut out = Vec::with_capacity(range.end - range.start);
                                        for ix in range {
                                            let Some(r) = rows.get(ix) else {
                                                continue;
                                            };
                                            let pid = r.pid;
                                            let row_sel = r.selection_identity();
                                            let is_sel = sel_id
                                                .as_ref()
                                                .is_some_and(|s| s.matches_row(r));
                                            let bg = if is_sel {
                                                p.selected
                                            } else if ix % 2 == 1 {
                                                p.surface_alt
                                            } else {
                                                p.bg
                                            };
                                            let cpu_txt = if r.cpu_pct >= 0.05 {
                                                format!("{:.1}%", r.cpu_pct)
                                            } else {
                                                "0.0%".to_string()
                                            };
                                            let hot_cpu = r.cpu_pct >= 12.0;
                                            let mem_txt = match r.mem_metric {
                                                Some(MemoryMetric::RssFallback) => {
                                                    format!("{} RSS*", fmt_mem(r.mem_bytes))
                                                }
                                                Some(MemoryMetric::Mixed) => {
                                                    format!("{} ~PSS", fmt_mem(r.mem_bytes))
                                                }
                                                _ => fmt_mem(r.mem_bytes),
                                            };

                                            out.push(
                                                div()
                                                    .id((list_id, (pid as usize).saturating_add(100)))
                                                    .h(px(27.0))
                                                    .w_full()
                                                    .flex()
                                                    .flex_row()
                                                    .items_center()
                                                    .px(px(10.0))
                                                    .bg(bg)
                                                    .hover(|s| {
                                                        s.bg(if is_sel { p.selected } else { p.hover })
                                                    })
                                                    .border_l_2()
                                                    .border_color(if is_sel { p.accent } else { bg })
                                                    .cursor_pointer()
                                                    .text_size(okami_ui::typeface::text_px(11.5))
                                                    .on_click(cx.listener(move |this, _, _, cx| {
                                                        if this.selected_id.as_ref() != Some(&row_sel) {
                                                            this.pending_kill = None;
                                                        }
                                                        this.selected_id = Some(row_sel.clone());
                                                        cx.notify();
                                                    }))
                                                    // 1. PID
                                                    .child(
                                                        div()
                                                            .w(px(74.0))
                                                            .text_color(p.text_muted)
                                                            .child(pid.to_string()),
                                                    )
                                                    // 2. Processo / Aplicativo (+ group badge)
                                                    .child(
                                                        div()
                                                            .flex_1()
                                                            .flex()
                                                            .flex_row()
                                                            .items_center()
                                                            .gap(px(7.0))
                                                            .overflow_hidden()
                                                            .child(
                                                                div()
                                                                    .truncate()
                                                                    .font_weight(if is_sel {
                                                                        FontWeight::BOLD
                                                                    } else {
                                                                        FontWeight::NORMAL
                                                                    })
                                                                    .text_color(if r.is_mine {
                                                                        p.text
                                                                    } else {
                                                                        p.text_muted
                                                                    })
                                                                    .child(r.name.clone()),
                                                            )
                                                            .when_some(r.badge.clone(), |el, b| {
                                                                el.child(
                                                                    div()
                                                                        .flex_shrink_0()
                                                                        .text_size(okami_ui::typeface::text_px(9.5))
                                                                        .text_color(p.text_muted)
                                                                        .bg(p.surface)
                                                                        .border_1()
                                                                        .border_color(
                                                                            p.border_subtle,
                                                                        )
                                                                        .rounded(px(99.0))
                                                                        .px(px(6.0))
                                                                        .py(px(0.5))
                                                                        .child(b),
                                                                )
                                                            }),
                                                    )
                                                    // 3. S (Estado)
                                                    .child(
                                                        div()
                                                            .w(px(38.0))
                                                            .flex()
                                                            .justify_center()
                                                            .text_size(okami_ui::typeface::text_px(10.5))
                                                            .text_color(if r.state == 'R' {
                                                                p.ok
                                                            } else {
                                                                p.text_muted
                                                            })
                                                            .child(r.state.to_string()),
                                                    )
                                                    // 4. Memória
                                                    .child(
                                                        div()
                                                            .w(px(136.0))
                                                            .flex()
                                                            .justify_end()
                                                            .font_weight(if is_sel {
                                                                FontWeight::BOLD
                                                            } else {
                                                                FontWeight::MEDIUM
                                                            })
                                                            .text_color(p.text)
                                                            .child(mem_txt),
                                                    )
                                                    // 5. CPU
                                                    .child(
                                                        div()
                                                            .w(px(86.0))
                                                            .flex()
                                                            .justify_end()
                                                            .font_weight(if hot_cpu {
                                                                FontWeight::BOLD
                                                            } else {
                                                                FontWeight::NORMAL
                                                            })
                                                            .text_color(if hot_cpu {
                                                                p.danger
                                                            } else {
                                                                p.text_muted
                                                            })
                                                            .child(cpu_txt),
                                                    ),
                                            );
                                        }
                                        out
                                    }),
                                )
                                .size_full()
                                .track_scroll(scroll_handle)
                                .into_any_element()
                            }),
                    )
                    .child(self.render_scrollbar(scroll_handle)),
            )
    }

    pub(super) fn render_search_box(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        div()
            .id("search-box")
            .flex_1()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .cursor_pointer()
            .bg(p.surface)
            .border_1()
            .border_color(if self.search_active {
                p.accent
            } else if !self.query.is_empty() {
                p.border
            } else {
                p.border_subtle
            })
            .rounded(px(99.0))
            .px(px(11.0))
            .py(px(4.0))
            .on_click(cx.listener(|this, _, _, cx| {
                this.search_active = true;
                cx.notify();
            }))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(6.0))
                    .text_size(okami_ui::typeface::text_px(11.0))
                    .child(div().text_color(p.text_muted).child("󰍉"))
                    .child(if self.search_active {
                        div()
                            .text_color(p.text)
                            .font_weight(FontWeight::MEDIUM)
                            .child(format!("{}│", self.query))
                    } else if self.query.is_empty() {
                        div()
                            .text_color(p.text_muted)
                            .child("Pressione / para buscar por nome ou PID...")
                    } else {
                        div()
                            .text_color(p.text)
                            .font_weight(FontWeight::MEDIUM)
                            .child(self.query.clone())
                    }),
            )
            .when(!self.query.is_empty(), |el| {
                el.child(
                    div()
                        .id("btn-clear-q")
                        .cursor_pointer()
                        .text_size(okami_ui::typeface::text_px(10.5))
                        .text_color(p.text_muted)
                        .hover(|s| s.text_color(p.text))
                        .px(px(4.0))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.query.clear();
                            this.search_active = false;
                            this.rebuild_rows();
                            cx.notify();
                        }))
                        .child("×"),
                )
            })
    }

    pub(super) fn render_action_footer(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        let sel = self.selected_row().cloned();
        let can_signal = sel
            .as_ref()
            .is_some_and(|r| r.pid > 1 && r.pid != std::process::id() as i32);
        let kill_armed = self.is_kill_armed_for_selection();

        div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap(px(12.0))
            .px(px(14.0))
            .py(px(8.0))
            .border_t_1()
            .border_color(p.border_subtle)
            .child(
                div()
                    .flex_1()
                    .overflow_hidden()
                    .text_size(okami_ui::typeface::text_px(10.5))
                    .child(if let Some(ref st) = self.status {
                        div()
                            .font_weight(FontWeight::BOLD)
                            .text_color(if st.is_error { p.danger } else { p.ok })
                            .truncate()
                            .child(st.text.clone())
                    } else if let Some(ref r) = sel {
                        let mem_note = match r.mem_metric {
                            Some(MemoryMetric::Pss) => "PSS · ",
                            Some(MemoryMetric::Mixed) => "PSS+fallback RSS · ",
                            Some(MemoryMetric::RssFallback) => "fallback RSS · ",
                            None => "",
                        };
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(8.0))
                            .overflow_hidden()
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(p.text)
                                    .child(format!("{} (PID {})", r.name, r.pid)),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .truncate()
                                    .text_color(p.text_muted)
                                    .child(if r.group_identities.is_some() {
                                        format!(
                                            "{}Enter: processos · Ctrl+C: copiar · {}",
                                            mem_note, r.cmdline
                                        )
                                    } else {
                                        format!("Ctrl+C: copiar · {}", r.cmdline)
                                    }),
                            )
                    } else {
                        div()
                            .text_color(p.text_muted)
                            .child("↑↓ navegar · / buscar · Del encerrar · Esc fechar")
                    }),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(6.0))
                    .flex_shrink_0()
                    .child(
                        div()
                            .id("btn-open-folder")
                            .text_size(okami_ui::typeface::text_px(11.0))
                            .font_weight(FontWeight::MEDIUM)
                            .px(px(10.0))
                            .py(px(4.0))
                            .rounded(px(p.radius))
                            .border_1()
                            .border_color(if can_signal {
                                p.border_subtle
                            } else {
                                p.border_subtle
                            })
                            .bg(p.surface)
                            .text_color(if can_signal { p.text } else { p.text_muted })
                            .when(can_signal, |el| {
                                el.cursor_pointer()
                                    .hover(|s| s.bg(p.hover).border_color(p.border))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        if let Some(row) = this.selected_row().cloned() {
                                            let exe_link = format!("/proc/{}/exe", row.pid);
                                            if let Ok(exe_path) = std::fs::read_link(&exe_link) {
                                                if let Some(dir) = exe_path.parent() {
                                                    let home = std::env::var("HOME")
                                                        .unwrap_or_else(|_| "/".into());
                                                    let tana = format!("{home}/.local/bin/tana");
                                                    let _ = std::process::Command::new(tana)
                                                        .arg(dir)
                                                        .stdin(std::process::Stdio::null())
                                                        .stdout(std::process::Stdio::null())
                                                        .stderr(std::process::Stdio::null())
                                                        .spawn();
                                                    this.status = Some(StatusMessage {
                                                        text: format!("Abrindo pasta no tana: {}", dir.display()),
                                                        is_error: false,
                                                        created_at: Instant::now(),
                                                    });
                                                }
                                            } else {
                                                this.status = Some(StatusMessage {
                                                    text: format!("Sem permissão para ler executável de PID {}", row.pid),
                                                    is_error: true,
                                                    created_at: Instant::now(),
                                                });
                                            }
                                            cx.notify();
                                        }
                                    }))
                            })
                            .child("󰉋 Pasta"),
                    )
                    .child(
                        div()
                            .id("btn-term")
                            .text_size(okami_ui::typeface::text_px(11.0))
                            .font_weight(FontWeight::MEDIUM)
                            .px(px(10.0))
                            .py(px(4.0))
                            .rounded(px(p.radius))
                            .border_1()
                            .border_color(if can_signal {
                                p.border
                            } else {
                                p.border_subtle
                            })
                            .bg(p.surface)
                            .text_color(if can_signal { p.text } else { p.text_muted })
                            .when(can_signal, |el| {
                                el.cursor_pointer()
                                    .hover(|s| s.bg(p.accent).text_color(p.accent_fg))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.signal_selected(libc::SIGTERM);
                                        cx.notify();
                                    }))
                            })
                            .child("Encerrar"),
                    )
                    .when(kill_armed, |el| {
                        el.child(
                            div()
                                .id("btn-kill-cancel")
                                .cursor_pointer()
                                .text_size(okami_ui::typeface::text_px(11.0))
                                .font_weight(FontWeight::MEDIUM)
                                .px(px(9.0))
                                .py(px(4.0))
                                .rounded(px(p.radius))
                                .border_1()
                                .border_color(p.border_subtle)
                                .bg(p.surface)
                                .text_color(p.text_muted)
                                .hover(|s| s.bg(p.hover).text_color(p.text))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.pending_kill = None;
                                    this.status = Some(StatusMessage {
                                        text: "SIGKILL cancelado.".into(),
                                        is_error: false,
                                        created_at: Instant::now(),
                                    });
                                    cx.notify();
                                }))
                                .child("Cancelar"),
                        )
                    })
                    .child(
                        div()
                            .id("btn-kill")
                            .text_size(okami_ui::typeface::text_px(11.0))
                            .font_weight(FontWeight::BOLD)
                            .px(px(10.0))
                            .py(px(4.0))
                            .rounded(px(p.radius))
                            .border_1()
                            .border_color(if can_signal {
                                p.danger
                            } else {
                                p.border_subtle
                            })
                            .bg(if kill_armed {
                                p.danger
                            } else if can_signal {
                                p.danger_bg
                            } else {
                                p.surface
                            })
                            .text_color(if kill_armed {
                                p.bg
                            } else if can_signal {
                                p.danger
                            } else {
                                p.text_muted
                            })
                            .when(can_signal, |el| {
                                el.cursor_pointer()
                                    .hover(|s| s.bg(p.danger).text_color(p.bg))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.signal_selected(libc::SIGKILL);
                                        cx.notify();
                                    }))
                            })
                            .child(if kill_armed {
                                "Confirmar -9"
                            } else {
                                "Matar -9"
                            }),
                    ),
            )
    }
}
