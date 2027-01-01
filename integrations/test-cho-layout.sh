#!/usr/bin/env bash
# Usage: test-cho-layout.sh /path/to/okami /private/new-output-directory
# Keep captures private. The network and system pages may show local identifiers.
set -euo pipefail
umask 077
bin=$(realpath "${1:?Informe o executável}")
out=$(realpath -m "${2:?Informe um diretório novo para as capturas}")
for tool in sway swaymsg jq grim dbus-daemon; do command -v "$tool" >/dev/null; done
mkdir "$out"
root=$(mktemp -d)
export HOME=$root XDG_RUNTIME_DIR=$root XDG_CONFIG_HOME=$root/config XDG_CACHE_HOME=$root/cache XDG_STATE_HOME=$root/state XDG_DATA_HOME=$root/data XDG_CURRENT_DESKTOP=sway
unset DISPLAY WAYLAND_DISPLAY SWAYSOCK HYPRLAND_INSTANCE_SIGNATURE
export DBUS_SESSION_BUS_ADDRESS=unix:path=$root/bus DBUS_SYSTEM_BUS_ADDRESS=unix:path=$root/bus
cleanup(){
    for pid in "${app:-}" "${wm:-}" "${bus:-}"; do
        if [[ -n "$pid" ]]; then kill "$pid" 2>/dev/null || true; fi
    done
    if ! mountpoint -q "$root/gvfs" && ! mountpoint -q "$root/doc";then rm -rf --one-file-system -- "$root";fi
}
trap cleanup EXIT
bus=$(dbus-daemon --session --address="$DBUS_SESSION_BUS_ADDRESS" --fork --print-pid)
printf 'output HEADLESS-1 mode 1600x1000\ndefault_border none\nseat seat0 fallback true\nxwayland disable\n' >"$root/sway.conf"
WLR_BACKENDS=headless WLR_RENDERER=pixman WLR_LIBINPUT_NO_DEVICES=1 sway -c "$root/sway.conf" >"$out/compositor.log" 2>&1 & wm=$!
export SWAYSOCK="$root/sway-ipc.$UID.$wm.sock"
for n in {1..60}; do [[ -S "$SWAYSOCK" && -S "$root/wayland-1" ]] && break; sleep .1; done
test -S "$SWAYSOCK"
export WAYLAND_DISPLAY=wayland-1
mkdir "$root/bin"
ln -s /usr/bin/true "$root/bin/hyprctl"
export PATH="$root/bin:$PATH"
for theme in ${OKAMI_TEST_THEMES:-acid latte};do
    [[ $theme =~ ^[a-z0-9]+$ ]]
    "$bin" theme "$theme" >/dev/null
    for group in ${OKAMI_TEST_GROUPS:-1 2 3 4 5 6 7 8};do
        [[ $group =~ ^[1-8]$ ]]
        swaymsg -q output HEADLESS-1 scale 1
        "$bin" cho --grupo="$group" >"$out/$theme-$group.log" 2>&1 & app=$!
        for n in {1..120};do
            if swaymsg -t get_tree | jq -e --argjson p "$app" '..|objects|select(.pid==$p and .app_id=="cho")' >/dev/null;then break;fi
            sleep .1
        done
        kill -0 "$app"
        for scale in ${OKAMI_TEST_SCALES:-1 2}; do
            [[ $scale =~ ^(1|1\.25|1\.5|1\.75|2)$ ]]
            swaymsg -q output HEADLESS-1 scale "$scale"
            sleep .2
            swaymsg -q "[pid=$app] floating enable"
            for n in {1..25};do
                swaymsg -q "[pid=$app] resize set 720 450, move position center"
                sleep .15
                if swaymsg -t get_tree | jq -e --argjson p "$app" '..|objects|select(.pid==$p and .rect.width==720 and .rect.height==450)' >/dev/null;then break;fi
            done
            sleep .4
            swaymsg -t get_tree | jq -e --argjson p "$app" '..|objects|select(.pid==$p and .rect.width==720 and .rect.height==450)' >/dev/null
            grim -s .6 "$out/$theme-$group-$scale-window.png"
            swaymsg -q "[pid=$app] fullscreen enable"
            sleep .4
            grim -s .35 "$out/$theme-$group-$scale-full.png"
            swaymsg -q "[pid=$app] fullscreen disable"
        done
        swaymsg -q "[pid=$app] kill"
        wait "$app" || true
        unset app
        echo "$theme $group OK"
    done
done
