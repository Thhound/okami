use std::collections::HashMap;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::process::{Command, Stdio};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use zbus::object_server::SignalEmitter;
use zbus::zvariant::{OwnedValue, Structure, Value};
use zbus::{Connection, interface};

use crate::protocol::{
    CliResponse, ClientCommand, DaemonMessage, NotifAction, NotifItem, SuzuConfig, UiSnapshot,
    Urgency, cleanup_icon_file, extract_otp_code, history_path, now_unix_ms, resolve_icon_path,
    save_raw_image_hint, socket_path, strip_markup,
};

struct SharedDaemon {
    state: Mutex<DaemonState>,
    timer_cv: Condvar,
    dbus_tx: smol::channel::Sender<DbusOutSignal>,
}

enum DbusOutSignal {
    Closed { id: u32, reason: u32 },
    ActionInvoked { id: u32, action_key: String },
}

struct DaemonState {
    next_id: u32,
    toasts: Vec<NotifItem>,
    history: Vec<NotifItem>,
    center_open: bool,
    paused_id: Option<u32>,
    pause_started: Instant,
    ui_epoch: u64,
    config: SuzuConfig,
    ui_clients: Vec<UnixStream>,
    status_clients: Vec<UnixStream>,
    last_ui_spawn: Option<Instant>,
}

impl DaemonState {
    fn load() -> Self {
        let config = SuzuConfig::load();
        let history: Vec<NotifItem> = fs::read_to_string(history_path())
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default();
        let max_id = history.iter().map(|n| n.id).max().unwrap_or(0);
        Self {
            next_id: max_id.saturating_add(1).max(1),
            toasts: Vec::new(),
            history,
            center_open: false,
            paused_id: None,
            pause_started: Instant::now(),
            ui_epoch: 0,
            config,
            ui_clients: Vec::new(),
            status_clients: Vec::new(),
            last_ui_spawn: None,
        }
    }

    fn save_history(&self) {
        let p = history_path();
        if let Some(parent) = p.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string(&self.history) {
            let _ = fs::write(p, json);
        }
    }

    fn snapshot(&self) -> UiSnapshot {
        UiSnapshot {
            toasts: self.toasts.clone(),
            history: self.history.clone(),
            center_open: self.center_open,
            dnd: self.config.dnd,
            timers_paused: self.paused_id.is_some(),
            timeout_normal_ms: self.config.timeout_normal_ms,
            now_unix_ms: now_unix_ms(),
        }
    }

    fn status_response(&self, msg: &str) -> CliResponse {
        CliResponse {
            ok: true,
            message: msg.into(),
            count: self.history.len(),
            active_toasts: self.toasts.len(),
            dnd: self.config.dnd,
            center_open: self.center_open,
            timeout_normal_ms: self.config.timeout_normal_ms,
        }
    }

    fn broadcast_status(&mut self) {
        if self.status_clients.is_empty() {
            return;
        }
        let resp = self.status_response("update");
        let Ok(mut line) = serde_json::to_string(&resp) else {
            return;
        };
        line.push('\n');
        let bytes = line.as_bytes();
        self.status_clients.retain_mut(|stream| {
            let _ = stream.set_write_timeout(Some(Duration::from_millis(120)));
            stream.write_all(bytes).is_ok() && stream.flush().is_ok()
        });
    }

    fn broadcast_msg(&mut self, msg: &DaemonMessage) {
        let Ok(mut line) = serde_json::to_string(msg) else {
            return;
        };
        line.push('\n');
        let bytes = line.as_bytes();
        self.ui_clients.retain_mut(|stream| {
            let _ = stream.set_write_timeout(Some(Duration::from_millis(120)));
            stream.write_all(bytes).is_ok() && stream.flush().is_ok()
        });
    }

