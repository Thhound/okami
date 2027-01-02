const VOLUMES_MIN_H: f32 = 210.0;
const VOLUMES_MAX_H: f32 = 620.0;
const VOLUMES_CHROME_H: f32 = 112.0;
const VOLUMES_GROUP_H: f32 = 30.0;
const VOLUMES_ITEM_H: f32 = 56.0;

fn preferred_volumes_height(groups: usize, items: usize, max_h: f32) -> f32 {
    let upper = max_h.min(VOLUMES_MAX_H).max(0.0);
    let lower = VOLUMES_MIN_H.min(upper);
    let raw = VOLUMES_CHROME_H
        + (groups as f32) * VOLUMES_GROUP_H
        + (items as f32) * VOLUMES_ITEM_H;
    raw.clamp(lower, upper)
}

impl KomaView {
    fn volume_counts(&self) -> (usize, usize) {
        let mut groups = 0usize;
        if !self.volumes.streams.is_empty() {
            groups += 1;
        }
        if !self.volumes.sinks.is_empty() {
            groups += 1;
        }
        if !self.volumes.sources.is_empty() {
            groups += 1;
        }
        let items =
            self.volumes.streams.len() + self.volumes.sinks.len() + self.volumes.sources.len();
        (groups, items)
    }

    fn volume_limit_for(kind: u8) -> u32 {
        if kind != 1 && okami_core::volume_limit() == "2" {
            200
        } else {
            100
        }
    }

    fn current_volume_pct(&self, kind: u8, id: &str) -> Option<u32> {
        match kind {
            0 => self
                .volumes
                .sinks
                .iter()
                .find(|d| d.name == id)
                .map(|d| d.volume_pct),
            1 => self
                .volumes
                .sources
                .iter()
                .find(|d| d.name == id)
                .map(|d| d.volume_pct),
            _ => id.parse::<u32>().ok().and_then(|sid| {
                self.volumes
                    .streams
                    .iter()
                    .find(|s| s.id == sid)
                    .map(|s| s.volume_pct)
            }),
        }
    }

    fn apply_volume_level(&mut self, kind: u8, id: &str, level: u32, cx: &mut Context<Self>) {
        use okami_cho::audio::*;
        let limit = Self::volume_limit_for(kind);
        let level = level.min(limit);
        match kind {
            0 => {
                if let Some(d) = self.volumes.sinks.iter_mut().find(|d| d.name == id) {
                    d.volume_pct = level;
                }
            }
            1 => {
                if let Some(d) = self.volumes.sources.iter_mut().find(|d| d.name == id) {
                    d.volume_pct = level;
                }
            }
            _ => {
                if let Ok(sid) = id.parse::<u32>() {
                    if let Some(s) = self.volumes.streams.iter_mut().find(|s| s.id == sid) {
                        s.volume_pct = level;
                    }
                }
            }
        }
        cx.notify();

        let result = match kind {
            0 => set_sink_volume(id, level),
            1 => set_source_volume(id, level),
            _ => id
                .parse()
                .map_err(|_| "Fluxo inválido".to_owned())
                .and_then(|sid| set_stream_volume(sid, level)),
        };
        okami_core::diagnostics::record(
            okami_core::diagnostics::Event::VolumeChange,
            result.is_err().then_some(-1),
        );
        if let Err(e) = result {
            self.show_toast(e, false, cx);
        }
        self.refresh_volumes(cx);
    }

    fn toggle_volume_mute(&mut self, kind: u8, id: &str, cx: &mut Context<Self>) {
        use okami_cho::audio::*;
        let result = match kind {
            0 => toggle_sink_mute(id),
            1 => toggle_source_mute(id),
            _ => id
                .parse()
                .map_err(|_| "Fluxo inválido".to_owned())
                .and_then(toggle_stream_mute),
        };
        okami_core::diagnostics::record(
            okami_core::diagnostics::Event::VolumeChange,
            result.is_err().then_some(-1),
        );
        if let Err(e) = result {
            self.show_toast(e, false, cx);
        }
        self.refresh_volumes(cx);
    }

    fn select_default_device(&mut self, kind: u8, id: &str, cx: &mut Context<Self>) {
        use okami_cho::audio::*;
        let result = match kind {
            0 => set_default_sink(id),
            1 => set_default_source(id),
            _ => return,
        };
        okami_core::diagnostics::record(
            okami_core::diagnostics::Event::VolumeChange,
            result.is_err().then_some(-1),
        );
        if let Err(e) = result {
            self.show_toast(e, false, cx);
        }
        self.refresh_volumes(cx);
    }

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
        let mut panel = div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .pb(px(12.))
            .text_size(px(12.5));

