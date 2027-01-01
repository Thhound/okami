#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
bin="$HOME/.local/bin"
data="${XDG_DATA_HOME:-$HOME/.local/share}"
config="${XDG_CONFIG_HOME:-$HOME/.config}"
src="${1:-${CARGO_TARGET_DIR:-target}/release/okami}"
test -x "$src"
mkdir -p "$bin" "$data/applications" "$data/dbus-1/services"
backup=$(mktemp -d "$data/okami-before-riot-XXXXXXXX")
echo "Backup $backup"
for item in "$bin/okami" "$bin/okami-keyboard" "$data/applications/okami-keyboard.desktop" "$data/applications/fumi.desktop" "$data/applications/tana.desktop" "$config/hypr/hyprland.lua" "$config/hypr/okami_shortcuts.lua" "$data/dbus-1/services/org.freedesktop.FileManager1.service";do
    if test -f "$item";then cp -p "$item" "$backup/";fi
done
tmp=$(mktemp "$bin/.okami.XXXXXX")
install -m755 "$src" "$tmp"
mv -f "$tmp" "$bin/okami"
for app in obi cho mado miru myaku suzu hibiki tana koma fumi;do
    if [[ ! -e "$bin/$app" && ! -L "$bin/$app" ]];then ln -s okami "$bin/$app";fi
done
sed "s|^Exec=.*|Exec=\"$bin/fumi\" --toggle|" integrations/fumi.desktop > "$data/applications/fumi.desktop"
sed "s|^Exec=.*|Exec=\"$bin/tana\" %U|" integrations/tana.desktop > "$data/applications/tana.desktop"
if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "$data/applications" 2>/dev/null || true
fi
service="$data/dbus-1/services/org.freedesktop.FileManager1.service"
if [[ "$(xdg-mime query default inode/directory)" == tana.desktop && ! -e "$service" ]];then
    printf '# Okami FileManager1\n[D-BUS Service]\nName=org.freedesktop.FileManager1\nExec="%s/okami" tana --file-manager-service\n' "$bin" >"$service"
fi
if [[ -f "$config/hypr/hyprland.lua" && ${2:-} == --shortcuts ]];then
    install -m644 integrations/okami_shortcuts.lua "$config/hypr/"
    if ! grep -q okami_shortcuts "$config/hypr/hyprland.lua";then
        printf '\n-- Okami\nrequire("okami_shortcuts")\n' >> "$config/hypr/hyprland.lua"
    fi
fi
sed "s|^Exec=.*|Exec=\"$bin/cho\" --keyboard|" integrations/okami-keyboard.desktop > "$data/applications/okami-keyboard.desktop"

if systemctl --user is-active --quiet suzu.service; then
    systemctl --user restart suzu.service
fi
waybar="$config/waybar/config.jsonc"
if [[ -f "$waybar" ]] && grep -Fq "$bin/cho --toggle --tab audio" "$waybar"; then
    cp -p "$waybar" "$backup/"
    sed -i 's|/cho --toggle --tab audio"|/koma --toggle --tab volumes"|' "$waybar"
fi
