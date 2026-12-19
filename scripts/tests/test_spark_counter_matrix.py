"""Synthetic receipts exercise the checker only. No display, app or compiler."""
import copy
import json
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import check_spark_counter_matrix as matrix

ROOT = Path("/counter")
TOOLS = ROOT / "host/debug"
PREPARED = {
    "tools": {"auto": "cli", "auto-ui-tool": "checked", "emit-aunix-a2r-app": "maker"},
    "sources": {"A": "original", "B": "variant", "restored": "original"},
    "packages": {r: {"elf_sha256": "elf-" + r, "release_sha256": "rel-" + r}
                 for r in ("A", "B", "restored")},
}


def fixture():
    runs = []
    for backend in ("av", "a2r"):
        for mode in ("independent", "rq"):
            for scenario in ("A", "B", "restored", "pair", "loss"):
                if scenario == "loss" and mode != "rq":
                    continue
                kind = scenario if scenario in ("pair", "loss") else "main"
                name = scenario if kind == "main" else "A"
                base = 100 * (len(runs) + 1)
                endpoint = f"m35-277-{base}"
                clients, hosts, steps = {}, [], []
                run = dict(kind=kind, backend=backend, mode=mode, round=name,
                           endpoint=endpoint, hosts=hosts, clients=clients, steps=steps,
                           requested="x11", unlocked=True, children_left=[], windows_left=[])
                runs.append(run)
                if kind == "loss":
                    run["absent"] = dict(rc=1, log=f"connect {endpoint}: No such file",
                                         windows=[], children_left=[], timed_out=False)
                if mode == "rq":
                    for gen in range(1, 3 if kind == "loss" else 2):
                        hosts.append(dict(pid=base + gen, listener_pid=base + gen,
                                          exe_sha256="checked", generation=gen,
                                          argv=[str(TOOLS / "auto-ui-tool"), "rqhost",
                                                "--pipe", endpoint],
                                          log="[rqhost] first frame App\n",
                                          rc=-15 if kind == "loss" and gen == 1 else 0,
                                          listener_gone=True, reaped=True, timed_out=False))
                for i, key in enumerate("a" if kind == "main" else "abc", 1):
                    pid = base + i + 10
                    client = dict(pid=pid, launcher_pid=pid + 10, owner=pid, window=900 + i,
                                  connection=None, generation=0, endpoint=endpoint,
                                  source_sha256=PREPARED["sources"][name],
                                  protocol="x11", timed_out=False, reaped=True, rc=0)
                    clients[key] = client
                    if mode == "rq":
                        gen = 2 if kind == "loss" and key == "c" else 1
                        host = hosts[gen - 1]
                        pipe = f"{endpoint}-app-{1 if gen == 2 else i}"
                        host["log"] += f"[rqhost] adopt App -> {pipe}\n"
                        client.update(generation=gen, connection=pipe, owner=host["pid"],
                                      disconnect_ms=12,
                                      log="[autodesk-client] exit=HostLost revision=4")
                        if kind == "pair" and key != "c":
                            client["log"] = "[autodesk-client] exit=Closed revision=4"
                    if backend == "av":
                        exe = str(TOOLS / "auto-ui-tool")
                        app = ROOT / "samples" / name / "examples/ui/002-counter"
                        entry = dict(pid=pid, exe=exe, entry=str(app / "src/front/app.at"),
                                     stage="completed", error=None)
                        client.update(launcher_sha256="cli", exe=exe, exe_sha256="checked",
                                      client_argv=[exe, "--internal-vm-exec", entry["entry"]],
                                      cwd=str(app), entry=entry, argv=[str(TOOLS / "auto"),
                                      "run", "-r", "av", "--av-window", mode])
                    else:
                        pkg = ROOT / name / "candidate/counter"
                        exe = str(pkg / "bin/autonix-counter")
                        client.update(launcher_sha256="maker", exe=exe, exe_sha256="elf-" + name,
                                      release_sha256="rel-" + name,
                                      client_argv=[exe, "--render-mode", mode],
                                      argv=[str(TOOLS / "emit-aunix-a2r-app"), "launch-dev",
                                            "--package-target", "spark-arm64-dev", "--pkg",
                                            str(pkg), "--release", str(pkg) + ".release.json",
                                            "--render-mode", mode])
                if hosts:
                    hosts[-1]["log"] += "[rqhost] 末窗关闭——daemon 退出\n"
                if kind == "loss":
                    run["absent"]["argv"] = clients["a"]["argv"].copy()
                for t, (action, target, states) in enumerate(matrix.sequence(kind, name), 1):
                    frames = {}
                    for key, value in states.items():
                        c = clients[key]
                        frames[key] = dict(text=f"Counter: {value}", window=c["window"],
                                           owner=c["owner"], pid=c["pid"], viewable=True,
                                           png=f"{base}-{t}-{key}.png")
                    steps.append(dict(action=action, target=target, t_ns=t, frames=frames,
                                      focus=clients[target]["window"]))
    return runs


