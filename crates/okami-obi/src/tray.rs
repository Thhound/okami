use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use image::imageops::FilterType;
use image::{ImageBuffer, Rgba, RgbaImage};
use zbus::object_server::SignalEmitter;
use zbus::zvariant::{OwnedValue, Value};
use zbus::{Connection, Proxy, interface};

#[derive(Clone, Debug)]
pub struct TrayEntry {
    pub id_key: String,
    pub bus_name: String,
    pub object_path: String,
    pub title: String,
    pub icon_path: Option<String>,
    pub passive: bool,
    pub attention: bool,
}

#[derive(Clone)]
pub struct TrayHandle {
    cmd_tx: smol::channel::Sender<TrayAction>,
}

enum TrayAction {
    Context(String, String, i32, i32),
    Activate {
        bus_name: String,
        object_path: String,
    },
    SecondaryActivate {
        bus_name: String,
        object_path: String,
    },
}

impl TrayHandle {
    pub fn context(&self, bus: String, path: String, x: i32, width: i32) {
        let _ = self.cmd_tx.try_send(TrayAction::Context(bus, path, x, width));
    }
    pub fn activate(&self, bus_name: String, object_path: String) {
        let _ = self.cmd_tx.try_send(TrayAction::Activate {
            bus_name,
            object_path,
        });
    }

    pub fn secondary_activate(&self, bus_name: String, object_path: String) {
        let _ = self.cmd_tx.try_send(TrayAction::SecondaryActivate {
            bus_name,
            object_path,
        });
    }
}

fn tray_icons_dir() -> PathBuf {
    let rt = std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".into());
    PathBuf::from(rt).join("obi-tray")
}

struct WatcherState {
    items: Vec<String>,
    hosts: Vec<String>,
    refresh_tx: smol::channel::Sender<()>,
}

struct StatusNotifierWatcher {
    state: Arc<Mutex<WatcherState>>,
}

#[interface(name = "org.kde.StatusNotifierWatcher")]
impl StatusNotifierWatcher {
    async fn register_status_notifier_item(
        &self,
        service: &str,
        #[zbus(header)] header: zbus::message::Header<'_>,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) {
        let full = if service.starts_with('/') {
            let sender = header
                .sender()
                .map(|s| s.as_str().to_string())
                .unwrap_or_default();
            if sender.is_empty() {
                return;
            }
            format!("{sender}{service}")
        } else if service.contains('/') {
            service.to_string()
        } else {
            format!("{service}/StatusNotifierItem")
        };

        let added = {
            let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
            if !st.items.contains(&full) {
                st.items.push(full.clone());
                let _ = st.refresh_tx.try_send(());
                true
            } else {
                false
            }
        };

        if added {
            let _ = Self::status_notifier_item_registered(&emitter, &full).await;
        }
    }

    async fn register_status_notifier_host(
        &self,
        service: &str,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) {
        {
            let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
            if !st.hosts.iter().any(|h| h == service) {
                st.hosts.push(service.to_string());
            }
        }
        let _ = Self::status_notifier_host_registered(&emitter).await;
    }

    #[zbus(property)]
    fn registered_status_notifier_items(&self) -> Vec<String> {
        self.state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .items
            .clone()
    }

    #[zbus(property)]
    fn is_status_notifier_host_registered(&self) -> bool {
        true
    }

    #[zbus(property)]
    fn protocol_version(&self) -> i32 {
        0
    }

    #[zbus(signal)]
    async fn status_notifier_item_registered(
        emitter: &SignalEmitter<'_>,
        service: &str,
    ) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn status_notifier_item_unregistered(
        emitter: &SignalEmitter<'_>,
        service: &str,
    ) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn status_notifier_host_registered(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;
}

fn split_sni_service(raw: &str) -> (String, String) {
    if let Some(idx) = raw.find('/') {
        (raw[..idx].to_string(), raw[idx..].to_string())
    } else {
        (raw.to_string(), "/StatusNotifierItem".to_string())
    }
}

#[cfg(test)]
pub fn split_sni_service_pub(raw: &str) -> (String, String) {
    split_sni_service(raw)
}

fn find_sni_named_icon(name: &str, extra_theme: &str) -> Option<String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return None;
    }
    let p = Path::new(trimmed);
    if p.is_absolute() && p.is_file() {
        return Some(trimmed.to_string());
    }
    let clean = trimmed.trim_end_matches(".png").trim_end_matches(".svg");
    if !extra_theme.is_empty() {
        for cand in [
            Path::new(extra_theme).join(format!("{clean}.png")),
            Path::new(extra_theme)
                .join("hicolor/32x32/apps")
                .join(format!("{clean}.png")),
            Path::new(extra_theme)
                .join("hicolor/48x48/apps")
                .join(format!("{clean}.png")),
        ] {
            if cand.is_file() {
                return Some(cand.to_string_lossy().into_owned());
            }
        }
    }
    crate::hypr::resolve_class_icon(clean)
}

