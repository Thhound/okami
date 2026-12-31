//! Mini-prévias visuais fiéis do layout real de cada um dos 9 apps da suíte Okami.
//! Usadas na aba exclusiva de Temas do `cho` para pré-visualizar qualquer tema em qualquer app antes de aplicar.

use gpui::{Div, FontWeight, div, prelude::*, px, relative};
use okami_theme::{AppId, ThemeSpec};

use crate::{UiPalette, app_brand_badge, app_brand_compact};

pub fn render_app_theme_preview(app: AppId, spec: &ThemeSpec) -> Div {
    let p = UiPalette::from_spec(spec);
    match app {
        AppId::Obi => preview_obi(&p),
        AppId::Fumi => div().p_4().bg(p.bg).text_color(p.text).child(app_brand_badge(app,&p)).child(div().text_color(p.accent).child("Notas · Projeto")).child("☐ Revisar as anotações"),
        AppId::Tana => preview_tana(&p),
        AppId::Mado => preview_mado(&p),
        AppId::Cho => preview_cho(&p),
        AppId::Koma => preview_koma(&p),
        AppId::Myaku => preview_myaku(&p),
        AppId::Miru => preview_miru(&p),
        AppId::Suzu => preview_suzu(&p),
        AppId::Hibiki => preview_hibiki(&p),
    }
}

fn bar_line(w_frac: f32, h: f32, color: gpui::Rgba) -> Div {
    div()
        .w(relative(w_frac))
        .h(px(h))
        .rounded(px(99.0))
        .bg(color)
}

fn preview_obi(p: &UiPalette) -> Div {
    // Mini desktop wallpaper backdrop + top Obi capsule bar
    div()
        .w_full()
        .h(px(164.0))
        .rounded(px(p.card_radius))
        .bg(p.rail)
        .border_1()
        .border_color(p.border_subtle)
        .p(px(10.0))
        .flex()
        .flex_col()
        .justify_between()
        .child(
            div()
                .w_full()
                .h(px(30.0))
                .px(px(6.0))
                .rounded(px(p.radius))
                .bg(p.bg)
                .border_1()
                .border_color(p.border_subtle)
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(5.0))
                        .child(app_brand_compact(AppId::Obi, p))
                        .child(
                            div()
                                .px(px(6.0))
                                .py(px(2.0))
                                .rounded(px(99.0))
                                .bg(p.selected)
                                .border_1()
                                .border_color(p.accent)
                                .text_size(px(9.5))
                                .font_weight(FontWeight::BOLD)
                                .text_color(p.accent)
                                .child("1 · tana"),
                        )
                        .child(
                            div()
                                .px(px(5.0))
                                .py(px(2.0))
                                .rounded(px(99.0))
                                .bg(p.surface)
                                .text_size(px(9.5))
                                .text_color(p.text_muted)
                                .child("2"),
                        )
                        .child(
                            div()
                                .px(px(5.0))
                                .py(px(2.0))
                                .rounded(px(99.0))
                                .bg(p.surface)
                                .text_size(px(9.5))
                                .text_color(p.text_muted)
                                .child("3"),
                        ),
                )
                .child(
                    div()
                        .px(px(8.0))
                        .py(px(2.0))
                        .rounded(px(99.0))
                        .bg(p.surface)
                        .text_size(px(10.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(p.accent)
                        .child("04:30"),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(5.0))
                        .text_size(px(9.5))
                        .text_color(p.text_muted)
                        .child("󰕾 64%")
                        .child("󰂚 2")
                        .child(
                            div()
                                .w(px(7.0))
                                .h(px(7.0))
                                .rounded(px(99.0))
                                .bg(p.ok),
                        ),
                ),
        )
        .child(
            div()
                .flex_1()
                .mt(px(10.0))
                .rounded(px(p.radius))
                .border_1()
                .border_color(p.border_subtle)
                .bg(p.surface)
                .p(px(10.0))
                .flex()
                .flex_col()
                .justify_center()
                .gap(px(6.0))
                .child(
                    div()
                        .text_size(px(10.0))
                        .text_color(p.text_muted)
                        .child("Barra superior LayerShell · workspaces, relógio, áudio, bandeja"),
                )
                .child(
                    div()
                        .flex()
                        .gap(px(6.0))
                        .child(
                            div()
                                .w(px(64.0))
                                .h(px(6.0))
                                .rounded(px(99.0))
                                .bg(p.accent),
                        )
                        .child(
                            div()
                                .w(px(44.0))
                                .h(px(6.0))
                                .rounded(px(99.0))
                                .bg(p.border),
                        ),
                ),
        )
}