class MatrixTests(unittest.TestCase):
    def setUp(self):
        self.runs = fixture()
        self.av, self.pair, self.rq, self.loss = (self.runs[i] for i in (0, 3, 7, 8))
        self.b = self.runs[10]

    def check(self):
        matrix.check_matrix(self.runs, ROOT, PREPARED, lambda frame: frame["png"])

    def test_complete_matrix_and_connection_name_reuse_across_generations(self):
        self.check()
        self.assertEqual(len(self.runs), 18)
        self.assertEqual([s["frames"]["a"]["text"] for s in self.b["steps"]],
                         [f"Counter: {v}" for v in [0, 2, 3, 2, 0, 2, 0]])

    def test_duplicate_cannot_replace_restored(self):
        self.runs[2] = copy.deepcopy(self.av)
        with self.assertRaisesRegex(ValueError, "duplicate"):
            self.check()

    def test_missing_loss(self):
        self.runs.pop()
        with self.assertRaisesRegex(ValueError, "missing runs"):
            self.check()

    def test_stale_package(self):
        self.b["clients"]["a"]["exe_sha256"] = "elf-A"
        with self.assertRaisesRegex(ValueError, "exe_sha256"):
            self.check()

    def test_wrong_av_argv(self):
        self.av["clients"]["a"]["client_argv"][-1] = "different.at"
        with self.assertRaisesRegex(ValueError, "client_argv"):
            self.check()

    def test_wrong_av_child(self):
        self.av["clients"]["a"]["entry"]["pid"] += 1
        with self.assertRaisesRegex(ValueError, "pid"):
            self.check()

    def test_trace_only_launch(self):
        self.b["clients"]["a"]["client_argv"].extend(["--trace-script", "button:+"])
        with self.assertRaisesRegex(ValueError, "client_argv"):
            self.check()

    def test_missing_key(self):
        self.b["steps"].pop(2)
        with self.assertRaisesRegex(ValueError, "step"):
            self.check()

    def test_stale_b_count(self):
        self.b["steps"][1]["frames"]["a"]["text"] = "Counter: 1"
        with self.assertRaisesRegex(ValueError, "text"):
            self.check()

    def test_cross_delivery(self):
        self.pair["steps"][1]["frames"]["b"]["text"] = "Counter: 1"
        with self.assertRaisesRegex(ValueError, "text"):
            self.check()

    def test_wrong_focus(self):
        self.rq["steps"][2]["focus"] = self.rq["clients"]["a"]["window"]
        with self.assertRaisesRegex(ValueError, "focus"):
            self.check()

    def test_wrong_window_owner(self):
        self.rq["clients"]["b"]["owner"] = self.rq["clients"]["b"]["pid"]
        with self.assertRaisesRegex(ValueError, "owner"):
            self.check()

    def test_close_survivor_does_not_update(self):
        self.pair["steps"][5]["frames"]["b"]["text"] = "Counter: -1"
        with self.assertRaisesRegex(ValueError, "text"):
            self.check()

    def test_wrong_generation(self):
        self.loss["clients"]["c"]["generation"] = 1
        with self.assertRaisesRegex(ValueError, "generation"):
            self.check()

    def test_swapped_connections(self):
        clients = self.rq["clients"]
        a, b = clients["a"], clients["b"]
        a["connection"], b["connection"] = b["connection"], a["connection"]
        with self.assertRaisesRegex(ValueError, "adoption order"):
            self.check()

    def test_duplicate_connection_in_generation(self):
        self.rq["clients"]["b"]["connection"] = self.rq["clients"]["a"]["connection"]
        with self.assertRaisesRegex(ValueError, "duplicate connection"):
            self.check()

    def test_eof_without_last_window_close(self):
        host = self.rq["hosts"][0]
        host["log"] = host["log"].split("末窗关闭")[0]
        with self.assertRaisesRegex(ValueError, "last-window"):
            self.check()

    def test_last_window_close_is_not_forced_loss(self):
        self.loss["hosts"][0]["log"] += "[rqhost] 末窗关闭——daemon 退出"
        with self.assertRaisesRegex(ValueError, "last-window"):
            self.check()

    def test_first_window_cannot_claim_last_window_eof(self):
        self.rq["clients"]["a"]["log"] = "[autodesk-client] exit=HostLost revision=1"
        with self.assertRaisesRegex(ValueError, "early client EOF"):
            self.check()

    def test_zero_exit_without_host_lost(self):
        self.loss["clients"]["b"]["log"] = "[autodesk-client] exit=Closed revision=2"
        with self.assertRaisesRegex(ValueError, "HostLost"):
            self.check()

    def test_old_event_replay(self):
        self.loss["steps"][3]["frames"]["c"]["text"] = "Counter: 1"
        with self.assertRaisesRegex(ValueError, "text"):
            self.check()

    def test_timeout_is_not_recovery(self):
        self.loss["clients"]["b"]["timed_out"] = True
        with self.assertRaisesRegex(ValueError, "timed_out"):
            self.check()

    def test_fallback_window(self):
        self.loss["absent"]["windows"] = [123]
        with self.assertRaisesRegex(ValueError, "windows"):
            self.check()

    def test_residual_listener(self):
        self.loss["hosts"][0]["listener_gone"] = False
        with self.assertRaisesRegex(ValueError, "listener_gone"):
            self.check()

    def test_locked_login(self):
        self.av["unlocked"] = False
        with self.assertRaisesRegex(ValueError, "unlocked"):
            self.check()

    def test_wayland_outside_x11(self):
        self.av["clients"]["a"]["protocol"] = "wayland"
        with self.assertRaisesRegex(ValueError, "protocol"):
            self.check()

    def test_trace_without_captures(self):
        with tempfile.TemporaryDirectory() as folder:
            with self.assertRaises(FileNotFoundError):
                matrix.check_matrix(self.runs, ROOT, PREPARED, matrix.file_evidence(Path(folder)))


