//! Síntese orgânica em Rust puro de micro-efeito sonoro ("Washi") e reprodução
//! não-bloqueante via `pw-play` com cache em disco e cooldown.

use std::f32::consts::TAU;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

use crate::atomic::write_atomic;

const SAMPLE_RATE: u32 = 48_000;
const DURATION_MS: u32 = 96;
const NUM_SAMPLES: usize = (SAMPLE_RATE as usize * DURATION_MS as usize) / 1000;
const COOLDOWN_MS: u64 = 180;
const TARGET_PEAK: f32 = 0.22;
const MAX_PEAK: f32 = 0.25;

static MONOTONIC_ORIGIN: OnceLock<Instant> = OnceLock::new();
static LAST_PLAY_MS: AtomicU64 = AtomicU64::new(0);

/// Sintetiza em Rust puro o micro-efeito sonoro "Washi" (~96 ms, WAV PCM mono 48 kHz 16-bit):
/// ruído determinístico passa-banda com ataque rápido (3 ms), textura orgânica suave
/// e decaimento exponencial, limitado abaixo de 0.25 de pico (sem clipping).
pub fn synthesize_washi_wav() -> Vec<u8> {
    let dt = 1.0_f32 / SAMPLE_RATE as f32;
    let attack_s = 0.003_f32;
    let decay_tau = 0.024_f32;
    let total_s = NUM_SAMPLES as f32 * dt;
    let tail_fade_s = 0.006_f32;

    // Filtro passa-banda simples: passa-alta (~1250 Hz) + cascata passa-baixa (~4800 Hz).
    let rc_hp = 1.0_f32 / (TAU * 1250.0);
    let alpha_hp = rc_hp / (rc_hp + dt);
    let rc_lp = 1.0_f32 / (TAU * 4800.0);
    let alpha_lp = dt / (rc_lp + dt);

    let mut rng_state: u64 = 0x5741_5348_495F_3031; // "WASHI_01"
    let mut prev_x = 0.0_f32;
    let mut y_hp = 0.0_f32;
    let mut y_lp1 = 0.0_f32;
    let mut y_lp2 = 0.0_f32;

    let mut samples = Vec::with_capacity(NUM_SAMPLES);
    let mut peak = 0.0_f32;

    for i in 0..NUM_SAMPLES {
        let t = i as f32 * dt;

        // Ruído pseudoaleatório determinístico (xorshift64*) com distribuição triangular suave.
        let n1 = next_noise_f32(&mut rng_state);
        let n2 = next_noise_f32(&mut rng_state);
        let x = 0.5 * (n1 + n2);

        // Passa-banda simples.
        y_hp = alpha_hp * (y_hp + x - prev_x);
        prev_x = x;
        y_lp1 += alpha_lp * (y_hp - y_lp1);
        y_lp2 += alpha_lp * (y_lp1 - y_lp2);

        // Textura suave evocando fibras de papel washi deslizando.
        let texture = 0.84 + 0.10 * (TAU * 42.0 * t).sin() + 0.06 * (TAU * 115.0 * t + 0.7).sin();

        // Envelope: ataque rápido de 3 ms + decaimento exponencial + fade-out final sem clique.
        let env = if t < attack_s {
            let p = t / attack_s;
            0.5 - 0.5 * (std::f32::consts::PI * p).cos()
        } else {
            (-(t - attack_s) / decay_tau).exp()
        };
        let tail_env = if t > total_s - tail_fade_s {
            let remain = ((total_s - t) / tail_fade_s).clamp(0.0, 1.0);
            0.5 - 0.5 * (std::f32::consts::PI * remain).cos()
        } else {
            1.0
        };

        let val = y_lp2 * texture * env * tail_env;
        peak = peak.max(val.abs());
        samples.push(val);
    }

    let gain = if peak > 1e-6 {
        (TARGET_PEAK / peak).min(MAX_PEAK / peak)
    } else {
        0.0
    };

    encode_wav_pcm16_mono(&samples, gain)
}

fn next_noise_f32(state: &mut u64) -> f32 {
    let mut x = *state;
    x ^= x >> 12;
    x ^= x << 25;
    x ^= x >> 27;
    *state = x;
    let mixed = x.wrapping_mul(0x2545_F491_4F6C_DD1D);
    let unit = ((mixed >> 40) as u32) as f32 / ((1u32 << 24) as f32);
    unit * 2.0 - 1.0
}