fn preview_tana(p: &UiPalette) -> Div {
    div()
        .w_full()
        .h(px(164.0))
        .rounded(px(p.card_radius))
        .bg(p.rail)
        .border_1()
        .border_color(p.border_subtle)
        .p(px(7.0))
        .flex()
        .flex_row()
        .gap(px(7.0))
        .child(
            // Sidebar Ardia
            div()
                .w(px(98.0))
                .h_full()
                .flex()
                .flex_col()
                .gap(px(5.0))
                .p(px(4.0))
                .child(app_brand_badge(AppId::Tana, p))
                .child(
                    div()
                        .mt(px(4.0))
                        .px(px(6.0))
                        .py(px(3.0))
                        .rounded(px(p.radius))
                        .bg(p.selected)
                        .text_size(px(9.5))
                        .font_weight(FontWeight::BOLD)
                        .text_color(p.text)
                        .child("󰲋 Projetos"),
                )
                .child(
                    div()
                        .px(px(6.0))
                        .py(px(2.0))
                        .text_size(px(9.5))
                        .text_color(p.text_muted)
                        .child("󰇚 Downloads"),
                )
                .child(
                    div()
                        .mt(px(4.0))
                        .px(px(6.0))
                        .py(px(3.0))
                        .rounded(px(p.radius))
                        .bg(p.surface)
                        .border_1()
                        .border_color(p.ok)
                        .text_size(px(8.5))
                        .text_color(p.ok)
                        .child("● servidor TS"),
                ),
        )
        .child(
            // Floating file card
            div()
                .flex_1()
                .h_full()
                .rounded(px(p.card_radius - 2.0))
                .bg(p.bg)
                .border_1()
                .border_color(p.border_subtle)
                .p(px(8.0))
                .flex()
                .flex_col()
                .gap(px(5.0))
                .child(
                    div()
                        .px(px(8.0))
                        .py(px(3.0))
                        .rounded(px(99.0))
                        .bg(p.surface)
                        .text_size(px(9.5))
                        .text_color(p.text_muted)
                        .child("/home/demo › Projetos › okami"),
                )
                .child(
                    div()
                        .px(px(6.0))
                        .py(px(4.0))
                        .rounded(px(p.radius - 2.0))
                        .bg(p.selected)
                        .flex()
                        .justify_between()
                        .text_size(px(9.5))
                        .font_weight(FontWeight::BOLD)
                        .text_color(p.text)
                        .child("▾ crates/")
                        .child(div().text_color(p.accent).child("12 itens")),
                )
                .child(
                    div()
                        .px(px(14.0))
                        .py(px(3.0))
                        .flex()
                        .justify_between()
                        .text_size(px(9.5))
                        .text_color(p.text)
                        .child("󱘗 okami-theme")
                        .child(div().text_color(p.text_muted).child("14 KB")),
                )
                .child(
                    div()
                        .px(px(14.0))
                        .py(px(3.0))
                        .rounded(px(p.radius - 2.0))
                        .bg(p.surface_alt)
                        .flex()
                        .justify_between()
                        .text_size(px(9.5))
                        .text_color(p.text)
                        .child("󱘗 Cargo.toml")
                        .child(div().text_color(p.text_muted).child("1.2 KB")),
                ),
        )
}

