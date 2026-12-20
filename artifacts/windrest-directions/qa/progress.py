"""Play seven in-game days in temporary, isolated save slots.

No profession levels, inventories, gold or enemies are injected. The first
day's slot is also written by the previous two-rank game to test migration.
"""
import argparse
import json
from pathlib import Path
import tempfile
from capture import ROOT, GAME, RUNTIME, PREVIOUS, act, setup, capture, prepare, run

JOBS = ["lumber", "fruit", "herbs", "shore", "fishing", "mining", "combat", "cook"]
PRICES = {1: 55, 3: 110, 6: 180}
SHIP = {1: 1, 2: 1, 3: 1, 4: 2, 5: 3}
REST = dict(op="step", steps=14, dt=.06)


def fish():
    def reel(hold=False, count=1):
        return dict(op="step_fishing", steps=count, dt=.05, hold_reel=hold)
    return [reel(False,20), reel(True), *(reel(k == "1") for k in "010101001" * 5)]


def day_actions(n, collect):
    actions = setup()
    if n > 1:
        actions += act("load_game", "key_n") + [REST]
    for key in JOBS:
        actions += act("key_j", "trade_select_" + key, "trade_travel")
        if key == "cook" and n == 1:
            actions += act("key_j", "trade_lessons", "trade_next_recipe", "trade_next_recipe", "trade_cook")
        else:
            actions += act("trade_use")
        if key == "fishing":
            actions += fish()
        actions += [REST]
        if key == "shore" and n in (1, 2, 4):
            # Dig sand crabs for seven servings of soup, keeping the shell
            # supplies needed for the shovel upgrades.
            actions += [dict(op="warp_zone",zone="tide_shore",spawn=[17.55,12.6])]
            actions += act("trade_use") + [REST]
        if n == 1:
            actions += act("key_j", "trade_lessons", "trade_claim")
            if key == "combat":
                actions += act("trade_claim")
            actions += act("key_esc")
        if n in PRICES:
            actions += act("key_j", "trade_select_" + key)
            if collect:
                actions.append(capture(f"day{n}_{key}_before"))
            actions += act("trade_upgrade")
            if collect:
                actions.append(capture(f"day{n}_{key}_after"))
            actions += act("key_esc")
    if n in SHIP:
        actions += [dict(op="ship_item", item_id="spirit_crystal", count=SHIP[n])]
    # Try too early, then try a fully upgraded tool again. Neither spends coins.
    if n in (2, 4, 7):
        actions += act("key_j", "trade_select_lumber", "trade_upgrade", "key_esc")
    return actions + act("save_game")


def state(r):
    kv = r["script_kv"]
    return {"ranks": [int(kv[f"trade.tier.{k}"]) for k in JOBS],
            "uses": [int(kv[f"trade.count.{k}"]) for k in JOBS],
            "claimed": int(kv["trade.claimed"]), "day": r["day"], "gold": r["gold"],
            "stamina": r["stamina"], "hp": r["player_hp"], "zone":r["current_map"],
            "inventory":r["inventory_counts"], "selected":kv["trade.selected"]}


def verify_day(n, r, prior, dry_run):
    s = state(r)
    print(f"day {s['day']}, ranks {s['ranks']}, successes {s['uses']}, claimed {s['claimed']}, "
          f"gold {s['gold']}, soup {s['inventory'].get('seafood_soup')}", flush=True)
    assert r["disk_save_path"] and r["script_error_count"] == 0
    assert s["day"] == 14 + n
    tier = 2 if n < 3 or dry_run else 3 if n < 6 else 4
    assert s["ranks"] == [tier] * 8
    assert s["claimed"] == 9
    assert s["uses"] == [n, n, n, n+sum(n >= d for d in (1,2,4)), n, n, n, n]
    assert r["fish_caught_count"] == 1
    if n > 1:
        assert r["save_verified"]
        due = 0 if dry_run else 8 * PRICES.get(n, 0)
        mint = prior["gold"] + SHIP.get(n - 1, 0) * 260 + r.get("loot_gold",0)
        # The combat hit may produce a loot drop before the save.
        assert s["gold"] - (mint - due) in (0, 25, 35), (s["gold"],mint,due)
    old_soup = 0 if n == 1 else prior["inventory"]["seafood_soup"]
    soup = 1 if n == 1 else prior["ranks"][-1]
    assert s["inventory"]["seafood_soup"] == old_soup + soup
    return s


