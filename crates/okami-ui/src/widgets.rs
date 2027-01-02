//! Componentes de preferências. O aplicativo associa as ações aos elementos com ID.

use crate::UiPalette;
use gpui::{AnyElement, Div, ElementId, FontWeight, Stateful, div, prelude::*, px, relative};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BannerTone {
    Info,
    Ok,
    Warn,
    Danger,
}

pub fn section_header(title: impl Into<String>, p: &UiPalette) -> Div {
    div()
        .mb(px(8.0))
        .text_size(px(11.0))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(p.text_muted)
        .child(title.into())
}

pub fn settings_group(rows: Vec<AnyElement>, p: &UiPalette) -> Div {
    let mut group = div()
        .flex()
        .flex_col()
        .bg(p.surface)
        .border_1()
        .border_color(p.border_subtle)
        .rounded(px(p.card_radius))
        .overflow_hidden();

    for (index, row) in rows.into_iter().enumerate() {
        if index > 0 {
            group = group.child(
                div()
                    .h(px(1.0))
                    .flex_shrink_0()
                    .ml(px(16.0))
                    .bg(p.border_subtle),
            );
        }
        group = group.child(row);
    }
    group
}

pub fn settings_row(
    id: impl Into<ElementId>,
    title: impl Into<String>,
    subtitle: Option<String>,
    control: AnyElement,
    draft: bool,
    interactive: bool,
    p: &UiPalette,
) -> Stateful<Div> {
    let labels = div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .gap(px(2.0))
        .child(
            div()
                .text_size(px(13.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(p.text)
                .child(title.into()),
        )
        .when_some(subtitle, |labels, subtitle| {
            labels.child(
                div()
                    .text_size(px(11.5))
                    .text_color(p.text_muted)
                    .child(subtitle),
            )
        });

    div()
        .id(id)
        .relative()
        .flex()
        .items_center()
        .gap(px(12.0))
        .min_h(px(48.0))
        .px(px(16.0))
        .py(px(10.0))
        .when(interactive, |row| {
            row.cursor_pointer().hover(|style| style.bg(p.hover))
        })
        .when(draft, |row| {
            row.child(
                div()
                    .absolute()
                    .left_0()
                    .top_0()
                    .bottom_0()
                    .w(px(2.0))
                    .bg(p.accent),
            )
        })
        .child(labels)
        .child(div().flex().items_center().flex_shrink_0().child(control))
}

pub fn toggle_switch(id: impl Into<ElementId>, checked: bool, p: &UiPalette) -> Stateful<Div> {
    let track = div()
        .flex()
        .items_center()
        .w(px(38.0))
        .h(px(22.0))
        .rounded_full()
        .when(checked, |track| {
            track.justify_end().px(px(3.0)).bg(p.accent)
        })
        .when(!checked, |track| {
            track
                .px(px(2.0))
                .bg(p.bar_track)
                .border_1()
                .border_color(p.border)
        })
        .child(
            div()
                .size(px(16.0))
                .rounded_full()
                .bg(if checked { p.accent_fg } else { p.bg }),
        );

    div()
        .id(id)
        .min_w(px(44.0))
        .min_h(px(32.0))
        .flex()
        .items_center()
        .justify_end()
        .cursor_pointer()
        .child(track)
}

pub fn segmented_group(items: Vec<AnyElement>, p: &UiPalette) -> Div {
    div()
        .flex()
        .items_center()
        .p(px(3.0))
        .gap(px(2.0))
        .rounded(px(p.radius))
        .bg(p.bar_track)
        .children(items)
}

pub fn segmented_item(
    id: impl Into<ElementId>,
    label: impl Into<String>,
    active: bool,
    p: &UiPalette,
) -> Stateful<Div> {
    div()
        .id(id)
        .cursor_pointer()
        .px(px(10.0))
        .py(px(5.0))
        .rounded(px((p.radius - 3.0).max(0.0)))
        .border_1()
        .border_color(gpui::transparent_black())
        .text_size(px(12.0))
        .text_color(p.text_muted)
        .when(active, |item| {
            item.bg(p.surface)
                .border_color(p.border)
                .text_color(p.text)
                .font_weight(FontWeight::SEMIBOLD)
        })
        .when(!active, |item| item.hover(|style| style.bg(p.hover)))
        .child(label.into())
}

pub fn value_bar(fraction: f32, p: &UiPalette) -> Div {
    div()
        .w_full()
        .h(px(5.0))
        .rounded_full()
        .bg(p.bar_track)
        .child(
            div()
                .h_full()
                .w(relative(fraction.clamp(0.0, 1.0)))
                .rounded_full()
                .bg(p.accent),
        )
}

pub fn tab_strip_item(
    id: impl Into<ElementId>,
    label: impl Into<String>,
    active: bool,
    p: &UiPalette,
) -> Stateful<Div> {
    div()
        .id(id)
        .cursor_pointer()
        .px(px(12.0))
        .py(px(8.0))
        .text_size(px(13.0))
        .text_color(if active { p.text } else { p.text_muted })
        .border_b_2()
        .border_color(if active {
            p.accent
        } else {
            gpui::transparent_black().into()
        })
        .child(label.into())
}

pub fn disclosure_chevron(p: &UiPalette) -> Div {
    div()
        .flex()
        .items_center()
        .justify_center()
        .size(px(18.0))
        .text_size(px(16.0))
        .text_color(p.text_muted)
        .child("›")
}

pub fn inline_banner(message: impl Into<String>, tone: BannerTone, p: &UiPalette) -> Div {
    let color = match tone {
        BannerTone::Info => p.accent,
        BannerTone::Ok => p.ok,
        BannerTone::Warn => p.warn,
        BannerTone::Danger => p.danger,
    };
    div()
        .bg(p.surface_alt)
        .border_l(px(3.0))
        .border_color(color)
        .px(px(12.0))
        .py(px(10.0))
        .text_size(px(13.0))
        .text_color(p.text)
        .child(message.into())
}
