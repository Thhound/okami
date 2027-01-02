#!/usr/bin/env bash
set -euo pipefail
bin=$(realpath "${1:?Caminho do executável okami}")
root=$(mktemp -d)
trap 'rm -rf -- "$root"' EXIT
export HOME="$root" XDG_CONFIG_HOME="$root/.config" XDG_RUNTIME_DIR="$root" XDG_STATE_HOME="$root/state"
unset HYPRLAND_INSTANCE_SIGNATURE WAYLAND_DISPLAY DISPLAY
mkdir -p "$HOME/.config/okami" "$root/bin"
ln -s /usr/bin/true "$root/bin/hyprctl"
export PATH="$root/bin:$PATH"
themes=(washi sumi latte catppuccin tokyonight gruvbox nord rosepine kanagawa dracula)
apps=(cho fumi hibiki koma mado miru myaku obi suzu tana)
catalog=$("$bin" theme)
[[ $(grep -Ec '\[(escuro|claro )\]' <<<"$catalog") == 10 ]]
for id in "${themes[@]}"; do
    "$bin" theme "$id" >/dev/null
    catalog=$("$bin" theme)
    grep -Fxq "Tema global: $id" <<<"$catalog"
    [[ $(grep -Ec -- "-> +$id +\\(global\\)" <<<"$catalog") == 10 ]]
done
for app in "${apps[@]}"; do
    "$bin" theme washi --app "$app" >/dev/null
    grep -Eq "^ +$app +-> +washi +\\(override\\)" <<<"$("$bin" theme)"
    "$bin" theme global --app "$app" >/dev/null
    grep -Eq "^ +$app +-> +dracula +\\(global\\)" <<<"$("$bin" theme)"
done
echo '10 temas e 10 aplicativos OK'
