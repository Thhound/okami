"""Exercise the real bar on a private Wayland display and fake event socket."""
import os
from pathlib import Path
import socket
import subprocess
import sys
import tempfile
import time

if os.environ.get("OKAMI_PRIVATE_SWAY") != "1":
    sys.exit("Use a sessão privada de test-popups.sh")

display = Path(os.environ["WAYLAND_DISPLAY"])
if not display.is_absolute():
    display = Path(os.environ["XDG_RUNTIME_DIR"]) / display
with tempfile.TemporaryDirectory() as tmp, socket.socket(socket.AF_UNIX) as server:
    root = Path(tmp)
    directory = root / "hypr" / "reconnect"
    directory.mkdir(parents=True)
    server.bind(str(directory / ".socket2.sock"))
    server.listen()
    server.settimeout(8)
    env = dict(os.environ, HOME=tmp, XDG_RUNTIME_DIR=tmp, XDG_CONFIG_HOME=tmp,
               XDG_CACHE_HOME=tmp, XDG_DATA_HOME=tmp, XDG_STATE_HOME=tmp,
               WAYLAND_DISPLAY=str(display), HYPRLAND_INSTANCE_SIGNATURE="reconnect")
    proc = subprocess.Popen([sys.argv[1], "obi"], env=env)
    try:
        times = []
        for attempt in range(5):
            conn, _ = server.accept()
            with conn:
                times.append(time.monotonic())
                if attempt == 3:
                    conn.sendall(b"workspace>>1\n")
        intervals = [b - a for a, b in zip(times, times[1:])]
        print("Intervalos de reconexão", intervals)
        for observed, expected in zip(intervals, [.25, .5, 1, .25]):
            assert expected - .05 <= observed < expected + .2, intervals
    finally:
        proc.terminate()
        proc.wait(timeout=5)
