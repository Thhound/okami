mod app_main;
pub mod hypr;
mod menu;
pub mod services;
pub mod tray;

pub fn run() {
    let mut args = std::env::args().skip_while(|s| s != "--tray-menu");
    if args.next().is_some() {
        if let (Some(bus), Some(path), Some(x)) = (args.next(), args.next(), args.next()) {
            let _ = std::fs::write("/proc/thread-self/comm", "obi-menu");
            menu::run(bus, path, x.parse().unwrap_or(0.), args.next().and_then(|s| s.parse().ok()));
        }
        return;
    }
    app_main::run();
}
