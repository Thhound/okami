use okami_theme::AppId;
use okami_ui::UiPalette;

/// Retorna a paleta Okami resolvida para o Miru (global ou override por app).
pub fn palette() -> UiPalette {
    UiPalette::for_app(AppId::Miru)
}

/// Assinatura rápida para detecção de live-reload de tema.
pub fn signature() -> u64 {
    UiPalette::current_signature()
}
