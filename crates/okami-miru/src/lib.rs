//! Okami Miru — Visualizador de imagens e anotador rápido de capturas de tela.

#[allow(dead_code, unused_imports)]
#[path = "../../okami-tana/src/fs_ops.rs"]
pub(crate) mod shared_files;

mod app_main;
pub mod canvas_ops;
pub mod settings;
pub mod theme;

pub fn run() {
    app_main::run();
}
