use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::process::Command;

use crate::theme::ToolReport;

#[derive(Clone, Debug)]
pub struct NetInterface {
    pub name: String,
    pub kind: String,
    pub operstate: String,
    pub is_up: bool,
    pub driver: String,
    pub mac: String,
    pub speed_mbps: Option<u32>,
    pub duplex: String,
    pub mtu: Option<u32>,
    pub ipv4: String,
    pub ipv6: String,
    pub gateway: String,
    pub dns: Vec<String>,
    pub profile_name: String,
    pub rx_bytes: u64,
    pub tx_bytes: u64,
}

#[derive(Clone, Debug)]
pub struct NmProfile {
    pub wifi: bool,
    pub security: String,
    pub advanced: [String; 5],
    pub name: String,
    pub uuid: String,
    pub device: String,
    pub active: bool,
    pub autoconnect: bool,
    pub ipv4_method: String, // "auto" | "manual"
    pub ipv4_addr: String,
    pub ipv4_gw: String,
    pub dns: String,
}

#[derive(Clone, Debug, Default)]
pub struct NetworkSnapshot {
    pub bluetooth: Vec<crate::bluetooth::Device>,
    pub interfaces: Vec<NetInterface>,
    pub profiles: Vec<NmProfile>,
    pub server_name: String,
    pub server_ip: String,
}

pub fn scan_network() -> NetworkSnapshot {
    let routes = read_default_gateways();
    let dns_by_dev = read_dns_per_device();
    let active_profiles = read_active_profile_by_device();
    let addrs = read_ip_addrs();

    let mut interfaces = Vec::new();
    if let Ok(rd) = fs::read_dir("/sys/class/net") {
        let mut names: Vec<String> = rd
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n != "lo" && !n.starts_with("docker") && !n.starts_with("veth"))
            .collect();
        names.sort();

        for name in names {
            let base = Path::new("/sys/class/net").join(&name);
            let operstate = read_trim(&base.join("operstate")).unwrap_or_else(|| "unknown".into());
            let carrier = read_trim(&base.join("carrier")).unwrap_or_default();
            let is_up = operstate == "up" || carrier == "1";

            let kind = if base.join("wireless").exists() {
                "Wi-Fi".into()
            } else if name.contains('u') && !name.starts_with("enp8") {
                "USB / Tether".into()
            } else {
                "Cabo Ethernet".into()
            };

            let driver = fs::read_link(base.join("device/driver"))
                .ok()
                .and_then(|p| p.file_name().map(|s| s.to_string_lossy().into_owned()))
                .unwrap_or_else(|| "—".into());

            let mac = read_trim(&base.join("address")).unwrap_or_else(|| "—".into());
            let speed_mbps = read_trim(&base.join("speed"))
                .and_then(|s| s.parse::<i32>().ok())
                .filter(|&v| v > 0)
                .map(|v| v as u32);
            let duplex = read_trim(&base.join("duplex")).unwrap_or_default();
            let mtu = read_trim(&base.join("mtu")).and_then(|s| s.parse::<u32>().ok());
            let rx_bytes = read_trim(&base.join("statistics/rx_bytes"))
                .and_then(|s| s.parse::<u64>().ok())
                .unwrap_or(0);
            let tx_bytes = read_trim(&base.join("statistics/tx_bytes"))
                .and_then(|s| s.parse::<u64>().ok())
                .unwrap_or(0);

            let (ipv4, ipv6) = addrs
                .get(&name)
                .cloned()
                .unwrap_or_else(|| (String::new(), String::new()));
            let gateway = routes.get(&name).cloned().unwrap_or_default();
            let dns = dns_by_dev.get(&name).cloned().unwrap_or_default();
            let profile_name = active_profiles.get(&name).cloned().unwrap_or_default();

            interfaces.push(NetInterface {
                name,
                kind,
                operstate,
                is_up,
                driver,
                mac,
                speed_mbps,
                duplex,
                mtu,
                ipv4,
                ipv6,
                gateway,
                dns,
                profile_name,
                rx_bytes,
                tx_bytes,
            });
        }
    }

    interfaces.sort_by(|a, b| b.is_up.cmp(&a.is_up).then_with(|| a.name.cmp(&b.name)));
    let profiles = read_nm_profiles();
    let (server_name, server_ip) = read_koma_server();

    NetworkSnapshot {
        bluetooth: crate::bluetooth::scan(),
        interfaces,
        profiles,
        server_name,
        server_ip,
    }
}