    fn sync_ui(&mut self) {
        self.broadcast_status();
        let need_ui = self.center_open || !self.toasts.is_empty();
        if !need_ui {
            self.last_ui_spawn = None;
            self.ui_epoch = self.ui_epoch.wrapping_add(1);
            if !self.ui_clients.is_empty() {
                self.broadcast_msg(&DaemonMessage::ShutdownUi);
                self.ui_clients.clear();
            }
            return;
        }

        let snap = DaemonMessage::Snapshot(self.snapshot());
        self.broadcast_msg(&snap);

        if self.ui_clients.is_empty() {
            let can_spawn = self
                .last_ui_spawn
                .map(|t| t.elapsed() >= Duration::from_millis(280))
                .unwrap_or(true);
            if can_spawn {
                self.last_ui_spawn = Some(Instant::now());
                spawn_ui_process();
            }
        }
    }

    fn allocate_id(&mut self, replaces_id: u32) -> u32 {
        if replaces_id > 0 {
            return replaces_id;
        }
        let id = self.next_id;
        self.next_id = self.next_id.wrapping_add(1).max(1);
        id
    }

    fn remove_if_unused_icon(&self, icon: &Option<String>) {
        let Some(path) = icon else {
            return;
        };
        let still_used = self
            .toasts
            .iter()
            .chain(self.history.iter())
            .any(|n| n.icon_path.as_deref() == Some(path.as_str()));
        if !still_used {
            cleanup_icon_file(icon);
        }
    }
}

fn overflow_toast(items: &[NotifItem]) -> Option<usize> {
    let app = &items.first()?.app_name;
    let local = items.iter().filter(|n| &n.app_name == app).count() > 8;
    if !local && items.len() <= 32 {
        return None;
    }
    let eligible = |n: &NotifItem| !local || &n.app_name == app;
    items.iter().rposition(|n| eligible(n) && n.urgency != Urgency::Critical)
        .or_else(|| items.iter().rposition(eligible))
}

fn spawn_ui_process() {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    // An atomic update can unlink the daemon binary while it is still running.
    let mut cmd = Command::new("/proc/self/exe");
    use std::os::unix::process::CommandExt;
    cmd.arg0(exe.to_string_lossy().trim_end_matches(" (deleted)"));
    let is_standalone_suzu = exe
        .file_name()
        .map(|n| n.to_string_lossy().eq_ignore_ascii_case("suzu"))
        .unwrap_or(false);
    if !is_standalone_suzu {
        cmd.arg("suzu");
    }
    cmd.arg("--ui")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());

    // Ensure Wayland display is populated even if systemd unit started early
    if std::env::var("WAYLAND_DISPLAY").is_err() {
        let rt = std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| {
            let uid = unsafe { libc::geteuid() };
            format!("/run/user/{uid}")
        });
        if let Ok(rd) = fs::read_dir(&rt) {
            for entry in rd.flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                if name.starts_with("wayland-") && !name.ends_with(".lock") {
                    cmd.env("XDG_RUNTIME_DIR", &rt);
                    cmd.env("WAYLAND_DISPLAY", name);
                    break;
                }
            }
        }
    }

    if let Ok(mut child) = cmd.spawn() {
        thread::spawn(move || {
            let _ = child.wait();
        });
    }
}

struct NotificationServer {
    shared: Arc<SharedDaemon>,
}

fn hint_u8(hints: &HashMap<String, OwnedValue>, key: &str) -> Option<u8> {
    let val = hints.get(key)?;
    match &**val {
        Value::U8(v) => Some(*v),
        Value::I32(v) => (*v).try_into().ok(),
        Value::U32(v) => (*v).try_into().ok(),
        Value::I64(v) => (*v).try_into().ok(),
        Value::U64(v) => (*v).try_into().ok(),
        _ => None,
    }
}

fn hint_bool(hints: &HashMap<String, OwnedValue>, key: &str) -> bool {
    let Some(val) = hints.get(key) else {
        return false;
    };
    match &**val {
        Value::Bool(b) => *b,
        Value::U8(v) => *v != 0,
        Value::I32(v) => *v != 0,
        _ => false,
    }
}

fn hint_str(hints: &HashMap<String, OwnedValue>, key: &str) -> Option<String> {
    let val = hints.get(key)?;
    match &**val {
        Value::Str(s) => Some(s.as_str().to_string()),
        _ => None,
    }
}

