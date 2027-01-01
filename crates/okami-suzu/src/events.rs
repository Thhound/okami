//! Session events are delivered by the same daemon as desktop notifications.
use std::{collections::BTreeMap, fs, time::Duration};
use zbus::{Connection, Proxy};

type Devices = BTreeMap<String, String>;

fn usb_at(root: &std::path::Path) -> Option<Devices> {
    let mut found = Devices::new();
    for entry in fs::read_dir(root).ok()? {
        let path = entry.ok()?.path();
        let port = path.file_name()?.to_str()?;
        if !port.contains('-') || port.contains(':') {
            continue;
        }
        let read = |name: &str| {
            fs::read_to_string(path.join(name))
                .ok()
                .map(|s| s.trim().to_owned())
        };
        if read("bDeviceClass").as_deref() == Some("09") {
            continue;
        }
        let (Some(vid), Some(pid)) = (read("idVendor"), read("idProduct")) else {
            continue;
        };
        let name = read("product")
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| format!("USB {vid}:{pid}"));
        found.insert(format!("{port}/{vid}:{pid}"), name);
    }
    Some(found)
}

async fn bluetooth(bus: &Connection) -> Option<Devices> {
    let proxy = Proxy::new(bus, "org.bluez", "/", "org.freedesktop.DBus.ObjectManager")
        .await
        .ok()?;
    let objects: zbus::fdo::ManagedObjects = proxy.call("GetManagedObjects", &()).await.ok()?;
    let mut found = Devices::new();
    for (path, interfaces) in objects {
        for (interface, props) in interfaces {
            if interface.as_str() != "org.bluez.Device1"
                || props.get("Connected").and_then(|v| bool::try_from(v).ok()) != Some(true)
            {
                continue;
            }
            let name = props
                .get("Alias")
                .and_then(|v| <&str>::try_from(v).ok())
                .unwrap_or("Bluetooth");
            found.insert(path.to_string(), name.to_owned());
        }
    }
    Some(found)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Link {
    Online,
    Offline,
    Portal,
    Limited,
    Local,
}
async fn network(bus: &Connection) -> Option<Link> {
    let proxy = Proxy::new(
        bus,
        "org.freedesktop.NetworkManager",
        "/org/freedesktop/NetworkManager",
        "org.freedesktop.NetworkManager",
    )
    .await
    .ok()?;
    let state: u32 = proxy.get_property("State").await.ok()?;
    match state {
        10 | 20 => Some(Link::Offline),
        50 | 60 | 70 => match proxy.get_property::<u32>("Connectivity").await.ok()? {
            4 => Some(Link::Online),
            2 => Some(Link::Portal),
            1 | 3 => Some(Link::Limited),
            _ => Some(Link::Local),
        },
        _ => None,
    }
}

#[derive(Default)]
struct Monitor {
    usb: Option<Devices>,
    blue: Option<Devices>,
    link: Option<Link>,
    pending: Option<Link>,
}
fn diff(
    prev: &mut Option<Devices>,
    next: Option<Devices>,
    kind: &str,
    emit: &mut impl FnMut(String, String),
) {
    let Some(next) = next else { return };
    if let Some(old) = prev.as_ref() {
        for (a, b, event) in [(old, &next, "desconectado"), (&next, old, "conectado")] {
            for (id, name) in a {
                if !b.contains_key(id) {
                    okami_core::diagnostics::record(
                        okami_core::diagnostics::Event::DeviceChange,
                        None,
                    );
                    emit(
                        format!("{kind} {event}"),
                        name.chars().filter(|c| !c.is_control()).take(80).collect(),
                    );
                }
            }
        }
    }
    *prev = Some(next);
}
impl Monitor {
    fn connectivity(&mut self, next: Option<Link>) -> Option<&'static str> {
        let Some(next) = next else {
            self.pending = None;
            return None;
        };
        if self.link.is_none() || self.link == Some(next) {
            self.link = Some(next);
            self.pending = None;
            return None;
        }
        // Two successive readings avoid reporting brief changes during a handoff.
        if self.pending.replace(next) != Some(next) {
            return None;
        }
        self.pending = None;
        self.link = Some(next);
        Some(match next {
            Link::Online => "Acesso à internet restabelecido",
            Link::Offline => "Rede desconectada",
            Link::Portal => "Faça login na rede para acessar a internet",
            Link::Limited => "Rede conectada sem acesso confirmado à internet",
            Link::Local => "Rede conectada · acesso à internet não verificado",
        })
    }
}

