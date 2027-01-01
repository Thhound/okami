//! Exercise NetworkManager's actual checkpoints without touching the host network.
use okami_cho::network::{NmProfile, save_safe_profile};
use std::{process::Command, time::Duration};

#[test]
#[ignore = "requires bubblewrap, NetworkManager, dbus-run-session, busctl and iproute2"]
fn isolated_checkpoint() {
    if std::env::var_os("CHO_TEST_UUID").is_none() {
        let status = Command::new("bwrap")
            .args(["--unshare-all","--uid","0","--gid","0","--cap-add","CAP_NET_ADMIN",
                "--die-with-parent","--ro-bind","/","/","--dev","/dev","--proc","/proc",
                "--tmpfs","/run","--tmpfs","/tmp","--tmpfs","/var/lib/NetworkManager",
                "--tmpfs","/etc/NetworkManager","--clearenv","--setenv","PATH","/usr/bin",
                "--setenv","HOME","/tmp","--setenv","LANG","C.UTF-8","--chdir","/tmp",
                "dbus-run-session","--","bash","-eu","-c",r#"
export DBUS_SYSTEM_BUS_ADDRESS=$DBUS_SESSION_BUS_ADDRESS
mkdir -p /etc/NetworkManager/system-connections
printf "[main]\ndns=none\nrc-manager=unmanaged\nauth-polkit=false\n[connectivity]\nenabled=false\n" >/etc/NetworkManager/NetworkManager.conf
ip link set lo up
ip link add test0 type dummy
ip link set test0 up
NetworkManager -n --log-level=WARN >/tmp/log 2>&1 &
for i in {1..50}; do nmcli general status >/dev/null 2>&1 && break; sleep .1; done
nmcli con add type dummy ifname test0 con-name Teste ipv4.method manual ipv4.addresses 192.0.2.1/24 ipv6.method disabled ipv4.gateway 192.0.2.254
nmcli -w 5 con up Teste
test "$(nmcli -t networking connectivity check)" = full
export CHO_TEST_UUID=$(nmcli -g connection.uuid connection show Teste)
exec "$1" --ignored --exact isolated_checkpoint
"#,"test"])
            .arg(std::env::current_exe().unwrap()).status().unwrap();
        assert!(status.success());
        return;
    }
    assert!(std::process::id() > 1);
    assert_eq!(
        std::env::current_dir().unwrap(),
        std::path::Path::new("/tmp")
    );
    assert_eq!(
        std::env::var("DBUS_SYSTEM_BUS_ADDRESS").unwrap(),
        std::env::var("DBUS_SESSION_BUS_ADDRESS").unwrap()
    );
    let original = NmProfile {
        wifi: false,
        security: String::new(),
        advanced: Default::default(),
        name: "Teste".into(),
        uuid: std::env::var("CHO_TEST_UUID").unwrap(),
        device: "test0".into(),
        active: true,
        autoconnect: true,
        ipv4_method: "manual".into(),
        ipv4_addr: "192.0.2.1/24".into(),
        ipv4_gw: "192.0.2.254".into(),
        dns: String::new(),
    };
    let error = save_safe_profile(
        &original,
        false,
        &original.advanced,
        "manual",
        &original.ipv4_addr,
        "",
        "",
        true,
        true,
    )
    .unwrap_err();
    assert!(
        error.contains("Conectividade perdida") && error.contains("Reversão solicitada"),
        "{error}"
    );
    for _ in 0..50 {
        let route = Command::new("ip")
            .args(["route", "show", "default", "dev", "test0"])
            .output()
            .unwrap();
        let saved = Command::new("nmcli")
            .args(["-g", "ipv4.gateway", "con", "show", "Teste"])
            .output()
            .unwrap();
        if String::from_utf8_lossy(&route.stdout).contains(&original.ipv4_gw)
            && saved.stdout.trim_ascii() == original.ipv4_gw.as_bytes()
        {
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    panic!("gateway was not restored in both the active route and saved profile");
}
