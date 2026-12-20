"""Capture one deterministic WindRest Haven trades playthrough in an isolated save directory.

python -B capture.py installed --exe
python -B capture.py source --locale en
python -B capture.py smoke --quick
"""
from argparse import ArgumentParser
from pathlib import Path
from tempfile import TemporaryDirectory
import hashlib
import json
import re
import shutil
import subprocess

ROOT = Path(__file__).resolve().parent
REPO = ROOT.parents[2]
GAME = REPO.parent / "age-examples/games/windrest-haven"
RUNTIME = REPO / "crates/autographics-auto-driver/target/release/age-2d-window.exe"

JOBS = {
    "lumber": ("伐木", "松风林", "pine_woods", "wood", [(12.5, 10.5), (7.5, 10.5)]),
    "fruit": ("摘果", "松风林", "pine_woods", "fruit", [(18.5, 10.5), (8.5, 19.5)]),
    "herbs": ("采集", "松风林", "pine_woods", "herb", [(11.5, 13.5), (5.5, 10.5)]),
    "shore": ("赶海", "潮汐湾", "tide_shore", "shell", [(15.5, 13.5), (7.5, 15.5)]),
    "fishing": ("钓鱼", "潮汐湾", "tide_shore", None, [(9.5, 18.45)] * 2),
    "mining": ("采矿", "灵石矿洞", "spirit_cave", None, [(8., 4.8), (3., 12.5)]),
    "combat": ("战斗", "灵石矿洞", "spirit_cave", None, [(7.55, 13.8), (7.95, 13.8)]),
    "cook": ("烹饪", "农舍", "cottage", None, [(9.6, 8.25)] * 2),
}
MENTORS = {
    "woodcutter_lin": ("林师傅", "松风林", "pine_woods", 15.35, 11.05),
    "fisherman_yu": ("余船长", "潮汐湾", "tide_shore", 13.65, 11.05),
    "cook_mei": ("梅大厨", "农舍", "cottage", 9.35, 7.05),
}

# Actor centres in viewport percentages for the optional 2x close-ups.
FOCUS = {
    "lumber": [(50, 41), (34, 41)], "fruit": [(50, 41), (39, 69)],
    "herbs": [(50, 41), (24, 41)], "shore": [(50, 41), (34, 41)],
    "fishing": [(50, 60)] * 2, "mining": [(36, 34), (11, 43)],
    "combat": [(34, 54), (36, 54)], "cook": [(50, 59)] * 2,
}


