//! Okami Suite Theme Engine v2 — 10 temas oficiais selecionados (8 escuros + 2 claros:
//! Letters · Washi, Letters · Sumi, Catppuccin Latte e os clássicos mais amados da comunidade)
//! + suporte a temas customizados em Lua e overrides independentes por aplicativo.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AppId {
    Obi,
    Suzu,
    Koma,
    Mado,
    Cho,
    Hibiki,
    Miru,
    Myaku,
    Tana,
    Fumi,
}

impl AppId {
    pub const ALL: [AppId; 10] = [
        AppId::Obi,
        AppId::Tana,
        AppId::Fumi,
        AppId::Mado,
        AppId::Cho,
        AppId::Koma,
        AppId::Myaku,
        AppId::Miru,
        AppId::Suzu,
        AppId::Hibiki,
    ];

    pub const fn key(self) -> &'static str {
        match self {
            Self::Obi => "obi",
            Self::Suzu => "suzu",
            Self::Koma => "koma",
            Self::Mado => "mado",
            Self::Cho => "cho",
            Self::Hibiki => "hibiki",
            Self::Miru => "miru",
            Self::Myaku => "myaku",
            Self::Tana => "tana",
            Self::Fumi => "fumi",
        }
    }

    pub const fn display_name(self) -> &'static str {
        match self {
            Self::Obi => "obi",
            Self::Suzu => "suzu",
            Self::Koma => "koma",
            Self::Mado => "mado",
            Self::Cho => "cho",
            Self::Hibiki => "hibiki",
            Self::Miru => "miru",
            Self::Myaku => "myaku",
            Self::Tana => "Tana",
            Self::Fumi => "fumi",
        }
    }

    pub const fn role_pt(self) -> &'static str {
        match self {
            Self::Obi => "Barra Superior",
            Self::Suzu => "Notificações",
            Self::Koma => "Central Rápida",
            Self::Mado => "Launcher",
            Self::Cho => "Configurações",
            Self::Hibiki => "OSD Volume",
            Self::Miru => "Imagens & Prints",
            Self::Myaku => "Monitor Sistema",
            Self::Tana => "Arquivos",
            Self::Fumi => "Notas",
        }
    }

    pub fn from_key(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "obi" => Some(Self::Obi),
            "suzu" => Some(Self::Suzu),
            "koma" => Some(Self::Koma),
            "mado" => Some(Self::Mado),
            "cho" => Some(Self::Cho),
            "hibiki" => Some(Self::Hibiki),
            "miru" => Some(Self::Miru),
            "myaku" => Some(Self::Myaku),
            "tana" => Some(Self::Tana),
            "fumi" => Some(Self::Fumi),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemePolarity {
    Dark,
    Light,
}

fn mix_rgb(a: u32, b: u32, pct_b: u32) -> u32 {
    let pct = pct_b.min(100);
    [0u32, 8, 16]
        .into_iter()
        .map(|shift| {
            ((((a >> shift) & 255) * (100 - pct) + ((b >> shift) & 255) * pct) / 100) << shift
        })
        .sum()
}

pub fn relative_luminance(rgb: u32) -> f64 {
    let channel = |shift: u32| {
        let v = ((rgb >> shift) & 255) as f64 / 255.0;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(16) + 0.7152 * channel(8) + 0.0722 * channel(0)
}

pub fn contrast_ratio(a: u32, b: u32) -> f64 {
    let (x, y) = (relative_luminance(a), relative_luminance(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

/// Especificação completa de cores RGB (0xRRGGBB) e tokens semânticos v2:
/// 5 camadas de superfície (`rail` / `bg` / `surface` / `surface_elevated` / `surface_recessed`),
/// divisores `hairline`, hierarquia de tinta, elevação sutil e geometria por tema.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ThemeSpec {
    pub id: String,
    pub name: String,
    pub subtitle: String,
    pub polarity: ThemePolarity,

    /// Camada 1: fundo externo / sidebar calma
    pub rail: u32,
    /// Camada 2: canvas / fundo principal da janela
    pub bg: u32,
    /// Camada 3: folha principal / grupos de lista
    pub surface: u32,
    /// Superfície secundária / zebra / pills
    pub surface_alt: u32,
    /// Camada 4: popovers, menus, thumbs de controles
    #[serde(default)]
    pub surface_elevated: u32,
    /// Camada 5: poços de input, trilhas de slider, blocos de código
    #[serde(default)]
    pub surface_recessed: u32,
    /// Fundo de item selecionado (suave, tingido pelo acento)
    pub selected: u32,
    /// Fundo de hover
    pub hover: u32,
    /// Borda principal / foco
    pub border: u32,
    /// Borda sutil (contorno externo de grupos)
    pub border_subtle: u32,
    /// Divisor interno 1px entre linhas de uma lista agrupada
    #[serde(default)]
    pub hairline: u32,
    /// Borda reforçada (hover/foco de controle)
    #[serde(default)]
    pub border_strong: u32,
    /// Tinta principal
    pub text: u32,
    /// Texto secundário / legendas
    pub text_muted: u32,
    /// Tinta terciária / cabeçalhos de seção / atalhos
    #[serde(default)]
    pub text_tertiary: u32,
    /// Cor de destaque principal (selo Hanko nos temas Letters)
    pub accent: u32,
    /// Cor do texto sobre fundo `accent`
    pub accent_fg: u32,
    /// Lavagem suave de acento para estados ativos/seleção
    #[serde(default)]
    pub accent_subtle: u32,
    /// Trilha de barra de progresso
    pub bar_track: u32,
    /// Preenchimento de barra de progresso
    pub bar_fill: u32,
    /// Erro / perigo
    pub danger: u32,
    pub danger_bg: u32,
    /// Sucesso / online
    pub ok: u32,
    #[serde(default)]
    pub ok_bg: u32,
    /// Aviso
    pub warn: u32,
    #[serde(default)]
    pub warn_bg: u32,
    /// Sombra quente/suave na cor da tinta (nunca preto puro chapado)
    #[serde(default)]
    pub shadow_color: u32,
    #[serde(default)]
    pub shadow_alpha: f32,
    /// Raio de borda base dos controles
    pub radius: f32,
    /// Raio pequeno (botões compactos, inputs)
    #[serde(default)]
    pub radius_sm: f32,
    /// Raio do cartão principal / grupos de lista
    pub card_radius: f32,
    /// Raio grande (popovers / modais)
    #[serde(default)]
    pub radius_lg: f32,
    /// Estilo editorial (Letters · Sumi-e): bordas mais afiadas e acento contido
    #[serde(default)]
    pub is_editorial: bool,
}

impl ThemeSpec {
    pub fn is_dark(&self) -> bool {
        self.polarity == ThemePolarity::Dark
    }

    /// Converte 0xRRGGBB para `rgba(r, g, b, alpha)` compatível com Hyprland Lua `hl.config`.
    pub fn hypr_rgba(hex: u32, alpha: f32) -> String {
        let r = (hex >> 16) & 0xff;
        let g = (hex >> 8) & 0xff;
        let b = hex & 0xff;
        format!("rgba({r}, {g}, {b}, {alpha:.2})")
    }

    pub fn hypr_active_border(&self) -> String {
        Self::hypr_rgba(self.accent, 0.92)
    }

    pub fn hypr_inactive_border(&self) -> String {
        Self::hypr_rgba(self.border_subtle, 0.85)
    }

    /// Constrói um tema completo e coerente a partir de 4 âncoras (`canvas`, `surface`, `ink`, `accent`),
    /// derivando superfícies, bordas, sombras e garantindo contraste WCAG AA em `accent_fg` e `text_muted`.
    #[allow(clippy::too_many_arguments)]
    pub fn from_anchors(
        id: impl Into<String>,
        name: impl Into<String>,
        subtitle: impl Into<String>,
        polarity: ThemePolarity,
        canvas: u32,
        surface: u32,
        ink: u32,
        accent: u32,
        editorial: bool,
    ) -> Self {
        let light = polarity == ThemePolarity::Light;
        let rail = if light {
            mix_rgb(canvas, ink, 5)
        } else {
            mix_rgb(canvas, 0x000000, 22)
        };
        let surface_alt = if light {
            mix_rgb(surface, ink, 6)
        } else {
            mix_rgb(surface, ink, 8)
        };
        let surface_elevated = if light {
            mix_rgb(surface, 0xffffff, 65)
        } else {
            mix_rgb(surface, ink, 11)
        };
        let surface_recessed = if light {
            mix_rgb(canvas, ink, 8)
        } else {
            mix_rgb(canvas, 0x000000, 32)
        };
        let border = if light {
            mix_rgb(surface, ink, 19)
        } else {
            mix_rgb(surface, ink, 18)
        };
        let border_subtle = if light {
            mix_rgb(surface, ink, 12)
        } else {
            mix_rgb(surface, ink, 11)
        };
        let hairline = if light {
            mix_rgb(surface, ink, 9)
        } else {
            mix_rgb(surface, ink, 8)
        };
        let border_strong = if light {
            mix_rgb(surface, ink, 30)
        } else {
            mix_rgb(surface, ink, 28)
        };
        let hover = if light {
            mix_rgb(surface, ink, 6)
        } else {
            mix_rgb(surface, ink, 7)
        };
        let selected = mix_rgb(surface, accent, if light { 12 } else { 18 });
        let accent_subtle = mix_rgb(surface, accent, if light { 10 } else { 15 });

        // Escolhe `accent_fg` com maior contraste (tinta clara ou escura)
        let accent_fg = if contrast_ratio(0xfaf7f1, accent) >= contrast_ratio(0x131210, accent) {
            0xfaf7f1
        } else {
            0x131210
        };

        // Garante `text_muted` e `text_tertiary` legíveis (>= 4.5:1 sobre surface/bg)
        let mut text_muted = mix_rgb(ink, surface, 26);
        if contrast_ratio(text_muted, surface) < 4.7 || contrast_ratio(text_muted, surface_alt) < 4.5 {
            text_muted = mix_rgb(ink, surface, 18);
        }
        let mut text_tertiary = mix_rgb(ink, surface, 34);
        if contrast_ratio(text_tertiary, surface) < 4.6 {
            text_tertiary = text_muted;
        }

        let danger = if light { 0xa42424 } else { 0xeb6b6b };
        let ok = if light { 0x2a6549 } else { 0x6bbf8a };
        let warn = if light { 0x965710 } else { 0xe2a856 };

        Self {
            id: id.into(),
            name: name.into(),
            subtitle: subtitle.into(),
            polarity,
            rail,
            bg: canvas,
            surface,
            surface_alt,
            surface_elevated,
            surface_recessed,
            selected,
            hover,
            border,
            border_subtle,
            hairline,
            border_strong,
            text: ink,
            text_muted,
            text_tertiary,
            accent,
            accent_fg,
            accent_subtle,
            bar_track: surface_recessed,
            bar_fill: accent,
            danger,
            danger_bg: mix_rgb(surface, danger, if light { 12 } else { 16 }),
            ok,
            ok_bg: mix_rgb(surface, ok, if light { 12 } else { 16 }),
            warn,
            warn_bg: mix_rgb(surface, warn, if light { 12 } else { 16 }),
            shadow_color: if light { ink } else { 0x000000 },
            shadow_alpha: if light { 0.08 } else { 0.28 },
            radius: if editorial { 6.0 } else { 7.0 },
            radius_sm: if editorial { 5.0 } else { 6.0 },
            card_radius: if editorial { 8.0 } else { 10.0 },
            radius_lg: if editorial { 11.0 } else { 13.0 },
            is_editorial: editorial,
        }
    }
}

/// Paletas nativas enxutas (10 temas: Letters · Washi/Sumi + Catppuccin Latte + clássicos da comunidade).
pub fn builtin_themes() -> Vec<ThemeSpec> {
    use ThemePolarity::*;

    let mut themes = vec![
        // Tema autoral 1: Letters · Washi (papel de carta, nanquim, selo Hanko vermelhão)
        ThemeSpec {
            id: "washi".into(),
            name: "Letters · Washi".into(),
            subtitle: "Papel washi, nanquim e selo hanko".into(),
            polarity: Light,
            rail: 0xeae3d6,
            bg: 0xf4efe6,
            surface: 0xfaf7f1,
            surface_alt: 0xefe9dd,
            surface_elevated: 0xffffff,
            surface_recessed: 0xe4dccd,
            selected: 0xf1e2dc,
            hover: 0xf0eae0,
            border: 0xcfc5b3,
            border_subtle: 0xdcd3c3,
            hairline: 0xe2dacb,
            border_strong: 0xb7aa95,
            text: 0x1c1a17,
            text_muted: 0x554f46,
            text_tertiary: 0x625b50,
            accent: 0xb53428,
            accent_fg: 0xfaf7f1,
            accent_subtle: 0xf3e5e1,
            bar_track: 0xe4dccd,
            bar_fill: 0xb53428,
            danger: 0xa42424,
            danger_bg: 0xf4e3e1,
            ok: 0x2a6549,
            ok_bg: 0xe3efe8,
            warn: 0x8f530e,
            warn_bg: 0xf3eadc,
            shadow_color: 0x1c1a17,
            shadow_alpha: 0.07,
            radius: 6.0,
            radius_sm: 5.0,
            card_radius: 8.0,
            radius_lg: 11.0,
            is_editorial: true,
        },
        // Tema autoral 2: Letters · Sumi (pedra suzuri, papel claro, selo Hanko coral)
        ThemeSpec {
            id: "sumi".into(),
            name: "Letters · Sumi".into(),
            subtitle: "Pedra suzuri, nanquim e selo hanko".into(),
            polarity: Dark,
            rail: 0x0e0d0c,
            bg: 0x131210,
            surface: 0x1b1916,
            surface_alt: 0x23201c,
            surface_elevated: 0x27241f,
            surface_recessed: 0x0b0a09,
            selected: 0x2d1f1c,
            hover: 0x24211d,
            border: 0x3a352f,
            border_subtle: 0x2c2823,
            hairline: 0x26231f,
            border_strong: 0x4d463e,
            text: 0xece7dd,
            text_muted: 0xaba396,
            text_tertiary: 0x948c80,
            accent: 0xe66a58,
            accent_fg: 0x131210,
            accent_subtle: 0x291c19,
            bar_track: 0x23201c,
            bar_fill: 0xe66a58,
            danger: 0xee7878,
            danger_bg: 0x301e1e,
            ok: 0x6bbf8a,
            ok_bg: 0x1b2b22,
            warn: 0xe2a856,
            warn_bg: 0x2d2417,
            shadow_color: 0x000000,
            shadow_alpha: 0.30,
            radius: 6.0,
            radius_sm: 5.0,
            card_radius: 8.0,
            radius_lg: 11.0,
            is_editorial: true,
        },
    ];

    let classic = [
        (
            "latte",
            "Catppuccin Latte",
            Light,
            [
                0xeff1f5, 0xe6e9ef, 0xdce0e8, 0xbcc0cc, 0x4c4f69, 0x525569, 0x6c2cc8, 0xeff1f5,
                0xae0c2f, 0x2c6e1d,
            ],
        ),
        (
            "catppuccin",
            "Catppuccin Mocha",
            Dark,
            [
                0x1e1e2e, 0x24243a, 0x313244, 0x3a3a52, 0xcdd6f4, 0xa6adc8, 0xcba6f7, 0x1e1e2e,
                0xf38ba8, 0xa6e3a1,
            ],
        ),
        (
            "tokyonight",
            "Tokyo Night",
            Dark,
            [
                0x1a1b26, 0x212436, 0x292e42, 0x343a55, 0xc0caf5, 0x9aa5ce, 0x7fa5f7, 0x1a1b26,
                0xf7768e, 0x9ece6a,
            ],
        ),
        (
            "gruvbox",
            "Gruvbox",
            Dark,
            [
                0x282828, 0x32302f, 0x3c3836, 0x504945, 0xebdbb2, 0xc5b8a7, 0xfabd2f, 0x282828,
                0xfc9185, 0xb8bb26,
            ],
        ),
        (
            "nord",
            "Nord",
            Dark,
            [
                0x2e3440, 0x3b4252, 0x434c5e, 0x4c566a, 0xeceff4, 0xced4e1, 0xb9dae3, 0x2e3440,
                0xe6c2c6, 0xb1c89e,
            ],
        ),
        (
            "rosepine",
            "Rosé Pine",
            Dark,
            [
                0x191724, 0x1f1d2e, 0x26233a, 0x403d52, 0xe0def4, 0xa7a4bb, 0xebbcba, 0x191724,
                0xeb6f92, 0x9ccfd8,
            ],
        ),
        (
            "kanagawa",
            "Kanagawa",
            Dark,
            [
                0x1f1f28, 0x2a2a37, 0x363646, 0x54546d, 0xdcd7ba, 0xb0b0a7, 0xffa066, 0x1f1f28,
                0xea8c96, 0x98bb6c,
            ],
        ),
        (
            "dracula",
            "Dracula",
            Dark,
            [
                0x282a36, 0x313342, 0x3a3d52, 0x44475a, 0xf8f8f2, 0xb6bbd4, 0xcdaefa, 0x282a36,
                0xff9595, 0x50fa7b,
            ],
        ),
    ]
    .into_iter()
    .map(
        |(
            id,
            name,
            polarity,
            [
                bg,
                surface,
                surface_alt,
                border,
                text,
                text_muted,
                accent,
                accent_fg,
                danger,
                ok,
            ],
        )| {
            let light = polarity == Light;
            let warn = if light { 0x935800 } else { 0xffc875 };
            let rail = if light {
                mix_rgb(bg, text, 4)
            } else {
                mix_rgb(bg, 0x000000, 18)
            };
            ThemeSpec {
                id: id.into(),
                name: name.into(),
                subtitle: match id {
                    "acid" => "Grafite e lima",
                    "riot" => "Vinho e coral",
                    _ if light => "Comunidade · claro",
                    _ => "Comunidade · escuro",
                }
                .into(),
                polarity,
                rail,
                bg,
                surface,
                surface_alt,
                surface_elevated: if light {
                    mix_rgb(surface, 0xffffff, 60)
                } else {
                    mix_rgb(surface, text, 9)
                },
                surface_recessed: if light {
                    mix_rgb(bg, text, 7)
                } else {
                    mix_rgb(bg, 0x000000, 28)
                },
                selected: mix_rgb(surface, accent, if light { 14 } else { 18 }),
                hover: mix_rgb(surface, text, if light { 6 } else { 8 }),
                border,
                border_subtle: mix_rgb(surface, border, 65),
                hairline: mix_rgb(surface, border, 45),
                border_strong: mix_rgb(border, text, 18),
                text,
                text_muted,
                text_tertiary: text_muted,
                accent,
                accent_fg,
                accent_subtle: mix_rgb(surface, accent, if light { 10 } else { 14 }),
                bar_track: surface_alt,
                bar_fill: accent,
                danger,
                danger_bg: mix_rgb(surface, danger, 15),
                ok,
                ok_bg: mix_rgb(surface, ok, 15),
                warn,
                warn_bg: mix_rgb(surface, warn, 15),
                shadow_color: if light { text } else { 0x000000 },
                shadow_alpha: if light { 0.08 } else { 0.26 },
                radius: 7.,
                radius_sm: 6.,
                card_radius: 10.,
                radius_lg: 13.,
                is_editorial: false,
            }
        },
    );

    themes.extend(classic);
    themes
}

/// Estado resolvido de temas: tema global + overrides independentes por app + temas customizados em Lua.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ThemeRegistry {
    pub global: String,
    #[serde(default)]
    pub overrides: BTreeMap<String, String>,
    #[serde(default)]
    pub custom: Vec<ThemeSpec>,
}

impl Default for ThemeRegistry {
    fn default() -> Self {
        Self {
            global: "latte".into(),
            overrides: BTreeMap::new(),
            custom: Vec::new(),
        }
    }
}

impl ThemeRegistry {
    pub fn all_themes(&self) -> Vec<ThemeSpec> {
        let mut all = builtin_themes();
        for c in &self.custom {
            if let Some(existing) = all.iter_mut().find(|t| t.id == c.id) {
                *existing = c.clone();
            } else {
                all.push(c.clone());
            }
        }
        all
    }

    pub fn find(&self, id: &str) -> Option<ThemeSpec> {
        let normalized = self.canonical(id);
        self.all_themes()
            .into_iter()
            .find(|t| t.id.eq_ignore_ascii_case(normalized))
    }

    pub fn canonical<'a>(&self, id: &'a str) -> &'a str {
        if self.custom.iter().any(|t| t.id.eq_ignore_ascii_case(id)) {
            id
        } else {
            normalize_legacy_id(id)
        }
    }

    pub fn theme_id_for(&self, app: AppId) -> &str {
        self.overrides
            .get(app.key())
            .map(|s| self.canonical(s))
            .unwrap_or_else(|| self.canonical(&self.global))
    }

    pub fn has_override(&self, app: AppId) -> bool {
        self.overrides.contains_key(app.key())
    }

    pub fn resolve_for(&self, app: AppId) -> ThemeSpec {
        let wanted = self.theme_id_for(app);
        self.find(wanted)
            .or_else(|| self.find(&self.global))
            .unwrap_or_else(|| builtin_themes().remove(0))
    }
}

/// Mapeia IDs legados e aposentados para o catálogo enxuto de 10 temas da suíte Okami.
pub fn normalize_legacy_id(id: &str) -> &str {
    match id.trim() {
        "purge" | "memory" => "catppuccin",
        "signal" | "githubdark" => "nord",
        "noctalia" | "onedark" | "nightfox" => "tokyonight",
        "cafe" | "everforest" | "acid" => "gruvbox",
        "riot" => "rosepine",
        "ayu" => "kanagawa",
        "manga" | "jornal" | "bamboo" | "solarized" | "ardia" | "rose_dawn" => "latte",
        "letters" | "sumie" | "sumi-e" => "washi",
        other if other.is_empty() => "latte",
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_theme_counts() {
        let themes = builtin_themes();
        assert_eq!(themes.len(), 10);
        assert_eq!(
            themes
                .iter()
                .map(|t| &t.id)
                .collect::<std::collections::HashSet<_>>()
                .len(),
            10
        );
        assert_eq!(themes.iter().filter(|t| t.is_dark()).count(), 8);
        assert!(themes.iter().any(|t| t.id == "latte" && !t.is_dark()));
        assert!(themes.iter().any(|t| t.id == "washi" && t.is_editorial && !t.is_dark()));
        assert!(themes.iter().any(|t| t.id == "sumi" && t.is_editorial && t.is_dark()));
    }

    #[test]
    fn per_app_override_resolves_independently_of_global() {
        let mut reg = ThemeRegistry::default();
        reg.global = "washi".into();
        reg.overrides.insert("tana".into(), "jornal".into());
        reg.overrides.insert("obi".into(), "noctalia".into());
        assert_eq!(reg.resolve_for(AppId::Tana).id, "latte");
        assert_eq!(reg.resolve_for(AppId::Obi).id, "tokyonight");
        assert_eq!(reg.resolve_for(AppId::Mado).id, "washi");
    }

    #[test]
    fn legacy_ids_map_cleanly() {
        assert_eq!(normalize_legacy_id("purge"), "catppuccin");
        assert_eq!(normalize_legacy_id("manga"), "latte");
        assert_eq!(normalize_legacy_id("acid"), "gruvbox");
        assert_eq!(normalize_legacy_id("riot"), "rosepine");
        assert_eq!(normalize_legacy_id("letters"), "washi");
        assert_eq!(normalize_legacy_id("sumi-e"), "washi");
    }

    #[test]
    fn from_anchors_derives_accessible_theme() {
        let t = ThemeSpec::from_anchors(
            "custom-letter",
            "Carta",
            "Teste editorial",
            ThemePolarity::Light,
            0xf4f0e6,
            0xfffcf4,
            0x242421,
            0x993825,
            true,
        );
        assert!(t.is_editorial);
        assert!(contrast_ratio(t.text, t.surface) >= 4.5);
        assert!(contrast_ratio(t.text_muted, t.surface) >= 4.5);
        assert!(contrast_ratio(t.accent, t.surface) >= 4.5);
        assert!(contrast_ratio(t.accent_fg, t.accent) >= 4.5);
    }
}

#[cfg(test)]
mod catalog_checks {
    use super::*;

    #[test]
    fn catalog_contrast_and_resolution() {
        for t in builtin_themes() {
            let reg = ThemeRegistry {
                global: t.id.clone(),
                ..Default::default()
            };
            for app in AppId::ALL {
                assert_eq!(reg.resolve_for(app).id, t.id);
            }
            for (a, b) in [
                (t.text, t.bg),
                (t.text, t.surface),
                (t.text, t.surface_alt),
                (t.text, t.surface_elevated),
                (t.text_muted, t.surface),
                (t.text_muted, t.surface_alt),
                (t.accent, t.surface),
                (t.accent_fg, t.accent),
                (t.text, t.selected),
                (t.text, t.hover),
                (t.text_muted, t.bg),
                (t.text_muted, t.hover),
                (t.text_muted, t.selected),
                (t.accent, t.bg),
                (t.accent, t.hover),
                (t.accent, t.surface_alt),
                (t.accent, t.selected),
                (t.danger, t.danger_bg),
                (t.danger, t.surface),
                (t.danger, t.surface_alt),
                (t.ok, t.surface),
                (t.ok, t.surface_alt),
                (t.warn, t.surface),
            ] {
                let ratio = contrast_ratio(a, b);
                assert!(ratio >= 4.5, "{} {a:06x}/{b:06x} {ratio:.2}", t.id);
            }
        }
    }

    #[test]
    fn personal_palette_precedes_migration() {
        let mut reg = ThemeRegistry::default();
        let mut custom = builtin_themes().remove(0);
        custom.id = "jornal".into();
        reg.custom.push(custom);
        reg.global = "jornal".into();
        assert_eq!(reg.resolve_for(AppId::Tana).id, "jornal");
    }
}
