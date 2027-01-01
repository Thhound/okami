use std::process::{Command, Stdio};

use crate::theme::ToolReport;

#[derive(Clone, Debug)]
pub struct AudioDevice {
    pub id: u32,
    pub name: String,
    pub description: String,
    pub volume_pct: u32,
    pub muted: bool,
    pub is_default: bool,
    pub state: String,
}

#[derive(Clone, Debug)]
pub struct AudioStream {
    pub id: u32,
    pub app_name: String,
    pub media_name: String,
    pub sink_id: u32,
    pub volume_pct: u32,
    pub muted: bool,
}

#[derive(Clone, Debug)]
pub struct AudioCard {
    pub id: u32,
    pub name: String,
    pub description: String,
    pub active_profile: String,
    pub profiles: Vec<(String, String)>, // (profile_key, human_desc)
}

#[derive(Clone, Debug, Default)]
pub struct AudioSnapshot {
    pub sinks: Vec<AudioDevice>,
    pub sources: Vec<AudioDevice>,
    pub streams: Vec<AudioStream>,
    pub cards: Vec<AudioCard>,
    pub sample_rate: String,
    pub quantum: String,
    pub min_quantum: String,
}

pub fn scan_mixer() -> AudioSnapshot {
    let (def_sink, def_source) = read_defaults();
    let sinks = parse_pactl_devices("sinks", &def_sink, false);
    let sources = parse_pactl_devices("sources", &def_source, true);
    let streams = parse_sink_inputs();
    AudioSnapshot {
        sinks,
        sources,
        streams,
        ..Default::default()
    }
}

pub fn scan_audio() -> AudioSnapshot {
    let mixer = scan_mixer();
    let cards = parse_cards();
    let (sample_rate, quantum, min_quantum) = read_pw_settings();

    AudioSnapshot {
        cards,
        sample_rate,
        quantum,
        min_quantum,
        ..mixer
    }
}

pub fn set_default_sink(name: &str) -> Result<(), String> {
    run_pactl(&["set-default-sink", name])
}

pub fn set_default_source(name: &str) -> Result<(), String> {
    run_pactl(&["set-default-source", name])
}

// The UI gates amplification behind explicit opt-in.
pub fn set_sink_volume(name: &str, pct: u32) -> Result<(), String> {
    let clamped = pct.min(200);
    run_pactl(&["set-sink-volume", name, &format!("{clamped}%")])
}

pub fn set_source_volume(name: &str, pct: u32) -> Result<(), String> {
    let clamped = pct.min(100);
    run_pactl(&["set-source-volume", name, &format!("{clamped}%")])
}

pub fn toggle_sink_mute(name: &str) -> Result<(), String> {
    run_pactl(&["set-sink-mute", name, "toggle"])
}

pub fn toggle_source_mute(name: &str) -> Result<(), String> {
    run_pactl(&["set-source-mute", name, "toggle"])
}

pub fn set_stream_volume(id: u32, pct: u32) -> Result<(), String> {
    let clamped = pct.min(200);
    run_pactl(&[
        "set-sink-input-volume",
        &id.to_string(),
        &format!("{clamped}%"),
    ])
}

pub fn toggle_stream_mute(id: u32) -> Result<(), String> {
    run_pactl(&["set-sink-input-mute", &id.to_string(), "toggle"])
}

pub fn move_stream_to_sink(stream_id: u32, sink_name: &str) -> Result<(), String> {
    run_pactl(&["move-sink-input", &stream_id.to_string(), sink_name])
}

pub fn set_card_profile(card_name: &str, profile: &str) -> Result<(), String> {
    run_pactl(&["set-card-profile", card_name, profile])
}

