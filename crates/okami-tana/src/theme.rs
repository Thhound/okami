use std::ops::Deref;

use okami_theme::AppId;
use okami_ui::UiPalette;

/// Paleta semântica do Tana gerenciada pelo motor de temas da suíte Okami.
#[derive(Clone, Copy, Debug)]
pub struct Palette(pub UiPalette);

impl Palette {
    pub fn current() -> Self {
        Self(UiPalette::for_app(AppId::Tana))
    }

    /// Alias de compatibilidade com chamadas legadas.
    #[allow(dead_code)]
    pub fn manga() -> Self {
        Self::current()
    }

    pub fn current_signature() -> u64 {
        UiPalette::current_signature()
    }
}

impl Deref for Palette {
    type Target = UiPalette;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}