fn preview_mado(p: &UiPalette) -> Div {
    div()
        .w_full()
        .h(px(164.0))
        .rounded(px(p.card_radius))
        .bg(p.rail)
        .border_1()
        .border_color(p.border_subtle)
        .p(px(7.0))
        .flex()
        .flex_row()
        .gap(px(7.0))
        .child(
            // Quiet left rail: mado badge, T3, Celular, quiet favorites + Power
            div()
                .w(px(56.0))
                .h_full()
                .flex()
                .flex_col()
                .items_center()
                .justify_between()
                .py(px(3.0))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap(px(4.0))
                        .child(app_brand_compact(AppId::Mado, p))
                        .child(
                            div()
                                .w(px(26.0))
                                .h(px(20.0))
                                .rounded(px(p.radius - 2.0))
                                .bg(p.accent)
                                .text_color(p.accent_fg)
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_size(px(9.0))
                                .font_weight(FontWeight::BOLD)
                                .child("T3"),
                        )
                        .child(
                            div()
                                .w(px(26.0))
                                .h(px(20.0))
                                .rounded(px(p.radius - 2.0))
                                .bg(p.surface)
                                .border_1()
                                .border_color(p.ok)
                                .text_color(p.ok)
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_size(px(10.0))
                                .child("󰄜"),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap(px(3.0))
                        .child(div().text_size(px(10.0)).text_color(p.text_muted).child("󰒓"))
                        .child(div().text_size(px(10.0)).text_color(p.danger).child("⏻")),
                ),
        )
        .child(
            // Floating launcher card with search pill + 1..9 quick favorites
            div()
                .flex_1()
                .h_full()
                .rounded(px(p.card_radius - 2.0))
                .bg(p.bg)
                .border_1()
                .border_color(p.border_subtle)
                .p(px(8.0))
                .flex()
                .flex_col()
                .gap(px(7.0))
                .child(
                    div()
                        .px(px(9.0))
                        .py(px(4.0))
                        .rounded(px(99.0))
                        .bg(p.surface)
                        .border_1()
                        .border_color(p.accent)
                        .text_size(px(9.5))
                        .text_color(p.text_muted)
                        .child("⌕ Buscar aplicativos..."),
                )
                .child(
                    div()
                        .flex()
                        .gap(px(6.0))
                        .child(
                            div()
                                .flex_1()
                                .p(px(6.0))
                                .rounded(px(p.radius - 2.0))
                                .bg(p.selected)
                                .text_size(px(9.0))
                                .font_weight(FontWeight::BOLD)
                                .text_color(p.text)
                                .child("1  Helium"),
                        )
                        .child(
                            div()
                                .flex_1()
                                .p(px(6.0))
                                .rounded(px(p.radius - 2.0))
                                .bg(p.surface)
                                .text_size(px(9.0))
                                .text_color(p.text)
                                .child("2  Discord"),
                        )
                        .child(
                            div()
                                .flex_1()
                                .p(px(6.0))
                                .rounded(px(p.radius - 2.0))
                                .bg(p.surface)
                                .text_size(px(9.0))
                                .text_color(p.text)
                                .child("3  Kitty"),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .gap(px(6.0))
                        .child(
                            div()
                                .flex_1()
                                .p(px(6.0))
                                .rounded(px(p.radius - 2.0))
                                .bg(p.surface_alt)
                                .text_size(px(9.0))
                                .text_color(p.text_muted)
                                .child("4  Steam"),
                        )
                        .child(
                            div()
                                .flex_1()
                                .p(px(6.0))
                                .rounded(px(p.radius - 2.0))
                                .bg(p.surface_alt)
                                .text_size(px(9.0))
                                .text_color(p.text_muted)
                                .child("5  Tana"),
                        )
                        .child(
                            div()
                                .flex_1()
                                .p(px(6.0))
                                .rounded(px(p.radius - 2.0))
                                .bg(p.surface_alt)
                                .text_size(px(9.0))
                                .text_color(p.text_muted)
                                .child("6  Blender"),
                        ),
                ),
        )
}

fn preview_cho(p: &UiPalette) -> Div {
    div()
        .w_full()
        .h(px(164.0))
        .rounded(px(p.card_radius))
        .bg(p.rail)
        .border_1()
        .border_color(p.border_subtle)
        .p(px(7.0))
        .flex()
        .flex_row()
        .gap(px(7.0))
        .child(
            div()
                .w(px(88.0))
                .h_full()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .p(px(3.0))
                .child(app_brand_badge(AppId::Cho, p))
                .child(
                    div()
                        .mt(px(4.0))
                        .px(px(6.0))
                        .py(px(3.0))
                        .rounded(px(p.radius - 1.0))
                        .bg(p.accent)
                        .text_size(px(9.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(p.accent_fg)
                        .child("󰏘 Temas"),
                )
                .child(div().px(px(6.0)).text_size(px(9.0)).text_color(p.text_muted).child("󰍹 Tela"))
                .child(div().px(px(6.0)).text_size(px(9.0)).text_color(p.text_muted).child("󰛳 Rede"))
                .child(div().px(px(6.0)).text_size(px(9.0)).text_color(p.text_muted).child("󰕾 Áudio")),
        )
        .child(
            div()
                .flex_1()
                .h_full()
                .rounded(px(p.card_radius - 2.0))
                .bg(p.bg)
                .border_1()
                .border_color(p.border_subtle)
                .p(px(9.0))
                .flex()
                .flex_col()
                .justify_between()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(6.0))
                        .child(
                            div()
                                .text_size(px(10.5))
                                .font_weight(FontWeight::BOLD)
                                .text_color(p.text)
                                .child("Configurações · Auto-save Lua"),
                        )
                        .child(bar_line(0.85, 6.0, p.surface_alt))
                        .child(bar_line(0.62, 6.0, p.surface)),
                )
                .child(
                    div()
                        .flex()
                        .justify_between()
                        .items_center()
                        .child(div().text_size(px(9.0)).text_color(p.ok).child("● Salvo em overrides.lua"))
                        .child(
                            div()
                                .px(px(8.0))
                                .py(px(3.0))
                                .rounded(px(99.0))
                                .bg(p.accent)
                                .text_size(px(9.0))
                                .font_weight(FontWeight::BOLD)
                                .text_color(p.accent_fg)
                                .child("Aplicar"),
                        ),
                ),
        )
}

fn preview_koma(p: &UiPalette) -> Div {
    div()
        .w_full()
        .h(px(164.0))
        .rounded(px(p.card_radius))
        .bg(p.rail)
        .border_1()
        .border_color(p.border_subtle)
        .p(px(8.0))
        .flex()
        .flex_col()
        .gap(px(7.0))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(app_brand_badge(AppId::Koma, p))
                .child(
                    div()
                        .flex()
                        .gap(px(4.0))
                        .child(
                            div()
                                .px(px(6.0))
                                .py(px(2.0))
                                .rounded(px(99.0))
                                .bg(p.accent)
                                .text_size(px(8.5))
                                .font_weight(FontWeight::BOLD)
                                .text_color(p.accent_fg)
                                .child("Sistema"),
                        )
                        .child(div().px(px(5.0)).py(px(2.0)).text_size(px(8.5)).text_color(p.text_muted).child("Servidor")),
                ),
        )
        .child(
            div()
                .flex_1()
                .rounded(px(p.card_radius - 2.0))
                .bg(p.bg)
                .border_1()
                .border_color(p.border_subtle)
                .p(px(8.0))
                .flex()
                .flex_col()
                .justify_between()
                .child(
                    div()
                        .flex()
                        .justify_between()
                        .items_center()
                        .child(div().text_size(px(12.0)).font_weight(FontWeight::BOLD).text_color(p.text).child("04:30"))
                        .child(div().text_size(px(9.0)).text_color(p.ok).child("● servidor TS")),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(5.0))
                        .child(
                            div()
                                .w_full()
                                .h(px(6.0))
                                .rounded(px(99.0))
                                .bg(p.bar_track)
                                .child(div().w(relative(0.45)).h_full().rounded(px(99.0)).bg(p.bar_fill)),
                        )
                        .child(
                            div()
                                .w_full()
                                .h(px(6.0))
                                .rounded(px(99.0))
                                .bg(p.bar_track)
                                .child(div().w(relative(0.68)).h_full().rounded(px(99.0)).bg(p.ok)),
                        ),
                ),
        )
}

