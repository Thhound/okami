impl KomaView {
    fn refresh_volumes(&mut self, cx: &mut Context<Self>) {
        self.volume_generation += 1;
        let generation = self.volume_generation;
        cx.spawn(async move |this, cx| {
            let data = cx
                .background_executor()
                .spawn(async { okami_cho::audio::scan_mixer() })
                .await;
            let _ = this.update(cx, |v, cx| {
                if generation != v.volume_generation {
                    return;
                }
                v.volumes = data;
                cx.notify();
            });
        })
        .detach();
    }
    fn volume_panel(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        let mut panel = div().flex().flex_col().gap_2().text_size(px(13.));
        let mut rows = Vec::new();
        for (kind, devices) in [(0, &self.volumes.sinks), (1, &self.volumes.sources)] {
            for d in devices {
                rows.push((
                    kind,
                    d.name.clone(),
                    d.description
                        .trim_end_matches(" Estéreo analógico")
                        .trim_end_matches(" Analog Stereo")
                        .to_owned(),
                    d.is_default,
                    d.volume_pct,
                    d.muted,
                ));
            }
        }
        for a in &self.volumes.streams {
            rows.push((
                2,
                a.id.to_string(),
                if self
                    .volumes
                    .streams
                    .iter()
                    .filter(|s| s.app_name == a.app_name)
                    .count()
                    > 1
                {
                    format!("{} · #{}", a.app_name, a.id)
                } else {
                    a.app_name.clone()
                },
                false,
                a.volume_pct,
                a.muted,
            ));
        }
        if rows.is_empty() {
            return panel.child("Nenhum dispositivo disponível");
        }
        rows.sort_by_key(|r| match r.0 {
            2 => 0,
            0 => 1,
            _ => 2,
        });
        let mut group = div();
        let mut previous = None;
        for (i, (kind, id, label, default, pct, muted)) in rows.into_iter().enumerate() {
            if previous != Some(kind) {
                if previous.is_some() {
                    panel = panel.child(group);
                }
                previous = Some(kind);
                group = div()
                    .flex()
                    .flex_col()
                    .flex_shrink_0()
                    .gap_1()
                    .rounded(px(p.card_radius))
                    .bg(okami_ui::translucent_bg(&p))
                    .border_1()
                    .border_color(okami_ui::translucent_border(&p))
                    .p_2()
                    .child(
                        div()
                            .mt_1()
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(p.text_muted)
                            .text_size(px(11.))
                            .child(["Saídas", "Entradas", "Aplicativos"][kind as usize]),
                    );
            }
            let mut row = div().flex().items_center().gap_1();
            let icon = match (kind, muted) {
                (1, true) => "󰍭",
                (1, false) => "󰍬",
                (_, true) => "󰖁",
                _ => "󰕾",
            };
            for (j, title) in ["−", "+", icon].into_iter().enumerate() {
                let id = id.clone();
                row = row.child(
                    div()
                        .id(("volume", i * 3 + j))
                        .tab_index(0).border_1().border_color(rgba(0))
                        .focus_visible(move |s|s.border_color(p.accent))
                        .flex()
                        .items_center()
                        .justify_center()
                        .w(px(40.))
                        .h(px(40.))
                        .text_size(px(16.))
                        .rounded_md()
                        .bg(if j == 2 && muted {
                            p.selected
                        } else {
                            p.surface
                        })
                        .hover(move |s| s.bg(p.hover))
                        .cursor_pointer()
                        .child(title)
                        .on_click(cx.listener(move |v, _, _, cx| {
                            use okami_cho::audio::*;
                            let limit = if kind != 1 && okami_core::volume_limit() == "2" {
                                200
                            } else {
                                100
                            };
                            let next = if j == 0 {
                                pct.saturating_sub(5)
                            } else {
                                (pct + 5).min(limit)
                            };
                            let result = match (kind, j == 2) {
                                (0, true) => toggle_sink_mute(&id),
                                (1, true) => toggle_source_mute(&id),
                                (0, false) => set_sink_volume(&id, next),
                                (1, false) => set_source_volume(&id, next),
                                (_, mute) => id
                                    .parse()
                                    .map_err(|_| "Fluxo inválido".to_owned())
                                    .and_then(|id| {
                                        if mute {
                                            toggle_stream_mute(id)
                                        } else {
                                            set_stream_volume(id, next)
                                        }
                                    }),
                            };
                            okami_core::diagnostics::record(okami_core::diagnostics::Event::VolumeChange,result.is_err().then_some(-1));
                            if let Err(e) = result {
                                v.show_toast(e, false, cx);
                            }
                            v.refresh_volumes(cx);
                        })),
                );
            }
            let limit = if kind != 1 && okami_core::volume_limit() == "2" {
                200
            } else {
                100
            };
            let mut track = div().flex().items_center().flex_1().min_w_0().relative();
            for step in 1..=limit / 5 {
                let id = id.clone();
                let level = step * 5;
                track = track.child(
                    div()
                        .id(("level", i * 41 + step as usize))
                        .flex_1()
                        .py(px(18.))
                        .cursor_pointer()
                        .child(div().h(px(4.)).bg(if !muted && pct >= level {
                            p.accent
                        } else {
                            p.bar_track
                        }))
                        .on_click(cx.listener(move |v, _, _, cx| {
                            use okami_cho::audio::*;
                            let result = match kind {
                                0 => set_sink_volume(&id, level),
                                1 => set_source_volume(&id, level),
                                _ => id
                                    .parse()
                                    .map_err(|_| "Fluxo inválido".to_owned())
                                    .and_then(|id| set_stream_volume(id, level)),
                            };
                            okami_core::diagnostics::record(okami_core::diagnostics::Event::VolumeChange,result.is_err().then_some(-1));
                            if let Err(e) = result {
                                v.show_toast(e, false, cx);
                            }
                            v.refresh_volumes(cx);
                        })),
                );
            }
            let position = (pct.min(limit) as f32 / limit as f32).clamp(0.025, 0.975);
            track = track.child(
                div()
                    .absolute()
                    .left(gpui::relative(position))
                    .ml(px(-5.))
                    .size(px(11.))
                    .rounded_full()
                    .bg(if muted { p.text_muted } else { p.text }),
            );
            group = group.child(
                div()
                    .flex_shrink_0()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .rounded_md()
                    .bg(okami_ui::translucent_surface(&p))
                    .px_2()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .when(default, |d| {
                                d.child(div().text_size(px(10.)).text_color(p.accent).child("●"))
                            })
                            .child(div().flex_1().min_w_0().truncate().child(label))
                            .child(
                                div()
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .text_color(if muted { p.text_muted } else { p.text })
                                    .child(if muted {
                                        "Mudo".into()
                                    } else {
                                        format!("{pct}%")
                                    }),
                            ),
                    )
                    .child(div().flex().items_center().gap_1().child(track).child(row)),
            );
        }
        panel.child(group)
    }
}