class InputTests(unittest.TestCase):
    def test_second_increment_changed_even_with_updated_manifest(self):
        files = {matrix.ENTRY: matrix.PLUS + b"\n.Inc -> { .count += 1 }"}
        with tempfile.TemporaryDirectory() as folder, patch.object(matrix, "tracked_files",
                                                                  return_value=files):
            root = Path(folder)
            inventory = {"revision": "base", "rounds": {}}
            for name in ("A", "B", "restored"):
                source = files[matrix.ENTRY]
                if name == "B":
                    source = source.replace(b"+= 1", b"+= 2", 1)
                path = root / name / matrix.ENTRY
                path.parent.mkdir(parents=True)
                path.write_bytes(source)
                inventory["rounds"][name] = {matrix.ENTRY.as_posix(): matrix.sha(path)}
            manifest = root / "inputs.json"
            manifest.write_text(json.dumps(inventory))
            matrix.inputs(root, "base")
            path = root / "B" / matrix.ENTRY
            path.write_bytes(path.read_bytes().replace(b"+= 1", b"+= 2"))
            inventory["rounds"]["B"][matrix.ENTRY.as_posix()] = matrix.sha(path)
            manifest.write_text(json.dumps(inventory))
            with self.assertRaisesRegex(ValueError, "wrong input manifest"):
                matrix.inputs(root, "base")

    def test_relabelled_build_with_stale_embedded_source(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            gen = root / "gen"
            lib = gen / "a2r_biz/src/lib.rs"
            lib.parent.mkdir(parents=True)
            lib.write_text("variant")
            source = b"pac.at deadbeef\n"
            (gen / "source-manifest.txt").write_bytes(source)
            record = dict(app_id="counter", engine="a2r", arch="aarch64", abi=matrix.ARM,
                          source_sha256=matrix.digest(source), a2r_lib_rs_sha256=matrix.sha(lib),
                          source_manifest=[dict(path="pac.at", sha256="deadbeef")])
            (gen / "build-record.json").write_text(json.dumps(record))
            binary = root / "bin"
            header = bytes.fromhex("7f454c460201") + bytes(12) + bytes.fromhex("b700")
            body = header + matrix.sha(lib).encode()
            binary.write_bytes(body + matrix.digest(source).encode())
            matrix.check_build(root, source, binary)
            binary.write_bytes(body + matrix.digest(b"original").encode())
            with self.assertRaisesRegex(ValueError, "stale ELF source"):
                matrix.check_build(root, source, binary)

    def test_identical_pixels_cannot_prove_state_change(self):
        from PIL import Image
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            image = Image.new("RGB", (4, 4))
            image.putpixel((1, 1), (255, 255, 255))
            check = matrix.file_evidence(root)
            for name in ("a.png", "b.png"):
                image.save(root / name)
            sha = matrix.sha(root / "a.png")
            check(dict(png="a.png", sha256=sha, text="Counter: 0"))
            with self.assertRaisesRegex(ValueError, "same pixels"):
                check(dict(png="b.png", sha256=sha, text="Counter: 1"))