fn preview_myaku(p: &UiPalette) -> Div {
    div()
        .w_full()
        .h(px(164.0))
        .rounded(px(p.card_radius))
        .bg(p.rail)
        .border_1()
        .border_color(p.border_subtle)
        .p(px(8.0))
        .flex()
        .flex_col()
        .gap(px(7.0))
        .child(
            div()
                .flex()
                .justify_between()
                .items_center()
                .child(app_brand_badge(AppId::Myaku, p))
                .child(div().text_size(px(9.0)).text_color(p.text_muted).child("RAM · CPU/GPU · Rede · Hardware")),
        )
        .child(
            div()
                .flex_1()
                .rounded(px(p.card_radius - 2.0))
                .bg(p.bg)
                .border_1()
                .border_color(p.border_subtle)
                .p(px(8.0))
                .flex()
                .flex_col()
                .justify_between()
                .child(
                    div()
                        .flex()
                        .gap(px(6.0))
                        .child(
                            div()
                                .flex_1()
                                .p(px(6.0))
                                .rounded(px(p.radius - 2.0))
                                .bg(p.surface)
                                .child(div().text_size(px(8.5)).text_color(p.text_muted).child("CPU"))
                                .child(div().text_size(px(11.0)).font_weight(FontWeight::BOLD).text_color(p.accent).child("14%")),
                        )
                        .child(
                            div()
                                .flex_1()
                                .p(px(6.0))
                                .rounded(px(p.radius - 2.0))
                                .bg(p.surface)
                                .child(div().text_size(px(8.5)).text_color(p.text_muted).child("RAM"))
                                .child(div().text_size(px(11.0)).font_weight(FontWeight::BOLD).text_color(p.text).child("3.8 GiB")),
                        )
                        .child(
                            div()
                                .flex_1()
                                .p(px(6.0))
                                .rounded(px(p.radius - 2.0))
                                .bg(p.surface)
                                .child(div().text_size(px(8.5)).text_color(p.text_muted).child("RX 6600"))
                                .child(div().text_size(px(11.0)).font_weight(FontWeight::BOLD).text_color(p.ok).child("42°C")),
                        ),
                )
                .child(
                    div()
                        .px(px(6.0))
                        .py(px(4.0))
                        .rounded(px(p.radius - 2.0))
                        .bg(p.selected)
                        .flex()
                        .justify_between()
                        .text_size(px(9.0))
                        .text_color(p.text)
                        .child("okami (tana)")
                        .child(div().text_color(p.accent).child("72 MiB")),
                ),
        )
}