fn parse_image_data_hint(notif_id: u32, hints: &HashMap<String, OwnedValue>) -> Option<String> {
    let raw = hints.get("image-data").or_else(|| hints.get("icon_data"))?;
    let Value::Structure(s) = &**raw else {
        return None;
    };
    extract_image_struct(notif_id, s)
}

fn extract_image_struct(notif_id: u32, s: &Structure<'_>) -> Option<String> {
    let fields = s.fields();
    if fields.len() < 7 {
        return None;
    }
    let width = match &fields[0] {
        Value::I32(v) => *v,
        _ => return None,
    };
    let height = match &fields[1] {
        Value::I32(v) => *v,
        _ => return None,
    };
    let rowstride = match &fields[2] {
        Value::I32(v) => *v,
        _ => return None,
    };
    let has_alpha = match &fields[3] {
        Value::Bool(v) => *v,
        _ => return None,
    };
    let bits_per_sample = match &fields[4] {
        Value::I32(v) => *v,
        _ => return None,
    };
    let channels = match &fields[5] {
        Value::I32(v) => *v,
        _ => return None,
    };
    let bytes: Vec<u8> = match &fields[6] {
        Value::Array(arr) => {
            if !crate::protocol::valid_hint(width,height,rowstride,has_alpha,bits_per_sample,channels,arr.len()) {
                return None;
            }
            let mut buf = Vec::with_capacity(arr.len());
            for item in arr.iter() {
                if let Value::U8(b) = item {
                    buf.push(*b);
                }
            }
            buf
        }
        _ => return None,
    };

    save_raw_image_hint(
        notif_id,
        width,
        height,
        rowstride,
        has_alpha,
        bits_per_sample,
        channels,
        &bytes,
    )
}

#[interface(name = "org.freedesktop.Notifications")]
impl NotificationServer {
    fn get_capabilities(&self) -> Vec<String> {
        vec![
            "actions".into(),
            "body".into(),
            "body-markup".into(),
            "icon-static".into(),
            "persistence".into(),
            "action-icons".into(),
        ]
    }