class Tour:
    def __init__(self, project, locale):
        self.project = project
        self.actions = []
        self.chapters = []
        self.add("set_viewport", width=1280, height=720)
        self.add("set_locale", locale=locale)
        self.step(2)

    def add(self, op, **kw):
        self.actions.append(dict(op=op, **kw))

    def act(self, *names):
        for name in names:
            self.add("dispatch_ui_action", action=name)

    def step(self, n=1, dt=.06):
        self.add("step", steps=n, dt=dt)

    def warp(self, zone, x, y):
        # Only reposition the player. No inventory, progress, enemy or resource edits.
        self.add("warp_zone", zone=zone, spawn=[round(x, 3), round(y, 3)])
        self.step()

    def node(self, zone, kind, index, fallback):
        node_id = f"trade_{kind}_{index}"
        props = self.project["zones"].get(zone, {}).get("props", [])
        point = next((p for p in props if p["id"] == node_id), None)
        x, y = (point["world_pos"][0], point["foot_y"]) if point else fallback
        self.warp(zone, x - .96, y + .08)
        self.add("move", dx=1., dy=0., steps=1, dt=.03)

    def cap(self, name):
        self.add("capture", label=name)
        return name + ".png"

    def chapter(self, key, name, group, place, frames, improved=None, **kw):
        self.chapters.append(dict(key=key, name=name, group=group, place=place,
                                  frames=frames, improved=improved or [], **kw))

    def visit(self):
        for npc, (title, place, zone, x, y) in MENTORS.items():
            self.warp(zone, x, y)
            if zone != "cottage":
                self.chapter(zone, place, "风物", "场景", [self.cap(zone)])
            self.add("trigger_node_interact", arg="e")
            lines = [self.cap(npc + "_intro")]
            self.act("dlg_choose_0")
            lines.append(self.cap(npc + "_a"))
            self.act("dlg_choose_0", "dlg_choose_1")
            lines.append(self.cap(npc + "_b"))
            self.act("dlg_choose_1", "key_esc")
            self.chapter(npc, title, "乡亲", place, lines)

    def fish(self, prefix):
        # First advance ordinary world time to capture the cast itself. Then give
        # reel button inputs at the same cadence as verify_p7c.py, without warping time.
        self.act("key_fish")
        frames = []
        for n in range(9):
            frames.append(self.cap(f"{prefix}_{n:02}"))
            self.step(1, .05)
        self.step(10, .05)
        frames.append(self.cap(prefix + "_09"))
        self.add("step_fishing", hold_reel=True, steps=1, dt=.05)
        bar, velocity, fish, drift, seed = .35, 0., .45, 0., 15 * 13 + 7
        for tick in range(44):
            hold = bar < fish - .10
            velocity = max(-1.8, min(1.8, velocity + (2.4 if hold else -1.9) * .05))
            bar += velocity * .05
            if bar <= 0:
                bar, velocity = 0., max(0., velocity)
            elif bar >= .72:
                bar, velocity = .72, min(0., velocity)
            seed = (seed * 6364136223846793005 + 1442695040888963407) & ((1 << 64) - 1)
            noise = (seed >> 40) / (1 << 24) - .5
            drift = max(-.65, min(.65, drift * .90 + (noise * .9 + (.45 - fish) * .65) * .05))
            fish = max(.05, min(.90, fish + drift * .05))
            self.add("step_fishing", hold_reel=hold, steps=1, dt=.05)
            if tick % 6 == 2:
                frames.append(self.cap(f"{prefix}_{len(frames):02}"))
        self.step(4)
        frames.append(self.cap(prefix + "_catch"))
        self.step(12)
        return frames

    def work(self, key, tier):
        _, _, zone, kind, points = JOBS[key]
        self.node(zone, kind, tier, points[tier - 1])
        prefix = f"{key}_t{tier}"
        if key == "fishing":
            return self.fish(prefix)
        if key == "cook" and tier == 1:
            self.act("key_j", "trade_lessons", "trade_cook")
        else:
            self.act("key_attack" if key == "combat" else "trade_use")
        frames = []
        for n in range(11):
            frames.append(self.cap(f"{prefix}_{n:02}"))
            self.step()
        self.step(8)
        return frames

    def harvest_extra(self, key, kind, index, xy):
        self.node(JOBS[key][2], kind, index, xy)
        self.act("trade_use")
        self.step(4)
        pic = self.cap(kind + "_extra")
        self.step(14)
        return pic

    def play(self):
        self.visit()
        self.act("key_j")
        book = [self.cap("journal")]
        self.act("trade_lessons")
        lessons = [self.cap("lessons")]
        self.act("key_esc")
        claims, tools = [], []
        for key, (name, place, *_) in JOBS.items():
            self.act("key_j", "trade_select_" + key, "key_esc")
            first = self.work(key, 1)
            self.act("key_j", "trade_select_" + key, "trade_upgrade")
            tools.append(self.cap("upgrade_" + key))
            self.act("trade_lessons")
            claims.append(self.cap("lesson_" + key))
            self.act("trade_claim")
            if key == "combat":
                claims.append(self.cap("lesson_upgrade"))
                self.act("trade_claim")
            self.act("key_esc")
            second = self.work(key, 2)
            job = self.project.get("trades", {}).get("jobs", {}).get(key, {})
            labels = [t[0] for t in job.get("tools", [])]
            self.chapter(key, name, "百工", place, first, second, tools=labels, focus=FOCUS[key])
            if key == "herbs":
                self.node("pine_woods", "herb", 3, (22.5, 10.5))
                self.act("trade_use")
                self.step(18)
                flower = self.harvest_extra(key, "flower", 1, (15.5, 13.5))
                self.chapter("flower", "野花", "风物", place, [flower])
            if key == "shore":
                crab = self.harvest_extra(key, "crab", 1, (18.5, 12.5))
                self.chapter("crab", "沙蟹", "风物", place, [crab])
                self.act("key_8", "key_use_item")
                self.step(16)
            if key == "mining":
                self.act("key_9", "key_use_item")
                self.step(16)
        self.act("save_game")
        self.step(2)
        # Cross midnight to change the live state, then reload the original save
        # and retry a depleted tree. Its action counter must not increase.
        self.act("key_n")
        self.step(4)
        self.act("load_game")
        self.step(2)
        self.act("key_j", "trade_select_lumber", "key_esc")
        self.node("pine_woods", "wood", 1, (12.5, 10.5))
        self.act("trade_use")
        self.step(14)
        self.act("key_j")
        book.append(self.cap("journal_loaded"))
        self.act("trade_lessons")
        lessons.append(self.cap("lessons_done"))
        self.chapter("journal", "百工手札", "手札", "职业与熟练度", book)
        self.chapter("upgrades", "道具升级", "手札", "八件道具", tools)
        self.chapter("lessons", "乡里手札", "手札", "委托与食谱", lessons)
        self.chapter("claims", "学徒委托", "手札", "九项委托", claims)
        return self

    def regrowth(self):
        self.act("key_j", "trade_select_lumber", "key_esc")
        for attempt in range(3):
            if attempt == 2:
                self.act("key_n")
                self.step(2)
            self.node("pine_woods", "wood", 1, (12.5, 10.5))
            self.act("trade_use")
            self.step(15)
        self.act("key_j")
        return self


