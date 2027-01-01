#!/usr/bin/env bash
# Run in an idle desktop session. Opens Cho and the keyboard briefly.
set -euo pipefail
bin=$(realpath "${1:?Caminho do executável okami}")
if pgrep -x cho >/dev/null || systemctl --user is-active --quiet okami-keyboard.service; then
    echo 'Cho ou teclado já aberto. Teste ignorado.'
    exit 77
fi
for tab in usuario temas visual audio mixer sistema rede tela apps pacotes okami tailscale sobre; do
    "$bin" cho --toggle --tab "$tab" &
    pid=$!
    sleep 1.5
    kill -0 "$pid"
    grep -Fx "$pid:$tab" "$XDG_RUNTIME_DIR/cho.pid"
    "$bin" cho --toggle --tab "$tab"
    sleep .5
    if kill -0 "$pid" 2>/dev/null; then echo "Falha ao fechar $tab"; exit 1; fi
done
"$bin" cho --keyboard
systemctl --user is-active okami-keyboard.service
"$bin" cho --keyboard
if systemctl --user is-active --quiet okami-keyboard.service; then exit 1; fi
echo 'Teclado OK'
