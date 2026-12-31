use std::{path::PathBuf, process::Command, time::Duration};
use zbus::fdo;
pub fn local(uri: &str) -> Option<PathBuf> {
    let url = url::Url::parse(uri).ok()?;
    if url.scheme() != "file" {
        return None;
    }
    url.to_file_path().ok()
}
struct Files;
fn show(uris: Vec<String>, select: bool) -> fdo::Result<()> {
    let mut groups = std::collections::BTreeMap::<PathBuf, Vec<PathBuf>>::new();
    for uri in uris {
        let p =
            local(&uri).ok_or_else(|| fdo::Error::InvalidArgs("Apenas URLs file locais".into()))?;
        let dir = if select {
            p.parent().unwrap_or(&p).to_owned()
        } else {
            p.clone()
        };
        if !dir.is_dir() {
            return Err(fdo::Error::InvalidArgs("Pasta inexistente".into()));
        }
        groups.entry(dir).or_default().push(p);
    }
    for (dir, items) in groups {
        let exe = std::env::current_exe().map_err(|e| fdo::Error::Failed(e.to_string()))?;
        let mut cmd = Command::new(exe);
        cmd.arg("tana");
        cmd.arg(dir);
        if select {
            cmd.arg("--select").args(items);
        }
        cmd.spawn().map_err(|e| fdo::Error::Failed(e.to_string()))?;
    }
    Ok(())
}
#[zbus::interface(name = "org.freedesktop.FileManager1")]
impl Files {
    fn show_items(&self, uris: Vec<String>, _startup_id: String) -> fdo::Result<()> {
        show(uris, true)
    }
    fn show_folders(&self, uris: Vec<String>, _startup_id: String) -> fdo::Result<()> {
        show(uris, false)
    }
    fn show_item_properties(&self, _uris: Vec<String>, _startup_id: String) -> fdo::Result<()> {
        Err(fdo::Error::NotSupported(
            "Propriedades indisponíveis".into(),
        ))
    }
}
pub fn serve() -> zbus::Result<()> {
    smol::block_on(async {
        let _connection = zbus::connection::Builder::session()?
            .name("org.freedesktop.FileManager1")?
            .serve_at("/org/freedesktop/FileManager1", Files)?
            .build()
            .await?;
        smol::Timer::after(Duration::from_secs(30)).await;
        Ok(())
    })
}
#[test]
fn local_uris() {
    assert_eq!(
        local("file:///tmp/ol%C3%A1%20mundo").unwrap(),
        PathBuf::from("/tmp/olá mundo")
    );
    assert!(local("file://elsewhere/path").is_none());
    assert!(local("https://example.com").is_none());
}
