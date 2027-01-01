#!/usr/bin/env bash
# Run on an idle Wayland desktop. Keep the real daemon and history isolated.
set -euo pipefail
bin=$(realpath "$1")
tmp=$(mktemp -d)
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:?}"
if [[ $WAYLAND_DISPLAY != /* ]]; then export WAYLAND_DISPLAY="$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY"; fi
export XDG_RUNTIME_DIR="$tmp" XDG_CONFIG_HOME="$tmp/config" XDG_CACHE_HOME="$tmp/cache" XDG_DATA_HOME="$tmp/data"
cp "$bin" "$tmp/okami"
export BIN="$bin"
dbus-run-session -- bash -eu -c '
"$XDG_RUNTIME_DIR/okami" suzu --daemon &
pid=$!
trap "kill $pid" EXIT
sleep .6
unlink "$XDG_RUNTIME_DIR/okami"
"$BIN" suzu --toggle
sleep 1
"$BIN" suzu --status | grep -F "\"center_open\":true"
pgrep -P "$pid" -af "suzu --ui"
"$BIN" suzu --toggle
sleep .5
"$BIN" suzu --status | grep -F "\"center_open\":false"
'