fn encode_wav_pcm16_mono(samples: &[f32], gain: f32) -> Vec<u8> {
    let data_bytes = (samples.len() * 2) as u32;
    let riff_size = 36 + data_bytes;
    let byte_rate = SAMPLE_RATE * 2;
    let mut buf = Vec::with_capacity(44 + data_bytes as usize);

    buf.extend_from_slice(b"RIFF");
    buf.extend_from_slice(&riff_size.to_le_bytes());
    buf.extend_from_slice(b"WAVE");
    buf.extend_from_slice(b"fmt ");
    buf.extend_from_slice(&16u32.to_le_bytes()); // tamanho do subchunk PCM
    buf.extend_from_slice(&1u16.to_le_bytes()); // formato PCM linear
    buf.extend_from_slice(&1u16.to_le_bytes()); // 1 canal (mono)
    buf.extend_from_slice(&SAMPLE_RATE.to_le_bytes());
    buf.extend_from_slice(&byte_rate.to_le_bytes());
    buf.extend_from_slice(&2u16.to_le_bytes()); // block align (1 * 16 / 8)
    buf.extend_from_slice(&16u16.to_le_bytes()); // 16 bits por amostra
    buf.extend_from_slice(b"data");
    buf.extend_from_slice(&data_bytes.to_le_bytes());

    for &s in samples {
        let clamped = (s * gain).clamp(-MAX_PEAK, MAX_PEAK);
        let pcm = (clamped * f32::from(i16::MAX)).round() as i16;
        buf.extend_from_slice(&pcm.to_le_bytes());
    }

    buf
}

fn washi_cache_path() -> PathBuf {
    let base = std::env::var_os("XDG_CACHE_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            let home = std::env::var("HOME").unwrap_or_else(|_| "/".into());
            PathBuf::from(home).join(".cache")
        });
    base.join("okami/sounds/washi-v1.wav")
}

fn ensure_washi_cached(path: &Path) -> io::Result<()> {
    if path.is_file() {
        return Ok(());
    }
    let wav = synthesize_washi_wav();
    write_atomic(path, &wav)
}

fn now_monotonic_ms() -> u64 {
    let origin = MONOTONIC_ORIGIN.get_or_init(Instant::now);
    origin.elapsed().as_millis() as u64 + 1
}

fn acquire_cooldown(cooldown_ms: u64) -> bool {
    let now = now_monotonic_ms();
    let mut prev = LAST_PLAY_MS.load(Ordering::Relaxed);
    loop {
        if prev != 0 && now.saturating_sub(prev) < cooldown_ms {
            return false;
        }
        match LAST_PLAY_MS.compare_exchange_weak(prev, now, Ordering::AcqRel, Ordering::Relaxed) {
            Ok(_) => return true,
            Err(actual) => prev = actual,
        }
    }
}

/// Reproduz o micro-efeito sonoro "Washi" de forma assíncrona e não-bloqueante.
///
/// - Se `!force && !appearance::load_appearance().app_sound`, retorna imediatamente.
/// - Respeita cooldown de `180 ms` via `AtomicU64`.
/// - Garante cache atômico em `$XDG_CACHE_HOME/okami/sounds/washi-v1.wav`
///   (ou `~/.cache/okami/sounds/washi-v1.wav`).
/// - Dispara `pw-play --media-role=event --volume=0.35 <path>` em thread detached,
///   falhando silenciosamente caso `pw-play` não esteja disponível.
pub fn play_paper_sfx(force: bool) {
    if !force && !crate::appearance::load_appearance().app_sound {
        return;
    }
    if !acquire_cooldown(COOLDOWN_MS) {
        return;
    }

    let _ = std::thread::Builder::new()
        .name("okami-washi-sfx".into())
        .spawn(|| {
            let path = washi_cache_path();
            if ensure_washi_cached(&path).is_err() {
                return;
            }
            let _ = Command::new("pw-play")
                .args([
                    "--media-category=Playback",
                    "--media-role=event",
                    "--volume=0.35",
                ])
                .arg(&path)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn washi_wav_is_valid_pcm_and_non_clipping() {
        let wav = synthesize_washi_wav();
        assert!(wav.len() > 44, "WAV deve conter cabeçalho + amostras");

        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
        assert_eq!(&wav[12..16], b"fmt ");
        assert_eq!(&wav[36..40], b"data");

        let audio_format = u16::from_le_bytes([wav[20], wav[21]]);
        let channels = u16::from_le_bytes([wav[22], wav[23]]);
        let sample_rate = u32::from_le_bytes([wav[24], wav[25], wav[26], wav[27]]);
        let bits_per_sample = u16::from_le_bytes([wav[34], wav[35]]);
        let data_bytes = u32::from_le_bytes([wav[40], wav[41], wav[42], wav[43]]) as usize;

        assert_eq!(audio_format, 1);
        assert_eq!(channels, 1);
        assert_eq!(sample_rate, 48_000);
        assert_eq!(bits_per_sample, 16);
        assert_eq!(wav.len(), 44 + data_bytes);

        let sample_count = data_bytes / 2;
        let duration_ms = (sample_count as f64 / f64::from(sample_rate)) * 1000.0;
        assert!(
            (duration_ms - 96.0).abs() <= 1.0,
            "duração esperada ~96 ms, obtida {duration_ms:.2} ms"
        );

        let mut max_abs: i32 = 0;
        for chunk in wav[44..].chunks_exact(2) {
            let sample = i16::from_le_bytes([chunk[0], chunk[1]]);
            assert!(
                (-10_000..=10_000).contains(&sample),
                "amostra fora do limite seguro [-10000, 10000]: {sample}"
            );
            max_abs = max_abs.max(i32::from(sample).abs());
        }
        assert!(max_abs > 500, "sinal Washi não deve ser silencioso (max_abs={max_abs})");
    }
}
