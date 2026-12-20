"""Verify that a slot written by the previous release loads in this release."""
from pathlib import Path
import json, subprocess, shutil, tempfile, sys

qa = Path(__file__).resolve().parent
old = qa.parent / "original/WindRestHaven.exe"
new = Path(sys.argv[1]).resolve()
with tempfile.TemporaryDirectory(dir=qa) as tmp:
    folder = Path(tmp)
    def run(exe, actions):
        app = folder / "WindRestHaven.exe"
        shutil.copy2(exe, app)
        script = folder / "script.json"
        report = folder / "report.json"
        script.write_text(json.dumps([dict(op="dispatch_ui_action", action=name) for name in actions]), encoding="utf8")
        report.unlink(missing_ok=True)
        subprocess.run([app, "--script", script, "--report", report, "--out-dir", folder], cwd=folder,
                       timeout=60, stdout=subprocess.DEVNULL, check=True)
        result = json.loads(report.read_bytes())
        assert not result["script_error_count"],result["last_script_error"]
        return result
    before = run(old, ["travel_bamboo_pasture","key_n","save_game"])
    slot = folder / before["disk_save_path"]
    assert slot.exists() and slot.is_relative_to(folder)
    original = slot.read_bytes()
    assert "extensions" not in json.loads(original)
    after = run(new, ["load_game","key_j"])
    assert after["save_verified"]
    for key in ["day","gold","current_map","inventory_counts"]:
        assert before[key] == after[key],key
    assert original == slot.read_bytes()
    assert after["script_kv"]["trade.tier.lumber"]=="1"
    assert after["script_kv"]["trade.claimed"]=="0"
    print("PASS previous EXE -> new EXE, day", after["day"],after["current_map"],"gold",after["gold"],"inventory",len(after["inventory_counts"]))