def compare_inputs(cmd,work,folder):
    # At tier four, perform a real action at each side of one node, then use
    # the script preview sampler on the same game tick. Identical frame hashes
    # prove that input handling reached the same renderer, facing and tool.
    resources = {
        "lumber": ("pine_woods",12.5,10.5), "fruit": ("pine_woods",18.5,10.5),
        "herbs": ("pine_woods",11.5,13.5), "shore": ("tide_shore",15.5,13.5),
        "mining": ("spirit_cave",13.79,8.44)
    }
    piers = {"north":(14.3,17.7),"south":(14.6,14.3),
             "west":(8.65,18.45),"east":(12.5,15.8)}
    directions = {"north":(0,-1),"south":(0,1),"west":(-1,0),"east":(1,0)}
    script=setup()
    checks=[]
    for face,(dx,dy) in directions.items():
        script+=act("load_game","key_n")
        for key in JOBS:
            if key in resources:
                zone,x,y=resources[key]
                pos=[round(x-dx*1.28,2),round(y-dy*1.28,2)]
            elif key=="fishing":
                zone,pos="tide_shore",piers[face]
            elif key=="combat":
                zone,pos="moon_festival",[14.,14.2]
            else:
                zone,pos="cottage",[8.,8.55]
            script+=act("key_j","trade_select_"+key,"key_esc")
            script.append(dict(op="warp_zone",zone=zone,spawn=pos))
            script.append(dict(op="move",steps=1,dt=.03,dx=dx,dy=dy))
            script+=act("trade_use")
            label=f"{key}_{face}"
            checks.append(label)
            script.append(capture(label))
            script.append(dict(op="preview_trade",key=key,tier=4,direction=face,time=.12 if key=="fishing" else 0.))
            script.append(capture(label+"_expected"))
            script+=act("key_esc")
            script+=[REST]
    report=run(cmd,work,folder,"directions",script)
    hashes={row["label"]:row["sha256"] for row in report["captures"]}
    wrong=[key for key in checks if hashes[key]!=hashes[key+"_expected"]]
    assert not wrong,wrong
    print("PASS  All 32 real inputs match the corresponding tier 4 preview poses.")


def verify(args, work, folder):
    current = lambda: prepare(work,args.exe,args.runtime)
    old = prepare(work,args.previous,None)
    if not args.exe:
        # Standalone builds store saves in the working directory, while the
        # runtime uses the project folder. Both are private to this run.
        current()
    r = run(old,work,folder,"legacy",day_actions(1,False))
    expected = verify_day(1,r,None,True)
    slot = work / r["disk_save_path"]
    assert slot.is_file() and slot.resolve().is_relative_to(work)
    blob = slot.read_bytes()
    ext = json.loads(blob)["extensions"]
    assert "trades/v1" in ext and "ranks" not in json.loads(ext["trades/v1"])[0]
    if not args.exe:
        (work / "game" / "saves").mkdir(exist_ok=True)
        slot = work / "game" / "saves" / slot.name
        slot.write_bytes(blob)
    cmd = current()
    r = run(cmd,work,folder,"migration",setup() + act("load_game"))
    assert r["save_verified"] and state(r) == expected and slot.read_bytes() == blob
    print("PASS  Migrated prior release with all eight tier 2 tools and nine claims.",flush=True)
    if args.legacy_only:
        return
    # Start a new run on the current game without loading a slot. Saving
    # replaces only the temporary slot, never a player's existing progress.
    prior = None
    for day in range(1,8):
        result = run(cmd, work, folder, f"day_{day}", day_actions(day,args.screens))
        prior = verify_day(day, result, prior, args.dry_run)
    r = run(cmd,work,folder,"reload",setup() + act("load_game"))
    assert r["save_verified"] and state(r) == prior
    if args.dry_run:
        print("PASS  Previous release playthrough rehearsal.")
    else:
        print("PASS  All 24 upgrades, tier 4 gameplay and separate-process save restore.",flush=True)
        if args.screens:
            compare_inputs(cmd,work,folder/"inputs")


def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--runtime",type=Path,default=RUNTIME)
    p.add_argument("--exe",type=Path,nargs="?",const=GAME/"WindRestHaven.exe")
    p.add_argument("--previous",type=Path,default=PREVIOUS)
    p.add_argument("--screens",action="store_true")
    p.add_argument("--legacy-only",action="store_true")
    p.add_argument("--dry-run",action="store_true")
    args=p.parse_args()
    folder=ROOT / ("rehearsal" if args.dry_run else "progress")
    with tempfile.TemporaryDirectory(prefix="_progress_",dir=ROOT) as tmp:
        verify(args, Path(tmp), folder)


if __name__=="__main__":
    main()
