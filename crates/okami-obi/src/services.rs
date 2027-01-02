use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::thread;
use std::time::Duration;

use serde::Deserialize;

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct SuzuStatus {
    #[serde(default)]
    pub count: usize,
    #[serde(default)]
    pub active_toasts: usize,
    #[serde(default)]
    pub dnd: bool,
    #[serde(default)]
    pub center_open: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AudioState {
    pub outputs: usize,
    pub pct: u32,
    pub muted: bool,
    pub playing: bool,
}

impl Default for AudioState {
    fn default() -> Self {
        Self {
            outputs: 0,
            pct: 50,
            muted: false,
            playing: false,
        }
    }
}

pub fn try_spawn_detached(program: &str, args: &[&str]) -> bool {
    let mut cmd = Command::new(program);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if let Ok(mut child) = cmd.spawn() {
        thread::spawn(move || {
            let _ = child.wait();
        });
        true
    } else {
        false
    }
}

pub fn spawn_detached(program: &str, args: &[&str]) {
    let _ = try_spawn_detached(program, args);
}

fn clean_deleted_exe_path(path: &std::path::Path) -> PathBuf {
    let raw = path.to_string_lossy();
    if let Some(stripped) = raw.strip_suffix(" (deleted)") {
        PathBuf::from(stripped)
    } else {
        path.to_path_buf()
    }
}

/// Resolve o executável `okami` de forma resiliente mesmo quando o binário em disco
/// foi substituído durante uma atualização (quando `/proc/self/exe` ganha sufixo ` (deleted)`).
pub fn resolve_okami_exe() -> Option<String> {
    if let Ok(exe) = std::env::current_exe() {
        let candidate = clean_deleted_exe_path(&exe);
        if candidate.is_file() {
            return Some(candidate.to_string_lossy().into_owned());
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        for name in ["okami", "obi"] {
            let p = PathBuf::from(&home).join(".local/bin").join(name);
            if p.is_file() {
                return Some(p.to_string_lossy().into_owned());
            }
        }
    }
    Some("okami".into())
}

#[test]
fn clean_deleted_exe_path_strips_linux_deleted_suffix() {
    let stale = PathBuf::from("/home/user/.local/bin/okami (deleted)");
    assert_eq!(
        clean_deleted_exe_path(&stale),
        PathBuf::from("/home/user/.local/bin/okami")
    );
    let fresh = PathBuf::from("/home/user/.local/bin/okami");
    assert_eq!(clean_deleted_exe_path(&fresh), fresh);
}

pub fn read_audio_state() -> AudioState {
    let Ok(out) = Command::new("wpctl")
        .args(["get-volume", "@DEFAULT_AUDIO_SINK@"])
        .output()
    else {
        return AudioState::default();
    };
    let txt = String::from_utf8_lossy(&out.stdout);
    let muted = txt.contains("MUTED");
    let pct = txt
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse::<f32>().ok())
        .map(|v| (v * 100.0).round().max(0.0) as u32)
        .unwrap_or(0);
    let playing = !muted && pct > 0 && detect_audio_playing();
    AudioState {
        pct,
        muted,
        outputs: OUTPUTS.load(std::sync::atomic::Ordering::Relaxed),
        playing,
    }
}

fn parse_sink_inputs_playing(raw: &str) -> bool {
    for block in raw.split("Sink Input #").skip(1) {
        let mut corked = false;
        let mut muted = false;
        let mut is_event = false;
        for line in block.lines() {
            let t = line.trim();
            if t == "Corked: yes" {
                corked = true;
            } else if t == "Mute: yes" {
                muted = true;
            } else if t.contains("media.role = \"event\"") {
                is_event = true;
            }
        }
        if !corked && !muted && !is_event {
            return true;
        }
    }
    false
}

fn detect_audio_playing() -> bool {
    let Ok(out) = Command::new("pactl")
        .env("LC_ALL", "C")
        .args(["list", "sink-inputs"])
        .output()
    else {
        return false;
    };
    if !out.status.success() {
        return false;
    }
    parse_sink_inputs_playing(&String::from_utf8_lossy(&out.stdout))
}

#[test]
fn sink_inputs_parser_detects_active_music_and_ignores_corked_or_events() {
    let active = "Sink Input #12\n\tCorked: no\n\tMute: no\n\tProperties:\n\t\tmedia.role = \"music\"\n";
    assert!(parse_sink_inputs_playing(active));
    let paused = "Sink Input #12\n\tCorked: yes\n\tMute: no\n";
    assert!(!parse_sink_inputs_playing(paused));
    let sfx = "Sink Input #13\n\tCorked: no\n\tMute: no\n\tProperties:\n\t\tmedia.role = \"event\"\n";
    assert!(!parse_sink_inputs_playing(sfx));
}

pub fn adjust_volume(delta_up: bool) -> AudioState {
    let arg = if delta_up { "5%+" } else { "5%-" };
    let _ = Command::new("wpctl")
        .args(["set-volume", "-l", okami_core::volume_limit(), "@DEFAULT_AUDIO_SINK@", arg])
        .status();
    read_audio_state()
}

pub fn toggle_mute() -> AudioState {
    let _ = Command::new("wpctl")
        .args(["set-mute", "@DEFAULT_AUDIO_SINK@", "toggle"])
        .status();
    read_audio_state()
}

static OUTPUTS:std::sync::atomic::AtomicUsize=std::sync::atomic::AtomicUsize::new(0);
fn rows(kind:&str)->Option<Vec<(u32,String)>>{
    let out=Command::new("pactl").args(["list","short",kind]).output().ok()?;
    if !out.status.success(){return None}
    Some(String::from_utf8_lossy(&out.stdout).lines().filter_map(|row|{
        let mut f=row.split_whitespace();Some((f.next()?.parse().ok()?,f.next()?.to_owned()))
    }).collect())
}
fn routes()->Vec<(u32,String)>{rows("sink-inputs").unwrap_or_default()}
fn outputs()->Vec<(u32,String)>{
    let list=rows("sinks").unwrap_or_default();
    OUTPUTS.store(list.len(),std::sync::atomic::Ordering::Relaxed);
    list
}
fn disconnected(previous:&[(u32,String)],current:&[(u32,String)],streams:&[(u32,String)])->Vec<u32>{
    streams.iter().filter_map(|(id,sink)|{
        let key=sink.parse::<u32>().ok()?;
        (previous.iter().any(|p|p.0==key && !current.contains(p))).then_some(*id)
    }).collect()
}
#[test]
fn only_affected_streams(){
    let all=vec![(1,"headphones".into()),(2,"speakers".into())];
    assert_eq!(disconnected(&all,&all[1..],&[(3,"1".into()),(4,"2".into())]),vec![3]);
}
/// Listen to PipeWire/PulseAudio sink events via `pactl subscribe` (or fallback poll).
pub fn start_audio_watcher(on_audio: impl Fn(AudioState) + Send + 'static) {
    thread::spawn(move || {
        let mut devices=outputs();
        let mut streams=routes();
        let mut last = read_audio_state();
        on_audio(last.clone());

        loop {
            if let Ok(mut child) = Command::new("pactl")
                .env("LC_ALL","C").arg("subscribe")
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
            {
                if let Some(stdout) = child.stdout.take() {
                    let reader = BufReader::new(stdout);
                    for line in reader.lines().map_while(Result::ok) {
                        if line.contains(" on sink ") || line.contains(" on sink-input ") || line.contains(" on server ") {
                            let Some(now)=rows("sinks") else{continue};
                            let lost=disconnected(&devices,&now,&streams);
                            if devices.iter().any(|d|!now.contains(d)){
                                let automatic=okami_core::auto_route();
                                let mut muted=0;
                                if !automatic {
                                    for id in &lost{
                                        if Command::new("pactl").args(["set-sink-input-mute",&id.to_string(),"1"]).status().is_ok_and(|s|s.success()){muted+=1;}
                                    }
                                }
                                let msg=if automatic{"Troca automática habilitada.".into()}else{format!("{muted} reprodução(ões) silenciada(s). Confira o destino no Mixer.")};
                                spawn_detached("notify-send",&["-a","Obi","Saída de áudio desconectada",&msg]);
                            }
                            devices=now;
                            OUTPUTS.store(devices.len(),std::sync::atomic::Ordering::Relaxed);
                            if let Some(next)=rows("sink-inputs"){streams=next;}
                            let cur = read_audio_state();
                            if cur != last {
                                last = cur.clone();
                                on_audio(cur);
                            }
                        }
                    }
                }
                let _ = child.wait();
            }
            // Fallback lightweight poll if pactl is unavailable or restarts
            thread::sleep(Duration::from_millis(1200));
            let cur = read_audio_state();
            if cur != last {
                last = cur.clone();
                on_audio(cur);
            }
        }
    });
}

/// Real-time push subscription to `suzu --daemon` via Unix socket (auto-reconnects!).
pub fn start_suzu_watcher(on_status: impl Fn(SuzuStatus) + Send + 'static) {
    thread::spawn(move || {
        let rt = std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".into());
        let sock = PathBuf::from(rt).join("suzu.sock");

        loop {
            if let Ok(mut stream) = UnixStream::connect(&sock) {
                let _ = stream.write_all(b"{\"cmd\":\"subscribe_status\"}\n");
                let _ = stream.flush();
                let reader = BufReader::new(stream);
                for line in reader.lines().map_while(Result::ok) {
                    if let Ok(st) = serde_json::from_str::<SuzuStatus>(line.trim()) {
                        on_status(st);
                    }
                }
            }
            thread::sleep(Duration::from_secs(1));
        }
    });
}

/// Format local clock in Brazilian Portuguese: `󰥔 HH:MM · seg 28/12`
pub fn format_clock_pt_br() -> String {
    unsafe {
        let mut now: libc::time_t = 0;
        libc::time(&mut now);
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&now, &mut tm);
        let wday = match tm.tm_wday {
            0 => "dom",
            1 => "seg",
            2 => "ter",
            3 => "qua",
            4 => "qui",
            5 => "sex",
            6 => "sáb",
            _ => "---",
        };
        format!(
            "󰥔 {:02}:{:02} · {} {:02}/{:02}",
            tm.tm_hour,
            tm.tm_min,
            wday,
            tm.tm_mday,
            tm.tm_mon + 1
        )
    }
}
