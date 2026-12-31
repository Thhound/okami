use std::path::Path;
use std::process::ExitCode;

use crate::daemon::{run_daemon, send_cli_command};
use crate::protocol::ClientCommand;

fn print_help() {
    println!(
        "suzu {} — Daemon e central de notificações Okami (Rust + GPUI)\n\n\
         Uso:\n  \
           suzu --daemon     Inicia o daemon D-Bus org.freedesktop.Notifications (~3 MB RAM)\n  \
           suzu --toggle     Abre/fecha a central de notificações (Super+N)\n  \
           suzu --open       Abre a central de notificações\n  \
           suzu --close      Fecha a central de notificações\n  \
           suzu --dnd        Alterna Não Perturbe (DND)\n  \
           suzu --dnd-on     Ativa Não Perturbe\n  \
           suzu --dnd-off    Desativa Não Perturbe\n  \
           suzu --timeout N  Define duração dos popups em segundos (0 = fixo)\n  \
           suzu --dismiss    Dispensa todos os popups ativos\n  \
           suzu --clear      Limpa todo o histórico\n  \
           suzu --count      Mostra quantidade de notificações no histórico\n  \
           suzu --status     Mostra status em JSON\n",
        env!("CARGO_PKG_VERSION")
    );
}

/// Extrai os argumentos do app tanto via symlink (`suzu ...`) quanto via multicall
/// (`okami suzu ...` ou `okami --app suzu ...`).
fn extract_app_args(raw: &[String]) -> &[String] {
    if raw.is_empty() {
        return &[];
    }
    let invoked = Path::new(&raw[0])
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    if invoked.eq_ignore_ascii_case("suzu") {
        return &raw[1..];
    }
    if raw.get(1).is_some_and(|s| s == "--app")
        && raw.get(2).is_some_and(|s| s.eq_ignore_ascii_case("suzu"))
    {
        return &raw[3..];
    }
    if raw.get(1).is_some_and(|s| s.eq_ignore_ascii_case("suzu")) {
        return &raw[2..];
    }
    &raw[1..]
}

pub fn run() {
    let raw_args: Vec<String> = std::env::args().collect();
    let args = extract_app_args(&raw_args);
    let code = run_with_args(args);
    if code != ExitCode::SUCCESS {
        std::process::exit(1);
    }
}

fn run_with_args(args: &[String]) -> ExitCode {
    let arg = args.first().map(|s| s.as_str()).unwrap_or("--toggle");

    match arg {
        "--daemon" | "-d" => {
            if let Err(e) = run_daemon() {
                eprintln!("suzu --daemon erro: {e}");
                return ExitCode::FAILURE;
            }
            ExitCode::SUCCESS
        }
        "--ui" => {
            crate::ui::run_ui();
            ExitCode::SUCCESS
        }
        "--toggle" | "-t" => run_cli(ClientCommand::ToggleCenter, false, false),
        "--open" => run_cli(ClientCommand::OpenCenter, false, false),
        "--close" => run_cli(ClientCommand::CloseCenter, false, false),
        "--dnd" => run_cli(ClientCommand::ToggleDnd, false, false),
        "--dnd-on" => run_cli(ClientCommand::SetDnd { enabled: true }, false, false),
        "--dnd-off" => run_cli(ClientCommand::SetDnd { enabled: false }, false, false),
        "--timeout" => {
            let secs = args
                .get(1)
                .and_then(|s| s.parse::<u64>().ok())
                .unwrap_or(4);
            run_cli(
                ClientCommand::SetTimeout {
                    normal_ms: secs.saturating_mul(1000),
                },
                false,
                false,
            )
        }
        "--dismiss" => run_cli(ClientCommand::DismissAllToasts, false, false),
        "--clear" => run_cli(ClientCommand::ClearHistory, false, false),
        "--count" => run_cli(ClientCommand::Count, true, false),
        "--status" => run_cli(ClientCommand::Status, false, true),
        "--help" | "-h" => {
            print_help();
            ExitCode::SUCCESS
        }
        other => {
            eprintln!("suzu: argumento desconhecido '{other}'. Use --help.");
            ExitCode::FAILURE
        }
    }
}

fn run_cli(cmd: ClientCommand, print_count: bool, print_json: bool) -> ExitCode {
    match send_cli_command(&cmd) {
        Ok(resp) => {
            if print_count {
                println!("{}", resp.count);
            } else if print_json {
                if let Ok(j) = serde_json::to_string(&resp) {
                    println!("{j}");
                }
            }
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extract_app_args_handles_symlink_and_multicall() {
        let sym = vec!["/usr/local/bin/suzu".into(), "--daemon".into()];
        assert_eq!(extract_app_args(&sym), &["--daemon"]);

        let sub = vec!["okami".into(), "suzu".into(), "--timeout".into(), "6".into()];
        assert_eq!(extract_app_args(&sub), &["--timeout", "6"]);

        let flag = vec![
            "/usr/local/bin/okami".into(),
            "--app".into(),
            "suzu".into(),
            "--ui".into(),
        ];
        assert_eq!(extract_app_args(&flag), &["--ui"]);

        let bare = vec!["okami".into(), "suzu".into()];
        assert!(extract_app_args(&bare).is_empty());
    }
}
