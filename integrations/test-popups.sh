#!/usr/bin/env bash
# Usage: test-popups.sh /path/to/okami /private/new-output-directory
# Keep captures private. The network and system pages may show local identifiers.
set -euo pipefail
umask 077
bin=$(realpath "${1:?Informe o executável}")
out=$(realpath -m "${2:?Informe um diretório novo para as capturas}")
for tool in sway swaymsg jq grim dbus-daemon gdbus wtype; do command -v "$tool" >/dev/null; done
mkdir "$out"
root=$(mktemp -d)
export HOME=$root XDG_RUNTIME_DIR=$root XDG_CONFIG_HOME=$root/config XDG_CACHE_HOME=$root/cache XDG_STATE_HOME=$root/state XDG_DATA_HOME=$root/data XDG_CURRENT_DESKTOP=sway
unset DISPLAY WAYLAND_DISPLAY SWAYSOCK HYPRLAND_INSTANCE_SIGNATURE
export DBUS_SESSION_BUS_ADDRESS=unix:path=$root/bus DBUS_SYSTEM_BUS_ADDRESS=unix:path=$root/bus
cleanup(){
    for pid in "${tray:-}" "${keys:-}" "${daemon:-}" "${app:-}" "${wm:-}" "${bus:-}"; do
        if [[ -n "$pid" ]]; then kill "$pid" 2>/dev/null || true; fi
    done
    if ! mountpoint -q "$root/gvfs" && ! mountpoint -q "$root/doc";then rm -rf --one-file-system -- "$root";fi
}
trap cleanup EXIT
bus=$(dbus-daemon --session --address="$DBUS_SESSION_BUS_ADDRESS" --fork --print-pid)
printf 'output HEADLESS-1 mode 1280x800\ndefault_border none\nseat seat0 fallback true\nxwayland disable\n' >"$root/sway.conf"
WLR_BACKENDS=headless WLR_RENDERER=pixman WLR_LIBINPUT_NO_DEVICES=1 sway -c "$root/sway.conf" >"$out/compositor.log" 2>&1 & wm=$!
export SWAYSOCK="$root/sway-ipc.$UID.$wm.sock"
for n in {1..60}; do [[ -S "$SWAYSOCK" && -S "$root/wayland-1" ]] && break; sleep .1; done
test -S "$SWAYSOCK"
export WAYLAND_DISPLAY=wayland-1
mkdir "$root/bin"
ln -s /usr/bin/true "$root/bin/hyprctl"
export PATH="$root/bin:$PATH"
swaymsg -q output HEADLESS-1 scale 2
sleep .3
"$bin" suzu --daemon >"$out/daemon.log" 2>&1 & daemon=$!
sleep .7
"$bin" suzu --dnd-on
for i in {1..6}; do notify-send "Teste $i" "Texto de exemplo"; done
python3 "$(dirname "$0")/fixture-tray.py" >"$out/tray.log" 2>&1 & tray=$!
gdbus wait --session --timeout 5 org.okami.TestTray
for name in fumi koma keyboard obi suzu; do
    case "$name" in
        fumi) args=(fumi --note Teste);;
        koma) args=(koma --tab volumes);;
        keyboard) args=(cho --keyboard-popup);;
        obi) args=(obi --tray-menu org.okami.TestTray /Menu 639 640);;
        suzu) args=(suzu --toggle);;
    esac
    "$bin" "${args[@]}" >"$out/$name.log" 2>&1 & app=$!
    for attempt in {1..20}; do
        sleep .25
        grim -s 1 "$out/$name.png"
        python3 -c 'from PIL import Image;import sys;sys.exit(not Image.open(sys.argv[1]).convert("RGB").getbbox())' "$out/$name.png" && break
    done
    if [[ $name != suzu ]]; then kill "$app"; fi
    wait "$app" || true
    unset app
    sleep .3
done
kill "$daemon"
wait "$daemon" || true
unset daemon
# Send only to the private compositor socket created above.
"$bin" fumi --note Teclado >"$out/typing.log" 2>&1 & app=$!
sleep 1
"$bin" cho --keyboard-popup >"$out/keys.log" 2>&1 & keys=$!
sleep 1
python3 - "$root" <<'PYTHON'
from pathlib import Path
import socket
import struct
import sys
import time

root = Path(sys.argv[1])
pointer = socket.socket(socket.AF_UNIX)
pointer.settimeout(3)
pointer.connect(str(root / "wayland-1"))

