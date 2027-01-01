use std::process::Command;
#[derive(Debug, Clone)]
pub struct Device {
    pub path: String,
    pub label: String,
    pub connected: bool,
    pub adapter: bool,
}
fn parse(raw: &[u8]) -> Vec<Device> {
    let Ok(value) = serde_json::from_slice::<serde_json::Value>(raw) else {
        return vec![];
    };
    let Some(objects) = value["data"][0].as_object() else {
        return vec![];
    };
    objects
        .iter()
        .filter_map(|(path, interfaces)| {
            if !path.starts_with("/org/bluez/hci") {
                return None;
            }
            let adapter = interfaces.get("org.bluez.Adapter1").is_some();
            let fields = interfaces.get(if adapter {
                "org.bluez.Adapter1"
            } else {
                "org.bluez.Device1"
            })?;
            let prop = |key: &str| &fields[key]["data"];
            let flag = |key: &str| prop(key).as_bool().unwrap_or(false);
            if !adapter && !flag("Connected") && !flag("Paired") {
                return None;
            }
            let connected = flag(if adapter { "Powered" } else { "Connected" });
            let label = format!(
                "{} · {} · {}",
                prop("Alias").as_str().unwrap_or("Bluetooth"),
                prop("Address").as_str().unwrap_or(""),
                if adapter {
                    if connected { "Ligado" } else { "Desligado" }
                } else if connected {
                    "Conectado"
                } else {
                    "Pareado"
                }
            );
            Some(Device {
                path: path.clone(),
                label,
                connected,
                adapter,
            })
        })
        .collect()
}
pub fn scan() -> Vec<Device> {
    if !std::path::Path::new("/sys/class/bluetooth").exists() {
        return vec![];
    }
    Command::new("busctl")
        .args([
            "--system",
            "--timeout=4s",
            "--json=short",
            "call",
            "org.bluez",
            "/",
            "org.freedesktop.DBus.ObjectManager",
            "GetManagedObjects",
        ])
        .output()
        .map(|o| parse(&o.stdout))
        .unwrap_or_default()
}
pub fn toggle(d: Device) -> Result<(), String> {
    let mut cmd = Command::new("busctl");
    cmd.args(["--system", "--timeout=12s"]);
    if d.adapter {
        cmd.args([
            "set-property",
            "org.bluez",
            &d.path,
            "org.bluez.Adapter1",
            "Powered",
            "b",
            if d.connected { "false" } else { "true" },
        ]);
    } else {
        cmd.args([
            "call",
            "org.bluez",
            &d.path,
            "org.bluez.Device1",
            if d.connected { "Disconnect" } else { "Connect" },
        ]);
    }
    let out = cmd.output().map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_owned())
    }
}
pub fn stop_discovery() {
    if !std::path::Path::new("/sys/class/bluetooth").exists() {
        return;
    }
    for d in scan().into_iter().filter(|d| d.adapter && d.connected) {
        let _ = Command::new("busctl")
            .args([
                "--system",
                "--timeout=2s",
                "call",
                "org.bluez",
                &d.path,
                "org.bluez.Adapter1",
                "StopDiscovery",
            ])
            .output();
    }
}

#[test]
fn bluez_objects() {
    let v=parse(br#"{"data":[{"/org/bluez/hci3":{"org.bluez.Adapter1":{"Powered":{"data":true}}},"/org/bluez/hci3/dev_A":{"org.bluez.Device1":{"Paired":{"data":true},"Alias":{"data":"Headset"}}},"/org/bluez/hci3/dev_B":{"org.bluez.Device1":{}}}]}"#);
    assert_eq!(v.len(), 2);
    assert!(v.iter().any(|v| v.adapter && v.connected));
    assert!(v.iter().any(|v| v.label.contains("Headset")));
}
