//! Binário único multicall da Suíte Okami (Rust + Lua 5.4 + GPUI 0.3.0).
//!
//! Executa cada aplicativo como processo isolado a partir do symlink (`argv[0]`):
//!   obi, suzu, koma, mado, cho, hibiki, miru, myaku, tana, fumi
//! Ou diretamente via subcomando:
//!   okami <app> [args...]
//!   okami theme [id] [--app <app>]
//!   okami list

use std::path::Path;

use okami_core::hypr::sync_hypr_theme_borders;
use okami_core::lua_config::{load_theme_registry, save_theme_overrides};
use okami_theme::AppId;

fn print_usage() {
    println!(
        "okami 0.3.0 — Suíte desktop unificada (Rust + Lua 5.4 + GPUI 0.3.0)\n\
         \n\
         Uso:\n\
           okami <app> [argumentos...]   Abre um dos 10 aplicativos\n\
           okami list                    Lista apps e temas ativos\n\
           okami theme                   Lista os 15 temas e overrides ativos\n\
           okami theme <id>              Aplica tema global\n\
           okami theme <id> --app <app>  Aplica tema exclusivo para um app (ou 'global' para limpar)\n\
         \n\
         Apps: obi, suzu, koma, mado, cho, hibiki, miru, myaku, tana, fumi"
    );
}

fn handle_theme_cli(args: &[String]) {
    let mut reg = load_theme_registry();
    if args.is_empty() {
        println!("Tema global: {}", reg.global);
        println!("\nTemas disponíveis:");
        for t in reg.all_themes() {
            let pol = if t.is_dark() { "escuro" } else { "claro " };
            let mark = if t.id == reg.global { "*" } else { " " };
            println!(" {mark} {:<12} [{}] {} — {}", t.id, pol, t.name, t.subtitle);
        }
        println!("\nPor aplicativo:");
        for app in AppId::ALL {
            let resolved = reg.resolve_for(app);
            let tag = if reg.has_override(app) { "override" } else { "global" };
            println!("   {:<8} -> {:<12} ({})", app.key(), resolved.id, tag);
        }
        return;
    }

    let wanted = args[0].as_str();
    let mut target_app: Option<AppId> = None;
    let mut i = 1;
    while i < args.len() {
        if args[i] == "--app" {
            if let Some(a) = args.get(i + 1) {
                target_app = AppId::from_key(a);
                if target_app.is_none() {
                    eprintln!("App desconhecido: {a}");
                    std::process::exit(2);
                }
                i += 2;
                continue;
            }
        }
        i += 1;
    }

    if let Some(app) = target_app {
        if wanted.eq_ignore_ascii_case("global") || wanted.eq_ignore_ascii_case("reset") {
            reg.overrides.remove(app.key());
        } else if let Some(spec) = reg.find(wanted) {
            reg.overrides.insert(app.key().to_string(), spec.id);
        } else {
            eprintln!("Tema desconhecido: {wanted}");
            std::process::exit(2);
        }
        if let Err(e) = save_theme_overrides(&reg.global, &reg.overrides) {
            eprintln!("Erro ao salvar: {e}");
            std::process::exit(1);
        }
        println!("✓ Tema de {} atualizado para {}", app.key(), reg.resolve_for(app).name);
    } else if let Some(spec) = reg.find(wanted) {
        reg.global = spec.id.clone();
        if let Err(e) = save_theme_overrides(&reg.global, &reg.overrides) {
            eprintln!("Erro ao salvar: {e}");
            std::process::exit(1);
        }
        sync_hypr_theme_borders(&spec);
        println!("✓ Tema global Okami alterado para {} ({})", spec.name, spec.id);
    } else {
        eprintln!("Tema desconhecido: {wanted}");
        std::process::exit(2);
    }
}

fn dispatch(app: AppId) {
    // Linux comm is per thread. Set it before spawning any workers.
    #[cfg(target_os = "linux")]
    {
        let role = match app {
            AppId::Suzu if std::env::args().any(|s| s == "--ui") => "suzu-ui",
            AppId::Tana if std::env::args().any(|s| s == "--file-manager-service") => "tana-service",
            _ => app.key(),
        };
        let _ = std::fs::write("/proc/thread-self/comm", role);
    }
    let _diagnostics = okami_core::diagnostics::start(app);
    // Toca o micro-som opcional de papel washi ao abrir aplicativos interativos (nunca em daemons/serviços)
    let is_bg_service = std::env::args().any(|a| {
        matches!(
            a.as_str(),
            "--daemon" | "--file-manager-service" | "--restore-wallpaper" | "--tray-menu"
        )
    });
    if !is_bg_service
        && matches!(
            app,
            AppId::Tana
                | AppId::Fumi
                | AppId::Mado
                | AppId::Cho
                | AppId::Koma
                | AppId::Miru
                | AppId::Myaku
        )
    {
        okami_core::sound::play_paper_sfx(false);
    }
    match app {
        AppId::Obi => okami_obi::run(),
        AppId::Suzu => okami_suzu::run(),
        AppId::Koma => okami_koma::run(),
        AppId::Mado => okami_mado::run(),
        AppId::Cho => okami_cho::run(),
        AppId::Hibiki => okami_hibiki::run(),
        AppId::Miru => okami_miru::run(),
        AppId::Myaku => okami_myaku::run(),
        AppId::Fumi => okami_fumi::run(),
        AppId::Tana => okami_tana::run(),
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let invoked = args
        .first()
        .and_then(|s| Path::new(s).file_name())
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();

    if let Some(app) = AppId::from_key(&invoked) {
        dispatch(app);
        return;
    }

    match args.get(1).map(|s| s.as_str()) {
        None | Some("-h") | Some("--help") | Some("help") => print_usage(),
        Some("-V") | Some("--version") | Some("version") => {
            println!("okami 0.3.0 (Rust + Lua 5.4 + GPUI 0.3.0)");
        }
        Some("list") | Some("--list") => {
            let reg = load_theme_registry();
            for app in AppId::ALL {
                let t = reg.resolve_for(app);
                println!("{:<8} · {:<18} · tema: {}", app.key(), app.role_pt(), t.name);
            }
        }
        Some("theme") => handle_theme_cli(&args[2..]),
        Some("--app") => {
            if let Some(name) = args.get(2) {
                if let Some(app) = AppId::from_key(name) {
                    dispatch(app);
                    return;
                }
            }
            eprintln!("App inválido após --app");
            std::process::exit(2);
        }
        Some(sub) => {
            if let Some(app) = AppId::from_key(sub) {
                dispatch(app);
            } else {
                eprintln!("Subcomando ou app desconhecido: {sub}");
                print_usage();
                std::process::exit(2);
            }
        }
    }
}