fn preview_miru(p: &UiPalette) -> Div {
    div()
        .w_full()
        .h(px(164.0))
        .rounded(px(p.card_radius))
        .bg(p.rail)
        .border_1()
        .border_color(p.border_subtle)
        .p(px(8.0))
        .flex()
        .flex_col()
        .gap(px(6.0))
        .child(
            div()
                .flex()
                .justify_between()
                .items_center()
                .child(app_brand_badge(AppId::Miru, p))
                .child(
                    div()
                        .flex()
                        .gap(px(4.0))
                        .child(div().px(px(5.0)).py(px(2.0)).rounded(px(p.radius - 2.0)).bg(p.selected).text_size(px(8.5)).text_color(p.accent).child("↗ Seta"))
                        .child(div().px(px(5.0)).py(px(2.0)).rounded(px(p.radius - 2.0)).bg(p.surface).text_size(px(8.5)).text_color(p.text_muted).child("▭ Caixa"))
                        .child(div().px(px(6.0)).py(px(2.0)).rounded(px(99.0)).bg(p.accent).text_size(px(8.5)).font_weight(FontWeight::BOLD).text_color(p.accent_fg).child("✓ Copiar")),
                ),
        )
        .child(
            div()
                .flex_1()
                .rounded(px(p.card_radius - 2.0))
                .bg(p.bg)
                .border_1()
                .border_color(p.border_subtle)
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .w(px(140.0))
                        .h(px(72.0))
                        .rounded(px(p.radius))
                        .bg(p.surface)
                        .border_1()
                        .border_color(p.accent)
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(9.5))
                        .text_color(p.text_muted)
                        .child("󰈟 captura.png · 100%"),
                ),
        )
}