pub fn watch(mut emit: impl FnMut(String, String)) {
    let mut monitor = Monitor::default();
    smol::block_on(async {
        let mut bus = None;
        loop {
            diff(
                &mut monitor.usb,
                usb_at(std::path::Path::new("/sys/bus/usb/devices")),
                "USB",
                &mut emit,
            );
            if bus.is_none() {
                bus = Connection::system().await.ok();
            }
            if let Some(conn) = bus.as_ref() {
                let link = network(conn).await;
                if let Some(msg) = monitor.connectivity(link) {
                    okami_core::diagnostics::record(
                        okami_core::diagnostics::Event::Connectivity,
                        None,
                    );
                    emit("Conectividade".into(), msg.into());
                }
                let devices = match has_controller(std::path::Path::new("/sys/class/bluetooth")) {
                    Some(true) => bluetooth(conn).await,
                    Some(false) => Some(Devices::new()),
                    None => None,
                };
                diff(&mut monitor.blue, devices, "Bluetooth", &mut emit);
                if link.is_none() {
                    bus = None;
                }
            }
            smol::Timer::after(Duration::from_secs(2)).await;
        }
    })
}

#[test]
fn device_events_ignore_initial_state_and_read_errors() {
    let mut last = None;
    let mut events = Vec::new();
    let tablet = Devices::from([("1".into(), "Mesa".into())]);
    for snapshot in [
        Some(tablet.clone()),
        None,
        Some(tablet.clone()),
        Some(Devices::new()),
        Some(tablet),
    ] {
        diff(&mut last, snapshot, "USB", &mut |title, name| {
            events.push((title, name))
        });
    }
    assert_eq!(
        events,
        vec![
            ("USB desconectado".into(), "Mesa".into()),
            ("USB conectado".into(), "Mesa".into())
        ]
    );
}
#[test]
fn link_events_ignore_flapping_and_duplicates() {
    use Link::*;
    let mut m = Monitor::default();
    let changes = [
        Online, Offline, Online, Limited, Limited, Limited, Online, Online,
    ]
    .into_iter()
    .filter_map(|v| m.connectivity(Some(v)))
    .collect::<Vec<_>>();
    assert_eq!(
        changes,
        [
            "Rede conectada sem acesso confirmado à internet",
            "Acesso à internet restabelecido"
        ]
    );
}

// A missing class means there is no adapter. Preserve the last snapshot on I/O errors.
fn has_controller(path: &std::path::Path) -> Option<bool> {
    match fs::read_dir(path) {
        Ok(mut entries) => entries.next().transpose().ok().map(|e| e.is_some()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Some(false),
        Err(_) => None,
    }
}
#[test]
fn devices_follow_adapter_removal_and_usb_hotplug() {
    let dir = std::env::temp_dir().join(format!("okami-devices-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let bt = dir.join("bluetooth");
    assert_eq!(has_controller(&bt), Some(false));
    fs::create_dir(&bt).unwrap();
    fs::create_dir(bt.join("hci0")).unwrap();
    assert_eq!(has_controller(&bt), Some(true));
    fs::remove_dir(bt.join("hci0")).unwrap();
    assert_eq!(has_controller(&bt), Some(false));
    let mut events = Vec::new();
    let mut emit = |a: String, b: String| events.push((a, b));
    let mut last = Some(Devices::from([("1".into(), "Fone".into())]));
    diff(&mut last, Some(Devices::new()), "Bluetooth", &mut emit);
    diff(&mut last, Some(Devices::new()), "Bluetooth", &mut emit);
    let mut usb = usb_at(&dir);
    for (name, class) in [("2-1", "00"), ("2-2", "09"), ("2-1:1.0", "00")] {
        let item = dir.join(name);
        fs::create_dir(&item).unwrap();
        for (file, value) in [
            ("idVendor", "0001"),
            ("idProduct", "0002"),
            ("product", "Mesa"),
            ("bDeviceClass", class),
        ] {
            fs::write(item.join(file), value).unwrap();
        }
    }
    diff(&mut usb, usb_at(&dir), "USB", &mut emit);
    fs::remove_dir_all(dir.join("2-1")).unwrap();
    diff(&mut usb, usb_at(&dir), "USB", &mut emit);
    fs::remove_dir_all(dir).unwrap();
    assert_eq!(
        events,
        vec![
            ("Bluetooth desconectado".into(), "Fone".into()),
            ("USB conectado".into(), "Mesa".into()),
            ("USB desconectado".into(), "Mesa".into())
        ]
    );
}