    fn get_server_information(&self) -> (String, String, String, String) {
        (
            "suzu".into(),
            "okami-suite".into(),
            env!("CARGO_PKG_VERSION").into(),
            "1.2".into(),
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn notify(
        &self,
        app_name: String,
        replaces_id: u32,
        app_icon: String,
        summary: String,
        body: String,
        actions: Vec<String>,
        hints: HashMap<String, OwnedValue>,
        expire_timeout: i32,
    ) -> u32 {
        let urgency = hint_u8(&hints, "urgency")
            .map(Urgency::from_u8)
            .unwrap_or(Urgency::Normal);
        let transient = hint_bool(&hints, "transient");
        let resident = hint_bool(&hints, "resident");
        let progress = hint_u8(&hints, "value").map(|v| v.min(100));
        let sync_tag = hint_str(&hints, "x-canonical-private-synchronous")
            .or_else(|| hint_str(&hints, "synchronous"));
        let desktop_entry = hint_str(&hints, "desktop-entry");
        let hint_img_path = hint_str(&hints, "image-path").or_else(|| hint_str(&hints, "image_path"));

        let parsed_actions: Vec<NotifAction> = actions
            .chunks_exact(2)
            .filter_map(|pair| {
                let key = pair[0].trim();
                let label = pair[1].trim();
                if key.is_empty() {
                    return None;
                }
                let clean_label = if label.is_empty() {
                    if key == "default" {
                        "Abrir".to_string()
                    } else {
                        key.to_string()
                    }
                } else {
                    strip_markup(label)
                };
                Some(NotifAction {
                    key: key.to_string(),
                    label: clean_label,
                })
            })
            .collect();

        let clean_summary = strip_markup(&summary);
        let clean_body = strip_markup(&body);
        let display_app = if !app_name.trim().is_empty() {
            app_name.trim().to_string()
        } else if let Some(de) = &desktop_entry {
            de.clone()
        } else {
            "Sistema".into()
        };

        let otp_code = extract_otp_code(&clean_summary, &clean_body);

        let mut st = self.shared.state.lock().unwrap_or_else(|e| e.into_inner());

        // Support synchronous replacement tag (e.g. brightness/network/volume notifications)
        let effective_replace = if replaces_id > 0 {
            replaces_id
        } else if let Some(ref tag) = sync_tag {
            st.toasts
                .iter()
                .find(|n| n.sync_tag.as_deref() == Some(tag.as_str()))
                .map(|n| n.id)
                .unwrap_or(0)
        } else {
            0
        };

        let id = st.allocate_id(effective_replace);

        // Priority for icon: raw image-data -> image-path -> app_icon -> desktop-entry
        let icon_path = parse_image_data_hint(id, &hints)
            .or_else(|| hint_img_path.as_deref().and_then(resolve_icon_path))
            .or_else(|| resolve_icon_path(&app_icon))
            .or_else(|| desktop_entry.as_deref().and_then(resolve_icon_path));

        let timeout_ms: u64 = if st.config.timeout_normal_ms == 0 {
            0
        } else {
            match urgency {
                Urgency::Low => st.config.timeout_low_ms,
                Urgency::Normal => {
                    if expire_timeout > 0 {
                        (expire_timeout as u64).clamp(1500, st.config.timeout_normal_ms.max(4000))
                    } else {
                        st.config.timeout_normal_ms
                    }
                }
                Urgency::Critical => (st.config.timeout_normal_ms * 2).clamp(4000, 10_000),
            }
        };

        let item = NotifItem {
            id,
            app_name: display_app,
            summary: if clean_summary.is_empty() {
                "Notificação".into()
            } else {
                clean_summary
            },
            body: clean_body,
            icon_path,
            urgency,
            actions: parsed_actions,
            progress,
            otp_code,
            created_unix_ms: now_unix_ms(),
            timeout_ms,
            remaining_ms: timeout_ms,
            transient,
            resident,
            sync_tag,
        };

        // Update history unless transient
        if !item.transient {
            if let Some(pos) = st.history.iter().position(|n| n.id == id) {
                st.history.remove(pos);
            }
            st.history.insert(0, item.clone());
            let max_hist = st.config.max_history;
            while st.history.len() > max_hist {
                if let Some(evicted) = st.history.pop() {
                    st.remove_if_unused_icon(&evicted.icon_path);
                }
            }
            st.save_history();
        }

        // Show floating toast unless DND is active (Critical notifications still break through DND)
        let should_show_toast = (!st.config.dnd || item.urgency == Urgency::Critical) && !st.center_open;
        if should_show_toast {
            if let Some(pos) = st.toasts.iter().position(|n| n.id == id) {
                st.toasts.remove(pos);
            }
            st.toasts.insert(0, item);
            // Bound even persistent toasts. Prefer evicting older non-critical alerts.
            if let Some(index) = overflow_toast(&st.toasts) {
                let old = st.toasts.remove(index);
                if st.paused_id == Some(old.id) {
                    st.paused_id = None;
                }
                st.remove_if_unused_icon(&old.icon_path);
                let _ = self.shared.dbus_tx.try_send(DbusOutSignal::Closed {
                    id: old.id, reason: 1,
                });
            }
            st.sync_ui();
            self.shared.timer_cv.notify_all();
        } else if st.center_open {
            st.sync_ui();
        } else {
            st.broadcast_status();
        }

        id
    }

    fn close_notification(&self, id: u32) {
        let mut st = self.shared.state.lock().unwrap_or_else(|e| e.into_inner());
        let mut removed_icon = None;
        if let Some(pos) = st.toasts.iter().position(|n| n.id == id) {
            removed_icon = st.toasts.remove(pos).icon_path;
        }
        if let Some(pos) = st.history.iter().position(|n| n.id == id) {
            let old = st.history.remove(pos);
            if removed_icon.is_none() {
                removed_icon = old.icon_path;
            }
            st.save_history();
        }
        st.remove_if_unused_icon(&removed_icon);
        st.sync_ui();
        drop(st);
        let _ = self
            .shared
            .dbus_tx
            .try_send(DbusOutSignal::Closed { id, reason: 3 });
    }

    #[zbus(signal)]
    async fn notification_closed(
        emitter: &SignalEmitter<'_>,
        id: u32,
        reason: u32,
    ) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn action_invoked(
        emitter: &SignalEmitter<'_>,
        id: u32,
        action_key: &str,
    ) -> zbus::Result<()>;
}

fn handle_command(shared: &Arc<SharedDaemon>, cmd: ClientCommand, stream: &UnixStream) -> Option<CliResponse> {
    let mut st = shared.state.lock().unwrap_or_else(|e| e.into_inner());
    match cmd {
        ClientCommand::Subscribe => {
            if let Ok(mut clone) = stream.try_clone() {
                let snap = DaemonMessage::Snapshot(st.snapshot());
                if let Ok(mut line) = serde_json::to_string(&snap) {
                    line.push('\n');
                    let _ = clone.write_all(line.as_bytes());
                    let _ = clone.flush();
                }
                st.ui_clients.push(clone);
            }
            return None;
        }
        ClientCommand::SubscribeStatus => {
            if let Ok(mut clone) = stream.try_clone() {
                let resp = st.status_response("subscribed");
                if let Ok(mut line) = serde_json::to_string(&resp) {
                    line.push('\n');
                    let _ = clone.write_all(line.as_bytes());
                    let _ = clone.flush();
                }
                st.status_clients.push(clone);
            }
            return None;
        }
        ClientCommand::ToggleCenter => {
            st.center_open = !st.center_open;
            if st.center_open {
                st.toasts.clear();
                st.paused_id = None;
            }
            st.sync_ui();
            return Some(st.status_response(if st.center_open { "opened" } else { "closed" }));
        }
        ClientCommand::OpenCenter => {
            st.center_open = true;
            st.toasts.clear();
            st.paused_id = None;
            st.sync_ui();
            return Some(st.status_response("opened"));
        }
        ClientCommand::CloseCenter => {
            st.center_open = false;
            st.sync_ui();
            return Some(st.status_response("closed"));
        }
        ClientCommand::ToggleDnd => {
            st.config.dnd = !st.config.dnd;
            st.config.save();
            if st.config.dnd {
                st.toasts.retain(|n| n.urgency == Urgency::Critical);
            }
            st.sync_ui();
            return Some(st.status_response(if st.config.dnd { "dnd_on" } else { "dnd_off" }));
        }
        ClientCommand::SetDnd { enabled } => {
            st.config.dnd = enabled;
            st.config.save();
            if enabled {
                st.toasts.retain(|n| n.urgency == Urgency::Critical);
            }
            st.sync_ui();
            return Some(st.status_response(if enabled { "dnd_on" } else { "dnd_off" }));
        }
        ClientCommand::SetTimeout { normal_ms } => {
            let clamped = if normal_ms == 0 {
                0
            } else {
                normal_ms.clamp(1500, 30_000)
            };
            st.config.timeout_normal_ms = clamped;
            st.config.timeout_low_ms = if clamped == 0 {
                0
            } else {
                (clamped * 3 / 4).max(1500)
            };
            let low = st.config.timeout_low_ms;
            for toast in &mut st.toasts {
                toast.timeout_ms = match toast.urgency {
                    Urgency::Low => low,
                    Urgency::Critical if clamped > 0 => (clamped * 2).clamp(4000,10000),
                    _ => clamped,
                };
                toast.remaining_ms = toast.timeout_ms;
            }
            st.paused_id = None;
            shared.timer_cv.notify_all();
            st.config.save();
            st.sync_ui();
            return Some(st.status_response("timeout_updated"));
        }
        ClientCommand::DismissToast { id } => {
            let mut removed = false;
            if let Some(pos) = st.toasts.iter().position(|n| n.id == id) {
                let item = st.toasts.remove(pos);
                removed = true;
                st.remove_if_unused_icon(&item.icon_path);
            }
            if st.toasts.is_empty() {
                st.paused_id = None;
            }
            st.sync_ui();
            drop(st);
            if removed {
                let _ = shared
                    .dbus_tx
                    .try_send(DbusOutSignal::Closed { id, reason: 2 });
            }
            return None;
        }
        ClientCommand::DismissAllToasts => {
            let ids: Vec<u32> = st.toasts.iter().map(|n| n.id).collect();
            let old = std::mem::take(&mut st.toasts);
            for item in old {
                st.remove_if_unused_icon(&item.icon_path);
            }
            st.paused_id = None;
            st.sync_ui();
            let resp = st.status_response("dismissed");
            drop(st);
            for id in ids {
                let _ = shared
                    .dbus_tx
                    .try_send(DbusOutSignal::Closed { id, reason: 2 });
            }
            return Some(resp);
        }
        ClientCommand::RemoveHistory { id } => {
            if let Some(pos) = st.history.iter().position(|n| n.id == id) {
                let old = st.history.remove(pos);
                st.remove_if_unused_icon(&old.icon_path);
                st.save_history();
            }
            st.sync_ui();
            return None;
        }
        ClientCommand::ClearHistory => {
            let old = std::mem::take(&mut st.history);
            for item in old {
                st.remove_if_unused_icon(&item.icon_path);
            }
            st.save_history();
            st.sync_ui();
            return Some(st.status_response("cleared"));
        }
        ClientCommand::InvokeAction { id, key } => {
            let resident = st
                .toasts
                .iter()
                .chain(st.history.iter())
                .find(|n| n.id == id)
                .map(|n| n.resident)
                .unwrap_or(false);
            if !resident {
                if let Some(pos) = st.toasts.iter().position(|n| n.id == id) {
                    st.toasts.remove(pos);
                }
                if st.toasts.is_empty() {
                    st.paused_id = None;
                }
                st.sync_ui();
            }
            drop(st);
            let _ = shared
                .dbus_tx
                .try_send(DbusOutSignal::ActionInvoked { id, action_key: key });
            if !resident {
                let _ = shared
                    .dbus_tx
                    .try_send(DbusOutSignal::Closed { id, reason: 2 });
            }
            return None;
        }
        ClientCommand::PauseTimers { id } => {
            let id=id.filter(|id|st.toasts.iter().any(|n|n.id==*id));
            if st.paused_id!=id {
                st.paused_id=id;
                st.pause_started=Instant::now();
                let snap = DaemonMessage::Snapshot(st.snapshot());
                st.broadcast_msg(&snap);
                shared.timer_cv.notify_all();
            }
            return None;
        }
        ClientCommand::Status | ClientCommand::Count => {
            return Some(st.status_response("ok"));
        }
    }
}

fn run_socket_server(shared: Arc<SharedDaemon>) {
    let sock = socket_path();
    let _ = fs::remove_file(&sock);
    let listener = match UnixListener::bind(&sock) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("suzu: falha ao abrir socket {}: {e}", sock.display());
            return;
        }
    };

