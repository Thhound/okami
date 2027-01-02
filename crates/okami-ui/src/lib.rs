//! Okami UI — Design System inspirado no navegador Ardia para GPUI 0.3.0.
//!
//! Princípios:
//! - Assinatura fixa do nome do aplicativo sempre no canto superior esquerdo (`app_brand_badge`).
//! - Arquitetura Ardia em 3 camadas: moldura/rail calma (`rail`) → cartão principal flutuante
//!   arredondado (`bg` + `card_radius`) → controles/pills sutis (`surface`, `surface_alt`, `radius`).
//! - Prévia visual independente do layout real de cada um dos 9 apps para a aba de Temas do Cho.

pub mod previews;
pub mod icons;
pub mod typeface;
pub mod widgets;

use gpui::{
    BoxShadow, Div, FontWeight, Hsla, Rgba, div, point, prelude::*, px, rgb,
};
use okami_core::lua_config::{resolve_theme_for, theme_signature};
use okami_theme::{AppId, ThemeSpec};

/// Paleta semântica unificada v2 usada por todos os 10 aplicativos da suíte Okami.
#[derive(Clone, Copy, Debug)]
pub struct UiPalette {
    pub rail: Rgba,
    pub bg: Rgba,
    pub surface: Rgba,
    pub surface_alt: Rgba,
    pub surface_elevated: Rgba,
    pub surface_recessed: Rgba,
    pub selected: Rgba,
    pub hover: Rgba,
    pub border: Rgba,
    pub border_subtle: Rgba,
    pub hairline: Rgba,
    pub border_strong: Rgba,
    pub text: Rgba,
    pub text_muted: Rgba,
    pub text_tertiary: Rgba,
    pub accent: Rgba,
    pub accent_fg: Rgba,
    pub accent_subtle: Rgba,
    pub bar_track: Rgba,
    pub bar_fill: Rgba,
    pub danger: Rgba,
    pub danger_bg: Rgba,
    pub ok: Rgba,
    pub ok_bg: Rgba,
    pub warn: Rgba,
    pub warn_bg: Rgba,
    pub shadow_color: Rgba,
    pub shadow_alpha: f32,
    pub radius: f32,
    pub radius_sm: f32,
    pub card_radius: f32,
    pub radius_lg: f32,
    pub is_dark: bool,
    pub is_editorial: bool,
    pub font_family: &'static str,
}

impl UiPalette {
    pub fn from_spec(spec: &ThemeSpec) -> Self {
        Self {
            rail: rgb(spec.rail),
            bg: rgb(spec.bg),
            surface: rgb(spec.surface),
            surface_alt: rgb(spec.surface_alt),
            surface_elevated: rgb(if spec.surface_elevated != 0 { spec.surface_elevated } else { spec.surface }),
            surface_recessed: rgb(if spec.surface_recessed != 0 { spec.surface_recessed } else { spec.bar_track }),
            selected: rgb(spec.selected),
            hover: rgb(spec.hover),
            border: rgb(spec.border),
            border_subtle: rgb(spec.border_subtle),
            hairline: rgb(if spec.hairline != 0 { spec.hairline } else { spec.border_subtle }),
            border_strong: rgb(if spec.border_strong != 0 { spec.border_strong } else { spec.border }),
            text: rgb(typeface::COLORS[typeface::Typography::current().color].unwrap_or(spec.text)),
            text_muted: rgb(spec.text_muted),
            text_tertiary: rgb(if spec.text_tertiary != 0 { spec.text_tertiary } else { spec.text_muted }),
            accent: rgb(spec.accent),
            accent_fg: rgb(spec.accent_fg),
            accent_subtle: rgb(if spec.accent_subtle != 0 { spec.accent_subtle } else { spec.selected }),
            bar_track: rgb(spec.bar_track),
            bar_fill: rgb(spec.bar_fill),
            danger: rgb(spec.danger),
            danger_bg: rgb(spec.danger_bg),
            ok: rgb(spec.ok),
            ok_bg: rgb(if spec.ok_bg != 0 { spec.ok_bg } else { spec.surface }),
            warn: rgb(spec.warn),
            warn_bg: rgb(if spec.warn_bg != 0 { spec.warn_bg } else { spec.surface }),
            shadow_color: rgb(spec.shadow_color),
            shadow_alpha: if spec.shadow_alpha > 0.0 { spec.shadow_alpha } else if spec.is_dark() { 0.24 } else { 0.08 },
            radius: spec.radius,
            radius_sm: if spec.radius_sm > 0.0 { spec.radius_sm } else { (spec.radius - 1.0).max(4.0) },
            card_radius: spec.card_radius,
            radius_lg: if spec.radius_lg > 0.0 { spec.radius_lg } else { spec.card_radius + 3.0 },
            is_dark: spec.is_dark(),
            is_editorial: spec.is_editorial,
            font_family: typeface::FONTS[typeface::Typography::current().font],
        }
    }

    pub fn for_app(app: AppId) -> Self {
        Self::from_spec(&resolve_theme_for(app))
    }

    pub fn current_signature() -> u64 {
        theme_signature()
    }
}

/// Sombra quente/suave para grupos de lista e cartões (evita visual chapado).
pub fn card_shadow(p: &UiPalette) -> Vec<BoxShadow> {
    vec![BoxShadow {
        color: with_alpha(p.shadow_color, p.shadow_alpha),
        offset: point(px(0.0), px(1.5)),
        blur_radius: px(4.0),
        spread_radius: px(0.0),
        inset: false,
    }]
}