/// Safe NetworkManager profile update:
/// NEVER sets 802-3-ethernet.auto-negotiate=yes or DCB (strict guardrail!).
pub const EXTRA_FIELDS: [(&str, &str); 5] = [
    ("ipv6.addresses", "IPv6 manual · endereço/prefixo"),
    ("ipv6.gateway", "Gateway IPv6"),
    ("ipv6.dns", "DNS IPv6"),
    ("ipv4.routes", "Rotas IPv4 · destino/prefixo gateway"),
    ("ipv6.routes", "Rotas IPv6 · destino/prefixo gateway"),
];
fn checkpoint(method: &str, args: &[&str]) -> Result<String, String> {
    let out = Command::new("busctl")
        .args([
            "--system",
            "--timeout=5s",
            "call",
            "org.freedesktop.NetworkManager",
            "/org/freedesktop/NetworkManager",
            "org.freedesktop.NetworkManager",
            method,
        ])
        .args(args)
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_owned());
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned())
}
fn connected() -> bool {
    Command::new("nmcli")
        .env("LC_ALL", "C")
        .args(["-t", "networking", "connectivity", "check"])
        .output()
        .is_ok_and(|o| o.status.success() && o.stdout.trim_ascii() == b"full")
}
fn extra_args(before: &[String; 5], after: &[String; 5]) -> Result<Vec<String>, String> {
    let mut args = vec![];
    for (i, (field, _)) in EXTRA_FIELDS.iter().enumerate() {
        if before[i] == after[i] {
            continue;
        }
        let value = after[i].trim();
        if i == 0 {
            if !value.is_empty() {
                let (ip, bits) = value.split_once('/').ok_or("Use endereço IPv6/prefixo")?;
                if ip.parse::<std::net::Ipv6Addr>().is_err()
                    || bits.parse::<u8>().map_or(true, |n| n > 128)
                {
                    return Err("IPv6 inválido".into());
                }
            }
            args.extend([
                "ipv6.method".into(),
                if value.is_empty() { "auto" } else { "manual" }.into(),
            ]);
        }
        args.extend([field.to_string(), value.to_string()]);
    }
    Ok(args)
}

pub fn save_safe_profile(
    original: &NmProfile,
    require_pmf: bool,
    after: &[String; 5],
    ipv4_method: &str,
    ipv4_addr: &str,
    ipv4_gw: &str,
    dns_csv: &str,
    autoconnect: bool,
    was_active: bool,
) -> Result<String, String> {
    let profile_name = original.uuid.as_str();
    let mut args: Vec<String> = vec![
        "connection".into(),
        "modify".into(),
        "uuid".into(),
        profile_name.into(),
        "connection.autoconnect".into(),
        if autoconnect { "yes" } else { "no" }.into(),
    ];

    if require_pmf {
        if !matches!(
            original.security.as_str(),
            "wpa-psk" | "wpa-eap" | "sae" | "owe" | "wpa-eap-suite-b-192"
        ) {
            return Err("O perfil não permite exigir proteção de quadros Wi-Fi".into());
        }
        args.extend(["802-11-wireless-security.pmf".into(), "required".into()]);
    }
    let dns_clean: Vec<String> = dns_csv
        .split(|c: char| c == ',' || c.is_whitespace())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();

    let initial_method = if original.ipv4_method == "manual" {
        "manual"
    } else {
        "auto"
    };
    if initial_method != ipv4_method
        || (ipv4_method == "manual"
            && (original.ipv4_addr != ipv4_addr || original.ipv4_gw != ipv4_gw))
    {
        if ipv4_method == "manual" {
            let addr = ipv4_addr.trim();
            if addr.is_empty() || !addr.contains('/') {
                return Err(
                    "Para IP manual, informe no formato IP/máscara (ex: 192.168.1.52/24)".into(),
                );
            }
            args.push("ipv4.method".into());
            args.push("manual".into());
            args.push("ipv4.addresses".into());
            args.push(addr.to_string());
            args.push("ipv4.gateway".into());
            args.push(ipv4_gw.trim().to_string());
        } else {
            args.push("ipv4.method".into());
            args.push("auto".into());
            args.push("ipv4.addresses".into());
            args.push(String::new());
            args.push("ipv4.gateway".into());
            args.push(String::new());
        }
    }
    if original.dns != dns_csv {
        if dns_clean.is_empty() {
            args.push("ipv4.dns".into());
            args.push(String::new());
            args.push("ipv4.ignore-auto-dns".into());
            args.push("no".into());
        } else {
            args.push("ipv4.dns".into());
            args.push(dns_clean.join(" "));
            args.push("ipv4.ignore-auto-dns".into());
            args.push("yes".into());
        }
    }
    args.extend(extra_args(&original.advanced, after)?);
    let online = was_active && connected();
    let guard = if was_active {
        let reply = checkpoint("CheckpointCreate", &["aouu", "0", "45", "0"])?;
        Some(
            reply
                .strip_prefix("o \"")
                .and_then(|r| r.strip_suffix('"'))
                .filter(|p| p.starts_with("/org/freedesktop/NetworkManager/Checkpoint/"))
                .ok_or("Checkpoint inválido")?
                .to_owned(),
        )
    } else {
        None
    };
    let change = (|| -> Result<(), String> {
        let out = Command::new("nmcli")
            .env("LC_ALL", "C")
            .args(&args)
            .output()
            .map_err(|e| e.to_string())?;
        if !out.status.success() {
            return Err(String::from_utf8_lossy(&out.stderr).trim().into());
        }
        if was_active {
            let up = Command::new("nmcli")
                .args(["--wait", "15", "connection", "up", "uuid", profile_name])
                .output()
                .map_err(|e| e.to_string())?;
            if !up.status.success() {
                return Err(String::from_utf8_lossy(&up.stderr).trim().into());
            }
            let active = Command::new("nmcli")
                .args(["-g", "UUID", "connection", "show", "--active"])
                .output()
                .map_err(|e| e.to_string())?;
            if !active.status.success()
                || !String::from_utf8_lossy(&active.stdout)
                    .lines()
                    .any(|id| id.trim() == profile_name)
            {
                return Err("O perfil não permaneceu ativo".into());
            }
            if online && !connected() {
                return Err("Conectividade perdida".into());
            }
        }
        Ok(())
    })();
    if let Some(path) = guard {
        if let Err(e) = change {
            let reply = checkpoint("CheckpointRollback", &["o", &path])
                .map_err(|why| format!("{e}. Falha ao solicitar reversão: {why}"))?;
            return Err(format!(
                "{e}. Reversão solicitada ao NetworkManager ({reply})"
            ));
        }
        checkpoint("CheckpointDestroy", &["o", &path])?;
    } else {
        change?;
    }
    Ok("Perfil salvo".into())
}

