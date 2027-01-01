//! Okami Suite Theme Engine — 15 temas oficiais (13 escuros + 2 claros) + suporte a temas customizados em Lua
//! e overrides independentes por aplicativo.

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

/// Especificação completa de cores RGB (0xRRGGBB) na arquitetura Ardia de 3 camadas:
/// `rail` (moldura/sidebar calma) -> `bg` (cartão principal flutuante) -> `surface` / `surface_alt` (pills e controles).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ThemeSpec {
    pub id: String,
    pub name: String,
    pub subtitle: String,
    pub polarity: ThemePolarity,

    /// Camada 1: fundo externo / sidebar Ardia
    pub rail: u32,
    /// Camada 2: cartão principal flutuante
    pub bg: u32,
    /// Superfície secundária (cards internos, painéis)
    pub surface: u32,
    /// Superfície sutil / zebra / pills
    pub surface_alt: u32,
    /// Fundo de item selecionado (suave, tingido pelo acento)
    pub selected: u32,
    /// Fundo de hover
    pub hover: u32,
    /// Borda principal / foco
    pub border: u32,
    /// Borda sutil (1px hairline Ardia)
    pub border_subtle: u32,
    /// Tinta principal
    pub text: u32,
    /// Texto secundário / legendas
    pub text_muted: u32,
    /// Cor de destaque principal
    pub accent: u32,
    /// Cor do texto sobre fundo `accent`
    pub accent_fg: u32,
    /// Trilha de barra de progresso
    pub bar_track: u32,
    /// Preenchimento de barra de progresso
    pub bar_fill: u32,
    /// Erro / perigo
    pub danger: u32,
    pub danger_bg: u32,
    /// Sucesso / online
    pub ok: u32,
    /// Aviso
    pub warn: u32,
    /// Raio de borda base dos controles (Ardia: 8.0–10.0; Mangá editorial: 4.0)
    pub radius: f32,
    /// Raio do cartão principal flutuante Ardia
    pub card_radius: f32,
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
}