/// Sombra mais marcada para popovers, dropdowns e modais flutuantes.
pub fn popover_shadow(p: &UiPalette) -> Vec<BoxShadow> {
    vec![BoxShadow {
        color: with_alpha(p.shadow_color, (p.shadow_alpha * 1.6).min(0.45)),
        offset: point(px(0.0), px(6.0)),
        blur_radius: px(18.0),
        spread_radius: px(0.0),
        inset: false,
    }]
}

/// Selo fixo no canto superior esquerdo com o nome do app e ponto de acento do tema (padrão Okami/Ardia).
pub fn app_brand_badge(app: AppId, p: &UiPalette) -> Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .child(
            div()
                .w(px(7.0))
                .h(px(7.0))
                .rounded(px(99.0))
                .bg(p.accent)
                .flex_shrink_0(),
        )
        .child(
            div()
                .text_size(px(12.0))
                .font_weight(FontWeight::BOLD)
                .text_color(p.text)
                .child(format!("{}{}",icons::glyph(app.key(),""),app.display_name())),
        )
}

/// Versão compacta do selo para superfícies estreitas (ex.: Obi, Hibiki, trilho fino do Mado).
pub fn app_brand_compact(app: AppId, p: &UiPalette) -> Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(4.0))
        .px(px(6.0))
        .py(px(2.0))
        .rounded(px(99.0))
        .bg(p.surface)
        .border_1()
        .border_color(p.border_subtle)
        .child(
            div()
                .w(px(6.0))
                .h(px(6.0))
                .rounded(px(99.0))
                .bg(p.accent)
                .flex_shrink_0(),
        )
        .child(
            div()
                .text_size(px(10.0))
                .font_weight(FontWeight::BOLD)
                .text_color(p.text)
                .child(format!("{}{}",icons::glyph(app.key(),""),app.display_name())),
        )
}

/// Cartão principal flutuante estilo Ardia (arredondado + borda sutil 1px sobre a moldura `rail`).
pub fn ardia_card(p: &UiPalette) -> Div {
    div()
        .bg(p.bg)
        .border_1()
        .border_color(p.border_subtle)
        .rounded(px(p.card_radius))
        .overflow_hidden()
}

/// Pill discreto para tags, atalhos e indicadores.
pub fn ardia_pill(label: impl Into<String>, active: bool, p: &UiPalette) -> Div {
    div()
        .px(px(8.0))
        .py(px(2.5))
        .rounded(px(99.0))
        .border_1()
        .border_color(if active { p.accent } else { p.border_subtle })
        .bg(if active { p.accent } else { p.surface })
        .text_size(px(10.0))
        .font_weight(FontWeight::BOLD)
        .text_color(if active { p.accent_fg } else { p.text_muted })
        .child(label.into())
}

/// Converte um `Rgba` da paleta para `Hsla` com transparência customizada (0.0..=1.0).
pub fn with_alpha(color: Rgba, alpha: f32) -> Hsla {
    let mut h: Hsla = color.into();
    h.a = alpha.clamp(0.0, 1.0);
    h
}

/// Superfície translúcida para cards e controles sobre janelas transparentes (respeita `appearance.json`).
pub fn translucent_bg(p: &UiPalette) -> Hsla {
    let alpha = okami_core::appearance::effective_alpha(p.is_dark);
    with_alpha(p.bg, alpha)
}

pub fn translucent_surface(p: &UiPalette) -> Hsla {
    let base = okami_core::appearance::effective_alpha(p.is_dark);
    let alpha = (base - 0.08).max(if p.is_dark { 0.72 } else { 0.88 });
    with_alpha(p.surface, alpha)
}

pub fn translucent_border(p: &UiPalette) -> Hsla {
    with_alpha(p.border_subtle, 0.0)
}

/// Track the mapped output, whose logical size can change after a scale change.
/// Remember the request so compositor constraints cannot cause a resize loop.
#[derive(Default)]
pub struct PopupSize(Option<gpui::Size<gpui::Pixels>>);

impl PopupSize {
    fn target(area: gpui::Size<gpui::Pixels>, preferred: (f32, f32), margins: (f32, f32)) -> gpui::Size<gpui::Pixels> {
        gpui::size(
            px(preferred.0.min((f32::from(area.width) - margins.0).max(1.))),
            px(preferred.1.min((f32::from(area.height) - margins.1).max(1.))),
        )
    }

    pub fn fit(
        &mut self,
        window: &mut gpui::Window,
        cx: &gpui::App,
        preferred: (f32, f32),
        margins: (f32, f32),
    ) {
        let Some(display) = window.display(cx) else { return };
        let size = Self::target(display.bounds().size, preferred, margins);
        if self.0 != Some(size) {
            self.0 = Some(size);
            if window.viewport_size() != size {
                window.resize(size);
            }
        }
    }
}

#[test]
fn layer_size_respects_margins_and_restores_preferred_bounds() {
    for (w, h, width, height) in [
        (640., 400., 376., 384.),
        (320., 480., 300., 464.),
        (1920., 1080., 376., 540.),
    ] {
        assert_eq!(
            PopupSize::target(gpui::size(px(w), px(h)), (376., 540.), (20., 16.)),
            gpui::size(px(width), px(height))
        );
    }
}
