#!/usr/bin/env bash
set -euo pipefail
bin=$(realpath "$1")
temp=$(mktemp -d)
export XDG_DATA_HOME="$temp"
for app in cho fumi mado;do
    if pgrep -x "$app" >/dev/null;then echo "Skip busy $app"; continue;fi
    ln -s "$bin" "$temp/$app"
    "$temp/$app" --toggle & pid=$!
    sleep 2
    kill -0 "$pid"
    if [[ "$app" == fumi ]];then
        hyprctl layers | grep "namespace: fumi, pid: $pid"
    else
        hyprctl clients -j | jq -e ".[] | select(.pid==$pid) | [.class,.size,.floating]"
    fi
    "$temp/$app" --toggle
    sleep .4
    if kill -0 "$pid" 2>/dev/null; then echo "Still running $pid";exit 1;fi
    echo "$app closed"
done