def verify_report(r, locale, regrowth=False):
    kv = r["script_kv"]
    summary = {k: v for k, v in kv.items() if k.startswith(("trade.tier.", "trade.count."))}
    summary.update({k: kv.get(k) for k in ("trade.claimed", "trade.depleted")})
    summary.update({k: r.get(k) for k in ("day", "save_verified", "gold", "stamina",
                                         "dialogue_lines_shown", "fish_caught_count")})
    print(json.dumps(summary), flush=True)
    assert r["script_error_count"] == 0, r["last_script_error"]
    assert r["active_locale"] == locale and r["pass_outs"] == 0
    if regrowth:
        assert r["day"] == 16 and kv["trade.count.lumber"] == "2"
        assert kv["trade.depleted"] == "1" and kv["trade.tier.lumber"] == "1"
        return
    assert {"pine_woods", "tide_shore", "cottage", "spirit_cave"} <= set(r["visited_zones"])
    assert r["dialogue_lines_shown"] >= 12, "Some mentor choices were not visited"
    assert r["day"] == 15 and r["save_verified"] and r["disk_save_path"]
    for key in JOBS:
        count = {"herbs": 4, "shore": 3}.get(key, 2)
        assert kv["trade.count." + key] == str(count), f"wrong action count for {key}"
        assert kv["trade.tier." + key] == "2", f"tool upgrade failed for {key}"
    assert kv["trade.claimed"] == "9" and kv["trade.depleted"] == "13"
    assert r["fish_caught_count"] == 2 and r["inventory_counts"].get("river_crucian", 0) >= 1


