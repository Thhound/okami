#!/usr/bin/env bash
set -euo pipefail
export BIN=$(realpath "$1")
export TARGET=$(mktemp -d)
touch "$TARGET/ação com espaços.txt"
dbus-run-session -- bash -eu -c '
"$BIN" tana --file-manager-service &
service=$!
trap "kill $service 2>/dev/null || true" EXIT
sleep .5
gdbus call --session --dest org.freedesktop.FileManager1 --object-path /org/freedesktop/FileManager1 --method org.freedesktop.FileManager1.ShowItems "[\"file://$TARGET/a%C3%A7%C3%A3o%20com%20espa%C3%A7os.txt\"]" ""
sleep 2
python3 - "$service" "$TARGET" <<PY
import os, sys, signal
from pathlib import Path
pid,target=sys.argv[1:]
children=Path(f"/proc/{pid}/task/{pid}/children")
for task in children.parent.parent.iterdir():
    for child in (task/"children").read_text().split():
        args=Path(f"/proc/{child}/cmdline").read_bytes().decode().strip(chr(0)).split(chr(0))
        if args[1:]==["tana",target,"--select",target+"/ação com espaços.txt"]:
            os.kill(int(child),signal.SIGTERM)
            print("ShowItems OK")
            sys.exit(0)
sys.exit("ShowItems failed")
PY
'
