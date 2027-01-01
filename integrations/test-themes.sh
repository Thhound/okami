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
themes=(acid riot catppuccin gruvbox nord dracula tokyonight rosepine onedark solarized kanagawa nightfox ayu githubdark latte)
apps=(cho fumi hibiki koma mado miru myaku obi suzu tana)
catalog=$("$bin" theme)
[[ $(grep -Ec '\[(escuro|claro )\]' <<<"$catalog") == 15 ]]
for id in "${themes[@]}"; do
    "$bin" theme "$id" >/dev/null
    catalog=$("$bin" theme)
    grep -Fxq "Tema global: $id" <<<"$catalog"
    [[ $(grep -Ec -- "-> +$id +\\(global\\)" <<<"$catalog") == 10 ]]
done
for app in "${apps[@]}"; do
    "$bin" theme riot --app "$app" >/dev/null
    grep -Eq "^ +$app +-> +riot +\\(override\\)" <<<"$("$bin" theme)"
    "$bin" theme global --app "$app" >/dev/null
    grep -Eq "^ +$app +-> +latte +\\(global\\)" <<<"$("$bin" theme)"
done
echo '15 temas e 10 aplicativos OK'