def verify_frames(folder, chapters, report):
    hashes = {entry["label"] + ".png": entry["sha256"] for entry in report["captures"]}
    for name, sha in hashes.items():
        data = (folder / name).read_bytes()
        assert data[16:24] == bytes.fromhex("00000500000002d0"), name
        assert hashlib.sha256(data).hexdigest() == sha, name
    for c in chapters:
        base, improved = c["frames"], c["improved"]
        if improved:
            assert len(base) == len(improved) and len(base) >= 10
            for clip in (base, improved):
                assert len({hashes[name] for name in clip}) >= 4, clip
            assert all(hashes[a] != hashes[b] for a, b in zip(base, improved)), c["key"]
        elif c["group"] == "乡亲":
            assert len({hashes[name] for name in base}) == 3
    print(f"{len(hashes)} captures checked at 1280x720.")


def execute(args, folder, project):
    with TemporaryDirectory(dir=ROOT, prefix="_sandbox_") as tmp:
        work = Path(tmp)
        if args.exe:
            shutil.copy2(args.exe, work / "WindRestHaven.exe")
            cmd = [work / "WindRestHaven.exe"]
        else:
            game = work / "game"
            for part in ("assets", "scripts", "ui", "data", "zones"):
                shutil.copytree(GAME / part, game / part)
            shutil.copy2(GAME / "project.json", game)
            cmd = [args.runtime, "--project", game]
        reports = {}
        tour = Tour(project, args.locale).play()
        for key, script in [("regrowth", Tour(project, args.locale).regrowth()), ("play", tour)]:
            path = folder / (key + ".json")
            report = folder / (key + "_report.json")
            log = folder / (key + ".log")
            actions = [a for a in script.actions if a["op"] != "capture" or not args.quick]
            path.write_text(json.dumps(actions, indent=2), encoding="utf-8")
            with log.open("wb") as stream:
                p = subprocess.run([*cmd, "--script", path, "--out-dir", folder, "--report", report],
                                   cwd=work, timeout=240, stdout=stream, stderr=subprocess.STDOUT)
            if p.returncode:
                raise RuntimeError(f"{log}\n{log.read_text(encoding='utf-8', errors='replace')[-1700:]}")
            reports[key] = json.loads(report.read_bytes())
        verify_report(reports["play"], args.locale)
        verify_report(reports["regrowth"], args.locale, regrowth=True)
        if not args.quick:
            verify_frames(folder, tour.chapters, reports["play"])
            manifest = dict(locale=args.locale, chapters=tour.chapters)
            (folder / "manifest.js").write_text("window.REEL=" + json.dumps(manifest, ensure_ascii=False) + ";",
                                                encoding="utf-8")
            print((ROOT / "index.html").as_uri() + "?set=" + args.name)


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("name", nargs="?", default="installed")
    parser.add_argument("--exe", nargs="?", type=Path, const=GAME / "WindRestHaven.exe")
    parser.add_argument("--runtime", type=Path, default=RUNTIME)
    parser.add_argument("--locale", choices=("zh_CN", "en"), default="zh_CN")
    parser.add_argument("--quick", action="store_true", help="exercise progression without rendering frames")
    parser.add_argument("--plan", action="store_true", help="check script generation without launching the game")
    args = parser.parse_args()
    if not re.fullmatch(r"[a-zA-Z0-9_-]+", args.name):
        parser.error("expected a plain capture set name")
    if args.exe:
        args.exe = args.exe.resolve()
    args.runtime = args.runtime.resolve()
    project = json.loads((GAME / "project.json").read_bytes())
    if args.plan:
        tour = Tour(project, args.locale).play()
        frames = [a["label"] for a in tour.actions if a["op"] == "capture"]
        used = [pic for c in tour.chapters for pic in c["frames"] + c["improved"]]
        assert len(set(frames)) == len(frames)
        assert set(used) == {f + ".png" for f in frames}
        print(len(tour.actions), "steps", len(frames), "frames", len(tour.chapters), "chapters")
        return
    folder = ROOT / args.name
    folder.mkdir(exist_ok=True)
    execute(args, folder, project)
    print("PASS", args.name)


if __name__ == "__main__":
    main()
