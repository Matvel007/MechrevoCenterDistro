"""After cargo build --locked, run python tests/rates.py. No desktop required."""
import os
from pathlib import Path
import subprocess
import tempfile


def check(answer, external, expected, final, fail=False):
    with tempfile.TemporaryDirectory() as folder:
        root = Path(folder)
        mode = root / "mode"
        mode.write_text("4")
        doctor = root / "kscreen-doctor"
        doctor.write_text("""#!/usr/bin/env python3
import json, sys, os
from pathlib import Path
mode = Path("mode")
if sys.argv[1] == "-j":
    print(json.dumps({"outputs":[{"enabled":True, "connected":True, "name":"panel",
        "id":1, "currentModeId":mode.read_text(), "modes":[
            {"id":str(i), "refreshRate":hz, "size":{"width":1280, "height":720}}
            for i,hz in [(4,60),(5,90),(6,120)]]}]}))
else:
    assert sys.argv[1] in ("output.panel.mode.4", "output.panel.mode.5")
    mode.write_text(sys.argv[1][-1])
    if os.environ["FAIL"] == "1": sys.exit(1)
""")
        doctor.chmod(0o700)
        env = dict(os.environ, XDG_CURRENT_DESKTOP="KDE", FAIL=str(int(fail)),
                   PATH=folder + os.pathsep + os.environ["PATH"])
        request = "panel:1:1280x720:4:[(4, 60.0), (5, 90.0), (6, 120.0)]:5"
        with subprocess.Popen([Path("target/debug/mechrevo").resolve(), "--rate-trial", request],
                              cwd=root, env=env, text=True, stdin=subprocess.PIPE,
                              stdout=subprocess.PIPE) as guard:
            if not fail:
                assert guard.stdout.readline().strip() == "ready"
                assert mode.read_text() == "5"
                if external:
                    mode.write_text("6")
            output, _ = guard.communicate(answer, timeout=10)
            assert output.strip() == expected, output
            assert mode.read_text() == final


check("keep\n", False, "rateKept", "5")
check("", False, "rateRestored", "4")
check("", True, "rateFailed", "6")
check("", False, "rateRestored", "4", fail=True)

# Outside KDE the provider must not run at all.
with tempfile.TemporaryDirectory() as folder:
    root = Path(folder)
    mode = root / "mode"
    mode.write_text("4")
    marker = root / "called"
    doctor = root / "kscreen-doctor"
    doctor.write_text(f"""#!/usr/bin/env python3
from pathlib import Path
Path({str(marker)!r}).write_text("called")
""")
    doctor.chmod(0o700)
    env = dict(os.environ, XDG_CURRENT_DESKTOP="GNOME", FAIL="0",
               PATH=folder + os.pathsep + os.environ["PATH"])
    request = "panel:1:1280x720:4:[(4, 60.0), (5, 90.0), (6, 120.0)]:5"
    guard = subprocess.run([Path("target/debug/mechrevo").resolve(), "--rate-trial", request],
                           cwd=root, env=env, text=True, capture_output=True, timeout=10)
    assert guard.returncode != 0 and guard.stdout.strip() == "rateFailed", guard
    assert not marker.exists(), "kscreen-doctor started outside KDE"
    assert mode.read_text() == "4"
