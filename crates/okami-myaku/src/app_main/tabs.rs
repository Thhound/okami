use super::*;

impl MyakuView {
    pub(super) fn diagnosis(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        let snap = &self.snapshot;
        let loading = snap.ram_total_gib <= 0.;
        let sustained = sustained_cpu(&snap.cpu_history);
        let warning = snap.ram_pct >= 90. || sustained;
        let verdict = match (snap.ram_pct >= 90., snap.cpu_pct >= 90.) {
            _ if loading => "Coletando dados…",
            (true, true) => "Memória e CPU em 90% ou mais",
            (true, false) => "Memória sob pressão",
            (false, true) if sustained => "CPU alta nas últimas 5 leituras",
            (false, true) => "Pico de CPU",
            _ => "CPU e memória abaixo de 90%",
        };
        let mut summary = div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .gap_2()
            .px_3()
            .py_2()
            .bg(p.surface)
            .border_1()
            .border_color(p.border_subtle)
            .rounded_md();
        let mut heading = div()
            .flex()
            .items_center()
            .gap_3()
            .text_size(px(12.))
            .child(
                div()
                    .font_weight(FontWeight::BOLD)
                    .text_color(if warning { p.warn } else { p.text })
                    .child(verdict),
            )
            .child(div().flex_1());
        if snap.cpu_pct >= 90.
            && snap.ram_pct < 90.
            && let Some(app) = snap
                .apps
                .iter()
                .max_by(|a, b| a.cpu_pct.total_cmp(&b.cpu_pct))
        {
            heading = heading.child(div().truncate().text_color(p.text_muted).child(format!(
                "Maior uso de CPU{} · {} · {:.1}%",
                if self.paused { " (pausado)" } else { "" },
                app.display_name,
                app.cpu_pct
            )));
        } else if let Some(app) = snap.apps.iter().max_by_key(|app| app.mem_bytes) {
            heading = heading.child(div().truncate().text_color(p.text_muted).child(format!(
                "Maior uso de RAM{} · {} · {}",
                if self.paused { " (pausado)" } else { "" },
                app.display_name,
                fmt_mem(app.mem_bytes)
            )));
        }
        summary = summary.child(heading);
        let mut metrics = div().flex().items_center().gap_3();
        for (id, title, value, load, tab) in [
            (
                "mem",
                "RAM",
                format!("{:.0}%", snap.ram_pct),
                Some(snap.ram_pct),
                MainTab::Ram,
            ),
            (
                "cpu",
                "CPU",
                format!("{:.0}%", snap.cpu_pct),
                Some(snap.cpu_pct),
                MainTab::Cpu,
            ),
            (
                "net",
                "Rede",
                format!(
                    "↓ {}  ↑ {}",
                    fmt_rate(snap.net_rx_bps),
                    fmt_rate(snap.net_tx_bps)
                ),
                None,
                MainTab::Net,
            ),
        ] {
            metrics = metrics.child(
                div()
                    .id(id)
                    .flex_1()
                    .min_w_0()
                    .cursor_pointer()
                    .rounded_md()
                    .p_1()
                    .hover(move |s| s.bg(p.hover))
                    .flex()
                    .gap_2()
                    .items_center()
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(p.text_muted)
                            .child(title),
                    )
                    .child(
                        div()
                            .text_size(px(if load.is_some() { 19. } else { 12. }))
                            .truncate()
                            .font_weight(FontWeight::BOLD)
                            .child(value),
                    )
                    .when_some(load, |d, v| {
                        d.child(div().flex_1().child(self.render_bar(v / 100., 5.)))
                    })
                    .on_click(cx.listener(move |v, _, _, cx| {
                        v.switch_tab(tab, cx);
                        cx.notify();
                    })),
            );
        }
        summary.child(metrics)
    }

    // =========================================================================
    // TAB 1: RAM (Apps / Processos sub-tabs via A/D)
    // =========================================================================
    pub(super) fn render_ram_tab(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        let snap = &self.snapshot;
        let apps_count = snap.apps.len();
        let procs_count = if self.only_mine_procs {
            snap.processes.iter().filter(|pr| pr.is_mine).count()
        } else {
            snap.total_procs
        };

        div()
            .flex_1()
            .flex()
            .flex_col()
            .overflow_hidden()
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .px(px(14.0))
                    .py(px(10.0))
                    .overflow_hidden()
                    .child(
                        div()
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .gap_3()
                            .text_size(px(12.))
                            .text_color(p.text_muted)
                            .child(format!(
                                "RAM  {:.1} / {:.1} GiB",
                                snap.ram_used_gib, snap.ram_total_gib
                            ))
                            .child(format!("Cache  {:.1} GiB", snap.ram_cached_gib))
                            .child(div().flex_1())
                            .child(format!(
                                "Swap  {:.1} / {:.1} GiB",
                                snap.swap_used_gib, snap.swap_total_gib
                            ))
                            .child(
                                div()
                                    .w(px(96.))
                                    .child(self.render_bar(snap.swap_pct / 100., 5.)),
                            ),
                    )
                    // Sub-tabs (Apps / Processos via A/D) + Search + optional Meus/Todos
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(8.0))
                            // Sub-tab switcher (Ardia pills)
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .bg(p.surface)
                                    .border_1()
                                    .border_color(p.border_subtle)
                                    .rounded(px(99.0))
                                    .p(px(2.5))
                                    .gap(px(2.0))
                                    .child(
                                        div()
                                            .id("sub-apps")
                                            .cursor_pointer()
                                            .text_size(okami_ui::typeface::text_px(11.0))
                                            .px(px(10.0))
                                            .py(px(3.0))
                                            .rounded(px(99.0))
                                            .bg(if self.ram_subtab == RamSubTab::Apps {
                                                p.accent
                                            } else {
                                                p.surface
                                            })
                                            .text_color(if self.ram_subtab == RamSubTab::Apps {
                                                p.accent_fg
                                            } else {
                                                p.text_muted
                                            })
                                            .font_weight(if self.ram_subtab == RamSubTab::Apps {
                                                FontWeight::BOLD
                                            } else {
                                                FontWeight::NORMAL
                                            })
                                            .when(self.ram_subtab != RamSubTab::Apps, |el| {
                                                el.hover(move |s| s.bg(p.hover).text_color(p.text))
                                            })
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.switch_ram_subtab(RamSubTab::Apps);
                                                cx.notify();
                                            }))
                                            .child(format!("A · Apps ({})", apps_count)),
                                    )
                                    .child(
                                        div()
                                            .id("sub-procs")
                                            .cursor_pointer()
                                            .text_size(okami_ui::typeface::text_px(11.0))
                                            .px(px(10.0))
                                            .py(px(3.0))
                                            .rounded(px(99.0))
                                            .bg(if self.ram_subtab == RamSubTab::Processes {
                                                p.accent
                                            } else {
                                                p.surface
                                            })
                                            .text_color(
                                                if self.ram_subtab == RamSubTab::Processes {
                                                    p.accent_fg
                                                } else {
                                                    p.text_muted
                                                },
                                            )
                                            .font_weight(
                                                if self.ram_subtab == RamSubTab::Processes {
                                                    FontWeight::BOLD
                                                } else {
                                                    FontWeight::NORMAL
                                                },
                                            )
                                            .when(self.ram_subtab != RamSubTab::Processes, |el| {
                                                el.hover(move |s| s.bg(p.hover).text_color(p.text))
                                            })
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.switch_ram_subtab(RamSubTab::Processes);
                                                cx.notify();
                                            }))
                                            .child(format!("D · Processos ({})", procs_count)),
                                    ),
                            )
                            .child(self.render_search_box(cx))
                            .when(self.ram_subtab == RamSubTab::Processes, |el| {
                                el.when_some(self.expanded_group.clone(), |el, grp| {
                                    el.child(
                                        div()
                                            .id("btn-clear-group")
                                            .cursor_pointer()
                                            .text_size(okami_ui::typeface::text_px(10.5))
                                            .px(px(10.0))
                                            .py(px(4.5))
                                            .rounded(px(99.0))
                                            .border_1()
                                            .border_color(p.accent)
                                            .bg(p.selected)
                                            .text_color(p.text)
                                            .hover(|s| s.bg(p.hover))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.expanded_group = None;
                                                this.rebuild_rows();
                                                cx.notify();
                                            }))
                                            .child(format!(
                                                "Grupo: {} (PID {}) ×",
                                                grp.label, grp.root.pid
                                            )),
                                    )
                                })
                                .when(
                                    self.expanded_group.is_none(),
                                    |el| {
                                        el.child(
                                            div()
                                                .id("btn-scope")
                                                .cursor_pointer()
                                                .text_size(okami_ui::typeface::text_px(10.5))
                                                .px(px(10.0))
                                                .py(px(4.5))
                                                .rounded(px(99.0))
                                                .border_1()
                                                .border_color(p.border_subtle)
                                                .bg(p.surface)
                                                .text_color(p.text)
                                                .hover(|s| s.bg(p.hover))
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.only_mine_procs = !this.only_mine_procs;
                                                    this.rebuild_rows();
                                                    cx.notify();
                                                }))
                                                .child(if self.only_mine_procs {
                                                    "Filtro: Meus"
                                                } else {
                                                    "Filtro: Todos"
                                                }),
                                        )
                                    },
                                )
                            }),
                    )
                    // Main RAM table
                    .child(self.render_process_table(
                        "ram-list",
                        true,
                        if self.ram_subtab == RamSubTab::Apps {
                            "APLICATIVO"
                        } else {
                            "PROCESSO"
                        },
                        cx,
                    )),
            )
            .child(self.render_action_footer(cx))
    }

    // =========================================================================
    // TAB 2: CPU / GPU (sub-tabs A · CPU ↔ D · GPU RX 6600)
    // =========================================================================
    pub(super) fn render_cpu_tab(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        let snap = &self.snapshot;
        let hw = &self.hardware;

        let subtab_bar = div()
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
                    .bg(p.surface)
                    .border_1()
                    .border_color(p.border_subtle)
                    .rounded(px(99.0))
                    .p(px(2.5))
                    .gap(px(2.0))
                    .child(
                        div()
                            .id("sub-cpu")
                            .cursor_pointer()
                            .text_size(okami_ui::typeface::text_px(11.0))
                            .px(px(10.0))
                            .py(px(3.0))
                            .rounded(px(99.0))
                            .bg(if self.cpu_subtab == CpuSubTab::Cpu {
                                p.accent
                            } else {
                                p.surface
                            })
                            .text_color(if self.cpu_subtab == CpuSubTab::Cpu {
                                p.accent_fg
                            } else {
                                p.text_muted
                            })
                            .font_weight(if self.cpu_subtab == CpuSubTab::Cpu {
                                FontWeight::BOLD
                            } else {
                                FontWeight::NORMAL
                            })
                            .when(self.cpu_subtab != CpuSubTab::Cpu, |el| {
                                el.hover(move |s| s.bg(p.hover).text_color(p.text))
                            })
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.switch_cpu_subtab(CpuSubTab::Cpu);
                                cx.notify();
                            }))
                            .child(format!("A · CPU ({:.0}%)", snap.cpu_pct)),
                    )
                    .child(
                        div()
                            .id("sub-gpu")
                            .cursor_pointer()
                            .text_size(okami_ui::typeface::text_px(11.0))
                            .px(px(10.0))
                            .py(px(3.0))
                            .rounded(px(99.0))
                            .bg(if self.cpu_subtab == CpuSubTab::Gpu {
                                p.accent
                            } else {
                                p.surface
                            })
                            .text_color(if self.cpu_subtab == CpuSubTab::Gpu {
                                p.accent_fg
                            } else {
                                p.text_muted
                            })
                            .font_weight(if self.cpu_subtab == CpuSubTab::Gpu {
                                FontWeight::BOLD
                            } else {
                                FontWeight::NORMAL
                            })
                            .when(self.cpu_subtab != CpuSubTab::Gpu, |el| {
                                el.hover(move |s| s.bg(p.hover).text_color(p.text))
                            })
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.switch_cpu_subtab(CpuSubTab::Gpu);
                                cx.notify();
                            }))
                            .child(format!("D · GPU ({:.0}%)", snap.gpu_pct)),
                    ),
            )
            .when(self.cpu_subtab == CpuSubTab::Cpu, |el| {
                el.child(self.render_search_box(cx))
            })
            .when(self.cpu_subtab == CpuSubTab::Gpu, |el| {
                el.child(
                    div()
                        .text_size(okami_ui::typeface::text_px(10.5))
                        .text_color(p.text_muted)
                        .child(format!(
                            "{} · driver {}",
                            hw.gpu_primary_name, hw.gpu_driver
                        )),
                )
            });

        if self.cpu_subtab == CpuSubTab::Gpu {
            let gpu_hist: Vec<f64> = snap.gpu_history.iter().map(|&v| v as f64).collect();
            let watts_hist: Vec<f64> = snap.gpu_watts_history.iter().map(|&v| v as f64).collect();
            let temp_hist: Vec<f64> = snap.gpu_temp_history.iter().map(|&v| v as f64).collect();

            let temp_str = snap
                .gpu_temp
                .map(|t| format!("{:.0}°C", t))
                .unwrap_or_else(|| "—".into());
            let watts_str = snap
                .gpu_watts
                .map(|w| format!("{:.1} W", w))
                .unwrap_or_else(|| "—".into());
            let rpm_str = snap
                .gpu_rpm
                .map(|r| format!("{r} RPM"))
                .unwrap_or_else(|| "—".into());
            let sclk_str = snap
                .gpu_sclk_mhz
                .map(|m| format!("{m} MHz"))
                .unwrap_or_else(|| "—".into());
            let mclk_str = snap
                .gpu_mclk_mhz
                .map(|m| format!("{m} MHz"))
                .unwrap_or_else(|| "—".into());
            let vram_pct = if snap.vram_total_gib > 0.0 {
                (snap.vram_used_gib / snap.vram_total_gib) * 100.0
            } else {
                0.0
            };

            let stat_pill = |label: &'static str, val: String| {
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .bg(p.surface)
                    .border_1()
                    .border_color(p.border_subtle)
                    .rounded(px(p.radius))
                    .px(px(10.0))
                    .py(px(7.0))
                    .child(
                        div()
                            .text_size(okami_ui::typeface::text_px(10.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(p.text_muted)
                            .child(label),
                    )
                    .child(
                        div()
                            .text_size(okami_ui::typeface::text_px(15.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(p.text)
                            .child(val),
                    )
            };

            return div()
                .flex_1()
                .flex()
                .flex_col()
                .gap(px(10.0))
                .px(px(14.0))
                .py(px(10.0))
                .overflow_hidden()
                .child(subtab_bar)
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .gap(px(8.0))
                        .child(stat_pill("USO GPU", format!("{:.0}%", snap.gpu_pct)))
                        .child(stat_pill("TEMPERATURA", temp_str.clone()))
                        .child(stat_pill("CONSUMO", watts_str.clone()))
                        .child(stat_pill("VENTOINHA", rpm_str))
                        .child(stat_pill("CLOCK NÚCLEO", sclk_str)),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .bg(p.surface)
                        .border_1()
                        .border_color(p.border_subtle)
                        .rounded(px(p.radius))
                        .p(px(10.0))
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .justify_between()
                                .text_size(okami_ui::typeface::text_px(10.5))
                                .child(
                                    div()
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(p.text_muted)
                                        .child("USO DA GPU · HISTÓRICO (60s)"),
                                )
                                .child(
                                    div()
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(p.text)
                                        .child(format!("{:.0}%", snap.gpu_pct)),
                                ),
                        )
                        .child(self.render_sparkline(&gpu_hist, Some(100.0), 82.0)),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .gap(px(10.0))
                        .child(
                            div()
                                .flex_1()
                                .flex()
                                .flex_col()
                                .gap(px(4.0))
                                .bg(p.surface)
                                .border_1()
                                .border_color(p.border_subtle)
                                .rounded(px(p.radius))
                                .p(px(10.0))
                                .child(
                                    div()
                                        .flex()
                                        .flex_row()
                                        .justify_between()
                                        .text_size(okami_ui::typeface::text_px(10.5))
                                        .child(
                                            div()
                                                .font_weight(FontWeight::BOLD)
                                                .text_color(p.text_muted)
                                                .child("CONSUMO (W)"),
                                        )
                                        .child(
                                            div()
                                                .font_weight(FontWeight::BOLD)
                                                .text_color(p.text)
                                                .child(watts_str),
                                        ),
                                )
                                .child(self.render_sparkline(&watts_hist, Some(135.0), 62.0)),
                        )
                        .child(
                            div()
                                .flex_1()
                                .flex()
                                .flex_col()
                                .gap(px(4.0))
                                .bg(p.surface)
                                .border_1()
                                .border_color(p.border_subtle)
                                .rounded(px(p.radius))
                                .p(px(10.0))
                                .child(
                                    div()
                                        .flex()
                                        .flex_row()
                                        .justify_between()
                                        .text_size(okami_ui::typeface::text_px(10.5))
                                        .child(
                                            div()
                                                .font_weight(FontWeight::BOLD)
                                                .text_color(p.text_muted)
                                                .child("TEMPERATURA (°C)"),
                                        )
                                        .child(
                                            div()
                                                .font_weight(FontWeight::BOLD)
                                                .text_color(p.text)
                                                .child(temp_str),
                                        ),
                                )
                                .child(self.render_sparkline(&temp_hist, Some(95.0), 62.0)),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(5.0))
                        .bg(p.surface)
                        .border_1()
                        .border_color(p.border_subtle)
                        .rounded(px(p.radius))
                        .px(px(12.0))
                        .py(px(9.0))
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .justify_between()
                                .items_center()
                                .text_size(okami_ui::typeface::text_px(11.0))
                                .child(
                                    div()
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(p.text)
                                        .child(format!(
                                            "VRAM Dedicada · {:.2} / {:.1} GiB ({:.0}%)",
                                            snap.vram_used_gib, snap.vram_total_gib, vram_pct
                                        )),
                                )
                                .child(
                                    div()
                                        .text_color(p.text_muted)
                                        .child(format!("Clock VRAM: {}", mclk_str)),
                                ),
                        )
                        .child(self.render_bar(vram_pct / 100.0, 7.0))
                        .when_some(hw.gpu_secondary_name.clone(), |el, sec| {
                            el.child(
                                div()
                                    .text_size(okami_ui::typeface::text_px(10.5))
                                    .text_color(p.text_muted)
                                    .child(format!("GPU integrada detectada: {sec}")),
                            )
                        }),
                )
                .into_any_element();
        }

        let hist_f64: Vec<f64> = snap.cpu_history.iter().map(|&v| v as f64).collect();
        let freq_str = snap
            .cpu_freq_mhz
            .map(|m| format!("{:.2} GHz", m / 1000.0))
            .unwrap_or_else(|| "—".into());
        let temp_str = snap
            .cpu_temp
            .map(|t| format!("{:.0}°C", t))
            .unwrap_or_else(|| "—".into());

        let half = (snap.cpu_per_core.len() + 1) / 2;
        let row1: Vec<(usize, f32)> = snap
            .cpu_per_core
            .iter()
            .copied()
            .enumerate()
            .take(half)
            .collect();
        let row2: Vec<(usize, f32)> = snap
            .cpu_per_core
            .iter()
            .copied()
            .enumerate()
            .skip(half)
            .collect();

        let render_core_row = |cores: Vec<(usize, f32)>| {
            div()
                .flex()
                .flex_row()
                .gap(px(6.0))
                .children(cores.into_iter().map(|(idx, pct)| {
                    div()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .gap(px(3.0))
                        .bg(p.surface)
                        .border_1()
                        .border_color(p.border_subtle)
                        .rounded(px(p.radius))
                        .px(px(7.0))
                        .py(px(4.0))
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .justify_between()
                                .text_size(okami_ui::typeface::text_px(10.0))
                                .child(div().text_color(p.text_muted).child(format!("C{:02}", idx)))
                                .child(
                                    div()
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(if pct >= 70.0 { p.danger } else { p.text })
                                        .child(format!("{:.0}%", pct)),
                                ),
                        )
                        .child(self.render_bar(pct / 100.0, 4.0))
                }))
        };

        div()
            .flex_1()
            .flex()
            .flex_col()
            .overflow_hidden()
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .gap(px(7.0))
                    .px(px(14.0))
                    .py(px(10.0))
                    .overflow_hidden()
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .gap(px(10.0))
                            .child(
                                div()
                                    .w(px(310.0))
                                    .flex()
                                    .flex_col()
                                    .justify_between()
                                    .bg(p.surface)
                                    .border_1()
                                    .border_color(p.border_subtle)
                                    .rounded(px(p.radius))
                                    .px(px(10.0))
                                    .py(px(6.0))
                                    .child(
                                        div()
                                            .flex()
                                            .flex_row()
                                            .justify_between()
                                            .items_baseline()
                                            .child(
                                                div()
                                                    .text_size(okami_ui::typeface::text_px(19.0))
                                                    .font_weight(FontWeight::BOLD)
                                                    .text_color(p.text)
                                                    .child(format!("{:.0}%", snap.cpu_pct)),
                                            )
                                            .child(
                                                div()
                                                    .text_size(okami_ui::typeface::text_px(11.5))
                                                    .font_weight(FontWeight::BOLD)
                                                    .text_color(p.text)
                                                    .child(format!("{} · {}", temp_str, freq_str)),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .text_size(okami_ui::typeface::text_px(10.0))
                                            .text_color(p.text_muted)
                                            .truncate()
                                            .child(format!(
                                                "{} · load {}",
                                                hw.cpu_model, snap.load_avg
                                            )),
                                    ),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .flex()
                                    .flex_col()
                                    .gap(px(3.0))
                                    .child(
                                        div()
                                            .flex()
                                            .flex_row()
                                            .justify_between()
                                            .text_size(okami_ui::typeface::text_px(10.0))
                                            .text_color(p.text_muted)
                                            .child("HISTÓRICO CPU (60s)")
                                            .child(format!("{} ativos", snap.running_procs)),
                                    )
                                    .child(self.render_sparkline(&hist_f64, Some(100.0), 42.0)),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(4.0))
                            .child(render_core_row(row1))
                            .when(!row2.is_empty(), |el| el.child(render_core_row(row2))),
                    )
                    .child(subtab_bar)
                    .child(self.render_process_table("cpu-list", false, "PROCESSO", cx)),
            )
            .child(self.render_action_footer(cx))
            .into_any_element()
    }

    // =========================================================================
    // TAB 3: REDE (graphs + downshift alert + ping + TCP process owners)
    // =========================================================================
    pub(super) fn render_net_tab(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        let snap = &self.snapshot;

        let link_degraded = snap.net_kind == "Cabo" && snap.net_speed_mbps.is_some_and(|m| m < 100);
        let link_spd = match snap.net_speed_mbps {
            Some(m) if link_degraded => format!("{m} Mb/s ⚠ cabo/downshift"),
            Some(m) => format!("{m} Mb/s"),
            None => "—".into(),
        };
        let mtu_str = snap
            .net_mtu
            .map(|m| m.to_string())
            .unwrap_or_else(|| "—".into());
        let dns_str = if snap.net_dns.is_empty() {
            "—".into()
        } else {
            snap.net_dns.join(", ")
        };

        let kv = |k: &'static str, v: String, warn: bool| {
            div()
                .flex()
                .flex_row()
                .justify_between()
                .items_center()
                .py(px(2.5))
                .border_b_1()
                .border_color(p.border_subtle)
                .text_size(okami_ui::typeface::text_px(11.0))
                .child(div().text_color(p.text_muted).child(k))
                .child(
                    div()
                        .font_weight(if warn {
                            FontWeight::BOLD
                        } else {
                            FontWeight::MEDIUM
                        })
                        .text_color(if warn { p.danger } else { p.text })
                        .child(v),
                )
        };

        let fmt_ping = |ms: Option<f32>| -> String {
            if self.ping.running {
                "...".into()
            } else {
                match ms {
                    Some(v) => format!("{v:.1} ms"),
                    None if self.ping.ran_once => "offline".into(),
                    None => "—".into(),
                }
            }
        };

        div()
            .flex_1()
            .flex()
            .flex_col()
            .gap(px(9.0))
            .px(px(14.0))
            .py(px(10.0))
            .overflow_hidden()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .child(
                        div()
                            .text_size(okami_ui::typeface::text_px(10.5))
                            .font_weight(FontWeight::BOLD)
                            .text_color(p.text_muted)
                            .child("TRÁFEGO DE REDE EM TEMPO REAL"),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(4.0))
                            .when(self.net_style_menu_open, |el| {
                                el.children(NetMeterStyle::ALL.into_iter().map(|style| {
                                    let active = self.settings.net_meter_style == style;
                                    div()
                                        .id(format!("btn-net-style-{}", style.as_str()))
                                        .cursor_pointer()
                                        .px(px(9.0))
                                        .py(px(2.5))
                                        .rounded(px(99.0))
                                        .border_1()
                                        .border_color(if active {
                                            p.accent
                                        } else {
                                            p.border_subtle
                                        })
                                        .bg(if active { p.accent } else { p.surface })
                                        .text_color(if active { p.accent_fg } else { p.text_muted })
                                        .when(!active, |btn| {
                                            btn.hover(|s| {
                                                s.bg(p.hover)
                                                    .border_color(p.border)
                                                    .text_color(p.text)
                                            })
                                        })
                                        .text_size(okami_ui::typeface::text_px(10.0))
                                        .font_weight(if active {
                                            FontWeight::BOLD
                                        } else {
                                            FontWeight::MEDIUM
                                        })
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.settings.net_meter_style = style;
                                            let _ = this.settings.save();
                                            this.net_style_menu_open = false;
                                            cx.notify();
                                        }))
                                        .child(style.label())
                                }))
                            })
                            .child(
                                div()
                                    .id("btn-net-style-toggle")
                                    .cursor_pointer()
                                    .px(px(10.0))
                                    .py(px(2.5))
                                    .rounded(px(99.0))
                                    .border_1()
                                    .border_color(if self.net_style_menu_open {
                                        p.accent
                                    } else {
                                        p.border_subtle
                                    })
                                    .bg(if self.net_style_menu_open {
                                        p.selected
                                    } else {
                                        p.surface
                                    })
                                    .text_color(p.text)
                                    .hover(|s| s.bg(p.hover).border_color(p.border))
                                    .text_size(okami_ui::typeface::text_px(10.0))
                                    .font_weight(FontWeight::MEDIUM)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.net_style_menu_open = !this.net_style_menu_open;
                                        cx.notify();
                                    }))
                                    .child(format!(
                                        "⚙ Estilo · {}",
                                        self.settings.net_meter_style.label()
                                    )),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap(px(10.0))
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .gap(px(5.0))
                            .bg(p.surface)
                            .border_1()
                            .border_color(p.border_subtle)
                            .rounded(px(p.radius))
                            .p(px(9.0))
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .justify_between()
                                    .items_baseline()
                                    .child(
                                        div()
                                            .text_size(okami_ui::typeface::text_px(10.5))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(p.text_muted)
                                            .child("DOWNLOAD"),
                                    )
                                    .child(
                                        div()
                                            .text_size(okami_ui::typeface::text_px(15.0))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(p.text)
                                            .child(format!("↓ {}", fmt_rate(snap.net_rx_bps))),
                                    ),
                            )
                            .child(self.render_net_meter(&self.net_rx_anim, 62.0))
                            .child(
                                div()
                                    .text_size(okami_ui::typeface::text_px(10.0))
                                    .text_color(p.text_muted)
                                    .child(format!(
                                        "Total recebido: {}",
                                        fmt_mem(snap.net_rx_total)
                                    )),
                            ),
                    )
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .gap(px(5.0))
                            .bg(p.surface)
                            .border_1()
                            .border_color(p.border_subtle)
                            .rounded(px(p.radius))
                            .p(px(9.0))
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .justify_between()
                                    .items_baseline()
                                    .child(
                                        div()
                                            .text_size(okami_ui::typeface::text_px(10.5))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(p.text_muted)
                                            .child("UPLOAD"),
                                    )
                                    .child(
                                        div()
                                            .text_size(okami_ui::typeface::text_px(15.0))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(p.text)
                                            .child(format!("↑ {}", fmt_rate(snap.net_tx_bps))),
                                    ),
                            )
                            .child(self.render_net_meter(&self.net_tx_anim, 62.0))
                            .child(
                                div()
                                    .text_size(okami_ui::typeface::text_px(10.0))
                                    .text_color(p.text_muted)
                                    .child(format!(
                                        "Total enviado: {}",
                                        fmt_mem(snap.net_tx_total)
                                    )),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap(px(10.0))
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .bg(p.surface)
                            .border_1()
                            .border_color(if link_degraded {
                                p.danger
                            } else {
                                p.border_subtle
                            })
                            .rounded(px(p.radius))
                            .px(px(11.0))
                            .py(px(6.0))
                            .child(kv(
                                "Interface",
                                format!(
                                    "{} ({}) · {}",
                                    snap.net_iface, snap.net_kind, snap.net_state
                                ),
                                false,
                            ))
                            .child(kv("Velocidade do Link", link_spd, link_degraded))
                            .child(kv(
                                "MAC / MTU",
                                format!("{} · {}", snap.net_mac, mtu_str),
                                false,
                            )),
                    )
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .bg(p.surface)
                            .border_1()
                            .border_color(p.border_subtle)
                            .rounded(px(p.radius))
                            .px(px(11.0))
                            .py(px(6.0))
                            .child(kv("IP Local (LAN)", snap.net_local_ip.clone(), false))
                            .child(kv("Gateway", snap.net_gateway.clone(), false))
                            .child(kv("DNS", dns_str, false)),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .bg(p.surface)
                    .border_1()
                    .border_color(p.border_subtle)
                    .rounded(px(p.radius))
                    .px(px(11.0))
                    .py(px(5.0))
                    .text_size(okami_ui::typeface::text_px(11.0))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(18.0))
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .gap(px(6.0))
                                    .child(div().text_color(p.text_muted).child("Roteador:"))
                                    .child(
                                        div()
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(if self.ping.gw_ms.is_some() {
                                                p.ok
                                            } else {
                                                p.text_muted
                                            })
                                            .child(fmt_ping(self.ping.gw_ms)),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .gap(px(6.0))
                                    .child(
                                        div()
                                            .text_color(p.text_muted)
                                            .child(format!("{}:", self.ping.server_name)),
                                    )
                                    .child(
                                        div()
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(if self.ping.server_ms.is_some() {
                                                p.ok
                                            } else {
                                                p.text_muted
                                            })
                                            .child(fmt_ping(self.ping.server_ms)),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .gap(px(6.0))
                                    .child(
                                        div().text_color(p.text_muted).child("Internet (1.1.1.1):"),
                                    )
                                    .child(
                                        div()
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(if self.ping.inet_ms.is_some() {
                                                p.ok
                                            } else {
                                                p.text_muted
                                            })
                                            .child(fmt_ping(self.ping.inet_ms)),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .id("btn-open-cho-net")
                                    .cursor_pointer()
                                    .text_size(okami_ui::typeface::text_px(10.5))
                                    .font_weight(FontWeight::MEDIUM)
                                    .px(px(10.0))
                                    .py(px(2.5))
                                    .rounded(px(99.0))
                                    .border_1()
                                    .border_color(p.border_subtle)
                                    .bg(p.bg)
                                    .text_color(p.text)
                                    .hover(|s| s.bg(p.hover).border_color(p.border))
                                    .on_click(|_, _, _| {
                                        let home =
                                            std::env::var("HOME").unwrap_or_else(|_| "/".into());
                                        let cho = format!("{home}/.local/bin/cho");
                                        let _ = std::process::Command::new(cho)
                                            .args(["--tab", "rede"])
                                            .stdin(std::process::Stdio::null())
                                            .stdout(std::process::Stdio::null())
                                            .stderr(std::process::Stdio::null())
                                            .spawn();
                                    })
                                    .child("󰒓 Abrir no cho"),
                            )
                            .child(
                                div()
                                    .id("btn-ping")
                                    .cursor_pointer()
                                    .text_size(okami_ui::typeface::text_px(10.5))
                                    .font_weight(FontWeight::MEDIUM)
                                    .px(px(10.0))
                                    .py(px(2.5))
                                    .rounded(px(99.0))
                                    .border_1()
                                    .border_color(p.border_subtle)
                                    .bg(p.bg)
                                    .text_color(p.text)
                                    .hover(|s| s.bg(p.hover))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.trigger_ping(cx);
                                        cx.notify();
                                    }))
                                    .child(if self.ping.running {
                                        "testando..."
                                    } else {
                                        "󰑐 Ping"
                                    }),
                            ),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .border_1()
                    .border_color(p.border_subtle)
                    .rounded(px(p.radius))
                    .overflow_hidden()
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .bg(p.surface)
                            .border_b_1()
                            .border_color(p.border_subtle)
                            .px(px(10.0))
                            .py(px(5.0))
                            .text_size(okami_ui::typeface::text_px(10.5))
                            .font_weight(FontWeight::BOLD)
                            .text_color(p.text_muted)
                            .child(div().w(px(150.0)).child("PROCESSO"))
                            .child(div().flex_1().child("ENDEREÇO LOCAL"))
                            .child(div().flex_1().child("REMOTO"))
                            .child(div().w(px(95.0)).flex().justify_end().child("ESTADO")),
                    )
                    .child(div().flex_1().flex().flex_col().overflow_hidden().children(
                        snap.tcp_sockets.iter().take(7).enumerate().map(|(i, s)| {
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .px(px(10.0))
                                .py(px(4.0))
                                .bg(if i % 2 == 1 { p.surface_alt } else { p.bg })
                                .text_size(okami_ui::typeface::text_px(11.0))
                                .child(
                                    div()
                                        .w(px(150.0))
                                        .truncate()
                                        .font_weight(if s.process != "sistema" {
                                            FontWeight::MEDIUM
                                        } else {
                                            FontWeight::NORMAL
                                        })
                                        .text_color(if s.process != "sistema" {
                                            p.text
                                        } else {
                                            p.text_muted
                                        })
                                        .child(s.process.clone()),
                                )
                                .child(div().flex_1().text_color(p.text).child(s.local.clone()))
                                .child(
                                    div()
                                        .flex_1()
                                        .text_color(p.text_muted)
                                        .child(s.remote.clone()),
                                )
                                .child(
                                    div()
                                        .w(px(95.0))
                                        .flex()
                                        .justify_end()
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(if s.state == "ATIVA" {
                                            p.ok
                                        } else {
                                            p.text_muted
                                        })
                                        .child(s.state),
                                )
                        }),
                    )),
            )
    }

    // =========================================================================
    // TAB 4: HARDWARE (full PC spec sheet + live sensors)
    // =========================================================================
    pub(super) fn render_hardware_tab(&self) -> impl IntoElement {
        let p = self.palette;
        let snap = &self.snapshot;
        let hw = &self.hardware;

        let card = |title: &'static str, rows: Vec<(&'static str, String)>, bar: Option<f32>| {
            let mut box_el = div()
                .flex_1()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .bg(p.surface)
                .border_1()
                .border_color(p.border_subtle)
                .rounded(px(p.radius))
                .px(px(12.0))
                .py(px(9.0))
                .child(
                    div()
                        .text_size(okami_ui::typeface::text_px(10.5))
                        .font_weight(FontWeight::BOLD)
                        .text_color(p.text)
                        .pb(px(3.0))
                        .border_b_1()
                        .border_color(p.border_subtle)
                        .child(title),
                );

            for (k, v) in rows {
                box_el = box_el.child(
                    div()
                        .flex()
                        .flex_row()
                        .justify_between()
                        .gap(px(8.0))
                        .text_size(okami_ui::typeface::text_px(11.0))
                        .child(div().flex_shrink_0().text_color(p.text_muted).child(k))
                        .child(
                            div()
                                .truncate()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(p.text)
                                .child(v),
                        ),
                );
            }
            if let Some(frac) = bar {
                box_el = box_el.child(div().pt(px(3.0)).child(self.render_bar(frac, 5.0)));
            }
            box_el
        };

        let cpu_clock = match (snap.cpu_freq_mhz, hw.cpu_max_mhz) {
            (Some(c), Some(m)) => format!("{:.2} GHz (máx {:.2} GHz)", c / 1000.0, m / 1000.0),
            (Some(c), None) => format!("{:.2} GHz", c / 1000.0),
            _ => "—".into(),
        };
        let cpu_temp = snap
            .cpu_temp
            .map(|t| format!("{:.0}°C ({:.0}% uso)", t, snap.cpu_pct))
            .unwrap_or_else(|| format!("{:.0}% uso", snap.cpu_pct));

        let gpu_live = {
            let mut parts = vec![format!("{:.0}%", snap.gpu_pct)];
            if let Some(t) = snap.gpu_temp {
                parts.push(format!("{:.0}°C", t));
            }
            if let Some(w) = snap.gpu_watts {
                parts.push(format!("{:.0}W", w));
            }
            if let Some(rpm) = snap.gpu_rpm {
                parts.push(format!("{rpm} RPM"));
            }
            parts.join(" · ")
        };

        let mut gpu_rows = vec![
            ("Principal", hw.gpu_primary_name.clone()),
            ("Ao vivo", gpu_live),
            (
                "VRAM",
                format!("{:.2} / {:.1} GiB", snap.vram_used_gib, snap.vram_total_gib),
            ),
            ("Driver", hw.gpu_driver.clone()),
        ];
        if let Some(ref sec) = hw.gpu_secondary_name {
            gpu_rows.push(("Integrada", sec.clone()));
        }

        let vram_frac = if snap.vram_total_gib > 0.0 {
            Some(snap.vram_used_gib / snap.vram_total_gib)
        } else {
            None
        };

        let mut disk_rows: Vec<(&'static str, String)> = Vec::new();
        for d in &hw.disks {
            let temp_sfx = if d.transport == "NVMe" {
                snap.nvme_temp
                    .map(|t| format!(" · {:.0}°C", t))
                    .unwrap_or_default()
            } else {
                String::new()
            };
            disk_rows.push((
                d.transport,
                format!("{} · {}{}", d.model, fmt_storage(d.size_bytes), temp_sfx),
            ));
        }
        if let Some(io) = snap.disk_io.first() {
            disk_rows.push((
                "I/O ao vivo",
                format!(
                    "{} · L {} · E {}",
                    io.name,
                    fmt_rate(io.read_bps),
                    fmt_rate(io.write_bps)
                ),
            ));
        }
        disk_rows.push((
            "Raiz (/)",
            format!(
                "{:.1} / {:.1} GiB ({:.0}%)",
                snap.root_used_gib, snap.root_total_gib, snap.root_pct
            ),
        ));

        let display_str = if hw.displays.is_empty() {
            "—".into()
        } else {
            hw.displays.join(" · ")
        };

        div()
            .flex_1()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .px(px(14.0))
            .py(px(12.0))
            .overflow_hidden()
            // Row 1: CPU + GPU
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap(px(10.0))
                    .child(card(
                        "PROCESSADOR (CPU)",
                        vec![
                            ("Modelo", hw.cpu_model.clone()),
                            (
                                "Núcleos",
                                format!(
                                    "{} físicos / {} threads",
                                    hw.cpu_physical_cores, hw.cpu_logical_threads
                                ),
                            ),
                            ("Clock", cpu_clock),
                            (
                                "Cache L3",
                                if hw.cpu_l3_cache.is_empty() {
                                    "—".into()
                                } else {
                                    hw.cpu_l3_cache.clone()
                                },
                            ),
                            ("Sensor", cpu_temp),
                        ],
                        Some(snap.cpu_pct / 100.0),
                    ))
                    .child(card("PLACA DE VÍDEO (GPU)", gpu_rows, vram_frac)),
            )
            // Row 2: Memory + Motherboard/System
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap(px(10.0))
                    .child(card(
                        "MEMÓRIA",
                        vec![
                            (
                                "RAM Utilizável",
                                format!(
                                    "{:.2} / {:.1} GiB ({:.0}%)",
                                    snap.ram_used_gib, snap.ram_total_gib, snap.ram_pct
                                ),
                            ),
                            ("Cache / Buffers", format!("{:.2} GiB", snap.ram_cached_gib)),
                            (
                                "Swap (zram)",
                                format!(
                                    "{:.2} / {:.1} GiB ({:.0}%)",
                                    snap.swap_used_gib, snap.swap_total_gib, snap.swap_pct
                                ),
                            ),
                            ("Processos", format!("{} totais", snap.total_procs)),
                        ],
                        Some(snap.ram_pct / 100.0),
                    ))
                    .child(card(
                        "PLACA-MÃE & SISTEMA",
                        vec![
                            ("Placa-mãe", {
                                let b = format!(
                                    "{} {}",
                                    hw.board_vendor.split_whitespace().next().unwrap_or(""),
                                    hw.board_name
                                )
                                .trim()
                                .to_string();
                                match snap.board_temp {
                                    Some(t) => format!("{b} · {t:.0}°C"),
                                    None => b,
                                }
                            }),
                            ("BIOS", format!("{} ({})", hw.bios_version, hw.bios_date)),
                            ("Sistema", format!("{} ({})", hw.os_name, hw.arch)),
                            ("Kernel", hw.kernel_release.clone()),
                            (
                                "Host / Uptime",
                                format!("{} · {}", hw.hostname, fmt_uptime(snap.uptime_secs)),
                            ),
                        ],
                        None,
                    )),
            )
            // Row 3: Storage + Display
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap(px(10.0))
                    .child(card(
                        "ARMAZENAMENTO",
                        disk_rows,
                        Some(snap.root_pct / 100.0),
                    ))
                    .child(card(
                        "VÍDEO & REDE",
                        vec![
                            ("Monitor", display_str),
                            (
                                "Rede",
                                format!(
                                    "{} ({}) · {}",
                                    snap.net_iface, snap.net_kind, snap.net_local_ip
                                ),
                            ),
                            ("Gateway", snap.net_gateway.clone()),
                        ],
                        None,
                    )),
            )
    }
}
