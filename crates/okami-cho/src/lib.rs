pub mod audio;
pub mod display_visual;
pub mod network;
pub mod system_input;
pub mod theme;
mod app_main;

pub fn run() {
    app_main::run();
}
mod packages;
mod tailscale;
mod helpers;
mod meter;
mod bluetooth;
mod keyboard;
mod shortcuts;
