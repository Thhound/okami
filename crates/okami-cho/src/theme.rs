use gpui::Rgba;
use okami_theme::AppId;
use okami_ui::UiPalette;

/// Paleta Ardia da suíte Okami para o app de configurações `cho`.
#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub raw: UiPalette,
    pub rail: Rgba,
    pub bg: Rgba,
    pub surface: Rgba,
    pub surface_alt: Rgba,
    pub selected: Rgba,
    pub hover: Rgba,
    pub border: Rgba,
    pub border_subtle: Rgba,
    pub text: Rgba,
    pub text_muted: Rgba,
    pub accent: Rgba,
    pub accent_fg: Rgba,
    pub bar_track: Rgba,
    pub bar_fill: Rgba,
    pub danger: Rgba,
    pub danger_bg: Rgba,
    pub ok: Rgba,
    pub warn: Rgba,
    pub radius: f32,
    pub card_radius: f32,
    pub font_family: &'static str,
}

impl Palette {
    pub fn okami() -> Self {
        Self::from_ui(UiPalette::for_app(AppId::Cho))
    }
    pub fn from_ui(u: UiPalette) -> Self {
        Self {
            raw: u,
            rail: u.rail,
            bg: u.bg,
            surface: u.surface,
            surface_alt: u.surface_alt,
            selected: u.selected,
            hover: u.hover,
            border: u.border,
            border_subtle: u.border_subtle,
            text: u.text,
            text_muted: u.text_muted,
            accent: u.accent,
            accent_fg: u.accent_fg,
            bar_track: u.bar_track,
            bar_fill: u.bar_fill,
            danger: u.danger,
            danger_bg: u.danger_bg,
            ok: u.ok,
            warn: u.warn,
            radius: u.radius,
            card_radius: u.card_radius,
            font_family: u.font_family,
        }
    }
}

#[derive(Clone, Debug)]
pub struct ToolReport {
    pub title: String,
    pub subtitle: String,
    pub ok: bool,
    pub summary_pills: Vec<(String, String)>,
    pub output: String,
}
