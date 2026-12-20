"""Use the actual on-screen journal buttons. Test the same UI at two window sizes."""
from pathlib import Path
from tempfile import TemporaryDirectory
import json, shutil, subprocess, sys

root = Path(__file__).resolve().parent
game = root.parents[2].parent / "age-examples/games/windrest-haven"
runtime = Path(sys.argv[1]).resolve()
def check(locale,scale):
    actions = [dict(op="set_viewport",width=int(1280*scale),height=int(720*scale)),
               dict(op="set_locale",locale=locale),dict(op="step",steps=2,dt=.05)]
    def click(x,y):
        actions.extend([dict(op="ui_click",px=[x*scale,y*scale]),dict(op="step",steps=2,dt=.05)])
    def cap(label):
        actions.append(dict(op="capture",label=label))
    click(766,35)
    click(192,247)
    click(703,491)
    cap("destination")
    actions.append(dict(op="trigger_node_interact",arg="e"))
    actions.append(dict(op="step",steps=16,dt=.05))
    click(767,35)
    cap("ready")
    click(1020,488)
    click(305,585)
    cap("claim")
    click(508,489)
    click(1040,586)
    click(766,35)
    click(225,399)
    cap("seaside")
    click(701,493)
    actions.append(dict(op="trigger_node_interact",arg="e"))
    actions.extend([dict(op="step",steps=16,dt=.05),dict(op="dispatch_ui_action",action="key_bag")])
    cap("bag")
    out = root / ("pointer_"+locale)
    out.mkdir(exist_ok=True)
    script,report = out/"script.json",out/"report.json"
    script.write_text(json.dumps(actions))
    with TemporaryDirectory(dir=root) as tmp:
        run=Path(tmp)
        if runtime.name == "age-2d-window.exe":
            cmd=[runtime,"--project",game]
        else:
            target=run/"WindRestHaven.exe"
            shutil.copy2(runtime,target)
            cmd=[target]
        subprocess.run([*cmd,"--script",script,"--out-dir",out,"--report",report],check=True,
                       cwd=run,stdout=subprocess.DEVNULL,timeout=90)
        r=json.loads(report.read_bytes())
    print(locale,scale,r.get("ui_actions_triggered"),r["current_map"],r["gold"])
    assert r["script_error_count"]==0
    assert r["script_kv"]["trade.tier.lumber"]=="2"
    assert r["script_kv"]["trade.claimed"]=="1"
    assert r["script_kv"]["trade.count.shore"]=="1"
    assert r["gold"]==255 and r["current_map"]=="tide_shore"
    print("PASS",locale)
check("zh_CN",1.)
check("en",1.5)