    for conn in listener.incoming().flatten() {
        let shared = shared.clone();
        thread::spawn(move || {
            let Ok(reader_stream) = conn.try_clone() else {
                return;
            };
            let reader = BufReader::new(reader_stream);
            let mut writer = conn;
            let mut subscribed_epoch = None;
            let mut is_persistent = false;

            for line in reader.lines().map_while(Result::ok) {
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    continue;
                }
                let Ok(cmd) = serde_json::from_str::<ClientCommand>(trimmed) else {
                    continue;
                };
                if matches!(cmd, ClientCommand::Subscribe) {
                    subscribed_epoch = Some(shared.state.lock().unwrap_or_else(|e| e.into_inner()).ui_epoch);
                    is_persistent = true;
                } else if matches!(cmd, ClientCommand::SubscribeStatus) {
                    is_persistent = true;
                }
                if let Some(resp) = handle_command(&shared, cmd, &writer) {
                    if let Ok(mut out) = serde_json::to_string(&resp) {
                        out.push('\n');
                        let _ = writer.write_all(out.as_bytes());
                        let _ = writer.flush();
                    }
                    if !is_persistent {
                        break;
                    }
                }
            }

            if let Some(epoch) = subscribed_epoch {
                let mut st = shared.state.lock().unwrap_or_else(|e| e.into_inner());
                // A retired window can disconnect after a new one was requested.
                if epoch != st.ui_epoch { return; }
                // Prune dead UI sockets; if none left, ensure center_open & timers_paused reset cleanly
                let ping = DaemonMessage::Snapshot(st.snapshot());
                st.broadcast_msg(&ping);
                if st.ui_clients.is_empty() {
                    st.center_open = false;
                    st.paused_id = None;
                    st.broadcast_status();
                    shared.timer_cv.notify_all();
                }
            }
        });
    }
}