/// Paletas nativas. Os temas pessoais são carregados separadamente pelo Lua.
pub fn builtin_themes() -> Vec<ThemeSpec> {
    use ThemePolarity::*;
    fn mix(a: u32, b: u32, n: u32) -> u32 {
        [0u32, 8, 16]
            .into_iter()
            .map(|shift| {
                ((((a >> shift) & 255) * (100 - n) + ((b >> shift) & 255) * n) / 100) << shift
            })
            .sum()
    }
    [
        (
            "acid",
            "ACID",
            Dark,
            [
                0x101311, 0x181d19, 0x222a23, 0x272d1b, 0xe9eedb, 0xadbca8, 0xb9fa46, 0x131a02,
                0xff6b5e, 0x9ece6a,
            ],
        ),
        (
            "riot",
            "Riot",
            Dark,
            [
                0x150e12, 0x21161b, 0x302127, 0x382020, 0xf3e7e7, 0xc19da4, 0xff655c, 0x1c0503,
                0xffb340, 0x9ece6a,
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
            "dracula",
            "Dracula",
            Dark,
            [
                0x282a36, 0x313342, 0x3a3d52, 0x44475a, 0xf8f8f2, 0xb6bbd4, 0xcdaefa, 0x282a36,
                0xff9595, 0x50fa7b,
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
            "rosepine",
            "Rosé Pine",
            Dark,
            [
                0x191724, 0x1f1d2e, 0x26233a, 0x403d52, 0xe0def4, 0xa7a4bb, 0xebbcba, 0x191724,
                0xeb6f92, 0x9ccfd8,
            ],
        ),
        (
            "onedark",
            "One Dark",
            Dark,
            [
                0x282c34, 0x2f333d, 0x3a3f4b, 0x454c5c, 0xd7dae0, 0xb3bbc7, 0x83c0f2, 0x282c34,
                0xea9da3, 0x98c379,
            ],
        ),
        (
            "solarized",
            "Solarized Light",
            Light,
            [
                0xfdf6e3, 0xf4ecd8, 0xeee8d5, 0xd8cfb4, 0x073642, 0x4a5c62, 0x0e5d8e, 0xfdf6e3,
                0xad2725, 0x5a6800,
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
            "nightfox",
            "Nightfox",
            Dark,
            [
                0x192330, 0x212e3f, 0x29394f, 0x39506d, 0xcdcecf, 0xa9b4c6, 0x63cdcf, 0x192330,
                0xde95a7, 0x81b29a,
            ],
        ),
        (
            "ayu",
            "Ayu Dark",
            Dark,
            [
                0x0b0e14, 0x131721, 0x1c212e, 0x2d3343, 0xbfbdb6, 0x989ea5, 0xffb454, 0x0b0e14,
                0xf07178, 0xaad94c,
            ],
        ),
        (
            "githubdark",
            "GitHub Dark",
            Dark,
            [
                0x0d1117, 0x161b22, 0x21262d, 0x30363d, 0xe6edf3, 0x939ba4, 0x58a6ff, 0x0d1117,
                0xf85d55, 0x3fb950,
            ],
        ),
        (
            "latte",
            "Catppuccin Latte",
            Light,
            [
                0xeff1f5, 0xe6e9ef, 0xdce0e8, 0xbcc0cc, 0x4c4f69, 0x525569, 0x6c2cc8, 0xeff1f5,
                0xae0c2f, 0x2c6e1d,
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
                rail: mix(bg, 0, 5),
                bg,
                surface,
                surface_alt,
                selected: mix(surface, accent, 18),
                hover: mix(surface, text, 8),
                border,
                border_subtle: mix(surface, border, 65),
                text,
                text_muted,
                accent,
                accent_fg,
                bar_track: surface_alt,
                bar_fill: accent,
                danger,
                danger_bg: mix(surface, danger, 15),
                ok,
                warn: if light { 0x935800 } else { 0xffc875 },
                radius: 7.,
                card_radius: 10.,
            }
        },
    )
    .collect()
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
            global: "acid".into(),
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

/// Mapeia IDs legados da era Manga para os IDs da suíte Okami.
pub fn normalize_legacy_id(id: &str) -> &str {
    match id.trim() {
        "purge" | "memory" => "catppuccin",
        "signal" => "githubdark",
        "noctalia" => "tokyonight",
        "cafe" | "everforest" => "gruvbox",
        "manga" | "jornal" | "bamboo" => "solarized",
        "ardia" | "rose_dawn" => "latte",
        other if other.is_empty() => "acid",
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_theme_counts() {
        let themes = builtin_themes();
        assert_eq!(themes.len(), 15);
        assert_eq!(
            themes
                .iter()
                .map(|t| &t.id)
                .collect::<std::collections::HashSet<_>>()
                .len(),
            15
        );
        assert_eq!(themes.iter().filter(|t| t.is_dark()).count(), 13);
    }

    #[test]
    fn per_app_override_resolves_independently_of_global() {
        let mut reg = ThemeRegistry::default();
        reg.global = "acid".into();
        reg.overrides.insert("tana".into(), "jornal".into());
        reg.overrides.insert("obi".into(), "noctalia".into());
        assert_eq!(reg.resolve_for(AppId::Tana).id, "solarized");
        assert_eq!(reg.resolve_for(AppId::Obi).id, "tokyonight");
        assert_eq!(reg.resolve_for(AppId::Mado).id, "acid");
    }

    #[test]
    fn legacy_ids_map_cleanly() {
        assert_eq!(normalize_legacy_id("purge"), "catppuccin");
        assert_eq!(normalize_legacy_id("manga"), "solarized");
    }
}

#[cfg(test)]
mod catalog_checks {
    use super::*;
    fn luminance(rgb: u32) -> f64 {
        let channel = |shift: u32| {
            let v = ((rgb >> shift) & 255) as f64 / 255.;
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * channel(16) + 0.7152 * channel(8) + 0.0722 * channel(0)
    }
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
                let (x, y) = (luminance(a), luminance(b));
                let ratio = (x.max(y) + 0.05) / (x.min(y) + 0.05);
                assert!(ratio >= 4.5, "{} {a:x}/{b:x} {ratio}", t.id);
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
