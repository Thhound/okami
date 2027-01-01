#!/bin/bash
set -eu
tmp=$(mktemp -d)
cleanup() {
    for attempt in {1..30}; do
        if ! mountpoint -q "$tmp/gvfs" && ! mountpoint -q "$tmp/doc"; then
            rm -rf --one-file-system -- "$tmp"
            return
        fi
        sleep .1
    done
    echo "Portal ainda montado. Diretório temporário preservado." >&2
}
trap cleanup EXIT
if [[ ${2:-} == --wayland ]]; then
    export VERIFY_LAYER=1
    if [[ $WAYLAND_DISPLAY != /* ]]; then export WAYLAND_DISPLAY="$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY"; fi
    export ORIGINAL_RUNTIME="$XDG_RUNTIME_DIR"
else
    unset DISPLAY WAYLAND_DISPLAY
fi
export XDG_RUNTIME_DIR="$tmp" XDG_STATE_HOME="$tmp/state" XDG_DATA_HOME="$tmp/data"
export XDG_CACHE_HOME="$XDG_RUNTIME_DIR/cache" XDG_CONFIG_HOME="$XDG_RUNTIME_DIR/config"
export BIN="${1:?Informe o caminho do binário okami}"
dbus-run-session -- bash -eu <<'TEST'
"$BIN" suzu --daemon &
pid=$!
trap "kill $pid" EXIT
sleep .5
"$BIN" suzu --timeout 2
id=$(notify-send -p "Teste de saída perdida")
python3 - "$id" <<'PY'
import json,os,socket,sys
with socket.socket(socket.AF_UNIX) as sock:
    sock.connect(os.environ["XDG_RUNTIME_DIR"]+"/suzu.sock")
    sock.sendall((json.dumps(dict(cmd="pause_timers",id=int(sys.argv[1])))+"\n").encode())
PY
sleep 2.4
"$BIN" suzu --status | grep '"active_toasts":1'
if [[ ${VERIFY_LAYER:-} == 1 ]]; then
    ui=$(pgrep -P "$pid" -f 'suzu --ui')
    layer() { XDG_RUNTIME_DIR="$ORIGINAL_RUNTIME" hyprctl layers | grep -F "namespace: suzu-toasts, pid: $ui"; }
    layer
fi
sleep 2.3
if [[ ${VERIFY_LAYER:-} == 1 ]] && layer; then exit 1; fi
"$BIN" suzu --status | grep '"active_toasts":0'
# Exceed the four visible slots, using two different clients on this private bus.
senders=()
for i in 1 2 3 4 5; do
    notify-send -a "Okami teste $i" "Aviso $i" &
    senders+=("$!")
done
gdbus call --session --dest org.freedesktop.Notifications --object-path /org/freedesktop/Notifications --method org.freedesktop.Notifications.Notify 'Teste D-Bus' 0 '' 'Aviso 6' '' '[]' '{}' 2000
for sender in "${senders[@]}"; do wait "$sender"; done
sleep .6
"$BIN" suzu --status | grep '"active_toasts":6'
if [[ ${VERIFY_LAYER:-} == 1 ]]; then
    ui=$(pgrep -P "$pid" -f 'suzu --ui')
    layer
fi
sleep 4
"$BIN" suzu --status | grep '"active_toasts":0'
if [[ ${VERIFY_LAYER:-} == 1 ]] && layer; then exit 1; fi
TEST
