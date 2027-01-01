use std::{path::PathBuf, process::Command, time::Duration};
use zbus::fdo;
pub fn local(uri: &str) -> Option<PathBuf> {
    let url = url::Url::parse(uri).ok()?;
    if url.scheme() != "file" {
        return None;
    }
    url.to_file_path().ok()
}
use std::{
    sync::{Arc, Mutex},
    time::Instant,
};
struct Files(Arc<Mutex<Instant>>);
impl Files {
    fn dispatch(
        &self,
        uris: Vec<String>,
        select: bool,
        inspect: bool,
        startup_id: &str,
    ) -> fdo::Result<()> {
        let mut last = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let result = show(uris, select, inspect, startup_id);
        *last = Instant::now();
        result
    }
}
fn apply_startup_token(cmd: &mut Command, startup_id: &str) {
    let token = startup_id.trim();
    if !token.is_empty() {
        cmd.env("XDG_ACTIVATION_TOKEN", token);
        cmd.env("DESKTOP_STARTUP_ID", token);
    }
}
fn show(uris: Vec<String>, select: bool, inspect: bool, startup_id: &str) -> fdo::Result<()> {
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
        if inspect {
            cmd.arg("--inspect");
        }
        if select {
            cmd.arg("--select").args(items);
        }
        apply_startup_token(&mut cmd, startup_id);
        cmd.spawn().map_err(|e| fdo::Error::Failed(e.to_string()))?;
    }
    Ok(())
}
#[zbus::interface(name = "org.freedesktop.FileManager1")]
impl Files {
    fn show_items(&self, uris: Vec<String>, startup_id: String) -> fdo::Result<()> {
        self.dispatch(uris, true, false, &startup_id)
    }
    fn show_folders(&self, uris: Vec<String>, startup_id: String) -> fdo::Result<()> {
        self.dispatch(uris, false, false, &startup_id)
    }
    fn show_item_properties(&self, uris: Vec<String>, startup_id: String) -> fdo::Result<()> {
        self.dispatch(uris, true, true, &startup_id)
    }
}
pub fn serve() -> zbus::Result<()> {
    serve_for(Duration::from_secs(30))
}
fn serve_for(timeout: Duration) -> zbus::Result<()> {
    let last = Arc::new(Mutex::new(Instant::now()));
    smol::block_on(async {
        let _connection = zbus::connection::Builder::session()?
            .name("org.freedesktop.FileManager1")?
            .serve_at("/org/freedesktop/FileManager1", Files(last.clone()))?
            .build()
            .await?;
        smol::Timer::after(timeout).await;
        loop {
            let remaining =
                timeout.saturating_sub(last.lock().unwrap_or_else(|e| e.into_inner()).elapsed());
            if remaining.is_zero() {
                return Ok(());
            }
            smol::Timer::after(remaining).await;
        }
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

#[test]
fn idle_renewal() {
    if std::env::var_os("OKAMI_TEST_BUS").is_some() {
        serve_for(Duration::from_millis(500)).unwrap();
        return;
    }
    let status=Command::new("dbus-run-session").args(["--","bash","-ec",r#"
 OKAMI_TEST_BUS=1 "$1" --exact file_manager::idle_renewal &
 pid=$!
 call(){ gdbus call --session --dest org.freedesktop.FileManager1 --object-path /org/freedesktop/FileManager1 --method org.freedesktop.FileManager1.$1 '[]' ''; }
 gdbus wait --session --timeout 5 org.freedesktop.FileManager1
 call ShowItems
 sleep .35
 call ShowFolders
 sleep .30
 kill -0 "$pid"
 sleep .35
 if kill -0 "$pid" 2>/dev/null;then kill "$pid";exit 1;fi
 wait "$pid"
 "#,"test"]).arg(std::env::current_exe().unwrap()).status().unwrap();
    assert!(status.success());
}