pub fn reconnect_profile(profile_name: &str) -> Result<String, String> {
    let out = Command::new("nmcli")
        .args(["connection", "up", profile_name])
        .output()
        .map_err(|e| format!("Falha ao reconectar: {e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    Ok(format!("✓ '{profile_name}' reconectado / DHCP renovado"))
}

pub fn run_ping_diagnostics(gateway: &str, server_name: &str, server_ip: &str) -> ToolReport {
    let mut targets: Vec<(String, String)> = Vec::new();
    if !gateway.is_empty() {
        targets.push(("ROTEADOR".into(), gateway.to_string()));
    }
    if !server_ip.is_empty() {
        let lbl = if server_name.is_empty() {
            "SERVIDOR".into()
        } else {
            server_name.to_uppercase()
        };
        targets.push((lbl, server_ip.to_string()));
    }
    targets.push(("INTERNET (1.1.1.1)".into(), "1.1.1.1".into()));

    let mut pills = Vec::new();
    let mut log = String::new();
    let mut all_ok = true;

    for (label, host) in targets {
        let out = Command::new("ping")
            .args(["-c", "3", "-W", "2", &host])
            .output();
        match out {
            Ok(o) => {
                let s = String::from_utf8_lossy(&o.stdout);
                let ok = o.status.success();
                if !ok {
                    all_ok = false;
                }
                let avg = extract_ping_avg(&s).unwrap_or_else(|| {
                    if ok {
                        "OK".into()
                    } else {
                        "Sem resposta".into()
                    }
                });
                pills.push((label.clone(), avg));
                log.push_str(&format!("=== {label} ({host}) ===\n{}\n", s.trim()));
            }
            Err(e) => {
                all_ok = false;
                pills.push((label, "Erro".into()));
                log.push_str(&format!("Erro ping {host}: {e}\n"));
            }
        }
    }

    ToolReport {
        title: "Teste de Ping & Latência".into(),
        subtitle: "3 pacotes ICMP por destino".into(),
        ok: all_ok,
        summary_pills: pills,
        output: log.trim().to_string(),
    }
}

pub fn run_dns_diagnostics() -> ToolReport {
    let mut pills = Vec::new();
    let mut log = String::new();
    let mut ok = true;

    for domain in ["archlinux.org", "cloudflare.com", "github.com"] {
        let t0 = std::time::Instant::now();
        let out = Command::new("getent").args(["hosts", domain]).output();
        let ms = t0.elapsed().as_millis();
        match out {
            Ok(o) if o.status.success() => {
                let s = String::from_utf8_lossy(&o.stdout).trim().to_string();
                let first_ip = s.split_whitespace().next().unwrap_or("OK");
                pills.push((domain.to_uppercase(), format!("{ms} ms")));
                log.push_str(&format!("✓ {domain} → {first_ip} ({ms} ms)\n"));
            }
            _ => {
                ok = false;
                pills.push((domain.to_uppercase(), "Falhou".into()));
                log.push_str(&format!("✗ {domain} — falha na resolução\n"));
            }
        }
    }

    let mut showed_resolved = false;
    if let Ok(r) = Command::new("resolvectl").arg("status").output() {
        if r.status.success() {
            let txt = String::from_utf8_lossy(&r.stdout);
            if !txt.trim().is_empty() {
                log.push_str("\n--- resolvectl status ---\n");
                log.push_str(txt.trim());
                showed_resolved = true;
            }
        }
    }
    if !showed_resolved {
        if let Ok(rc) = fs::read_to_string("/etc/resolv.conf") {
            log.push_str("\n--- /etc/resolv.conf (NetworkManager) ---\n");
            log.push_str(rc.trim());
        }
    }

    ToolReport {
        title: "Diagnóstico de DNS".into(),
        subtitle: "Resolução de nomes e servidores ativos".into(),
        ok,
        summary_pills: pills,
        output: log.trim().to_string(),
    }
}

pub fn run_ethtool_readonly(iface: &str) -> ToolReport {
    let out = Command::new("ethtool").arg(iface).output();
    match out {
        Ok(o) => {
            let stdout = String::from_utf8_lossy(&o.stdout).into_owned();
            let mut pills = Vec::new();
            for line in stdout.lines() {
                let t = line.trim();
                for (prefix, key) in [
                    ("Speed:", "VELOCIDADE"),
                    ("Duplex:", "DUPLEX"),
                    ("Auto-negotiation:", "AUTONEG"),
                    ("Link detected:", "LINK"),
                ] {
                    if let Some(v) = t.strip_prefix(prefix) {
                        pills.push((key.into(), v.trim().to_string()));
                    }
                }
            }
            let routes = Command::new("ip")
                .args(["route", "show", "dev", iface])
                .output()
                .ok()
                .map(|r| String::from_utf8_lossy(&r.stdout).into_owned())
                .unwrap_or_default();
            let mut full = stdout.trim().to_string();
            if !routes.trim().is_empty() {
                full.push_str("\n\n--- Rotas da interface ---\n");
                full.push_str(routes.trim());
            }
            ToolReport {
                title: format!("Diagnóstico Físico · {iface}"),
                subtitle: "Somente leitura (ethtool + ip route)".into(),
                ok: o.status.success(),
                summary_pills: pills,
                output: full,
            }
        }
        Err(e) => ToolReport {
            title: format!("Diagnóstico Físico · {iface}"),
            subtitle: "ethtool".into(),
            ok: false,
            summary_pills: Vec::new(),
            output: format!("Erro ao executar ethtool: {e}"),
        },
    }
}

pub fn run_flush_dns() -> ToolReport {
    let resolved_active = Command::new("systemctl")
        .args(["is-active", "--quiet", "systemd-resolved"])
        .status()
        .map(|s| s.success())
        .unwrap_or(false);

    if resolved_active {
        let out = Command::new("resolvectl").arg("flush-caches").output();
        return match out {
            Ok(o) => ToolReport {
                title: "Limpar Cache DNS".into(),
                subtitle: "systemd-resolved".into(),
                ok: o.status.success(),
                summary_pills: vec![(
                    "STATUS".into(),
                    if o.status.success() {
                        "Cache limpo".into()
                    } else {
                        "Falhou".into()
                    },
                )],
                output: if o.status.success() {
                    "✓ Cache de DNS do systemd-resolved limpo com sucesso.".into()
                } else {
                    String::from_utf8_lossy(&o.stderr).trim().to_string()
                },
            },
            Err(e) => ToolReport {
                title: "Limpar Cache DNS".into(),
                subtitle: "resolvectl".into(),
                ok: false,
                summary_pills: Vec::new(),
                output: format!("Erro: {e}"),
            },
        };
    }

    let resolv = fs::read_to_string("/etc/resolv.conf").unwrap_or_default();
    ToolReport {
        title: "Cache de DNS do Sistema".into(),
        subtitle: "NetworkManager direto (/etc/resolv.conf)".into(),
        ok: true,
        summary_pills: vec![
            ("SYSTEMD-RESOLVED".into(), "Inativo".into()),
            ("CACHE LOCAL".into(), "Nenhum (direto)".into()),
        ],
        output: format!(
            "O serviço systemd-resolved não está ativo nesta máquina.\n\
             Seu DNS vai direto para o servidor configurado no NetworkManager (sem cache local do SO para limpar).\n\n\
             --- /etc/resolv.conf atual ---\n{}",
            resolv.trim()
        ),
    }
}

pub fn run_ufw_status() -> ToolReport {
    let out = Command::new("pkexec")
        .args(["ufw", "status", "verbose"])
        .output();
    match out {
        Ok(o) => {
            let txt = String::from_utf8_lossy(&o.stdout).trim().to_string();
            let err = String::from_utf8_lossy(&o.stderr).trim().to_string();
            let active = txt.to_lowercase().contains("status: active")
                || txt.to_lowercase().contains("estado: ativo");
            ToolReport {
                title: "Firewall (UFW)".into(),
                subtitle: "Somente leitura (pkexec ufw status verbose)".into(),
                ok: o.status.success(),
                summary_pills: vec![(
                    "ESTADO".into(),
                    if !o.status.success() {
                        "Cancelado / Erro".into()
                    } else if active {
                        "Ativo".into()
                    } else {
                        "Inativo".into()
                    },
                )],
                output: if txt.is_empty() { err } else { txt },
            }
        }
        Err(e) => ToolReport {
            title: "Firewall (UFW)".into(),
            subtitle: "ufw".into(),
            ok: false,
            summary_pills: Vec::new(),
            output: format!("Erro: {e}"),
        },
    }
}

pub fn fmt_bytes(b: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    let f = b as f64;
    if f >= GB {
        format!("{:.2} GB", f / GB)
    } else if f >= MB {
        format!("{:.1} MB", f / MB)
    } else if f >= KB {
        format!("{:.0} KB", f / KB)
    } else {
        format!("{b} B")
    }
}

fn read_trim(p: &Path) -> Option<String> {
    fs::read_to_string(p).ok().map(|s| s.trim().to_string())
}

fn read_default_gateways() -> HashMap<String, String> {
    let mut map = HashMap::new();
    if let Ok(out) = Command::new("ip")
        .args(["-4", "route", "show", "default"])
        .output()
    {
        for line in String::from_utf8_lossy(&out.stdout).lines() {
            let cols: Vec<&str> = line.split_whitespace().collect();
            let via = cols.windows(2).find(|w| w[0] == "via").map(|w| w[1]);
            let dev = cols.windows(2).find(|w| w[0] == "dev").map(|w| w[1]);
            if let (Some(g), Some(d)) = (via, dev) {
                map.entry(d.to_string()).or_insert_with(|| g.to_string());
            }
        }
    }
    map
}

fn read_ip_addrs() -> HashMap<String, (String, String)> {
    let mut map: HashMap<String, (String, String)> = HashMap::new();
    if let Ok(out) = Command::new("ip").args(["-br", "addr"]).output() {
        for line in String::from_utf8_lossy(&out.stdout).lines() {
            let cols: Vec<&str> = line.split_whitespace().collect();
            if cols.len() < 3 {
                continue;
            }
            let dev = cols[0].to_string();
            let mut v4 = String::new();
            let mut v6 = String::new();
            for addr in &cols[2..] {
                if !addr.contains(':') && v4.is_empty() {
                    v4 = addr.to_string();
                } else if addr.contains(':') && !addr.starts_with("fe80:") && v6.is_empty() {
                    v6 = addr.to_string();
                }
            }
            map.insert(dev, (v4, v6));
        }
    }
    map
}

fn read_dns_per_device() -> HashMap<String, Vec<String>> {
    let mut map: HashMap<String, Vec<String>> = HashMap::new();
    if let Ok(out) = Command::new("nmcli")
        .env("LC_ALL", "C")
        .args(["-t", "-f", "GENERAL.DEVICE,IP4.DNS", "device", "show"])
        .output()
    {
        let mut cur_dev = String::new();
        for line in String::from_utf8_lossy(&out.stdout).lines() {
            if let Some(d) = line.strip_prefix("GENERAL.DEVICE:") {
                cur_dev = d.trim().to_string();
            } else if line.starts_with("IP4.DNS") && !cur_dev.is_empty() {
                if let Some((_, val)) = line.split_once(':') {
                    let v = val.trim();
                    if !v.is_empty() {
                        map.entry(cur_dev.clone()).or_default().push(v.to_string());
                    }
                }
            }
        }
    }
    map
}

fn read_active_profile_by_device() -> HashMap<String, String> {
    let mut map = HashMap::new();
    if let Ok(out) = Command::new("nmcli")
        .env("LC_ALL", "C")
        .args(["-t", "-f", "NAME,DEVICE", "connection", "show", "--active"])
        .output()
    {
        for line in String::from_utf8_lossy(&out.stdout).lines() {
            if let Some((name, dev)) = line.rsplit_once(':') {
                if !dev.is_empty() && dev != "lo" {
                    map.insert(dev.to_string(), name.replace("\\:", ":"));
                }
            }
        }
    }
    map
}

fn split_nmcli_terse(line: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut cur = String::new();
    let mut esc = false;
    for ch in line.chars() {
        if esc {
            cur.push(ch);
            esc = false;
        } else if ch == '\\' {
            esc = true;
        } else if ch == ':' {
            parts.push(std::mem::take(&mut cur));
        } else {
            cur.push(ch);
        }
    }
    parts.push(cur);
    parts
}

fn read_nm_profiles() -> Vec<NmProfile> {
    let mut out = Vec::new();
    let Ok(cmd) = Command::new("nmcli")
        .env("LC_ALL", "C")
        .args([
            "-t",
            "-f",
            "NAME,UUID,TYPE,DEVICE,AUTOCONNECT",
            "connection",
            "show",
        ])
        .output()
    else {
        return out;
    };

    for line in String::from_utf8_lossy(&cmd.stdout).lines() {
        let parts = split_nmcli_terse(line);
        if parts.len() < 5 {
            continue;
        }
        let kind = parts[2].as_str();
        if kind != "802-3-ethernet" && kind != "802-11-wireless" {
            continue;
        }
        let name = parts[0].clone();
        let uuid = parts[1].clone();
        let device = parts[3].clone();
        let active = !device.is_empty() && device != "--";
        let autoconnect = parts[4] == "yes" || parts[4] == "sim";

        let mut security = String::new();
        let mut advanced = std::array::from_fn(|_| String::new());
        let mut ipv4_method = "auto".to_string();
        let mut ipv4_addr = String::new();
        let mut ipv4_gw = String::new();
        let mut dns = String::new();

        if let Ok(det) = Command::new("nmcli")
            .env("LC_ALL", "C")
            .args([
                "-t",
                "--escape","no","-f","ipv4.method,ipv4.addresses,ipv4.gateway,ipv4.dns,ipv6.addresses,ipv6.gateway,ipv6.dns,ipv4.routes,ipv6.routes,802-11-wireless-security.key-mgmt",
                "connection",
                "show",
                &uuid,
            ])
            .output()
        {
            if !det.status.success(){continue;}
            for dline in String::from_utf8_lossy(&det.stdout).lines() {
                if let Some((field,value))=dline.split_once(':') && let Some(i)=EXTRA_FIELDS.iter().position(|(key,_)|*key==field) && value.trim()!="--"{advanced[i]=value.trim().to_owned();}
                if let Some(v)=dline.strip_prefix("802-11-wireless-security.key-mgmt:"){security=v.trim().to_owned();}
                if let Some(v) = dline.strip_prefix("ipv4.method:") {
                    ipv4_method = v.trim().to_string();
                } else if let Some(v) = dline.strip_prefix("ipv4.addresses:") {
                    let s = v.trim();
                    if s != "--" {
                        ipv4_addr = s.to_string();
                    }
                } else if let Some(v) = dline.strip_prefix("ipv4.gateway:") {
                    let s = v.trim();
                    if s != "--" {
                        ipv4_gw = s.to_string();
                    }
                } else if let Some(v) = dline.strip_prefix("ipv4.dns:") {
                    let s = v.trim();
                    if s != "--" {
                        dns = s.to_string();
                    }
                }
            }
        }

        out.push(NmProfile {
            wifi: kind == "802-11-wireless",
            security,
            advanced,
            name,
            uuid,
            device,
            active,
            autoconnect,
            ipv4_method,
            ipv4_addr,
            ipv4_gw,
            dns,
        });
    }
    out.sort_by(|a, b| b.active.cmp(&a.active).then_with(|| a.name.cmp(&b.name)));
    out
}

fn read_koma_server() -> (String, String) {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/".into());
    let Ok(raw) = fs::read_to_string(Path::new(&home).join(".config/koma/config.json")) else {
        return (String::new(), String::new());
    };
    let mut name = String::new();
    let mut ip = String::new();
    let mut in_srv = false;
    for line in raw.lines() {
        let t = line.trim();
        if t.starts_with("\"server\"") {
            in_srv = true;
            continue;
        }
        if in_srv && t.starts_with('}') {
            break;
        }
        if !in_srv {
            continue;
        }
        if let Some((_, rhs)) = t.split_once(':') {
            let v = rhs.trim().trim_end_matches(',').trim_matches('"');
            if t.starts_with("\"name\"") {
                name = v.to_string();
            } else if t.starts_with("\"ip\"") {
                ip = v.to_string();
            }
        }
    }
    (name, ip)
}

fn extract_ping_avg(out: &str) -> Option<String> {
    for line in out.lines() {
        if line.contains("min/avg/max") {
            let (_, rhs) = line.split_once('=')?;
            let avg = rhs.trim().split('/').nth(1)?;
            return Some(format!("{avg} ms"));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_nmcli_terse_preserves_escaped_colons() {
        let cols = split_nmcli_terse(r"Casa\:5G:uuid-123:802-11-wireless:wlan0");
        assert_eq!(
            cols,
            vec!["Casa:5G", "uuid-123", "802-11-wireless", "wlan0"]
        );
    }

    #[test]
    fn extract_ping_avg_parses_iputils_summary() {
        let out = "3 packets transmitted, 3 received, 0% packet loss\nrtt min/avg/max/mdev = 0.412/0.589/0.710/0.123 ms\n";
        assert_eq!(extract_ping_avg(out).as_deref(), Some("0.589 ms"));
        assert_eq!(extract_ping_avg("100% packet loss"), None);
    }

    #[test]
    fn fmt_bytes_scales_cleanly() {
        assert_eq!(fmt_bytes(500), "500 B");
        assert_eq!(fmt_bytes(1024 * 1024), "1.0 MB");
    }
}

#[test]
fn profile_preserves_untouched_ipv6_and_routes() {
    let initial = std::array::from_fn(|_| String::new());
    let mut after = initial.clone();
    assert!(extra_args(&initial, &after).unwrap().is_empty());
    after[0] = "2001:db8::1/129".into();
    assert!(extra_args(&initial, &after).is_err());
    after[0] = "2001:db8::1/64".into();
    assert_eq!(
        extra_args(&initial, &after).unwrap(),
        ["ipv6.method", "manual", "ipv6.addresses", "2001:db8::1/64"]
    );
}

#[cfg(test)]
mod recovery_tests {
    use super::*;
    #[test]
    fn network_loss_requests_rollback() {
        if std::env::var_os("OKAMI_MOCK_NM").is_some() {
            assert_eq!(
                std::env::var_os("PATH").unwrap(),
                std::env::current_dir().unwrap().as_os_str()
            );
            let p = NmProfile {
                wifi: true,
                security: "wpa-psk".into(),
                advanced: Default::default(),
                name: "fixture".into(),
                uuid: "fixture-id".into(),
                device: "test0".into(),
                active: true,
                autoconnect: true,
                ipv4_method: "auto".into(),
                ipv4_addr: String::new(),
                ipv4_gw: String::new(),
                dns: String::new(),
            };
            let result = save_safe_profile(&p, true, &p.advanced, "auto", "", "", "", true, true);
            assert!(result.unwrap_err().contains("Conectividade perdida"));
            return;
        }
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("okami-network-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        for (name, body) in [
            (
                "nmcli",
                r#"case "$*" in
            *connectivity*) if [ -f modified ]; then echo limited; else echo full; fi;;
            *modify*) : > modified;;
            *--active*) echo fixture-id;;
        esac"#,
            ),
            (
                "busctl",
                r#"case "$*" in
            *CheckpointCreate*) echo 'o "/org/freedesktop/NetworkManager/Checkpoint/1"';;
            *CheckpointRollback*) echo reverted;;
        esac"#,
            ),
        ] {
            let file = dir.join(name);
            std::fs::write(&file, format!("#!/bin/sh\necho \"$*\" >> calls\n{body}\n")).unwrap();
            std::fs::set_permissions(file, std::fs::Permissions::from_mode(0o700)).unwrap();
        }
        let result = Command::new(std::env::current_exe().unwrap())
            .current_dir(&dir)
            .env("PATH", &dir)
            .env("OKAMI_MOCK_NM", "1")
            .arg("network_loss_requests_rollback")
            .output()
            .unwrap();
        let calls = std::fs::read_to_string(dir.join("calls")).unwrap();
        std::fs::remove_dir_all(dir).unwrap();
        assert!(
            result.status.success()
                && calls.contains("pmf required")
                && calls.contains("CheckpointRollback")
                && !calls.contains("CheckpointDestroy"),
            "{calls}"
        );
    }
}

