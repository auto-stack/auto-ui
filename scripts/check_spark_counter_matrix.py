#!/usr/bin/env python3
"""Audit UI-277 prepared inputs or X11 observations. Never launches an app.

See docs/guides/spark-counter-matrix.md for the capture contract. A screenshot
label is an operator observation, checked against the sequence and raw image
identity here. Independent review must inspect the pixels.
"""
import argparse
import hashlib
import json
from pathlib import Path
import re
import subprocess

from stage_counter_iteration import APP, ENTRY, PLUS, tracked_files

ROUNDS = ("A", "B", "restored")
MODES = ("independent", "rq")
BACKENDS = ("av", "a2r")
ARM = "aarch64-unknown-linux-gnu"


def require(ok, reason):
    if not ok:
        raise ValueError(reason)


def fields(row, **expected):
    for key, value in expected.items():
        actual = row[key]
        require(type(actual) is type(value) and actual == value,
                f"{key}: expected {value!r}, got {actual!r}")


def digest(data):
    return hashlib.sha256(data).hexdigest()


def sha(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def read(path):
    return json.loads(path.read_bytes())


def executable(path):
    with path.open("rb") as stream:
        header = stream.read(20)
        require(header[:6] == b"\x7fELF\x02\x01" and header[18:20] == b"\xb7\x00",
                f"expected ELF64 LE AArch64: {path}")
        stream.seek(0)
        return hashlib.file_digest(stream, "sha256").hexdigest()


def inputs(samples, revision):
    inventory = read(samples / "inputs.json")
    fields(inventory, revision=revision)
    files = tracked_files(revision)
    original = files[ENTRY]
    require(original.count(PLUS) == 1, "expected one + handler")
    sources = {}
    for name in ROUNDS:
        paths = files.copy()
        if name == "B":
            paths[ENTRY] = original.replace(PLUS, PLUS.replace(b"+= 1", b"+= 2"))
        folder = samples / name
        expected = {path.as_posix(): digest(data) for path, data in paths.items()}
        require(inventory["rounds"][name] == expected, f"{name}: wrong input manifest")
        actual = {}
        for path in folder.rglob("*"):
            require(not path.is_symlink(), f"linked input: {path}")
            if path.is_file():
                actual[path.relative_to(folder).as_posix()] = sha(path)
        require(actual == expected, f"{name}: wrong staged input or extra files")
        # Same logical paths consumed by collect_canonical_source_manifest.
        manifest = {}
        for path, data in paths.items():
            if path.suffix == ".at" or path.name == "theme-package.json":
                key = (path.relative_to(APP) if path.is_relative_to(APP)
                       else Path("deps") / path.relative_to("packages"))
                manifest[key.as_posix()] = digest(data)
        sources[name] = "".join(f"{key} {manifest[key]}\n" for key in sorted(manifest)).encode()
    return sources


def check_build(folder, source, binary):
    gen = folder / "gen"
    record = read(gen / "build-record.json")
    expected = dict(app_id="counter", engine="a2r", arch="aarch64", abi=ARM,
                    source_sha256=digest(source))
    require((gen / "source-manifest.txt").read_bytes() == source, "source manifest mismatch")
    fields(record, source_manifest=[dict(path=line.split()[0], sha256=line.split()[1])
                                    for line in source.decode().splitlines()])
    business = sha(gen / "a2r_biz/src/lib.rs")
    fields(record, **expected, a2r_lib_rs_sha256=business)
    # The generated trace code embeds both values. Cargo can incorrectly reuse
    # another generated crate's bin even when the new manifest verifies.
    elf = executable(binary)
    data = binary.read_bytes()
    for key in ("source_sha256", "a2r_lib_rs_sha256"):
        require(record[key].encode() in data, f"{folder.name}: stale ELF {key}")
    return elf, business


def package(folder, source):
    pkg = folder / "candidate/counter"
    release = pkg.with_suffix(".release.json")
    manifest = pkg / "package-manifest.json"
    elf, business = check_build(folder, source, pkg / "bin/autonix-counter")
    identity = dict(app_id="counter", arch="aarch64", abi=ARM, render_modes=list(MODES),
                    source_sha256=digest(source), entry="bin/autonix-counter", elf_sha256=elf)
    fields(read(manifest), **identity, engine="a2r")
    fields(read(release), **identity, manifest_sha256=sha(manifest),
           signature_status="spark-arm64-dev-unsigned")
    return dict(elf_sha256=elf, release_sha256=sha(release), business_sha256=business)


def prepare(root, revision):
    sources = inputs(root / "samples", revision)
    packages = {name: package(root / name, sources[name]) for name in ROUNDS}
    for key in ("elf_sha256", "business_sha256"):
        require(packages["A"][key] != packages["B"][key], f"stale B {key}")
    require(packages["A"]["business_sha256"] == packages["restored"]["business_sha256"],
            "restored A business changed")
    tools = {tool: executable(root / "host/debug" / tool)
             for tool in ("auto", "auto-ui-tool", "emit-aunix-a2r-app")}
    return dict(revision=revision, tools=tools, packages=packages,
                sources={name: digest(data) for name, data in sources.items()})


def sequence(kind, name):
    """Each action is followed by the visible labels of ALL live clients."""
    if kind == "main":
        plus = 2 if name == "B" else 1
        return [(action, "a", {"a": count}) for action, count in zip(
            ("open", "+", "ArrowUp", "ArrowDown", "Home", "+", "Reset"),
            (0, plus, plus + 1, plus, 0, plus, 0), strict=True)]
    pair = [("open", "a", {"a": 0, "b": 0}),
            ("+", "a", {"a": 1, "b": 0}),
            ("-", "b", {"a": 1, "b": -1})]
    if kind == "pair":
        return pair + [("Reset", "a", {"a": 0, "b": -1}),
                       ("close", "a", {"b": -1}),
                       ("-", "b", {"b": -2}),
                       ("reopen", "c", {"b": -2, "c": 0})]
    return pair + [("restart", "c", {"c": 0}), ("+", "c", {"c": 1})]


def check_steps(steps, clients, expected, image):
    require(len(steps) == len(expected), "missing or extra step")
    last = 0
    for step, (action, target, states) in zip(steps, expected, strict=True):
        window = clients[target]["window"]
        fields(step, action=action, target=target, focus=window)
        require(type(step["t_ns"]) is int and step["t_ns"] > last, "step time/order")
        last = step["t_ns"]
        require(set(step["frames"]) == states.keys(), "wrong live clients")
        for key, count in states.items():
            frame = step["frames"][key]
            client = clients[key]
            fields(frame, pid=client["pid"], window=client["window"],
                   owner=client["owner"], text=f"Counter: {count}", viewable=True)
            image(frame)


def file_evidence(directory):
    # Content may repeat for the same state. An unchanged frame cannot establish
    # two different Counter values. Each observation needs its own capture.
    seen, labels = set(), {}

    def check(frame):
        from PIL import Image
        path = (directory / frame["png"]).resolve()
        require(path.is_relative_to(directory) and path not in seen, "reused or external image")
        seen.add(path)
        fields(frame, sha256=sha(path))
        with Image.open(path, formats=["PNG"]) as img:
            require(img.width > 1 and img.height > 1, "empty capture")
            pixels = img.convert("RGB")
            require(any(lo != hi for lo, hi in pixels.getextrema()), "blank capture")
            fingerprint = digest(pixels.tobytes())
        require(labels.setdefault(fingerprint, frame["text"]) == frame["text"],
                "same pixels for different labels")

    return check


def check_host(host, endpoint, generation, tool, lost):
    fields(host, generation=generation, listener_pid=host["pid"], reaped=True, timed_out=False,
           argv=[str(tool), "rqhost", "--pipe", endpoint],
           rc=-15 if lost else 0, listener_gone=True)
    require("[rqhost] first frame" in host["log"], "missing RQ first frame")
    # Closing the last window also produces EOF. Bind the distinction to
    # the daemon's shutdown path, never to the client's rc=0 alone.
    last_window = "[rqhost] 末窗关闭——daemon 退出" in host["log"]
    require(last_window != lost, "wrong RQ last-window shutdown")


def check_client(client, root, prepared, name, backend, mode, endpoint, host, lost):
    tools = root / "host/debug"
    if backend == "av":
        launcher, binary = tools / "auto", tools / "auto-ui-tool"
        argv = [str(launcher), "run", "-r", "av", "--av-window", mode]
        binary_sha = prepared["tools"][binary.name]
        entry = str(root / "samples" / name / ENTRY)
        fields(client, cwd=str(root / "samples" / name / APP),
               client_argv=[str(binary), "--internal-vm-exec", entry])
        fields(client["entry"], pid=client["pid"], exe=str(binary), stage="completed",
               error=None, entry=entry)
    else:
        launcher = tools / "emit-aunix-a2r-app"
        pkg = root / name / "candidate/counter"
        binary = pkg / "bin/autonix-counter"
        package_info = prepared["packages"][name]
        binary_sha = package_info["elf_sha256"]
        argv = [str(launcher), "launch-dev", "--package-target", "spark-arm64-dev",
                "--pkg", str(pkg), "--release", str(pkg.with_suffix(".release.json")),
                "--render-mode", mode]
        fields(client, release_sha256=package_info["release_sha256"],
               client_argv=[str(binary), "--render-mode", mode])
    fields(client, argv=argv, launcher_sha256=prepared["tools"][launcher.name],
           exe=str(binary), exe_sha256=binary_sha, source_sha256=prepared["sources"][name],
           endpoint=endpoint, protocol="x11", rc=0, reaped=True, timed_out=False,
           owner=host["pid"] if host else client["pid"])
    if host:
        connection = client["connection"]
        require(re.fullmatch(re.escape(endpoint) + r"-app-\d+", connection),
                "wrong RQ endpoint")
        fields(client, generation=host["generation"])
        exits = re.findall(r"\[autodesk-client\] exit=(\w+)\b", client["log"])
        require(exits == ["HostLost"] or (not lost and exits == ["Closed"]),
                "expected RQ HostLost on disconnect or a normal close")
        if lost:
            elapsed = client["disconnect_ms"]
            require(type(elapsed) in (int, float) and 0 <= elapsed < float("inf"),
                    "disconnect elapsed time")
    else:
        fields(client, generation=0, connection=None)


def check_matrix(runs, root, prepared, image):
    expected = {(kind, backend, mode, name)
                for backend in BACKENDS for mode in MODES
                for kind in ("main", "pair", "loss") if kind != "loss" or mode == "rq"
                for name in (ROUNDS if kind == "main" else ("A",))}
    pids, endpoints, connections = set(), set(), set()
    order = {(backend, mode): [] for backend in BACKENDS for mode in MODES}

    def unique(group, value, label):
        require(value not in group, f"duplicate {label}: {value}")
        group.add(value)

    def pid(value):
        require(type(value) is int and value > 1, "invalid PID")
        unique(pids, value, "PID")

    for index, run in enumerate(runs):
        keys = ("kind", "backend", "mode", "round")
        require(isinstance(run, dict) and all(k in run for k in keys),
                f"runs[{index}]: expected X11 scene identity, trace alone is insufficient")
        key = tuple(run[k] for k in keys)
        require(key in expected, f"duplicate or unexpected run {key}")
        expected.remove(key)
        kind, backend, mode, name = key
        if kind == "main":
            order[backend, mode].append(name)
        fields(run, requested="x11", unlocked=True, children_left=[], windows_left=[])
        endpoint = run["endpoint"]
        require(re.fullmatch(r"m35-277-[A-Za-z0-9_-]+", endpoint), "invalid endpoint")
        unique(endpoints, endpoint, "endpoint")
        hosts, clients = run["hosts"], run["clients"]
        recovery = kind == "loss"
        if recovery:
            missing = run["absent"]
            fields(missing, rc=1, windows=[], children_left=[], timed_out=False,
                   argv=clients["a"]["argv"])
            require(f"connect {endpoint}:" in missing["log"], "missing refusal diagnostic")
        generations = (2 if recovery else 1) if mode == "rq" else 0
        require(len(hosts) == generations, "wrong host count")
        for gen, host in enumerate(hosts, 1):
            pid(host["pid"])
            fields(host, exe_sha256=prepared["tools"]["auto-ui-tool"])
            check_host(host, endpoint, gen, root / "host/debug/auto-ui-tool", recovery and gen == 1)
        require(set(clients) == ({"a"} if kind == "main" else {"a", "b", "c"}),
                "wrong client count")
        for instance, client in clients.items():
            pid(client["launcher_pid"])
            pid(client["pid"])
            require(type(client["window"]) is int and client["window"] > 0, "invalid XID")
            gen = 2 if recovery and instance == "c" else 1
            host = hosts[gen - 1] if hosts else None
            check_client(client, root, prepared, name, backend, mode, endpoint, host,
                         recovery and gen == 1)
            if host:
                # The host's per-app name counter restarts at 1 after process loss.
                unique(connections, (host["pid"], client["connection"]), "connection")
        for host in hosts:
            adopted = re.findall(r"\[rqhost\] adopt .*? -> (\S+)", host["log"])
            assigned = [clients[k]["connection"] for k in sorted(clients)
                        if clients[k]["generation"] == host["generation"]]
            require(adopted == assigned, "wrong RQ adoption order")
            if kind == "pair":
                # a closes while b is still responsive. Only the last window
                # may see EOF under a normally exiting daemon.
                require("exit=Closed" in clients["a"]["log"], "early client EOF")
                require(sum("exit=HostLost" in c["log"] for c in clients.values()) <= 1,
                        "multiple EOFs without forced loss")
        if kind != "main":
            require(clients["a"]["window"] != clients["b"]["window"], "shared XID")
            if kind == "pair":
                require(clients["b"]["window"] != clients["c"]["window"], "reopen XID collision")
        try:
            check_steps(run["steps"], clients, sequence(kind, name), image)
        except (KeyError, ValueError) as exc:
            raise ValueError(f"{key}: {exc}") from exc
    require(not expected, f"missing runs: {sorted(expected)}")
    require(all(tuple(names) == ROUNDS for names in order.values()), "expected A, B, restored")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", required=True, type=Path)
    parser.add_argument("--revision", required=True)
    parser.add_argument("--elf", type=Path)
    group = parser.add_mutually_exclusive_group(required=True)
    group.add_argument("--check-build", choices=ROUNDS)
    group.add_argument("--prepare-only", action="store_true")
    group.add_argument("--evidence", type=Path)
    args = parser.parse_args()
    if bool(args.check_build) != bool(args.elf):
        parser.error("--check-build requires --elf and vice versa")
    root = args.root.resolve()
    try:
        if args.check_build:
            name = args.check_build
            source = inputs(root / "samples", args.revision)[name]
            elf, business = check_build(root / name, source, args.elf)
            print(json.dumps(dict(elf_sha256=elf, business_sha256=business, x11="NOT_RUN")))
            return
        prepared = prepare(root, args.revision)
        if args.prepare_only:
            print(json.dumps(dict(prepared=prepared, x11="NOT_RUN"), indent=2))
            return
        path = args.evidence.resolve()
        evidence = read(path)
        fields(evidence, prepared=prepared)
        check_matrix(evidence["runs"], root, prepared, file_evidence(path.parent))
    except (ValueError, TypeError, KeyError, OSError,
            ImportError, subprocess.CalledProcessError) as exc:
        parser.error(str(exc))
    print("X11 records checked: 12 main, 4 pair, 2 loss. Review captured labels independently.")


if __name__ == "__main__":
    main()
