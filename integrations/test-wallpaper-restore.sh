#!/usr/bin/env bash
# Requires Wayland and systemd --user. Only use while no user animation is active.
set -euo pipefail
bin=$(realpath "${1:?Caminho do executável okami}")
unit=okami-wallpaper.service
if systemctl --user is-active --quiet "$unit";then echo 'Animação já em uso';exit 77;fi
tmp=$(mktemp -d)
cleanup_wallpaper_test() {
    systemctl --user stop "$unit" 2>/dev/null || true
    rm -rf -- "$tmp"
}
trap cleanup_wallpaper_test EXIT
mkdir -p "$tmp/.config/okami"
ffmpeg -loglevel error -f lavfi -i color=c=black:s=160x90:d=1 "$tmp/papel de teste.mp4"
printf '%s' "$tmp/papel de teste.mp4" > "$tmp/.config/okami/animated-wallpaper"
HOME="$tmp" "$bin" cho --restore-wallpaper
pid=$(systemctl --user show -p MainPID --value "$unit")
test "$pid" -gt 1
HOME="$tmp" "$bin" cho --restore-wallpaper
test "$pid" = "$(systemctl --user show -p MainPID --value "$unit")"
echo 'Restauração sem duplicação OK'