fn run_timer_thread(shared: Arc<SharedDaemon>) {
    const TICK_MS: u64 = 100;
    loop {
        let mut st = shared.state.lock().unwrap_or_else(|e| e.into_inner());
        // Zero CPU wakeups when idle!
        while !st.toasts.iter().any(|n| n.timeout_ms > 0)
        {
            st = shared.timer_cv.wait(st).unwrap();
        }
        drop(st);

        let tick_started = Instant::now();
        thread::sleep(Duration::from_millis(TICK_MS));

        let mut st = shared.state.lock().unwrap_or_else(|e| e.into_inner());
        if st.toasts.is_empty() {
            continue;
        }

        let mut expired: Vec<u32> = Vec::new();
        let elapsed = tick_started.elapsed().as_millis() as u64;
        // A lost pointer-leave must never turn a timed toast into a permanent one.
        if st.paused_id.is_some() && st.pause_started.elapsed() >= Duration::from_secs(2) {
            st.paused_id = None;
        }
        let paused=st.paused_id;
        let mut any_ticked = false;
        for item in &mut st.toasts {
            if item.timeout_ms > 0 && Some(item.id)!=paused {
                any_ticked = true;
                item.remaining_ms = item.remaining_ms.saturating_sub(elapsed);
                if item.remaining_ms == 0 {
                    expired.push(item.id);
                }
            }
        }

        if !expired.is_empty() {
            let mut removed_items = Vec::new();
            st.toasts.retain(|n| {
                if expired.contains(&n.id) {
                    removed_items.push(n.clone());
                    false
                } else {
                    true
                }
            });
            for item in removed_items {
                st.remove_if_unused_icon(&item.icon_path);
            }
            if st.toasts.is_empty() {
                st.paused_id = None;
            }
            st.sync_ui();
        } else if any_ticked {
            let snap = DaemonMessage::Snapshot(st.snapshot());
            st.broadcast_msg(&snap);
        }

        drop(st);
        for id in expired {
            let _ = shared
                .dbus_tx
                .try_send(DbusOutSignal::Closed { id, reason: 1 });
        }
    }
}

