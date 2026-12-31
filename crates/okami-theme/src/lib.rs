//! Okami Suite Theme Engine — 11 temas oficiais (6 escuros + 5 claros) + suporte a temas customizados em Lua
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
            Self::Tana => "tana",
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

/// Os 11 temas oficiais da suíte Okami: 5 Escuros + 5 Claros.
pub fn builtin_themes() -> Vec<ThemeSpec> {
    vec![
        // =====================================================================
        // 5 TEMAS ESCUROS
        // =====================================================================
        ThemeSpec {
            id: "acid".into(),
            name: "Ácido".into(),
            subtitle: "Obsidian + limão elétrico".into(),
            polarity: ThemePolarity::Dark,
            rail: 0x0b0d0e,
            bg: 0x121517,
            surface: 0x181c1f,
            surface_alt: 0x1e2327,
            selected: 0x263314,
            hover: 0x22282c,
            border: 0x3b4540,
            border_subtle: 0x252c30,
            text: 0xf2f4ee,
            text_muted: 0x9aa69e,
            accent: 0xa6ff00,
            accent_fg: 0x0d1208,
            bar_track: 0x252c30,
            bar_fill: 0xa6ff00,
            danger: 0xff6b6b,
            danger_bg: 0x36191a,
            ok: 0xa6ff00,
            warn: 0xffc857,
            radius: 8.0,
            card_radius: 12.0,
        },
        ThemeSpec {
            id: "riot".into(),
            name: "Riot".into(),
            subtitle: "Preto e vermelho intenso".into(),
            polarity: ThemePolarity::Dark,
            rail: 0x090708,
            bg: 0x100b0d,
            surface: 0x151012,
            surface_alt: 0x211419,
            selected: 0x521321,
            hover: 0x34161e,
            border: 0x60333b,
            border_subtle: 0x332027,
            text: 0xfff4f5,
            text_muted: 0xbdaaaf,
            accent: 0xff1838,
            accent_fg: 0x090708,
            bar_track: 0x332027,
            bar_fill: 0xff1838,
            danger: 0xff6b6b,
            danger_bg: 0x36191a,
            ok: 0xff1838,
            warn: 0xffc857,
            radius: 8.0,
            card_radius: 12.0,
        },
        ThemeSpec {
            id: "signal".into(),
            name: "Sinal".into(),
            subtitle: "Grafite industrial + laranja".into(),
            polarity: ThemePolarity::Dark,
            rail: 0x0e0f11,
            bg: 0x15171a,
            surface: 0x1c1f23,
            surface_alt: 0x23272c,
            selected: 0x3d2117,
            hover: 0x272b31,
            border: 0x484d56,
            border_subtle: 0x2b3037,
            text: 0xf4f2ee,
            text_muted: 0xa6a39d,
            accent: 0xff6029,
            accent_fg: 0x140a06,
            bar_track: 0x2b3037,
            bar_fill: 0xff6029,
            danger: 0xff6e6e,
            danger_bg: 0x3b1a18,
            ok: 0x8cd97c,
            warn: 0xffb74d,
            radius: 8.0,
            card_radius: 12.0,
        },
        ThemeSpec {
            id: "memory".into(),
            name: "Memória".into(),
            subtitle: "Invertido · roxo profundo sóbrio".into(),
            polarity: ThemePolarity::Dark,
            rail: 0x0f0d14,
            bg: 0x16131f,
            surface: 0x1e1a2a,
            surface_alt: 0x252035,
            selected: 0x32264b,
            hover: 0x2a243b,
            border: 0x4c3f6b,
            border_subtle: 0x2d263f,
            text: 0xedeaf4,
            text_muted: 0xa39bb6,
            accent: 0x7e52b8,
            accent_fg: 0xf8f5ff,
            bar_track: 0x2d263f,
            bar_fill: 0x7e52b8,
            danger: 0xe57385,
            danger_bg: 0x381b24,
            ok: 0x84c99b,
            warn: 0xdcb46c,
            radius: 8.0,
            card_radius: 12.0,
        },
        ThemeSpec {
            id: "noctalia".into(),
            name: "Noctalia".into(),
            subtitle: "Meia-noite + índigo gelo".into(),
            polarity: ThemePolarity::Dark,
            rail: 0x0d1018,
            bg: 0x141926,
            surface: 0x1b2233,
            surface_alt: 0x222b40,
            selected: 0x233457,
            hover: 0x252f47,
            border: 0x3f4e73,
            border_subtle: 0x263049,
            text: 0xe6ecf8,
            text_muted: 0x93a0be,
            accent: 0x7aa2f7,
            accent_fg: 0x0c1322,
            bar_track: 0x263049,
            bar_fill: 0x7aa2f7,
            danger: 0xf7768e,
            danger_bg: 0x381b26,
            ok: 0x9ece6a,
            warn: 0xe0af68,
            radius: 9.0,
            card_radius: 12.0,
        },
        ThemeSpec {
            id: "everforest".into(),
            name: "Everforest".into(),
            subtitle: "Musgo escuro + verde sálvia".into(),
            polarity: ThemePolarity::Dark,
            rail: 0x21272b,
            bg: 0x2b3339,
            surface: 0x323c41,
            surface_alt: 0x3a454a,
            selected: 0x3c4c3c,
            hover: 0x3e4a4f,
            border: 0x56635f,
            border_subtle: 0x414d52,
            text: 0xd3c6aa,
            text_muted: 0x9da9a0,
            accent: 0xa7c080,
            accent_fg: 0x1e2520,
            bar_track: 0x414d52,
            bar_fill: 0xa7c080,
            danger: 0xe67e80,
            danger_bg: 0x472c2e,
            ok: 0xa7c080,
            warn: 0xdbbc7f,
            radius: 8.0,
            card_radius: 12.0,
        },
        // =====================================================================
        // 5 TEMAS CLAROS
        // =====================================================================
        ThemeSpec {
            id: "manga".into(),
            name: "Mangá".into(),
            subtitle: "Papel puro + tinta nanquim original".into(),
            polarity: ThemePolarity::Light,
            rail: 0xf0f0f0,
            bg: 0xffffff,
            surface: 0xf7f7f7,
            surface_alt: 0xf3f3f3,
            selected: 0xe6e6e6,
            hover: 0xeeeeee,
            border: 0x262626,
            border_subtle: 0xd8d8d8,
            text: 0x141414,
            text_muted: 0x666666,
            accent: 0x141414,
            accent_fg: 0xffffff,
            bar_track: 0xe5e5e5,
            bar_fill: 0x141414,
            danger: 0x9e2222,
            danger_bg: 0xfff0f0,
            ok: 0x1f5c3a,
            warn: 0x8a5a00,
            radius: 6.0,
            card_radius: 10.0,
        },
        ThemeSpec {
            id: "jornal".into(),
            name: "Jornal".into(),
            subtitle: "Papel-jornal 60-30-10 + tinta carmim".into(),
            polarity: ThemePolarity::Light,
            rail: 0xe5decb,
            bg: 0xf4efe2,
            surface: 0xebe4d3,
            surface_alt: 0xe2dac6,
            selected: 0xe5d3cb,
            hover: 0xe6decb,
            border: 0x3b362e,
            border_subtle: 0xcfc6b2,
            text: 0x1d1b18,
            text_muted: 0x635d52,
            accent: 0x9e2a2b,
            accent_fg: 0xfbf7ee,
            bar_track: 0xd6cebc,
            bar_fill: 0x9e2a2b,
            danger: 0x9e2a2b,
            danger_bg: 0xf5e0dc,
            ok: 0x2f5d44,
            warn: 0x8f5d14,
            radius: 6.0,
            card_radius: 10.0,
        },
        ThemeSpec {
            id: "ardia".into(),
            name: "Ardia Mist".into(),
            subtitle: "Rail névoa + cartão branco puro".into(),
            polarity: ThemePolarity::Light,
            rail: 0xe6eaf3,
            bg: 0xffffff,
            surface: 0xf4f6fb,
            surface_alt: 0xedf0f8,
            selected: 0xe0e5fb,
            hover: 0xeef1fa,
            border: 0x9aa5c4,
            border_subtle: 0xd6dce9,
            text: 0x1b202b,
            text_muted: 0x626c82,
            accent: 0x5465e8,
            accent_fg: 0xffffff,
            bar_track: 0xe2e7f2,
            bar_fill: 0x5465e8,
            danger: 0xc93545,
            danger_bg: 0xfdecee,
            ok: 0x1d7a52,
            warn: 0xa6630a,
            radius: 9.0,
            card_radius: 12.0,
        },
        ThemeSpec {
            id: "bamboo".into(),
            name: "Bambu".into(),
            subtitle: "Papel orgânico + verde bambu".into(),
            polarity: ThemePolarity::Light,
            rail: 0xe7e1cf,
            bg: 0xf7f4ea,
            surface: 0xeee9da,
            surface_alt: 0xe6e0ce,
            selected: 0xdbe6d2,
            hover: 0xeae5d5,
            border: 0x8a917d,
            border_subtle: 0xd4cdb8,
            text: 0x252a21,
            text_muted: 0x656c5e,
            accent: 0x4e7a42,
            accent_fg: 0xfafbf7,
            bar_track: 0xdad4c0,
            bar_fill: 0x4e7a42,
            danger: 0xb03a3a,
            danger_bg: 0xf6e2e0,
            ok: 0x3b7438,
            warn: 0x996615,
            radius: 8.0,
            card_radius: 12.0,
        },
        ThemeSpec {
            id: "rose_dawn".into(),
            name: "Rosé Dawn".into(),
            subtitle: "Pergaminho rosado + rosa seco".into(),
            polarity: ThemePolarity::Light,
            rail: 0xf0e6de,
            bg: 0xfaf4ed,
            surface: 0xf2e9e1,
            surface_alt: 0xebe0d7,
            selected: 0xefdbe0,
            hover: 0xeee4db,
            border: 0xa89aa8,
            border_subtle: 0xdfd3c8,
            text: 0x3c3754,
            text_muted: 0x76708f,
            accent: 0xb4637a,
            accent_fg: 0xfdf9f6,
            bar_track: 0xe2d6cb,
            bar_fill: 0xb4637a,
            danger: 0xb43b57,
            danger_bg: 0xf8e2e7,
            ok: 0x286983,
            warn: 0xb56d1f,
            radius: 9.0,
            card_radius: 12.0,
        },
    ]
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
        let normalized = normalize_legacy_id(id);
        self.all_themes()
            .into_iter()
            .find(|t| t.id.eq_ignore_ascii_case(normalized))
    }

    pub fn theme_id_for(&self, app: AppId) -> &str {
        self.overrides
            .get(app.key())
            .map(|s| normalize_legacy_id(s))
            .unwrap_or_else(|| normalize_legacy_id(&self.global))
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
        "purge" => "memory",
        "cafe" => "everforest",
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
        assert_eq!(themes.len(), 11);
        let dark = themes.iter().filter(|t| t.polarity == ThemePolarity::Dark).count();
        let light = themes.iter().filter(|t| t.polarity == ThemePolarity::Light).count();
        assert_eq!(dark, 6);
        assert_eq!(light, 5);
        assert!(themes.iter().any(|t| t.id == "jornal"));
        assert!(themes.iter().any(|t| t.id == "manga"));
        assert!(themes.iter().any(|t| t.id == "memory" && t.is_dark()));
    }

    #[test]
    fn per_app_override_resolves_independently_of_global() {
        let mut reg = ThemeRegistry::default();
        reg.global = "acid".into();
        reg.overrides.insert("tana".into(), "jornal".into());
        reg.overrides.insert("obi".into(), "noctalia".into());
        assert_eq!(reg.resolve_for(AppId::Tana).id, "jornal");
        assert_eq!(reg.resolve_for(AppId::Obi).id, "noctalia");
        assert_eq!(reg.resolve_for(AppId::Mado).id, "acid");
    }

    #[test]
    fn legacy_ids_map_cleanly() {
        assert_eq!(normalize_legacy_id("purge"), "memory");
        assert_eq!(normalize_legacy_id("manga"), "manga");
    }
}
