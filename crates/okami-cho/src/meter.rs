use std::{
    io::Read,
    process::{Child, Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicU32, Ordering},
    },
};

pub const STYLES: [&str; 6] = ["Barra", "Fios", "Blocos", "Batidas", "Batimentos", "Raios"];
pub fn path() -> std::path::PathBuf {
    okami_core::lua_config::config_dir().join("meter-style")
}
pub fn style() -> usize {
    let choice = std::fs::read_to_string(path()).unwrap_or_default();
    STYLES.iter().position(|s| *s == choice).unwrap_or(0)
}
pub fn height(mode: usize, n: usize) -> f32 {
    match mode {
        1 => 2.,
        3 => [4., 8., 13., 8.][n % 4],
        4 => [3., 3., 6., 15., 5., 9., 3., 3.][n % 8],
        5 => 3. + ((n * 7) % 13) as f32,
        _ => 10.,
    }
}
pub struct Meter {
    child: Child,
    peak: Arc<AtomicU32>,
    pub level: u32,
}
impl Meter {
    pub fn new(id: u32, sink: &str) -> Option<Self> {
        use std::os::unix::process::CommandExt;
        let mut command = Command::new("parec");
        // Only async-signal-safe calls between fork and exec.
        let parent = std::process::id();
        unsafe {
            command.pre_exec(move || {
                if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL) != 0 {
                    return Err(std::io::Error::last_os_error());
                }
                if libc::getppid() as u32 != parent {
                    libc::_exit(1)
                }
                Ok(())
            });
        }
        let mut child = command
            .args([
                "--raw",
                "--format=s16le",
                "--channels=1",
                "--rate=12000",
                "--latency-msec=50",
            ])
            .arg(format!("--device={sink}.monitor"))
            .arg(format!("--monitor-stream={id}"))
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let mut pipe = child.stdout.take()?;
        let peak = Arc::new(AtomicU32::new(0));
        let p = peak.clone();
        std::thread::spawn(move || {
            let mut buf = [0u8; 1200];
            while pipe.read_exact(&mut buf).is_ok() {
                let v = buf
                    .chunks_exact(2)
                    .map(|b| i16::from_le_bytes([b[0], b[1]]).unsigned_abs() as u32)
                    .max()
                    .unwrap_or(0);
                p.fetch_max(v, Ordering::Relaxed);
            }
        });
        Some(Self {
            child,
            peak,
            level: 0,
        })
    }
    pub fn tick(&mut self) -> bool {
        let old = self.level;
        self.level =
            (self.peak.swap(0, Ordering::Relaxed) * 100 / 32768).max(old.saturating_sub(7));
        old != self.level
    }
}
impl Drop for Meter {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
#[test]
fn styles_fit() {
    for m in 0..6 {
        for i in 0..40 {
            assert!((2.0..=16.0).contains(&height(m, i)));
        }
    }
}
