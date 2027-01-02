use super::store;
use std::io;
use std::path::PathBuf;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicU64, Ordering},
};

#[derive(Clone, Default)]
pub(super) struct Writer {
    generation: Arc<AtomicU64>,
    gate: Arc<Mutex<()>>,
}

pub(super) struct Snapshot {
    pub path: PathBuf,
    pub content: Option<(String, String)>,
    pub cursor: usize,
}

impl Writer {
    pub fn advance(&self) -> u64 {
        self.generation.fetch_add(1, Ordering::SeqCst) + 1
    }

    pub fn current(&self, generation: u64) -> bool {
        self.generation.load(Ordering::SeqCst) == generation
    }

    pub fn save(&self, generation: u64, note: Snapshot) -> io::Result<()> {
        // Check after taking the gate so a queued save cannot undo a flush or deletion.
        let _guard = self.gate.lock().unwrap_or_else(|e| e.into_inner());
        if !self.current(generation) {
            return Ok(());
        }
        if let Some((name, body)) = note.content {
            store(&note.path, &body)?;
            store(&note.path.with_extension("name"), &name)?;
        }
        store(
            &note.path.with_extension("cursor"),
            &note.cursor.to_string(),
        )
    }
}

#[test]
fn delayed_save_cannot_restore_deleted_note() {
    let dir = std::env::temp_dir().join(format!("fumi-delay-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("note.md");
    let note = |body: &str| Snapshot {
        path: path.clone(),
        content: Some(("note".into(), body.into())),
        cursor: body.len(),
    };
    let writer = Writer::default();
    let old = writer.advance();
    writer.save(writer.advance(), note("atual")).unwrap();
    writer.save(old, note("antiga")).unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "atual");
    std::fs::remove_file(&path).unwrap();
    writer.save(old, note("antiga")).unwrap();
    assert!(!path.exists());
    std::fs::remove_dir_all(dir).unwrap();
}