#[derive(Clone)]
pub enum ProfileAction {
    Create {
        security: &'static str,
        name: String,
        enterprise: [String; 5],
        target: Option<String>,
        field: usize,
    },
    Delete {
        uuid: String,
        name: String,
    },
}
impl ProfileAction {
    pub fn run(self) -> Result<String, String> {
        let result = self.execute();
        okami_core::diagnostics::record(
            okami_core::diagnostics::Event::NetworkProfile,
            result.is_err().then_some(-1),
        );
        result
    }
    fn execute(self) -> Result<String, String> {
        let mut cmd = Command::new("nmcli");
        cmd.args(["--wait", "10", "connection"]);
        match self {
            Self::Create {
                security,
                name,
                enterprise,
                target,
                ..
            } => {
                let wifi = security != "ethernet";
                if name.trim().is_empty()
                    || (target.is_none() && wifi && name.len() > 32)
                    || name.chars().any(char::is_control)
                {
                    return Err("Informe um nome válido. O SSID aceita até 32 bytes.".into());
                }
                if let Some(uuid) = target {
                    if !wifi
                        || !read_nm_profiles()
                            .iter()
                            .any(|p| p.uuid == uuid && p.name == name && p.wifi && !p.active)
                    {
                        return Err("O perfil mudou ou está ativo. Atualize a lista.".into());
                    }
                    cmd.args([
                        "modify", "uuid", &uuid, "remove", "802-1x", "remove", "wifi-sec",
                    ]);
                } else {
                    cmd.args([
                        "add",
                        "type",
                        if wifi { "wifi" } else { "ethernet" },
                        "ifname",
                        "*",
                        "con-name",
                        &name,
                        "connection.autoconnect",
                        "no",
                    ]);
                    if wifi {
                        cmd.args(["ssid", &name]);
                    }
                }
                if wifi {
                    if !matches!(security, "peap" | "ttls" | "tls") {
                        cmd.args(["wifi-sec.key-mgmt", security]);
                    }
                    if matches!(security, "peap" | "ttls" | "tls") {
                        let [identity, domain, ca, client, key] = enterprise;
                        if identity.trim().is_empty()
                            || identity.chars().any(char::is_control)
                            || !valid_domain(&domain)
                        {
                            return Err("Informe a identidade e o domínio completo do servidor de autenticação.".into());
                        }
                        cmd.args([
                            "wifi-sec.key-mgmt",
                            "wpa-eap",
                            "802-1x.eap",
                            security,
                            "802-1x.identity",
                            &identity,
                            "802-1x.domain-suffix-match",
                            &domain,
                        ]);
                        let cert = |path: &str| -> Result<(), String> {
                            if Path::new(path).is_absolute() && Path::new(path).is_file() {
                                Ok(())
                            } else {
                                Err("Informe o caminho absoluto de um certificado ou chave existente.".into())
                            }
                        };
                        if ca.is_empty() {
                            cmd.args(["802-1x.system-ca-certs", "yes"]);
                        } else {
                            cert(&ca)?;
                            cmd.args(["802-1x.ca-cert", &ca, "802-1x.system-ca-certs", "no"]);
                        }
                        if security == "tls" {
                            cert(&client)?;
                            cert(&key)?;
                            cmd.args([
                                "802-1x.client-cert",
                                &client,
                                "802-1x.private-key",
                                &key,
                                "802-1x.private-key-password-flags",
                                "2",
                            ]);
                        } else {
                            cmd.args([
                                "802-1x.password-flags",
                                "2",
                                "802-1x.phase2-auth",
                                if security == "peap" {
                                    "mschapv2"
                                } else {
                                    "pap"
                                },
                            ]);
                        }
                    } else if security != "owe" {
                        cmd.args(["wifi-sec.psk-flags", "2"]);
                    }
                    if matches!(security, "sae" | "owe") {
                        cmd.args(["wifi-sec.pmf", "required"]);
                    }
                }
            }
            Self::Delete { uuid, name } => {
                let active = Command::new("nmcli")
                    .args(["-t", "-f", "UUID", "connection", "show", "--active"])
                    .output()
                    .map_err(|e| e.to_string())?;
                if !active.status.success()
                    || String::from_utf8_lossy(&active.stdout)
                        .lines()
                        .any(|line| line == uuid)
                    || !read_nm_profiles()
                        .iter()
                        .any(|p| p.uuid == uuid && p.name == name && !p.active)
                {
                    return Err("Perfil ativo, alterado ou indisponível. Atualize a lista.".into());
                }
                cmd.args(["delete", "uuid", &uuid]);
            }
        }
        let out = cmd.output().map_err(|e| e.to_string())?;
        if !out.status.success() {
            return Err(String::from_utf8_lossy(&out.stderr).trim().to_owned());
        }
        Ok("Perfis atualizados".into())
    }
}

