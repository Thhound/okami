//! Okami Miru — Visualizador de imagens e anotador rápido de capturas de tela.

mod app_main;
pub mod canvas_ops;
pub mod settings;
pub mod theme;
pub mod trash;

pub fn run() {
    app_main::run();
}
