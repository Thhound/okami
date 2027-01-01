use okami_cho::network::ProfileAction;
use std::{fs, os::unix::fs::PermissionsExt, process::Command};

#[test]
#[ignore = "requires NetworkManager CLI and openssl"]
fn wifi_offline() {
    if let Some(dir) = std::env::var_os("CHO_OFFLINE_TEST") {
        let root = std::path::PathBuf::from(dir);
        assert_eq!(std::env::var_os("PATH").unwrap(), root.as_os_str());
        for mode in ["tls", "peap", "ttls", "wpa-psk", "owe", "sae"] {
            let file = |name: &str| root.join(name).display().to_string();
            let action = ProfileAction::Create {
                target: (mode != "tls").then(|| "uuid-test".into()),
                security: mode,
                name: "Teste".into(),
                field: 0,
                enterprise: [
                    "teste".into(),
                    "example.org".into(),
                    file("cert.pem"),
                    file("cert.pem"),
                    file("key.pem"),
                ],
            };
            action.run().unwrap();
            let raw = fs::read_to_string(root.join("profile")).unwrap();
            assert!(raw.contains("ssid=Teste"));
            if matches!(mode, "tls" | "peap" | "ttls") {
                assert!(raw.contains(&format!("eap={mode};")));
                assert!(raw.contains("domain-suffix-match=example.org"));
                assert!(raw.contains("ca-cert="));
                assert_eq!(raw.contains("private-key="), mode == "tls");
            } else {
                assert!(!raw.contains("[802-1x]"));
                assert!(raw.contains(&format!("key-mgmt={mode}")));
            }
        }
        return;
    }
    let root = std::env::temp_dir().join(format!("cho-wifi-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    fs::set_permissions(&root, fs::Permissions::from_mode(0o700)).unwrap();
    let wrapper = root.join("nmcli");
    fs::write(&wrapper,r#"#!/bin/bash
set -eu
cd "$CHO_OFFLINE_TEST"
if [[ $3 == NAME,UUID,TYPE,DEVICE,AUTOCONNECT ]]; then echo "Teste:uuid-test:802-11-wireless:--:no";exit;fi
if [[ $1 == -t ]]; then echo "ipv4.method:auto";exit;fi
shift 3
case $1 in
add) /usr/bin/nmcli --offline connection "$@" >profile;;
modify) shift 3; /usr/bin/nmcli --offline connection modify "$@" <profile >next; /usr/bin/mv next profile;;
*) exit 1;;
esac
"#).unwrap();
    fs::set_permissions(wrapper, fs::Permissions::from_mode(0o700)).unwrap();
    assert!(
        Command::new("openssl")
            .current_dir(&root)
            .args([
                "req",
                "-x509",
                "-newkey",
                "rsa:2048",
                "-nodes",
                "-subj",
                "/CN=example.org",
                "-days",
                "1",
                "-keyout",
                "key.pem",
                "-out",
                "cert.pem"
            ])
            .output()
            .unwrap()
            .status
            .success()
    );
    let status = Command::new(std::env::current_exe().unwrap())
        .env("CHO_OFFLINE_TEST", &root)
        .env("PATH", &root)
        .env("DBUS_SYSTEM_BUS_ADDRESS", "unix:path=/nonexistent")
        .args(["--ignored", "--exact", "wifi_offline"])
        .status()
        .unwrap();
    fs::remove_dir_all(root).unwrap();
    assert!(status.success());
}
