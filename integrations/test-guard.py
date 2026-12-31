"""Exercise the display fallback with a fake compositor, never touching the session."""
import os, re, subprocess, tempfile
from pathlib import Path
source = (Path(__file__).resolve().parents[1] / "crates/okami-cho/src/display_visual.rs").read_text()
script = re.search('r#"(if ! read .*?; fi)"#', source).group(1)
with tempfile.TemporaryDirectory() as d:
    fake = Path(d) / "hyprctl"
    fake.write_text('#!/bin/sh\nprintf "%s" "$2" > "$GUARD_RESULT"\n')
    fake.chmod(0o700)
    result = Path(d) / "result"
    env = dict(os.environ, PATH=d + ":" + os.environ["PATH"], GUARD_RESULT=str(result))
    for event in ["keep", "crash", "timeout"]:
        proc = subprocess.Popen(["bash", "-c", script, "guard", "old mode"], stdin=subprocess.PIPE, env=env)
        if event == "keep":
            proc.stdin.write(b"keep\n")
        if event != "timeout":
            proc.stdin.close()
        assert proc.wait(timeout=12) == 0
        assert result.exists() == (event != "keep")
        if result.exists():
            assert result.read_text() == "old mode"
            result.unlink()
        print(event, "OK")