fn preview_suzu(p: &UiPalette) -> Div {
    div()
        .w_full()
        .h(px(164.0))
        .rounded(px(p.card_radius))
        .bg(p.rail)
        .border_1()
        .border_color(p.border_subtle)
        .p(px(10.0))
        .flex()
        .flex_col()
        .justify_between()
        .child(app_brand_badge(AppId::Suzu, p))
        .child(
            div()
                .w_full()
                .rounded(px(p.card_radius - 2.0))
                .bg(p.bg)
                .border_1()
                .border_color(p.accent)
                .p(px(10.0))
                .flex()
                .flex_col()
                .gap(px(5.0))
                .child(
                    div()
                        .flex()
                        .justify_between()
                        .child(div().text_size(px(10.0)).font_weight(FontWeight::BOLD).text_color(p.text).child("Transferência concluída"))
                        .child(div().text_size(px(8.5)).text_color(p.accent).child("agora")),
                )
                .child(
                    div()
                        .text_size(px(9.0))
                        .text_color(p.text_muted)
                        .child("HoundLauncher.apk enviado para android-demo via Tailscale."),
                )
                .child(
                    div()
                        .mt(px(3.0))
                        .w_full()
                        .h(px(3.0))
                        .rounded(px(99.0))
                        .bg(p.bar_track)
                        .child(div().w(relative(0.65)).h_full().rounded(px(99.0)).bg(p.accent)),
                ),
        )
        .child(div().text_size(px(8.5)).text_color(p.text_muted).child("Pausa automática ao passar o mouse"))
}

fn preview_hibiki(p: &UiPalette) -> Div {
    div()
        .w_full()
        .h(px(164.0))
        .rounded(px(p.card_radius))
        .bg(p.rail)
        .border_1()
        .border_color(p.border_subtle)
        .p(px(12.0))
        .flex()
        .flex_col()
        .justify_between()
        .child(app_brand_badge(AppId::Hibiki, p))
        .child(
            div()
                .mx_auto()
                .w(px(210.0))
                .px(px(14.0))
                .py(px(10.0))
                .rounded(px(p.card_radius))
                .bg(p.bg)
                .border_1()
                .border_color(p.border)
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(
                    div()
                        .flex()
                        .justify_between()
                        .items_center()
                        .child(div().text_size(px(10.5)).font_weight(FontWeight::BOLD).text_color(p.text).child("󰕾 Volume"))
                        .child(div().text_size(px(10.5)).font_weight(FontWeight::BOLD).text_color(p.accent).child("72%")),
                )
                .child(
                    div()
                        .w_full()
                        .h(px(6.0))
                        .rounded(px(99.0))
                        .bg(p.bar_track)
                        .child(div().w(relative(0.72)).h_full().rounded(px(99.0)).bg(p.accent)),
                ),
        )
        .child(div().text_size(px(8.5)).text_color(p.text_muted).child("Overlay flutuante · não rouba foco de jogos"))
}
