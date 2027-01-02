use super::*;

impl MyakuView {
    pub(super) fn render_bar(&self, frac: f32, height: f32) -> impl IntoElement {
        let p = self.palette;
        div()
            .w_full()
            .h(px(height))
            .bg(p.bar_track)
            .rounded(px(99.0))
            .overflow_hidden()
            .child(
                div()
                    .h_full()
                    .w(relative(frac.clamp(0.0, 1.0)))
                    .rounded(px(99.0))
                    .bg(p.bar_fill),
            )
    }

    pub(super) fn render_net_meter(&self, anim: &NetMeterAnim, height: f32) -> impl IntoElement {
        let p = self.palette;
        let usable_h = (height - 10.0).max(16.0);

        let inner = match self.settings.net_meter_style {
            NetMeterStyle::Onda => {
                // Smooth fine-stepped wave with translucent fill and bright 2px crest
                let mut steps = Vec::with_capacity(NET_METER_BINS * 2 - 1);
                for i in 0..NET_METER_BINS {
                    steps.push((anim.display[i], anim.peaks[i]));
                    if i + 1 < NET_METER_BINS {
                        let mid_v = (anim.display[i] + anim.display[i + 1]) * 0.5;
                        let mid_p = (anim.peaks[i] + anim.peaks[i + 1]) * 0.5;
                        steps.push((mid_v, mid_p));
                    }
                }
                let fill_col = okami_ui::with_alpha(p.accent, 0.26);
                let crest_col = p.accent;
                let peak_col = okami_ui::with_alpha(p.accent, 0.55);

                div()
                    .w_full()
                    .h_full()
                    .flex()
                    .flex_row()
                    .items_end()
                    .children(steps.into_iter().map(|(v, pk)| {
                        let body_h = (usable_h * v).max(if v > 0.005 { 2.0 } else { 1.0 });
                        let peak_y = (usable_h * pk).clamp(0.0, (usable_h - 2.0).max(0.0));
                        let show_peak = pk > v + 0.04;
                        div()
                            .flex_1()
                            .h_full()
                            .relative()
                            .flex()
                            .flex_col()
                            .justify_end()
                            .when(show_peak, |el| {
                                el.child(
                                    div()
                                        .absolute()
                                        .bottom(px(peak_y))
                                        .left_0()
                                        .right_0()
                                        .h(px(1.5))
                                        .bg(peak_col),
                                )
                            })
                            .child(
                                div()
                                    .w_full()
                                    .h(px(body_h))
                                    .bg(if v > 0.005 {
                                        fill_col
                                    } else {
                                        p.bar_track.into()
                                    })
                                    .border_t_2()
                                    .border_color(if v > 0.005 { crest_col } else { p.bar_track }),
                            )
                    }))
                    .into_any_element()
            }
            NetMeterStyle::Equalizador => div()
                .w_full()
                .h_full()
                .flex()
                .flex_row()
                .items_end()
                .gap(px(2.0))
                .children((0..NET_METER_BINS).map(|i| {
                    let v = anim.display[i];
                    let pk = anim.peaks[i];
                    let bar_h = (usable_h * v).max(if v > 0.005 { 3.0 } else { 1.5 });
                    let peak_y = (usable_h * pk).clamp(1.0, (usable_h - 2.0).max(1.0));
                    div()
                        .flex_1()
                        .h_full()
                        .relative()
                        .flex()
                        .flex_col()
                        .justify_end()
                        .when(pk > 0.02, |el| {
                            el.child(
                                div()
                                    .absolute()
                                    .bottom(px(peak_y))
                                    .left_0()
                                    .right_0()
                                    .h(px(2.0))
                                    .rounded(px(99.0))
                                    .bg(p.accent),
                            )
                        })
                        .child(
                            div()
                                .w_full()
                                .h(px(bar_h))
                                .rounded_t(px(3.0))
                                .bg(if v > 0.005 { p.bar_fill } else { p.bar_track }),
                        )
                }))
                .into_any_element(),
            NetMeterStyle::Fios => {
                let stem_col = okami_ui::with_alpha(p.accent, 0.65);
                let glow_col = okami_ui::with_alpha(p.accent, 0.30);
                div()
                    .w_full()
                    .h_full()
                    .relative()
                    .flex()
                    .flex_row()
                    .items_end()
                    .gap(px(1.5))
                    .child(
                        div()
                            .absolute()
                            .bottom_0()
                            .left_0()
                            .right_0()
                            .h(px(1.0))
                            .bg(p.bar_track),
                    )
                    .children((0..NET_METER_BINS).map(|i| {
                        let v = anim.display[i];
                        let pk = anim.peaks[i];
                        let active = v > 0.008;
                        let stem_h = (usable_h * v).max(0.0);
                        let peak_y = (usable_h * pk).clamp(0.0, (usable_h - 3.0).max(0.0));
                        div()
                            .flex_1()
                            .h_full()
                            .relative()
                            .flex()
                            .flex_col()
                            .items_center()
                            .justify_end()
                            .when(pk > v + 0.04, |el| {
                                el.child(
                                    div()
                                        .absolute()
                                        .bottom(px(peak_y))
                                        .w(px(3.0))
                                        .h(px(2.0))
                                        .rounded(px(99.0))
                                        .bg(glow_col),
                                )
                            })
                            .child(div().w(px(4.5)).h(px(4.5)).rounded(px(99.0)).bg(if active {
                                p.accent
                            } else {
                                p.bar_track
                            }))
                            .when(stem_h >= 1.0, |el| {
                                el.child(div().w(px(1.5)).h(px(stem_h)).bg(stem_col))
                            })
                    }))
                    .into_any_element()
            }
            NetMeterStyle::Blocos => {
                const LED_COLS: usize = 24;
                const LED_ROWS: usize = 8;
                let start = NET_METER_BINS.saturating_sub(LED_COLS);
                let unlit = okami_ui::with_alpha(p.bar_track, 0.50);

                div()
                    .w_full()
                    .h_full()
                    .flex()
                    .flex_row()
                    .gap(px(2.5))
                    .children((start..NET_METER_BINS).map(|i| {
                        let v = anim.display[i];
                        let pk = anim.peaks[i];
                        let lit = if v <= 0.01 {
                            0
                        } else {
                            ((v * LED_ROWS as f32).round() as usize).clamp(1, LED_ROWS)
                        };
                        let peak_row = if pk > 0.03 {
                            Some(
                                ((pk * LED_ROWS as f32).ceil() as usize)
                                    .saturating_sub(1)
                                    .min(LED_ROWS - 1),
                            )
                        } else {
                            None
                        };

                        div()
                            .flex_1()
                            .h_full()
                            .flex()
                            .flex_col_reverse()
                            .gap(px(1.5))
                            .children((0..LED_ROWS).map(|r| {
                                let cell_bg: gpui::Hsla = if r < lit {
                                    if r >= LED_ROWS - 1 {
                                        p.danger.into()
                                    } else if r >= LED_ROWS - 2 {
                                        p.warn.into()
                                    } else {
                                        p.bar_fill.into()
                                    }
                                } else if peak_row == Some(r) {
                                    p.accent.into()
                                } else {
                                    unlit
                                };
                                div().w_full().flex_1().rounded(px(1.5)).bg(cell_bg)
                            }))
                    }))
                    .into_any_element()
            }
        };

        div()
            .w_full()
            .h(px(height))
            .bg(p.bg)
            .border_1()
            .border_color(p.border_subtle)
            .rounded(px(p.radius))
            .px(px(4.0))
            .py(px(4.0))
            .overflow_hidden()
            .child(inner)
    }

    pub(super) fn render_sparkline(
        &self,
        values: &[f64],
        max_override: Option<f64>,
        height: f32,
    ) -> impl IntoElement {
        let p = self.palette;
        let max_val = max_override
            .unwrap_or_else(|| values.iter().copied().fold(0.0_f64, f64::max).max(1024.0));

        div()
            .w_full()
            .h(px(height))
            .bg(p.bg)
            .border_1()
            .border_color(p.border_subtle)
            .rounded(px(p.radius))
            .px(px(3.0))
            .py(px(3.0))
            .flex()
            .flex_row()
            .items_end()
            .gap(px(1.5))
            .children(values.iter().map(|&v| {
                let ratio = (v / max_val).clamp(0.0, 1.0) as f32;
                let bar_h = ((height - 6.0) * ratio).max(if v > 0.0 { 2.0 } else { 1.0 });
                div()
                    .flex_1()
                    .h(px(bar_h))
                    .bg(if v > 0.0 { p.bar_fill } else { p.bar_track })
            }))
    }
}