fn argb32_to_rgba(w: i32, h: i32, argb: &[u8]) -> Option<RgbaImage> {
    if w <= 0 || h <= 0 || w > 512 || h > 512 {
        return None;
    }
    let wu = w as u32;
    let hu = h as u32;
    let needed = (wu as usize).checked_mul(hu as usize)?.checked_mul(4)?;
    if argb.len() < needed {
        return None;
    }
    let mut rgba: RgbaImage = ImageBuffer::new(wu, hu);
    for y in 0..hu {
        for x in 0..wu {
            let off = ((y * wu + x) * 4) as usize;
            let a = argb[off];
            let r = argb[off + 1];
            let g = argb[off + 2];
            let b = argb[off + 3];
            rgba.put_pixel(x, y, Rgba([r, g, b, a]));
        }
    }
    Some(rgba)
}

fn save_argb_pixmap(key: &str, val: &OwnedValue) -> Option<String> {
    let Value::Array(arr) = &**val else {
        return None;
    };
    // Pick the pixmap closest to 24..48 px
    let mut best: Option<(i32, i32, Vec<u8>)> = None;
    for elem in arr.iter() {
        let Value::Structure(st) = elem else {
            continue;
        };
        let fields = st.fields();
        if fields.len() < 3 {
            continue;
        }
        let w = match &fields[0] {
            Value::I32(v) if *v > 0 && *v <= 512 => *v,
            _ => continue,
        };
        let h = match &fields[1] {
            Value::I32(v) if *v > 0 && *v <= 512 => *v,
            _ => continue,
        };
        let bytes: Vec<u8> = match &fields[2] {
            Value::Array(b) => b
                .iter()
                .filter_map(|x| match x {
                    Value::U8(v) => Some(*v),
                    _ => None,
                })
                .collect(),
            _ => continue,
        };
        let Some(needed) = (w as usize).checked_mul(h as usize).and_then(|n| n.checked_mul(4)) else {
            continue;
        };
        if bytes.len() < needed {
            continue;
        }
        let better = match &best {
            None => true,
            Some((bw, _, _)) => {
                let score_cur = (*bw - 32).abs();
                let score_new = (w - 32).abs();
                score_new < score_cur
            }
        };
        if better {
            best = Some((w, h, bytes));
        }
    }

    let (w, h, argb) = best?;
    let rgba = argb32_to_rgba(w, h, &argb)?;
    let final_img = if w > 24 || h > 24 {
        image::imageops::resize(&rgba, 24, 24, FilterType::Triangle)
    } else {
        rgba
    };
    let dir = tray_icons_dir();
    let _ = fs::create_dir_all(&dir);
    let safe: String = key
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    use std::hash::{Hash, Hasher};
    let mut hash = std::collections::hash_map::DefaultHasher::new();
    final_img.dimensions().hash(&mut hash);
    final_img.as_raw().hash(&mut hash);
    let out = dir.join(format!("{safe}-{:016x}.png", hash.finish()));
    if !out.exists() {
        let tmp = dir.join(format!("{safe}.tmp.png"));
        final_img.save(&tmp).ok()?;
        fs::rename(tmp, &out).ok()?;
    }
    Some(out.to_string_lossy().into_owned())
}

async fn fetch_sni_item(conn: &Connection, raw: &str) -> Option<TrayEntry> {
    let (bus_name, object_path) = split_sni_service(raw);
    let proxy = Proxy::new(
        conn,
        bus_name.as_str(),
        object_path.as_str(),
        "org.kde.StatusNotifierItem",
    )
    .await
    .ok()?;

    let title: String = proxy
        .get_property("Title")
        .await
        .ok()
        .filter(|s: &String| !s.is_empty())
        .or_else(|| None)
        .unwrap_or_else(|| bus_name.rsplit('.').next().unwrap_or("App").to_string());

    let status: String = proxy
        .get_property("Status")
        .await
        .unwrap_or_else(|_| "Active".into());

    let icon_theme_path: String = proxy
        .get_property("IconThemePath")
        .await
        .unwrap_or_default();
    let icon_name: String = proxy.get_property("IconName").await.unwrap_or_default();

    let mut icon_path = find_sni_named_icon(&icon_name, &icon_theme_path);
    if icon_path.is_none() {
        if let Ok(pixmap) = proxy.get_property::<OwnedValue>("IconPixmap").await {
            icon_path = save_argb_pixmap(raw, &pixmap);
        }
    }

    // Fallback check: verify object still responds to at least one property
    let id_prop: Result<String, _> = proxy.get_property("Id").await;
    if id_prop.is_err() && icon_name.is_empty() && icon_path.is_none() {
        return None;
    }

    Some(TrayEntry {
        id_key: raw.to_string(),
        bus_name,
        object_path,
        title,
        icon_path,
        passive: status.eq_ignore_ascii_case("Passive"),
        attention: status.eq_ignore_ascii_case("NeedsAttention"),
    })
}