fn valid_domain(domain: &str) -> bool {
    domain.len() <= 253
        && domain.contains('.')
        && domain.split('.').all(|part| {
            (1..=63).contains(&part.len())
                && !part.starts_with('-')
                && !part.ends_with('-')
                && part.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
        })
}
#[test]
fn enterprise_domain_required() {
    assert!(valid_domain("radius.example.org"));
    for invalid in [
        "",
        "org",
        "*.org",
        "example..org",
        "-example.org",
        "example.org;test",
    ] {
        assert!(!valid_domain(invalid));
    }
}

pub fn redact_credentials(text: &str) -> String {
    text.lines()
        .map(|line| {
            let lower = line.to_ascii_lowercase();
            if lower.contains("psk")
                || lower.contains("password")
                || lower.contains("senha")
                || lower.contains("secret")
            {
                if let Some((k, _)) = line.split_once(':') {
                    return format!("{k}: [REDACTED]");
                }
                if let Some((k, _)) = line.split_once('=') {
                    return format!("{k}=[REDACTED]");
                }
                return "[REDACTED]".to_string();
            }
            line.to_string()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn logs_and_errors_never_leak_wifi_password() {
    let raw = "802-11-wireless-security.psk: SuperSecretPass123!\npassword=OutraSenha99\nssid: OkamiNet";
    let safe = redact_credentials(raw);
    assert!(!safe.contains("SuperSecretPass123!"));
    assert!(!safe.contains("OutraSenha99"));
    assert!(safe.contains("[REDACTED]"));
    assert!(safe.contains("ssid: OkamiNet"));
}