/// Safe validated PipeWire min-quantum preset (32 / 512 / 1024).
pub fn set_pipewire_min_quantum(val: u32) -> Result<String, String> {
    let safe = match val {
        32 | 256 | 512 | 1024 => val,
        _ => return Err("Valor de quantum fora dos presets seguros".into()),
    };
    let out = Command::new("pw-metadata")
        .args([
            "-n",
            "settings",
            "0",
            "clock.min-quantum",
            &safe.to_string(),
        ])
        .output()
        .map_err(|e| format!("Falha ao executar pw-metadata: {e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    Ok(format!("✓ PipeWire min-quantum ajustado para {safe}"))
}

pub fn restart_pipewire() -> Result<String, String> {
    let out = Command::new("systemctl")
        .args([
            "--user",
            "restart",
            "pipewire",
            "pipewire-pulse",
            "wireplumber",
        ])
        .output()
        .map_err(|e| format!("Falha ao reiniciar PipeWire: {e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    Ok("✓ PipeWire & WirePlumber reiniciados".into())
}

pub fn play_speaker_test(channel: u8) -> Result<String, String> {
    let ch = if channel == 2 { "2" } else { "1" };
    let side = if channel == 2 { "Direito" } else { "Esquerdo" };
    // Avoid overlapping tones if clicked repeatedly
    let _ = Command::new("pkill").args(["-x", "speaker-test"]).output();
    Command::new("speaker-test")
        .args(["-t", "sine", "-f", "440", "-c", "2", "-l", "1", "-s", ch])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("Falha ao testar alto-falante: {e}"))?;
    Ok(format!("󰕾 Testando canal {side} (440 Hz)"))
}

pub fn run_pipewire_diagnostics() -> ToolReport {
    let wp = Command::new("wpctl")
        .arg("status")
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default();
    let pw = Command::new("pw-metadata")
        .args(["-n", "settings"])
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default();

    let (rate, q, minq) = read_pw_settings();
    ToolReport {
        title: "Diagnóstico PipeWire & WirePlumber".into(),
        subtitle: "wpctl status + pw-metadata settings".into(),
        ok: !wp.is_empty(),
        summary_pills: vec![
            ("TAXA".into(), format!("{rate} Hz")),
            ("QUANTUM".into(), q),
            ("MIN-QUANTUM".into(), minq),
        ],
        output: format!(
            "{}\n\n--- pw-metadata settings ---\n{}",
            wp.trim(),
            pw.trim()
        ),
    }
}

fn run_pactl(args: &[&str]) -> Result<(), String> {
    let out = Command::new("pactl")
        .args(args)
        .output()
        .map_err(|e| format!("Falha ao executar pactl: {e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    Ok(())
}

fn read_defaults() -> (String, String) {
    let mut def_sink = String::new();
    let mut def_source = String::new();
    if let Ok(out) = Command::new("pactl")
        .env("LC_ALL", "C")
        .arg("info")
        .output()
    {
        for line in String::from_utf8_lossy(&out.stdout).lines() {
            if let Some(v) = line.strip_prefix("Default Sink:") {
                def_sink = v.trim().to_string();
            } else if let Some(v) = line.strip_prefix("Default Source:") {
                def_source = v.trim().to_string();
            }
        }
    }
    (def_sink, def_source)
}

fn parse_pactl_devices(kind: &str, default_name: &str, skip_monitors: bool) -> Vec<AudioDevice> {
    let Ok(out) = Command::new("pactl")
        .env("LC_ALL", "C")
        .args(["list", kind])
        .output()
    else {
        return Vec::new();
    };
    let raw = String::from_utf8_lossy(&out.stdout);
    let prefix = if kind == "sinks" {
        "Sink #"
    } else {
        "Source #"
    };
    let mut devs = Vec::new();

    for block in raw.split(prefix).skip(1) {
        let mut lines = block.lines();
        let id = lines
            .next()
            .and_then(|s| s.trim().parse::<u32>().ok())
            .unwrap_or(0);
        let mut name = String::new();
        let mut desc = String::new();
        let mut state = String::new();
        let mut muted = false;
        let mut vol = 0u32;

        for line in lines {
            let t = line.trim();
            if let Some(v) = t.strip_prefix("State:") {
                state = v.trim().to_string();
            } else if let Some(v) = t.strip_prefix("Name:") {
                name = v.trim().to_string();
            } else if let Some(v) = t.strip_prefix("Description:") {
                desc = v.trim().to_string();
            } else if let Some(v) = t.strip_prefix("Mute:") {
                muted = v.trim().eq_ignore_ascii_case("yes");
            } else if t.starts_with("Volume:") {
                if let Some(pct) = extract_first_percent(t) {
                    vol = pct;
                }
            }
        }
        if name.is_empty() || (skip_monitors && name.ends_with(".monitor")) {
            continue;
        }
        let is_default = name == default_name;
        devs.push(AudioDevice {
            id,
            name: name.clone(),
            description: if desc.is_empty() { name } else { desc },
            volume_pct: vol,
            muted,
            is_default,
            state,
        });
    }
    devs.sort_by(|a, b| {
        b.is_default
            .cmp(&a.is_default)
            .then_with(|| a.id.cmp(&b.id))
    });
    devs
}

fn parse_sink_inputs() -> Vec<AudioStream> {
    let Ok(out) = Command::new("pactl")
        .env("LC_ALL", "C")
        .args(["list", "sink-inputs"])
        .output()
    else {
        return Vec::new();
    };
    let raw = String::from_utf8_lossy(&out.stdout);
    streams_from_pactl(&raw)
}
fn streams_from_pactl(raw: &str) -> Vec<AudioStream> {
    let mut list = Vec::new();

    for block in raw.split("Sink Input #").skip(1) {
        let mut lines = block.lines();
        let id = lines
            .next()
            .and_then(|s| s.trim().parse::<u32>().ok())
            .unwrap_or(0);
        let mut sink_id = 0u32;
        let mut muted = false;
        let mut vol = 100u32;
        let mut app_name = String::new();
        let mut media_name = String::new();
        let mut binary = String::new();
        let mut node = String::new();

        for line in lines {
            let t = line.trim();
            if let Some(v) = t.strip_prefix("Sink:") {
                sink_id = v.trim().parse::<u32>().unwrap_or(0);
            } else if let Some(v) = t.strip_prefix("Mute:") {
                muted = v.trim().eq_ignore_ascii_case("yes");
            } else if t.starts_with("Volume:") {
                if let Some(pct) = extract_first_percent(t) {
                    vol = pct;
                }
            } else if let Some(v) = t.strip_prefix("application.name = ") {
                app_name = v.trim().trim_matches('"').to_string();
            } else if let Some(v) = t.strip_prefix("application.process.binary = ") {
                binary = v.trim_matches('"').to_owned();
            } else if let Some(v) = t.strip_prefix("node.name = ") {
                node = v.trim_matches('"').to_owned();
            } else if let Some(v) = t.strip_prefix("media.name = ") {
                media_name = v.trim().trim_matches('"').to_string();
            }
        }
        if app_name.is_empty() {
            app_name = [binary, node, media_name.clone()]
                .into_iter()
                .find(|s| !s.is_empty())
                .unwrap_or_else(|| format!("Fluxo #{id}"));
        }
        list.push(AudioStream {
            id,
            app_name,
            media_name,
            sink_id,
            volume_pct: vol,
            muted,
        });
    }
    list
}

fn parse_cards() -> Vec<AudioCard> {
    let Ok(out) = Command::new("pactl")
        .env("LC_ALL", "C")
        .args(["list", "cards"])
        .output()
    else {
        return Vec::new();
    };
    let raw = String::from_utf8_lossy(&out.stdout);
    let mut cards = Vec::new();

    for block in raw.split("Card #").skip(1) {
        let mut lines = block.lines();
        let id = lines
            .next()
            .and_then(|s| s.trim().parse::<u32>().ok())
            .unwrap_or(0);
        let mut name = String::new();
        let mut desc = String::new();
        let mut active_profile = String::new();
        let mut profiles: Vec<(String, String)> = Vec::new();
        let mut in_profiles = false;

        for line in lines {
            let t = line.trim();
            if let Some(v) = t.strip_prefix("Name:") {
                name = v.trim().to_string();
            } else if let Some(v) = t.strip_prefix("device.description = ") {
                desc = v.trim().trim_matches('"').to_string();
            } else if t == "Profiles:" {
                in_profiles = true;
                continue;
            } else if let Some(v) = t.strip_prefix("Active Profile:") {
                in_profiles = false;
                active_profile = v.trim().to_string();
            } else if t.starts_with("Ports:") {
                in_profiles = false;
            } else if in_profiles {
                if let Some((pkey, pdesc)) = t.split_once(": ") {
                    if !pdesc.contains("available: no") {
                        let clean_desc = pdesc
                            .split(" (sinks:")
                            .next()
                            .unwrap_or(pdesc)
                            .trim()
                            .to_string();
                        profiles.push((pkey.trim().to_string(), clean_desc));
                    }
                }
            }
        }
        if name.is_empty() {
            continue;
        }
        cards.push(AudioCard {
            id,
            name: name.clone(),
            description: if desc.is_empty() { name } else { desc },
            active_profile,
            profiles,
        });
    }
    cards
}

fn read_pw_settings() -> (String, String, String) {
    let mut rate = "48000".to_string();
    let mut quantum = "1024".to_string();
    let mut min_q = "32".to_string();
    if let Ok(out) = Command::new("pw-metadata")
        .args(["-n", "settings"])
        .output()
    {
        for line in String::from_utf8_lossy(&out.stdout).lines() {
            if line.contains("'clock.rate'") {
                if let Some(v) = extract_quoted_value(line) {
                    rate = v;
                }
            } else if line.contains("'clock.quantum'") {
                if let Some(v) = extract_quoted_value(line) {
                    quantum = v;
                }
            } else if line.contains("'clock.min-quantum'") {
                if let Some(v) = extract_quoted_value(line) {
                    min_q = v;
                }
            }
        }
    }
    (rate, quantum, min_q)
}

fn extract_quoted_value(line: &str) -> Option<String> {
    let idx = line.find("value:'")? + 7;
    let rest = &line[idx..];
    let end = rest.find('\'')?;
    Some(rest[..end].to_string())
}

fn extract_first_percent(line: &str) -> Option<u32> {
    let pct_idx = line.find('%')?;
    let before = &line[..pct_idx];
    let digits: String = before
        .chars()
        .rev()
        .take_while(|c| c.is_ascii_digit())
        .collect::<String>()
        .chars()
        .rev()
        .collect();
    digits.parse::<u32>().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extract_quoted_value_parses_pw_metadata() {
        let line = "update: id:0 key:'clock.force-quantum' value:'1024' type:''";
        assert_eq!(extract_quoted_value(line).as_deref(), Some("1024"));
        assert_eq!(extract_quoted_value("no value here"), None);
    }

    #[test]
    fn extract_first_percent_parses_pactl_volume_line() {
        let line =
            "\tVolume: front-left: 49152 /  75% / -7.50 dB,   front-right: 49152 /  75% / -7.50 dB";
        assert_eq!(extract_first_percent(line), Some(75));
        assert_eq!(extract_first_percent("Mute: no"), None);
    }
}

#[test]
fn mixer_keeps_independent_streams() {
    let streams = streams_from_pactl(
        "Sink Input #17\n node.name = \"Player\"\n Volume: mono: 32768 / 50% / -18 dB\nSink Input #31\n application.name = \"Player\"\n Mute: yes\n",
    );
    assert_eq!(streams.len(), 2);
    assert_eq!(
        (
            streams[0].id,
            streams[0].app_name.as_str(),
            streams[0].volume_pct
        ),
        (17, "Player", 50)
    );
    assert_eq!((streams[1].id, streams[1].muted), (31, true));
}
