#!/bin/bash
# Use a private bus and state directory. No notifications reach the desktop.
set -euo pipefail
export BIN=$(realpath "${1:?Informe o executável okami}")
tmp=$(mktemp -d)
trap 'rm -rf --one-file-system -- "$tmp"' EXIT
export HOME=$tmp XDG_RUNTIME_DIR=$tmp XDG_STATE_HOME=$tmp/state XDG_DATA_HOME=$tmp/data
export XDG_CACHE_HOME=$tmp/cache XDG_CONFIG_HOME=$tmp/config
unset DISPLAY WAYLAND_DISPLAY HYPRLAND_INSTANCE_SIGNATURE
dbus-run-session -- bash -eu <<'TEST'
export DBUS_SYSTEM_BUS_ADDRESS="$DBUS_SESSION_BUS_ADDRESS"
"$BIN" suzu --daemon >"$HOME/daemon.log" 2>&1 &
pid=$!
trap 'kill "$pid" 2>/dev/null || true; wait "$pid" || true' EXIT
gdbus wait --session --timeout 8 org.freedesktop.Notifications
"$BIN" suzu --timeout 0
python3 - <<'PY'
import dbus, json, os, subprocess
name = "org.freedesktop.Notifications"
service = dbus.Interface(dbus.SessionBus().get_object(name, "/org/freedesktop/Notifications"), name)
def status():
    return json.loads(subprocess.check_output([os.environ["BIN"], "suzu", "--status"]))
def notify(app, index, replace=0):
    return service.Notify(app, replace, "", str(index), "teste", [], {}, 0)
first = notify("A", 0)
assert notify("A", 1, first) == first
assert status()["count"] == 1
for i in range(1000):
    notify("A", i)
s = status()
assert s["count"] == 80 and s["active_toasts"] == 8, s
for i in range(40):
    notify(f"app-{i}", i)
s = status()
assert s["count"] == 80 and s["active_toasts"] == 32, s
print("Suzu OK — substituição e limites por origem, globais e de histórico")
PY
TEST
