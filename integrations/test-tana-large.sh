#!/usr/bin/env bash
# Exercise a private Tana window. Dispatch shortcuts only to its own address.
set -euo pipefail
bin=$(realpath "${1:?Informe o binário okami}")
dir=$(mktemp -d)
cleanup() {
    if [[ -n ${pid:-} ]]; then
        kill "$pid" 2>/dev/null || true
        wait "$pid" || true
    fi
    rm -rf --one-file-system -- "$dir"
}
trap cleanup EXIT
mkdir -p "$dir/.config/tana" "$dir/Arquivos"
printf '{\n  "split_ratio": 0.37100,\n  "split_view": false\n}\n' >"$dir/.config/tana/config.json"
python3 - "$dir/Arquivos" <<'PY'
from pathlib import Path
import sys
root=Path(sys.argv[1])
for n in range(10000):
    (root/f"Teste {n:05}.txt").touch()
PY
start=$(date +%s%3N)
HOME="$dir" XDG_CONFIG_HOME="$dir/.config" XDG_CACHE_HOME="$dir/cache" XDG_STATE_HOME="$dir/state" XDG_DATA_HOME="$dir/data" "$bin" tana "$dir/Arquivos" >"$dir/out" 2>&1 & pid=$!
for attempt in {1..80}; do
    addr=$(hyprctl clients -j|jq -r --argjson pid "$pid" '.[]|select(.pid==$pid and .mapped)|.address')
    [[ "$addr" =~ ^0x[0-9a-f]+$ ]] && break
    sleep .05
done
[[ "$addr" =~ ^0x[0-9a-f]+$ ]]
echo "Janela mapeada em $(( $(date +%s%3N) - start )) ms"
for flag in true false true false; do
    kill -0 "$pid"
    start=$(date +%s%3N)
    hyprctl eval "hl.dispatch(hl.dsp.send_shortcut({mods='',key='F3',window='address:$addr'}))"
    for attempt in {1..80}; do
        if jq -e ".split_view==$flag and .split_ratio==0.371" "$dir/.config/tana/config.json" >/dev/null; then break; fi
        sleep .05
    done
    jq -e ".split_view==$flag and .split_ratio==0.371" "$dir/.config/tana/config.json" >/dev/null
    echo "F3 persistido em $(( $(date +%s%3N) - start )) ms"
done
