use std::ops::Deref;

use okami_theme::AppId;
use okami_ui::UiPalette;

/// Paleta semântica Okami para o Myaku (resolve tema global ou override individual).
#[derive(Clone, Copy, Debug)]
pub struct Palette(pub UiPalette);

impl Deref for Palette {
    type Target = UiPalette;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl Palette {
    pub fn load_active() -> Self {
        Self::manga()
    }

    pub fn manga() -> Self {
        Self(UiPalette::for_app(AppId::Myaku))
    }
}
