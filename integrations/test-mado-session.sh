#!/usr/bin/env bash
# Open only an isolated launcher. Never signal an existing Mado.
set -euo pipefail
bin=$(realpath "${1:?Informe o binário okami}")
[[ $WAYLAND_DISPLAY == /* ]] || export WAYLAND_DISPLAY="$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY"
root=$(mktemp -d)
export HOME=$root XDG_RUNTIME_DIR=$root XDG_CONFIG_HOME=$root/config XDG_CACHE_HOME=$root/cache XDG_STATE_HOME=$root/state XDG_DATA_HOME=$root/data
cleanup() {
    if [[ -n ${pid:-} ]]; then kill "$pid" 2>/dev/null || true; fi
    if ! mountpoint -q "$root/gvfs" && ! mountpoint -q "$root/doc"; then rm -rf --one-file-system -- "$root"; fi
}
trap cleanup EXIT
for n in 1 2 3 4 5; do
    "$bin" mado --toggle & pid=$!
    sleep 1
    kill -0 "$pid"
    grep -q "^$pid:" "$root/mado.pid"
    "$bin" mado --toggle
    for attempt in {1..20}; do
        if ! kill -0 "$pid" 2>/dev/null; then break; fi
        sleep .1
    done
    if kill -0 "$pid" 2>/dev/null; then exit 1; fi
    wait "$pid" || true
    unset pid
    echo "Mado $n OK"
done
