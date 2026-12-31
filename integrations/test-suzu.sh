#!/bin/bash
set -eu
export XDG_RUNTIME_DIR=$(mktemp -d)
export XDG_CACHE_HOME="$XDG_RUNTIME_DIR/cache" XDG_CONFIG_HOME="$XDG_RUNTIME_DIR/config"
unset DISPLAY WAYLAND_DISPLAY
export BIN="${1:?Informe o caminho do binário okami}"
dbus-run-session -- bash -eu -c '
"$BIN" suzu --daemon &
pid=$!
trap "kill $pid" EXIT
sleep .5
"$BIN" suzu --timeout 0
notify-send --app-name=Teste "Teste do temporizador"
sleep .4
"$BIN" suzu --status | grep -E "active_toasts[^0-9]+1"
"$BIN" suzu --timeout 2
sleep 3.5
"$BIN" suzu --status | grep -E "active_toasts[^0-9]+0"
'
