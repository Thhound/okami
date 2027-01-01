use crate::packages::terminal;
use std::process::Command;
pub fn scan() -> (String, Vec<(String, String, Option<String>, bool)>) {
    let run = |args: &[&str]| {
        Command::new("tailscale")
            .args(args)
            .output()
            .map(|o| {
                format!(
                    "{}{}",
                    String::from_utf8_lossy(&o.stdout),
                    String::from_utf8_lossy(&o.stderr)
                )
            })
            .unwrap_or_default()
    };
    let mut peers = vec![];
    if let Ok(v) = serde_json::from_str::<serde_json::Value>(&run(&["status", "--json"])) {
        peers.push(format!(
            "Estado · {}",
            v["BackendState"].as_str().unwrap_or("—")
        ));
        for node in std::iter::once(&v["Self"])
            .chain(v["Peer"].as_object().into_iter().flat_map(|m| m.values()))
        {
            peers.push(format!(
                "{}  {} · {}",
                if node["Online"] == true { "●" } else { "○" },
                node["HostName"].as_str().unwrap_or("—"),
                node["TailscaleIPs"][0].as_str().unwrap_or("—")
            ));
        }
    } else {
        peers.push("Tailscale indisponível".into());
    }
    // Read only the explicitly mapped settings. Never retain or log Config or keys.
    let prefs = Command::new("tailscale")
        .args(["debug", "prefs"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| serde_json::from_slice(&o.stdout).ok())
        .unwrap_or(serde_json::Value::Null);
    let help = run(&["set", "--help"]);
    let mut lines = help.lines().peekable();
    let mut flags = vec![];
    while let Some(l) = lines.next() {
        if let Some(f) = l.trim().strip_prefix("--") {
            let key = f.split([',', ' ']).next().unwrap_or("");
            if key != "accept-risk" && key.chars().all(|c| c.is_ascii_lowercase() || c == '-') {
                flags.push((
                    key.to_owned(),
                    format!(
                        "{} · {}",
                        if f.contains("=false") {
                            "true / false"
                        } else {
                            "Valor"
                        },
                        lines.peek().unwrap_or(&"").trim()
                    ),
                    current(&prefs, key),
                    f.contains("=false"),
                ));
            }
        }
    }
    (peers.join("\n"), flags)
}
pub fn review(flag: &str, val: &str) -> Result<(), String> {
    if !valid_input(flag, val) {
        return Err("Valor inválido para a preferência selecionada".into());
    }
    let term = terminal().ok_or("Terminal indisponível")?;
    let mut cmd = Command::new(term);
    match term {
        "kitty" | "foot" => {}
        "wezterm" => {
            cmd.arg("start").arg("--");
        }
        _ => {
            cmd.arg("-e");
        }
    }
    cmd.args(["sh","-c",r#"printf 'tailscale set %s\nDigite SIM para aplicar: ' "$1"; read -r ok; if [ "$ok" = SIM ]; then tailscale set "$1"; printf 'Enter para fechar'; read -r done; fi"#,"cho",&format!("--{flag}={val}")]).spawn().map(|_|()).map_err(|e|e.to_string())
}

fn current(p: &serde_json::Value, key: &str) -> Option<String> {
    let field = match key {
        "accept-dns" => "CorpDNS",
        "accept-routes" => "RouteAll",
        "ssh" => "RunSSH",
        "webclient" => "RunWebClient",
        "shields-up" => "ShieldsUp",
        "exit-node-allow-lan-access" => "ExitNodeAllowLANAccess",
        "report-posture" => "PostureChecking",
        "hostname" => "Hostname",
        "operator" => "OperatorUser",
        "nickname" => "Nickname",
        "relay-server-port" => "RelayServerPort",
        "relay-server-static-endpoints" => {
            let endpoints = p["RelayServerStaticEndpoints"].as_array()?;
            return Some(
                endpoints
                    .iter()
                    .map(|v| v.as_str())
                    .collect::<Option<Vec<_>>>()?
                    .join(","),
            );
        }
        "advertise-connector" => {
            return Some(p["AppConnector"]["Advertise"].as_bool()?.to_string());
        }
        "update-check" | "auto-update" => {
            return Some(
                p["AutoUpdate"][if key == "update-check" {
                    "Check"
                } else {
                    "Apply"
                }]
                .as_bool()?
                .to_string(),
            );
        }
        "snat-subnet-routes" | "stateful-filtering" => {
            return Some(
                (!p[if key == "stateful-filtering" {
                    "NoStatefulFiltering"
                } else {
                    "NoSNAT"
                }]
                .as_bool()?)
                .to_string(),
            );
        }
        "advertise-routes" | "advertise-exit-node" => {
            let routes = p.get("AdvertiseRoutes")?;
            let all = routes
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|s| s.as_str());
            if key == "advertise-exit-node" {
                return Some(
                    all.clone()
                        .any(|r| r == "0.0.0.0/0" || r == "::/0")
                        .to_string(),
                );
            }
            return Some(
                all.filter(|r| *r != "0.0.0.0/0" && *r != "::/0")
                    .collect::<Vec<_>>()
                    .join(","),
            );
        }
        "exit-node" => {
            return p["ExitNodeIP"]
                .as_str()
                .filter(|s| !s.is_empty())
                .or(p["ExitNodeID"].as_str())
                .map(str::to_owned);
        }
        "netfilter-mode" => {
            return Some(
                match p["NetfilterMode"].as_u64()? {
                    0 => "off",
                    1 => "nodivert",
                    2 => "on",
                    _ => return None,
                }
                .into(),
            );
        }
        _ => return None,
    };
    let v = &p[field];
    if let Some(v) = v.as_str() {
        Some(v.into())
    } else if v.is_boolean() || v.is_number() {
        Some(v.to_string())
    } else {
        None
    }
}
#[test]
fn maps_only_selected_preferences() {
    let p = serde_json::json!({"NoSNAT":true,"CorpDNS":false,"AdvertiseRoutes":["::/0","10.0.0.0/8"],"Config":{"secret":true}});
    assert_eq!(current(&p, "snat-subnet-routes").as_deref(), Some("false"));
    assert_eq!(
        current(&p, "advertise-routes").as_deref(),
        Some("10.0.0.0/8")
    );
    assert_eq!(current(&p, "advertise-exit-node").as_deref(), Some("true"));
    assert_eq!(current(&p, "Config"), None);
}

fn valid_input(flag: &str, value: &str) -> bool {
    if value.chars().any(char::is_control) {
        return false;
    }
    match flag {
        "relay-server-port" => value.is_empty() || value.parse::<u16>().is_ok(),
        "relay-server-static-endpoints" => {
            value.is_empty()
                || value.split(',').all(|v| {
                    v.parse::<std::net::SocketAddr>()
                        .is_ok_and(|a| a.port() != 0)
                })
        }
        "advertise-routes" => {
            value.is_empty()
                || value.split(',').all(|v| {
                    let Some((ip, bits)) = v.split_once('/') else {
                        return false;
                    };
                    match (ip.parse::<std::net::IpAddr>(), bits.parse::<u32>()) {
                        (Ok(std::net::IpAddr::V4(a)), Ok(n @ 0..=32)) => {
                            u32::from(a).trailing_zeros() >= 32 - n
                        }
                        (Ok(std::net::IpAddr::V6(a)), Ok(n @ 0..=128)) => {
                            u128::from(a).trailing_zeros() >= 128 - n
                        }
                        _ => false,
                    }
                })
        }
        "netfilter-mode" => matches!(value, "on" | "off" | "nodivert"),
        "hostname" => {
            value.is_empty()
                || (value.len() <= 63
                    && !value.starts_with('-')
                    && !value.ends_with('-')
                    && value
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'-'))
        }
        "exit-node" => {
            value.is_empty()
                || value == "auto:any"
                || value.parse::<std::net::IpAddr>().is_ok()
                || value
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.')
        }
        _ => true,
    }
}
#[test]
fn typed_network_values() {
    assert!(valid_input("advertise-routes", "10.0.0.0/8,2001:db8::/32"));
    assert!(!valid_input("advertise-routes", "10.0.0.1/8"));
    assert!(!valid_input("advertise-routes", "::/129"));
    assert!(valid_input("relay-server-port", ""));
    assert!(!valid_input("relay-server-port", "65536"));
    assert!(valid_input(
        "relay-server-static-endpoints",
        "[::1]:443,127.0.0.1:53"
    ));
    assert!(!valid_input("relay-server-static-endpoints", "host:foo"));
}