        let mut rows = Vec::new();
        for (kind, devices) in [(0u8, &self.volumes.sinks), (1u8, &self.volumes.sources)] {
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
                2u8,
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
            return panel.child(
                div()
                    .w_full()
                    .p(px(14.))
                    .text_size(px(11.5))
                    .text_color(p.text_muted)
                    .child("Nenhum dispositivo disponível"),
            );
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
                    panel = panel.child(group).child(
                        div().w_full().h(px(1.)).flex_shrink_0().bg(p.hairline),
                    );
                }
                previous = Some(kind);
                group = div()
                    .flex()
                    .flex_col()
                    .flex_shrink_0()
                    .gap(px(6.))
                    .px(px(4.))
                    .child(
                        div()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.text_tertiary)
                            .text_size(px(10.5))
                            .child(["Saídas", "Entradas", "Aplicativos"][kind as usize]),
                    );
            }

            let limit = Self::volume_limit_for(kind);
            let icon = match (kind, muted) {
                (1, true) => "󰍭",
                (1, false) => "󰍬",
                (_, true) => "󰖁",
                _ => "󰕾",
            };

            let id_default = id.clone();
            let id_mute = id.clone();
            let id_dec = id.clone();
            let id_inc = id.clone();

            let left_label = if kind == 0 || kind == 1 {
                div()
                    .id(("vol-default", i))
                    .tab_index(0)
                    .flex()
                    .items_center()
                    .gap(px(5.))
                    .flex_1()
                    .min_w_0()
                    .rounded(px(p.radius_sm))
                    .px(px(2.))
                    .py(px(1.))
                    .border_1()
                    .border_color(rgba(0))
                    .focus_visible(move |s| s.border_color(p.accent))
                    .when(!default, |el| {
                        el.cursor_pointer()
                            .hover(move |s| s.bg(p.hover))
                            .on_click(cx.listener(move |v, _, _, cx| {
                                v.select_default_device(kind, &id_default, cx);
                            }))
                    })
                    .when(default, |el| {
                        el.child(
                            div()
                                .text_size(px(9.))
                                .text_color(p.accent)
                                .flex_shrink_0()
                                .child("●"),
                        )
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(12.5))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(if muted { p.text_muted } else { p.text })
                            .child(label),
                    )
                    .into_any_element()
            } else {
                div()
                    .flex()
                    .items_center()
                    .gap(px(5.))
                    .flex_1()
                    .min_w_0()
                    .px(px(2.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(12.5))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(if muted { p.text_muted } else { p.text })
                            .child(label),
                    )
                    .into_any_element()
            };

            let line_1 = div()
                .h(px(26.))
                .flex()
                .items_center()
                .justify_between()
                .gap(px(6.))
                .child(left_label)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(4.))
                        .flex_shrink_0()
                        .child(
                            div()
                                .min_w(px(34.))
                                .text_right()
                                .text_size(px(11.5))
                                .text_color(p.text_muted)
                                .child(if muted {
                                    "Mudo".to_owned()
                                } else {
                                    format!("{pct}%")
                                }),
                        )
                        .child(
                            div()
                                .id(("vol-mute", i))
                                .tab_index(0)
                                .w(px(26.))
                                .h(px(26.))
                                .rounded_full()
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .border_1()
                                .border_color(if muted { p.accent } else { rgba(0) })
                                .focus_visible(move |s| s.border_color(p.accent))
                                .bg(if muted { p.selected } else { rgba(0) })
                                .hover(move |s| s.bg(p.hover))
                                .text_size(px(13.))
                                .text_color(if muted { p.accent } else { p.text_muted })
                                .child(icon)
                                .on_click(cx.listener(move |v, _, _, cx| {
                                    v.toggle_volume_mute(kind, &id_mute, cx);
                                })),
                        ),
                );

            let ratio = (pct.min(limit) as f32 / limit as f32).clamp(0.0, 1.0);
            let thumb_pos = ratio.clamp(0.025, 0.975);
            let fill_color = if muted { p.text_muted } else { p.accent };

            let mut hitbox = div()
                .absolute()
                .inset_0()
                .h(px(22.))
                .flex()
                .items_center();
            let steps = limit / 5;
            for step in 0..=steps {
                let id_down = id.clone();
                let id_move = id.clone();
                let level = step * 5;
                hitbox = hitbox.child(
                    div()
                        .id(("vol-step", i * 42 + step as usize))
                        .flex_1()
                        .h(px(22.))
                        .cursor_pointer()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |v, _, _, cx| {
                                v.apply_volume_level(kind, &id_down, level, cx);
                            }),
                        )
                        .on_mouse_move(cx.listener(
                            move |v, ev: &gpui::MouseMoveEvent, _, cx| {
                                if ev.pressed_button == Some(MouseButton::Left)
                                    && v.current_volume_pct(kind, &id_move) != Some(level)
                                {
                                    v.apply_volume_level(kind, &id_move, level, cx);
                                }
                            },
                        )),
                );
            }

            let slider = div()
                .flex_1()
                .min_w_0()
                .h(px(22.))
                .relative()
                .flex()
                .items_center()
                .child(
                    div()
                        .w_full()
                        .h(px(3.))
                        .rounded_full()
                        .bg(p.bar_track)
                        .overflow_hidden()
                        .child(
                            div()
                                .h_full()
                                .w(gpui::relative(ratio))
                                .rounded_full()
                                .bg(fill_color),
                        ),
                )
                .child(
                    div()
                        .absolute()
                        .left(gpui::relative(thumb_pos))
                        .ml(px(-4.))
                        .size(px(8.))
                        .rounded_full()
                        .bg(fill_color),
                )
                .child(hitbox);

            let btn_dec = div()
                .id(("vol-dec", i))
                .tab_index(0)
                .size(px(20.))
                .rounded(px(4.))
                .flex()
                .items_center()
                .justify_center()
                .flex_shrink_0()
                .cursor_pointer()
                .text_size(px(13.))
                .text_color(p.text_tertiary)
                .focus_visible(move |s| s.text_color(p.accent))
                .hover(move |s| s.bg(p.hover).text_color(p.text))
                .child("−")
                .on_click(cx.listener(move |v, _, _, cx| {
                    let next = pct.saturating_sub(5);
                    v.apply_volume_level(kind, &id_dec, next, cx);
                }));

            let btn_inc = div()
                .id(("vol-inc", i))
                .tab_index(0)
                .size(px(20.))
                .rounded(px(4.))
                .flex()
                .items_center()
                .justify_center()
                .flex_shrink_0()
                .cursor_pointer()
                .text_size(px(13.))
                .text_color(p.text_tertiary)
                .focus_visible(move |s| s.text_color(p.accent))
                .hover(move |s| s.bg(p.hover).text_color(p.text))
                .child("+")
                .on_click(cx.listener(move |v, _, _, cx| {
                    let next = (pct + 5).min(limit);
                    v.apply_volume_level(kind, &id_inc, next, cx);
                }));

            let line_2 = div()
                .h(px(22.))
                .on_scroll(cx.listener(move |v, ev: &gpui::ScrollEvent, _, cx| {
                    let dy = ev.delta.pixel_delta(px(1.)).y;
                    if dy == px(0.) {
                        return;
                    }
                    cx.stop_propagation();
                    if let Some(current) = v.current_volume_pct(kind, &id) {
                        let next = if dy > px(0.) {
                            (current + 5).min(limit)
                        } else {
                            current.saturating_sub(5)
                        };
                        if next != current {
                            v.apply_volume_level(kind, &id, next, cx);
                        }
                    }
                }))
                .flex()
                .items_center()
                .gap(px(8.))
                .child(btn_dec)
                .child(slider)
                .child(btn_inc);

            let item = div()
                .flex_shrink_0()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(line_1)
                .child(line_2);

            group = group.child(item);
        }

        panel.child(group)
    }
}

