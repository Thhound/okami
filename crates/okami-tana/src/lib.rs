//! Núcleo do Okami Tana (gerenciador de arquivos da suíte Okami).
//! Módulos headless públicos testáveis isoladamente via `cargo test --lib`.

mod archive_browser;
pub mod batch_rename;
pub mod config;
pub mod devices;
pub mod disk_tools;
pub mod fs_ops;
pub mod text_input;
pub mod watch;

mod app_main;
mod file_manager;
mod theme;

pub fn run() {
    let writer = config::start_writer();
    app_main::run();
    if let Some(writer) = writer { writer.finish(); }
}