pub fn run_daemon() -> Result<(), Box<dyn std::error::Error>> {
    // Clean any stale icon files from previous boot
    let icons = crate::protocol::icons_dir();
    if icons.exists() {
        let _ = fs::remove_dir_all(&icons);
    }
    let _ = fs::create_dir_all(&icons);

    let (dbus_tx, dbus_rx) = smol::channel::unbounded::<DbusOutSignal>();
    let shared = Arc::new(SharedDaemon {
        state: Mutex::new(DaemonState::load()),
        timer_cv: Condvar::new(),
        dbus_tx,
    });

    // Spawn Unix IPC server
    {
        let s = shared.clone();
        thread::spawn(move || run_socket_server(s));
    }

    // Spawn idle-zero timer thread
    {
        let s = shared.clone();
        thread::spawn(move || run_timer_thread(s));
    }

    // Run lightweight async D-Bus service on smol (no GPUI/Vulkan/Wayland!)
    smol::block_on(async move {
        let server = NotificationServer {
            shared: shared.clone(),
        };
        let conn: Connection = zbus::connection::Builder::session()?
            .name("org.freedesktop.Notifications")?
            .serve_at("/org/freedesktop/Notifications", server)?
            .build()
            .await?;

        let iface_ref = conn
            .object_server()
            .interface::<_, NotificationServer>("/org/freedesktop/Notifications")
            .await?;

        let events = NotificationServer { shared: shared.clone() };
        thread::Builder::new().name("suzu-events".into()).spawn(move || {
            crate::events::watch(|title, body| {
                events.notify("Sistema".into(), 0, String::new(), title, body,
                    Vec::new(), HashMap::new(), -1);
            });
        })?;
        while let Ok(sig) = dbus_rx.recv().await {
            let emitter = iface_ref.signal_emitter();
            match sig {
                DbusOutSignal::Closed { id, reason } => {
                    let _ = NotificationServer::notification_closed(emitter, id, reason).await;
                }
                DbusOutSignal::ActionInvoked { id, action_key } => {
                    let _ = NotificationServer::action_invoked(emitter, id, &action_key).await;
                }
            }
        }
        Ok::<(), zbus::Error>(())
    })?;

    Ok(())
}