pub fn start_tray_service(on_items: impl Fn(Vec<TrayEntry>) + Send + 'static) -> TrayHandle {
    let (cmd_tx, cmd_rx) = smol::channel::unbounded::<TrayAction>();
    let (refresh_tx, refresh_rx) = smol::channel::bounded::<()>(1);

    std::thread::spawn(move || {
        let dir = tray_icons_dir();
        let _ = fs::remove_dir_all(&dir);
        let _ = fs::create_dir_all(&dir);

        smol::block_on(async move {
            let state = Arc::new(Mutex::new(WatcherState {
                items: Vec::new(),
                hosts: Vec::new(),
                refresh_tx: refresh_tx.clone(),
            }));

            let conn = loop {
                let watcher = StatusNotifierWatcher {
                    state: state.clone(),
                };
                let builder = zbus::connection::Builder::session()
                    .and_then(|b| b.name("org.kde.StatusNotifierWatcher"))
                    .and_then(|b| b.serve_at("/StatusNotifierWatcher", watcher));
                if let Ok(b) = builder {
                    if let Ok(c) = b.build().await {
                        break c;
                    }
                }
                smol::Timer::after(std::time::Duration::from_secs(2)).await;
            };

            // Also announce a StatusNotifierHost name so Electron/Qt apps immediately register
            let host_name = format!("org.kde.StatusNotifierHost-{}", std::process::id());
            let _ = conn.request_name(host_name.as_str()).await;

            // Coalesce icon/status changes; polling is only a fallback.
            for rule in [
                "type='signal',interface='org.kde.StatusNotifierItem'",
                "type='signal',interface='org.freedesktop.DBus.Properties',member='PropertiesChanged',arg0='org.kde.StatusNotifierItem'",
            ] {
                if let Ok(mut stream) =
                    zbus::MessageStream::for_match_rule(rule, &conn, Some(32)).await
                {
                    let tx = refresh_tx.clone();
                    smol::spawn(async move {
                        use smol::stream::StreamExt;
                        while let Some(Ok(_)) = stream.next().await {
                            let _ = tx.try_send(());
                        }
                    })
                    .detach();
                }
            }
            // Spawn action executor task
            {
                let c = conn.clone();
                smol::spawn(async move {
                    while let Ok(act) = cmd_rx.recv().await {
                        match act {
                            TrayAction::Context(bus, path, x, width) => {
                                if let Ok(p) = Proxy::new(
                                    &c,
                                    bus.as_str(),
                                    path.as_str(),
                                    "org.kde.StatusNotifierItem",
                                )
                                .await
                                {
                                    if let Ok(menu) = p
                                        .get_property::<zbus::zvariant::OwnedObjectPath>("Menu")
                                        .await
                                    {
                                        let m = menu.as_str();
                                        if !m.is_empty() && m != "/" && m != "/NO_DBUSMENU" {
                                            if let Some(exe) = crate::services::resolve_okami_exe() {
                                                if crate::services::try_spawn_detached(
                                                    &exe,
                                                    &[
                                                        "obi",
                                                        "--tray-menu",
                                                        &bus,
                                                        m,
                                                        &x.to_string(),
                                                        &width.to_string(),
                                                    ],
                                                ) {
                                                    continue;
                                                }
                                            }
                                        }
                                    }
                                    let _ = p.call_method("ContextMenu", &(x, 33i32)).await;
                                }
                            }
                            TrayAction::Activate {
                                bus_name,
                                object_path,
                            } => {
                                if let Ok(p) = Proxy::new(
                                    &c,
                                    bus_name.as_str(),
                                    object_path.as_str(),
                                    "org.kde.StatusNotifierItem",
                                )
                                .await
                                {
                                    let _ = p.call_method("Activate", &(0i32, 0i32)).await;
                                }
                            }
                            TrayAction::SecondaryActivate {
                                bus_name,
                                object_path,
                            } => {
                                if let Ok(p) = Proxy::new(
                                    &c,
                                    bus_name.as_str(),
                                    object_path.as_str(),
                                    "org.kde.StatusNotifierItem",
                                )
                                .await
                                {
                                    if p.call_method("SecondaryActivate", &(0i32, 0i32))
                                        .await
                                        .is_err()
                                    {
                                        let _ = p.call_method("ContextMenu", &(0i32, 0i32)).await;
                                    }
                                }
                            }
                        }
                    }
                })
                .detach();
            }

            // Periodic + event-driven refresh of registered tray items (pruning dead services)
            let mut last_sig = String::new();
            let mut previous = std::collections::HashMap::<String, TrayEntry>::new();
            let mut last_icons = std::collections::HashSet::<String>::new();
            loop {
                let raw_list = state
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .items
                    .clone();
                let mut entries = Vec::new();
                let mut expired = Vec::new();
                for raw in &raw_list {
                    let result = smol::future::or(fetch_sni_item(&conn, raw), async {
                        smol::Timer::after(std::time::Duration::from_millis(950)).await;
                        None
                    })
                    .await;
                    if let Some(entry) = result {
                        previous.insert(raw.clone(), entry);
                    } else {
                        // Keep the last valid icon for as long as the service owns its name.
                        let (bus, _) = split_sni_service(raw);
                        if let Ok(dbus) = zbus::fdo::DBusProxy::new(&conn).await {
                            if let Ok(name) = zbus::names::BusName::try_from(bus.as_str()) {
                                if matches!(dbus.name_has_owner(name).await, Ok(false)) {
                                    expired.push(raw.clone());
                                    previous.remove(raw);
                                }
                            }
                        }
                    }
                    if let Some(entry) = previous.get(raw) {
                        if !entry.passive {
                            entries.push(entry.clone());
                        }
                    }
                }
                if !expired.is_empty() {
                    state
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .items
                        .retain(|k| !expired.contains(k));
                }

                let icons = previous
                    .values()
                    .filter_map(|e| e.icon_path.clone())
                    .collect::<std::collections::HashSet<_>>();
                let dir = tray_icons_dir();
                if let Ok(files) = fs::read_dir(&dir) {
                    for path in files.flatten().map(|f| f.path()) {
                        let name = path.to_string_lossy();
                        if path.extension().is_some_and(|e| e == "png")
                            && !icons.contains(name.as_ref())
                            && !last_icons.contains(name.as_ref())
                        {
                            let _ = fs::remove_file(path);
                        }
                    }
                }
                last_icons = icons;
                let sig: String = entries
                    .iter()
                    .map(|e| {
                        format!(
                            "{}:{}:{}:{}:{}",
                            e.id_key,
                            e.title,
                            e.icon_path.as_deref().unwrap_or(""),
                            e.passive,
                            e.attention
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("|");
                if sig != last_sig {
                    last_sig = sig;
                    on_items(entries);
                }

                // Wait for either new registration or 15s heartbeat to catch icon/exit changes
                let _ = smol::future::or(
                    async {
                        let _ = refresh_rx.recv().await;
                        smol::Timer::after(std::time::Duration::from_millis(90)).await;
                    },
                    async {
                        smol::Timer::after(std::time::Duration::from_secs(15)).await;
                    },
                )
                .await;
            }
        });
    });

    TrayHandle { cmd_tx }
}

#[cfg(test)]
fn prune_dead_owner(items: &mut Vec<String>, dead_owner: &str) -> Vec<String> {
    let mut removed = Vec::new();
    items.retain(|raw| {
        let (bus, _) = split_sni_service_pub(raw);
        if bus == dead_owner {
            removed.push(raw.clone());
            false
        } else {
            true
        }
    });
    removed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn argb32_to_rgba_rejects_invalid_dimensions_and_truncated_buffers() {
        assert!(argb32_to_rgba(0, 16, &[0; 64]).is_none());
        assert!(argb32_to_rgba(16, 0, &[0; 64]).is_none());
        assert!(argb32_to_rgba(-4, 4, &[0; 64]).is_none());
        assert!(argb32_to_rgba(4096, 4096, &[0; 64]).is_none());
        assert!(argb32_to_rgba(2, 2, &[0; 15]).is_none());

        let img = argb32_to_rgba(1, 1, &[0x80, 0x11, 0x22, 0x33]).expect("valid 1x1");
        assert_eq!(*img.get_pixel(0, 0), Rgba([0x11, 0x22, 0x33, 0x80]));
    }

    #[test]
    fn prune_dead_owner_removes_ghost_sni_items() {
        let mut items = vec![
            ":1.55/org/ayatana/NotificationItem/discord".into(),
            ":1.99/StatusNotifierItem".into(),
            ":1.55/StatusNotifierItem".into(),
        ];
        let removed = prune_dead_owner(&mut items, ":1.55");
        assert_eq!(removed.len(), 2);
        assert_eq!(items, vec![":1.99/StatusNotifierItem"]);
    }
}
