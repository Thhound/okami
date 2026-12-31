//! Okami Suzu — Daemon D-Bus `org.freedesktop.Notifications` e central/popups de notificações.

mod app_main;
mod daemon;
mod protocol;
mod ui;

pub fn run() {
    app_main::run();
}