/// Send a single CLI command to the running daemon (auto-spawning if needed for status/toggle).
pub fn send_cli_command(cmd: &ClientCommand) -> Result<CliResponse, String> {
    let sock = socket_path();
    let mut stream = UnixStream::connect(&sock).map_err(|_| {
        format!(
            "suzu daemon não está ativo (socket {} ausente). Inicie com `systemctl --user start suzu.service`.",
            sock.display()
        )
    })?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));

    let mut payload = serde_json::to_string(cmd).map_err(|e| e.to_string())?;
    payload.push('\n');
    stream
        .write_all(payload.as_bytes())
        .and_then(|_| stream.flush())
        .map_err(|e| e.to_string())?;

    let mut reader = BufReader::new(stream);
    let mut resp_line = String::new();
    reader
        .read_line(&mut resp_line)
        .map_err(|e| e.to_string())?;
    serde_json::from_str::<CliResponse>(resp_line.trim()).map_err(|e| e.to_string())
}

pub fn copy_to_clipboard(text: &str) {
    if let Ok(mut child) = Command::new("wl-copy")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(text.as_bytes());
        }
        let _ = child.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_test_iface() -> (NotificationServer, smol::channel::Receiver<DbusOutSignal>) {
        let (dbus_tx, dbus_rx) = smol::channel::bounded(16);
        let shared = Arc::new(SharedDaemon {
            state: Mutex::new(DaemonState {
                next_id: 1,
                config: SuzuConfig::default(),
                toasts: Vec::new(),
                history: Vec::new(),
                center_open: false,
                paused_id: None,
                pause_started: Instant::now(),
                ui_epoch: 0,
                ui_clients: Vec::new(),
                status_clients: Vec::new(),
                last_ui_spawn: Some(Instant::now()),
            }),
            timer_cv: Condvar::new(),
            dbus_tx,
        });
        (NotificationServer { shared }, dbus_rx)
    }

    #[test]
    fn replaces_id_updates_in_place_and_close_emits_signal() {
        let (iface, dbus_rx) = make_test_iface();
        let id1 = iface.notify(
            "Spotify".into(),
            0,
            "".into(),
            "Faixa 1".into(),
            "Artista A".into(),
            vec![],
            HashMap::new(),
            5000,
        );
        let id2 = iface.notify(
            "Spotify".into(),
            id1,
            "".into(),
            "Faixa 2".into(),
            "Artista B".into(),
            vec![],
            HashMap::new(),
            5000,
        );
        assert_eq!(id1, id2);
        {
            let st = iface.shared.state.lock().unwrap_or_else(|e| e.into_inner());
            assert_eq!(st.toasts.len(), 1);
            assert_eq!(st.toasts[0].id, id1);
            assert_eq!(st.toasts[0].summary, "Faixa 2");
        }

        iface.close_notification(id1);
        {
            let st = iface.shared.state.lock().unwrap_or_else(|e| e.into_inner());
            assert!(st.toasts.is_empty());
        }
        match dbus_rx.try_recv().expect("NotificationClosed signal") {
            DbusOutSignal::Closed { id, reason } => {
                assert_eq!(id, id1);
                assert_eq!(reason, 3);
            }
            _ => panic!("expected Closed signal"),
        }
    }
}