def send(obj, opcode, *args):
    body = b"".join(struct.pack("I", v) if isinstance(v, int) else v for v in args)
    pointer.sendall(struct.pack("II", obj, (8 + len(body)) << 16 | opcode) + body)

# wl_display.get_registry and sync
send(1, 1, 2)
send(1, 0, 3)
stream = pointer.makefile("rb")
found = False
while True:
    obj, header = struct.unpack("II", stream.read(8))
    data = stream.read((header >> 16) - 8)
    if obj == 3:
        break
    if obj == 2:
        name, length = struct.unpack("II", data[:8])
        if data[8:8+length-1] == b"zwlr_virtual_pointer_manager_v1":
            send(2, 0, name, length, data[8:-4], 1, 4)
            send(4, 0, 0, 5)
            found = True
assert found, "Compositor sem protocolo de ponteiro virtual"
time.sleep(.3)
# A, B, left arrow, A and Close on a 640 x 400 logical output.
for x, y in [(554, 134), (58, 134), (86, 266), (298, 310), (447, 354), (86, 266), (600, 134)]:
    for opcode, args in [(1,(x,y,640,400)),(2,(272,1)),(2,(272,0))]:
        send(5, opcode, int(time.monotonic()*1000) % 2**32, *args)
        send(5, 4)
        time.sleep(.075)
time.sleep(.4)
notes = list(root.glob("**/Fumi/Teclado.md"))
assert len(notes)==1 and notes[0].read_text()=="aab", ("Falha na digitação ou no direcional", [n.read_text() for n in notes])
PYTHON
if kill -0 "$keys" 2>/dev/null;then echo 'O teclado não fechou'; exit 1;fi
wait "$keys"
unset keys
kill "$app"
wait "$app" || true
unset app
echo 'Teclado, seta esquerda e fechamento OK'
# Open a blank draft beside a saved note, discard it, then trash the saved note.
"$bin" fumi --note Rascunho >"$out/draft.log" 2>&1 & app=$!
sleep 1
wtype -M ctrl -s 80 -k w -s 80 -m ctrl
sleep .25
test -f "$root/Fumi/Teclado.md"
wtype -M ctrl -s 80 -k w -s 80 -m ctrl
sleep .5
test ! -f "$root/Fumi/Teclado.md"
test ! -f "$root/Fumi/Rascunho.md"
kill "$app"
wait "$app" || true
unset app
echo 'Descarte e lixeira OK'

# Finish every operation before the 350 ms debounce expires.
"$bin" fumi --note Primeira >"$out/autosave.log" 2>&1 & app=$!
sleep 1
wtype -s 100 abc -s 60
kill -TERM "$app"
for _ in {1..50}; do kill -0 "$app" 2>/dev/null || break; sleep .05; done
if kill -0 "$app" 2>/dev/null; then echo 'SIGTERM sem resposta'; exit 1; fi
wait "$app"
unset app
test "$(cat "$root/Fumi/Primeira.md")" = abc
"$bin" fumi --note Segunda >>"$out/autosave.log" 2>&1 & app=$!
sleep 1
wtype -s 100 def -s 60 -k Tab -s 100
test "$(cat "$root/Fumi/Segunda.md")" = def
wtype -s 100 x -s 60 -M ctrl -k w -m ctrl -s 100
sleep .5
test ! -e "$root/Fumi/Primeira.md"
test "$(cat "$root/Fumi/Segunda.md")" = def
wtype -s 100 g -s 60 -k Escape
for _ in {1..50}; do kill -0 "$app" 2>/dev/null || break; sleep .05; done
if kill -0 "$app" 2>/dev/null; then echo 'Escape sem resposta'; exit 1; fi
wait "$app"
unset app
test "$(cat "$root/Fumi/Segunda.md")" = defg
echo 'Fumi OK — SIGTERM, troca, exclusão e Escape com edição pendente'
OKAMI_PRIVATE_SWAY=1 python3 "$(dirname "$0")/test-obi-reconnect.py" "$bin"

python3 - "$out" <<'PYTHON'
from pathlib import Path
from PIL import Image
import sys
for path in Path(sys.argv[1]).glob("*.png"):
    im=Image.open(path).convert("RGB")
    box=im.getbbox()
    assert box and box[0]>0 and box[1]>0 and box[2]<im.width and box[3]<im.height,(path,box)
    if path.name=="obi.png": assert 630 <= box[2] <= 636, box
    print(path.name,box)
PYTHON
