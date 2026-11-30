"""PLAN-132: drive auto-ui-tool.exe (framed JSON) to generate + build the Vue project.

usage: vue_build.py <auto-ui-tool.exe> <project_root> [--no-build]
Env passed through: AUTO_UI_ACE_VUE=1, AUTO_UI_THEME (not set here: the index.html is theme-agnostic).
Prints each response's op/id/status and the first 600 chars of any error.
"""
import json, os, struct, subprocess, sys, time


def send(proc, envelope):
    payload = json.dumps(envelope, ensure_ascii=False).encode("utf-8")
    proc.stdin.write(struct.pack(">I", len(payload)) + payload)
    proc.stdin.flush()


def read_exact(stream, count):
    buf = b""
    while len(buf) < count:
        chunk = stream.read(count - len(buf))
        if not chunk:
            raise EOFError("tool closed the control stream")
        buf += chunk
    return buf


def next_response(proc):
    (length,) = struct.unpack(">I", read_exact(proc.stdout, 4))
    return json.loads(read_exact(proc.stdout, length))


def roundtrip(proc, envelope, timeout=None):
    send(proc, envelope)
    while True:
        reply = next_response(proc)
        if reply.get("id") == envelope["id"] and reply.get("type") != "event":
            return reply
        if reply.get("type") == "event":
            event = reply.get("event", {})
            print("  event", event.get("event"), str(event.get("message", ""))[:160], flush=True)


def request(project_root, name, mode):
    return {
        "origin": {"kind": "static", "source": {"path": project_root + "/pac.at"}, "unsupported": []},
        "project_root": project_root,
        "identity": {"name": name, "version": None, "lang": None},
        "display": {k: None for k in ("title", "title_zh", "icon", "category", "opens", "theme", "accent",
                                      "desktop_render", "daemon", "desktop", "desktop_exe", "ui_config")},
        "runtime": {"api": None, "scene": None, "front_port": None, "back_port": None, "media_root": None,
                    "photo_root": None, "window": {"kind": "fit"}},
        "scene": "ui",
        "members": [],
        "render": {"render": {"kind": "single", "name": "vue"}, "legacy_backend": None, "effective_backend": None},
        "external_backend": None,
        "toggles": {"shadcn": {"kind": "unset"}, "default_classes": {"kind": "unset"}},
        "theme_decl": None,
        "dep_roots": [],
        "package_assets": {"npm_deps": None, "styles": None, "i18n": None},
        "exe_name": None,
        "has_rust_sidecar": False,
        "front_decl": None,
        "front_node_form": "src/front",
        "input_sources": [],
        "output_root": None,
        "mode": mode,
        "raw": [],
        "raw_nodes": [],
    }


def main():
    exe, root = sys.argv[1], sys.argv[2].replace("\\", "/")
    do_build = "--no-build" not in sys.argv
    env = dict(os.environ, AUTO_UI_ACE_VUE="1")
    proc = subprocess.Popen([exe], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE, env=env)
    ident = 1
    try:
        for op in ["generate_ui"] + (["build_ui"] if do_build else []):
            started = time.time()
            reply = roundtrip(proc, {"protocol_version": 1, "id": ident, "body": {"op": op, "request": {"wire": 1, "request": request(root, "ace-base-style-parity", "generate" if op == "generate_ui" else "build")}}})
            ident += 1
            body = reply.get("body", reply)
            print(op, "in %.1fs" % (time.time() - started), "->", json.dumps(body, ensure_ascii=False)[:900], flush=True)
            if body.get("type") == "error":
                print("STOP after", op)
                break
    finally:
        try:
            proc.stdin.close()
        except Exception:
            pass
        try:
            proc.wait(timeout=30)
        except subprocess.TimeoutExpired:
            proc.kill()
        err = proc.stderr.read().decode("utf-8", "replace")
        tail = "\n".join(err.strip().splitlines()[-12:])
        if tail:
            print("stderr tail:\n" + tail)


if __name__ == "__main__":
    main()
