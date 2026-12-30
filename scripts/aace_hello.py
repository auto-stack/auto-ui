"""Connect the AAV UI session for an original Auto source file to a live AutoUI window."""
import argparse
import asyncio
from contextlib import asynccontextmanager
from hashlib import sha256
import json
import os
from pathlib import Path
import sys

from aace_view import ViewProgram
from aace_ui_package import resolve_themes


UI = Path(__file__).resolve().parents[1]
START_TIMEOUT = 15
REPLY_TIMEOUT = 5


def save(path, value):
    path.write_text(json.dumps(value, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")


def digest(path):
    return sha256(path.read_bytes()).hexdigest()


class Peer:
    """Line protocol over binary pipes. Keep a byte-for-byte copy of stdout."""

    def __init__(self, name, proc, log):
        self.name, self.proc, self.log = name, proc, log

    async def line(self):
        data = await self.proc.stdout.readline()
        if not data:
            return None
        self.log.write(data)
        if not data.endswith(b"\n"):
            raise ValueError(f"truncated {self.name} reply")
        return data[:-1].removesuffix(b"\r").decode("utf-8")

    async def send(self, line):
        self.proc.stdin.write((line + "\n").encode("utf-8"))
        await self.proc.stdin.drain()

    async def finish(self):
        self.proc.stdin.close()
        if await self.line() is not None:
            raise ValueError(f"unexpected trailing {self.name} output")
        status = await self.proc.wait()
        if status:
            raise ValueError(f"{self.name} exited with {status}, see {self.name}.stderr")


@asynccontextmanager
async def process(name, args, work, env=None):
    with (work / f"{name}.stdout").open("wb", buffering=0) as log, \
            (work / f"{name}.stderr").open("wb") as err:
        proc = await asyncio.create_subprocess_exec(
            *args, cwd=work, env=env, stdin=asyncio.subprocess.PIPE, stdout=asyncio.subprocess.PIPE,
            stderr=err, limit=1024 * 1024)
        try:
            yield Peer(name, proc, log)
        finally:
            if proc.returncode is None:
                proc.kill()
            # Keep diagnostics emitted after the first bad line, too.
            log.write(await proc.stdout.read())
            await proc.wait()


async def timed(task, seconds, action):
    try:
        return await asyncio.wait_for(task, seconds)
    except asyncio.TimeoutError as exc:
        raise ValueError(f"timed out waiting for {action}") from exc


async def aav_line(vm):
    line = await vm.line()
    if line is None:
        raise ValueError("AAV ended before a complete reply, see aav.stdout and aav.stderr")
    if line.startswith("ERROR\t"):
        raise ValueError(f"AAV rejected request: {line}")
    return line


async def ast_report(vm):
    lines = []
    while (line := await aav_line(vm)) != "END_AST":
        lines.append(line)
    return "\n".join(lines) + "\n"


def field_value(kind, raw):
    if kind == "str":
        return raw
    if kind == "bool" and raw in ("false", "true"):
        return raw == "true"
    digits = raw.removeprefix("-")
    if kind in ("int", "i32") and digits.isascii() and digits.isdecimal():
        return int(raw)
    raise ValueError(f"invalid AAV field {kind} {raw!r}")


async def receive(vm, seq, fields):
    if await aav_line(vm) != f"BEGIN\t{seq}":
        raise ValueError(f"expected AAV frame {seq}")
    model, texts = {}, []
    while (line := await aav_line(vm)) != "END":
        if line.startswith("TEXT\t"):
            texts.append(line[5:])
        elif line.startswith("FIELD\t"):
            _, name, kind, raw = line.split("\t", 3)
            if name in model or fields.get(name) != kind:
                raise ValueError(f"unexpected AAV field {name} ({kind})")
            model[name] = field_value(kind, raw)
        else:
            raise ValueError(f"unexpected AAV frame line {line!r}")
    if model.keys() != fields.keys():
        raise ValueError(f"missing AAV fields {sorted(fields.keys() - model.keys())}")
    return model, texts


def buttons(node):
    if node["kind"] == "button":
        yield node["event"]
    for child in node.get("children", []):
        yield from buttons(child)


async def next_frame(vm, program, fields, trace, seq, event=None):
    if event is not None:
        await vm.send(f"{seq}\t{event}")
    model, texts = await receive(vm, seq, fields)
    frame = program.frame(seq, model, texts)
    trace.write(json.dumps(dict(frame, event=event, model=model, texts=texts),
                           ensure_ascii=False) + "\n")
    trace.flush()
    return frame


async def display(opts, vm, program, fields, trace, frame, desktop):
    work = opts.out
    title = desktop.get("title", program.name)
    env = os.environ.copy()
    if "window" in desktop:
        env.setdefault("AUTO_VM_WINDOW", desktop["window"])
    receipt = work / "window.json"
    args = [opts.host, "--live", "--title", title, "--evidence", receipt,
            "--hold-ms", str(opts.hold_ms)]
    events = []
    allowed = set(buttons(frame["view"])) | set(frame["bindings"].values())
    async with process("host", args, work, env) as host:
        pid = host.proc.pid
        save(work / "launched.json", dict(title=title, pid=pid, host_sha256=digest(opts.host),
                                         argv=list(map(str, args))))
        await timed(host.send(json.dumps(frame)), REPLY_TIMEOUT, "initial window frame")
        while True:
            # A user can leave the window open indefinitely. Notice an AAV crash
            # even if the user hasn't sent a new event yet.
            if vm.proc.returncode is not None:
                raise ValueError(f"AAV exited while the window was open ({vm.proc.returncode})")
            try:
                line = await asyncio.wait_for(host.line(), 0.5)
            except asyncio.TimeoutError:
                continue
            if line is None:
                break
            if not line.startswith("AACE_EVENT "):
                continue  # Renderer log, preserved in host.stdout.
            request = json.loads(line.removeprefix("AACE_EVENT "))
            seq = len(events) + 1
            if (not isinstance(request, dict) or type(request.get("seq")) is not int
                    or request["seq"] != seq or not isinstance(request.get("event"), str)
                    or request["event"] not in allowed):
                raise ValueError(f"invalid host request {request!r}")
            event = request["event"]
            frame = await timed(next_frame(vm, program, fields, trace, seq, event),
                                REPLY_TIMEOUT, f"AAV frame {seq}")
            await timed(host.send(json.dumps(frame)), REPLY_TIMEOUT, f"window frame {seq}")
            events.append(event)
        await timed(host.finish(), REPLY_TIMEOUT, "window close")
    window = json.loads(receipt.read_bytes())
    if (window["pid"] != pid or window["title"] != title or window["frames"] <= 0
            or window["errors"] != [] or window["events"] != events
            or window["answered"] != len(events) or any(window[k] != v for k, v in frame.items())):
        raise ValueError("renderer receipt mismatch")
    return frame, events


async def run(opts, evidence):
    work = opts.out
    scripts = opts.lang / "scripts"
    if not (scripts / "aace_ui.py").is_file():
        raise ValueError(f"missing language adapter in {scripts}")
    sys.path.insert(0, str(scripts))
    from aace_ui import read_tree
    from aace_ui_hir import component_hir

    source = opts.source.read_bytes()
    args = [opts.aav, opts.source.as_posix(), "--live"]
    evidence.update(source=str(opts.source), source_sha256=sha256(source).hexdigest(),
                    aav_sha256=digest(opts.aav), argv=list(map(str, args)))
    async with process("aav", args, work) as vm:
        evidence["aav_pid"] = vm.proc.pid
        report = await timed(ast_report(vm), START_TIMEOUT, "AAV AST")
        (work / "generated-ast.txt").write_bytes(report.encode("utf-8"))
        root = read_tree(source, report)
        program = ViewProgram(root)
        package = resolve_themes(opts.source, root)
        hir = component_hir(root, program.blueprint(), package)
        save(work / "themes.json", package)
        save(work / "component.json", hir)
        evidence.update(component_sha256=digest(work / "component.json"))
        fields = {key: field["type"] for key, field in hir["fields"].items()}
        if source != opts.source.read_bytes():
            raise ValueError("source changed during parsing")
        save(work / "source.json", dict(evidence, component=program.name, inline=program.inline,
                                       ast_sha256=digest(work / "generated-ast.txt")))
        events = []
        with (work / "frames.jsonl").open("w", encoding="utf-8") as trace:
            frame = await timed(next_frame(vm, program, fields, trace, 0),
                                REPLY_TIMEOUT, "initial AAV frame")
            save(work / "view.json", frame)
            if not opts.no_window:
                limit = opts.hold_ms / 1000 + 10 if opts.hold_ms else None
                frame, events = await timed(display(opts, vm, program, fields, trace, frame, hir["desktop"]),
                                            limit, "window shutdown")
        await timed(vm.finish(), REPLY_TIMEOUT, "AAV shutdown")
    if source != opts.source.read_bytes():
        raise ValueError("source changed during execution")
    evidence.update(ok=True, window=not opts.no_window, events=events, frames=len(events) + 1)
    return frame


def main():
    def absolute(value):
        return Path(value).resolve()

    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--lang", type=absolute, default=UI.parent / "auto-lang")
    for key in ("source", "aav", "out"):
        p.add_argument("--" + key, type=absolute, required=True)
    mode = p.add_mutually_exclusive_group(required=True)
    mode.add_argument("--host", type=absolute)
    mode.add_argument("--no-window", action="store_true", help="verify just the initial frame")
    p.add_argument("--hold-ms", type=int, default=0, help="zero means wait for window close")
    opts = p.parse_args()
    if opts.hold_ms < 0:
        p.error("expected a nonnegative hold time")
    evidence = {"ok": False}
    try:
        opts.out.mkdir(parents=True, exist_ok=False)
        try:
            frame = asyncio.run(run(opts, evidence))
        except (ValueError, KeyError, TypeError, OSError, ImportError) as exc:
            evidence["error"] = str(exc)
            raise
        finally:
            save(opts.out / "run.json", evidence)
        print(json.dumps(frame))
    except (ValueError, KeyError, TypeError, OSError, ImportError) as exc:
        p.exit(1, f"AutoUI: {exc}\n")


if __name__ == "__main__":
    main()