#[cfg(test)]
mod volumes_tests {
    use super::*;

    #[test]
    fn preferred_volumes_height_scales_without_clipping_or_overflow() {
        let max_h = 900.0;

        let h0 = preferred_volumes_height(0, 0, max_h);
        assert_eq!(h0, VOLUMES_MIN_H);
        assert!(h0 <= max_h);

        let h1 = preferred_volumes_height(1, 1, max_h);
        assert!(h1 >= VOLUMES_MIN_H);
        assert!(h1 >= VOLUMES_CHROME_H + VOLUMES_GROUP_H + VOLUMES_ITEM_H);
        assert!(h1 <= max_h);

        let h4 = preferred_volumes_height(2, 4, max_h);
        assert!(h4 > h1);
        assert!(h4 >= VOLUMES_CHROME_H + 2.0 * VOLUMES_GROUP_H + 4.0 * VOLUMES_ITEM_H);
        assert!(h4 <= VOLUMES_MAX_H.min(max_h));

        let h12 = preferred_volumes_height(3, 12, max_h);
        assert_eq!(h12, VOLUMES_MAX_H);
        assert!(h12 <= max_h);

        let compact_max = 420.0;
        let h12_compact = preferred_volumes_height(3, 12, compact_max);
        assert_eq!(h12_compact, compact_max);
    }

    #[test]
    fn popup_background_opacity_is_readable() {
        assert!(
            POPUP_BG_ALPHA >= 0.94,
            "POPUP_BG_ALPHA ({POPUP_BG_ALPHA}) must be >= 0.94 for legibility"
        );
        assert!(POPUP_BG_ALPHA <= 1.0);
    }
}
