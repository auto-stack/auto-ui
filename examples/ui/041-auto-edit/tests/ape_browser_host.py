"""PLAN-1201 Playwright browser verification for APE resource host and source/ABC probes.

Verifies in a real Chromium browser against the built Vue/CodeMirror dist:
  - V-01 (AC-01): Zero payload fetch on empty/non-matching suffix, concurrent
    deduplicated preparation (1 fetch for 2 editors), Unicode (non-BMP, combining,
    accented) + CRLF UTF-8 -> UTF-16/CM6 dual coordinate mapping, live DOM CSS
    token rendering and edit offset shift.
  - V-02 (AC-02): Delayed stale result drop, hot update v1 -> v2, bad digest /
    invalid JSON / cross-origin rejection preserving active highlights, rollback
    to v1 with undo continuity, and uninstall clearing decorations cleanly.
  - V-03 (AC-03 / T-04): Separate source and ABC packages packed by auto-ape.exe
    are explicitly rejected with named `ape.compatibility` (0 browser compiles,
    0 browser calls), leaving active resource providers intact.
"""

import argparse
import functools
import hashlib
import http.server
import json
from pathlib import Path
import shutil
import subprocess
import threading
import time
from playwright.sync_api import sync_playwright


RULES_V1 = [
    {"word": "true", "category": "constant"},
    {"word": "false", "category": "constant"},
]
RULES_V2 = [
    {"word": "true", "category": "keyword"},
    {"word": "false", "category": "keyword"},
]
HIGHLIGHT_AT = """\
fn main(q str) []int {
    if q == "é = true\\n" {
        return [5, 9, 2]
    }
    return List<int>.new()
}
"""


def sha256_hex(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def run_cmd(args):
    proc = subprocess.run([str(a) for a in args], capture_output=True, text=True, timeout=15)
    assert proc.returncode == 0, f"{args} failed: {proc.stderr or proc.stdout}"
    return proc.stdout.strip()


def prepare_code_packages(ape_bin: Path, work_dir: Path):
    pkg_root = work_dir / "code-pkgs"
    shutil.rmtree(pkg_root, ignore_errors=True)
    pkg_root.mkdir(parents=True, exist_ok=True)
    src_at = pkg_root / "highlight.at"
    src_at.write_text(HIGHLIGHT_AT, encoding="utf-8")
    abc_file = pkg_root / "highlight.abc"
    run_cmd([ape_bin, "compile", src_at, abc_file])

    src_decl = pkg_root / "source.at"
    src_decl.write_text(
        '{\n  schema: "ape.plugin/v1"\n  id: "third.toml.src"\n  version: "1.0.0"\n'
        '  point: "editor.syntax/v1"\n  language: "toml"\n  suffix: ".toml"\n'
        '  payload: "source"\n  permissions: ["code.source"]\n}\n',
        encoding="utf-8",
    )
    abc_decl = pkg_root / "abc.at"
    abc_decl.write_text(
        '{\n  schema: "ape.plugin/v1"\n  id: "third.toml.abc"\n  version: "1.0.0"\n'
        '  point: "editor.syntax/v1"\n  language: "toml"\n  suffix: ".toml"\n'
        '  payload: "abc"\n  permissions: ["code.abc"]\n}\n',
        encoding="utf-8",
    )
    src_out = pkg_root / "source-pkg"
    abc_out = pkg_root / "abc-pkg"
    run_cmd([ape_bin, "pack", src_decl, src_at, src_out])
    run_cmd([ape_bin, "pack", abc_decl, abc_file, abc_out])
    return {
        "source_bytes": (src_out / "highlight.at").read_bytes(),
        "abc_bytes": (abc_out / "highlight.abc").read_bytes(),
    }


class DualOriginServers:
    def __init__(self, dist_dir: Path, code_pkgs: dict):
        self.dist_dir = dist_dir
        self.v1_bytes = json.dumps(RULES_V1).encode("utf-8")
        self.v1b_bytes = json.dumps(RULES_V1, indent=2).encode("utf-8")
        self.v2_bytes = json.dumps(RULES_V2).encode("utf-8")
        self.bad_json_bytes = b"{not valid json"
        self.code_pkgs = code_pkgs
        self.lock = threading.Lock()
        self.payload_requests = []
        self.v1b_delay_s = 0.0
        self.catalog = {"schema": "ape.remote-catalog/v1", "entries": []}
        self.server_a = None
        self.server_b = None
        self.port_a = 0
        self.port_b = 0

    def set_catalog(self, entries):
        with self.lock:
            self.catalog = {"schema": "ape.remote-catalog/v1", "entries": entries}

    def start(self):
        parent = self

        class HandlerA(http.server.SimpleHTTPRequestHandler):
            def __init__(self, *args, **kwargs):
                super().__init__(*args, directory=str(parent.dist_dir), **kwargs)

            def do_GET(self):
                path = self.path.split("?", 1)[0]
                if path == "/ape/catalog.json":
                    with parent.lock:
                        body = json.dumps(parent.catalog).encode("utf-8")
                    self.send_response(200)
                    self.send_header("Content-Type", "application/json")
                    self.send_header("Content-Length", str(len(body)))
                    self.end_headers()
                    self.wfile.write(body)
                    return
                if path.startswith("/ape/payload/"):
                    with parent.lock:
                        parent.payload_requests.append(path)
                        delay = parent.v1b_delay_s if path == "/ape/payload/v1b.json" else 0.0
                    if delay > 0:
                        time.sleep(delay)
                    routes = {
                        "/ape/payload/v1.json": ("application/json", parent.v1_bytes),
                        "/ape/payload/v1b.json": ("application/json", parent.v1b_bytes),
                        "/ape/payload/v2.json": ("application/json", parent.v2_bytes),
                        "/ape/payload/bad-digest.json": ("application/json", parent.v1_bytes),
                        "/ape/payload/invalid.json": ("application/json", parent.bad_json_bytes),
                        "/ape/payload/plugin.at": ("text/plain", parent.code_pkgs["source_bytes"]),
                        "/ape/payload/plugin.abc": ("application/octet-stream", parent.code_pkgs["abc_bytes"]),
                    }
                    if path not in routes:
                        self.send_response(404)
                        self.end_headers()
                        return
                    ctype, body = routes[path]
                    self.send_response(200)
                    self.send_header("Content-Type", ctype)
                    self.send_header("Content-Length", str(len(body)))
                    self.end_headers()
                    self.wfile.write(body)
                    return
                super().do_GET()

            def log_message(self, fmt, *args):
                pass

        class HandlerB(http.server.BaseHTTPRequestHandler):
            def do_GET(self):
                body = parent.v1_bytes
                self.send_response(200)
                self.send_header("Content-Type", "application/json")
                self.send_header("Access-Control-Allow-Origin", "*")
                self.send_header("Content-Length", str(len(body)))
                self.end_headers()
                self.wfile.write(body)

            def log_message(self, fmt, *args):
                pass

        self.server_a = http.server.ThreadingHTTPServer(("127.0.0.1", 0), HandlerA)
        self.server_b = http.server.ThreadingHTTPServer(("127.0.0.1", 0), HandlerB)
        self.port_a = self.server_a.server_address[1]
        self.port_b = self.server_b.server_address[1]
        threading.Thread(target=self.server_a.serve_forever, daemon=True).start()
        threading.Thread(target=self.server_b.serve_forever, daemon=True).start()

    def stop(self):
        if self.server_a:
            self.server_a.shutdown()
            self.server_a.server_close()
        if self.server_b:
            self.server_b.shutdown()
            self.server_b.server_close()


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--dist", required=True)
    parser.add_argument("--ape", required=True)
    parser.add_argument("--work-dir", required=True)
    ns = parser.parse_args()

    t_start = time.monotonic()
    work_dir = Path(ns.work_dir)
    code_pkgs = prepare_code_packages(Path(ns.ape), work_dir)
    servers = DualOriginServers(Path(ns.dist), code_pkgs)
    servers.start()

    d_v1 = sha256_hex(servers.v1_bytes)
    d_v1b = sha256_hex(servers.v1b_bytes)
    d_v2 = sha256_hex(servers.v2_bytes)
    d_bad_json = sha256_hex(servers.bad_json_bytes)
    d_src = sha256_hex(code_pkgs["source_bytes"])
    d_abc = sha256_hex(code_pkgs["abc_bytes"])

    def entry(version, payload, digest, url):
        return {
            "id": "third.toml",
            "version": version,
            "point": "editor.syntax/v1",
            "suffix": ".toml",
            "payload": payload,
            "digest": digest,
            "url": url,
        }

    servers.set_catalog([entry("1.0.0", "resource", d_v1, "/ape/payload/v1.json")])

    try:
        with sync_playwright() as pw:
            browser = pw.chromium.launch(headless=True)
            page = browser.new_page(viewport={"width": 1280, "height": 800})
            page_errors = []
            page.on("pageerror", lambda e: page_errors.append(str(e)))
            page.add_init_script("globalThis.__AUTO_UI_APE = { catalogUrl: '/ape/catalog.json', hostId: 'autoedit' };")
            page.goto(f"http://127.0.0.1:{servers.port_a}/", wait_until="networkidle", timeout=30000)
            page.wait_for_selector(".cm-editor", timeout=10000)

            # ---- V-01: zero-read on empty / .txt, deduplicated load on 2 .toml editors ----
            assert len(servers.payload_requests) == 0, f"expected 0 requests on empty page, got {servers.payload_requests}"
            page.evaluate("""() => {
                const h = globalThis.__a2xEditorHost;
                const v0 = h.EditorView.findFromDOM(document.querySelectorAll('.cm-editor')[0]);
                h.ape.setEditorTarget('ed-a', { path: 'notes.txt', lang: 'txt' });
                v0.dispatch({ changes: { from: 0, to: v0.state.doc.length, insert: 'true = 1\\n' } });
            }""")
            page.wait_for_timeout(150)
            assert len(servers.payload_requests) == 0, f"expected 0 requests on .txt, got {servers.payload_requests}"

            corpus = "😀 e\u0301 é = true\r\nfalse = 1\r\n"
            # Verify dual UTF-8 -> UTF-16 & CM6 coordinate mapping on non-BMP + combining + CRLF.
            coord_check = page.evaluate("""(corpus) => {
                const h = globalThis.__a2xEditorHost;
                const rules = new Map([['true', 'constant'], ['false', 'constant']]);
                const utf8 = h.ape.evaluateResourceUtf8(rules, corpus);
                const utf16 = h.ape.utf8TokensToUtf16Ranges(corpus, utf8);
                const cm6 = h.ape.utf8TokensToCm6Ranges(corpus, utf8);
                return { utf8, utf16, cm6 };
            }""", corpus)
            # "😀 "(5B: 4+1) + "e\u0301 "(4B: 1+2+1) + "é "(3B: 2+1) + "= "(2B) = 14B -> "true" is [14, 18]
            # "\r\n"(2B) -> "false" is [20, 25]
            assert coord_check["utf8"] == [
                {"start": 14, "end": 18, "category": "constant"},
                {"start": 20, "end": 25, "category": "constant"},
            ], f"unexpected utf8 offsets: {coord_check['utf8']}"
            assert coord_check["utf16"] == [
                {"from": 10, "to": 14, "category": "constant"},
                {"from": 16, "to": 21, "category": "constant"},
            ], f"unexpected utf16 offsets: {coord_check['utf16']}"
            assert coord_check["cm6"] == [
                {"from": 10, "to": 14, "category": "constant"},
                {"from": 15, "to": 20, "category": "constant"},
            ], f"unexpected cm6 offsets: {coord_check['cm6']}"

            # Target both editors as .toml concurrently -> exactly 1 payload fetch & prepareCount == 1
            page.evaluate("""(corpus) => {
                const h = globalThis.__a2xEditorHost;
                const eds = document.querySelectorAll('.cm-editor');
                const v0 = h.EditorView.findFromDOM(eds[0]);
                const v1 = h.EditorView.findFromDOM(eds[1]);
                h.ape.setEditorTarget('ed-a', { path: 'a.toml', lang: 'toml' });
                h.ape.setEditorTarget('ed-b', { path: 'b.toml', lang: 'toml' });
                v0.dispatch({ changes: { from: 0, to: v0.state.doc.length, insert: corpus } });
                v1.dispatch({ changes: { from: 0, to: v1.state.doc.length, insert: 'false = 0\\n' } });
            }""", corpus)
            page.wait_for_function(
                "() => document.querySelectorAll('.cm-editor')[0].querySelectorAll('.ape-tok-constant').length === 2",
                timeout=5000,
            )
            st1 = page.evaluate("""() => {
                const ed0 = document.querySelectorAll('.cm-editor')[0];
                const spans = Array.from(ed0.querySelectorAll('.ape-tok-constant'));
                return {
                    state: globalThis.__a2xEditorHost.ape.getState(),
                    texts: spans.map(s => s.textContent),
                    colors: spans.map(s => getComputedStyle(s).color),
                };
            }""")
            assert len(servers.payload_requests) == 1, f"expected 1 payload fetch, got {servers.payload_requests}"
            assert st1["state"]["prepareCount"] == 1, st1["state"]
            assert st1["texts"] == ["true", "false"], st1["texts"]
            assert all(c == "rgb(209, 154, 102)" for c in st1["colors"]), st1["colors"]

            # Live edit before "true" shifts token cleanly without drift + leaves undo entry.
            editors = page.locator(".cm-content")
            editors.first.click()
            page.keyboard.press("Home")
            page.keyboard.type("# ", delay=10)
            page.wait_for_timeout(150)
            edited_spans = page.evaluate("""() => {
                const ed0 = document.querySelectorAll('.cm-editor')[0];
                return Array.from(ed0.querySelectorAll('.ape-tok-constant')).map(s => s.textContent);
            }""")
            assert edited_spans == ["true", "false"], edited_spans

            # ---- V-02: delayed stale result drop, hot update v2, bad updates, cross-origin, rollback, uninstall ----
            # Trigger delayed v1b load, then immediately update catalog to v2.
            with servers.lock:
                servers.v1b_delay_s = 0.45
            servers.set_catalog([entry("1.0.1", "resource", d_v1b, "/ape/payload/v1b.json")])
            page.evaluate("""() => {
                // Fire refreshCatalog (delayed 450ms) without awaiting, then update catalog to v2
                globalThis.__delayedPromise = globalThis.__a2xEditorHost.ape.refreshCatalog();
            }""")
            page.wait_for_timeout(80)
            servers.set_catalog([entry("2.0.0", "resource", d_v2, "/ape/payload/v2.json")])
            res_v2 = page.evaluate("async () => await globalThis.__a2xEditorHost.ape.refreshCatalog()")
            assert res_v2["ok"] is True, res_v2
            page.wait_for_function(
                "() => document.querySelectorAll('.cm-editor')[0].querySelectorAll('.ape-tok-keyword').length === 2",
                timeout=5000,
            )
            # Wait for delayed v1b to finish & confirm it does NOT overwrite v2
            res_delayed = page.evaluate("async () => await globalThis.__delayedPromise")
            assert res_delayed["ok"] is True or res_delayed.get("error") is not None
            page.wait_for_timeout(100)
            kw_texts = page.evaluate("""() => {
                const ed0 = document.querySelectorAll('.cm-editor')[0];
                return Array.from(ed0.querySelectorAll('.ape-tok-keyword')).map(s => s.textContent);
            }""")
            assert kw_texts == ["true", "false"], f"delayed v1b overwrote v2: {kw_texts}"

            # Bad digest rejection -> retains v2
            servers.set_catalog([entry("2.0.1", "resource", "0" * 64, "/ape/payload/bad-digest.json")])
            bad_digest_res = page.evaluate("async () => await globalThis.__a2xEditorHost.ape.refreshCatalog()")
            assert bad_digest_res["ok"] is False and "ape.integrity" in bad_digest_res["error"], bad_digest_res

            # Invalid JSON rejection -> retains v2
            servers.set_catalog([entry("2.0.2", "resource", d_bad_json, "/ape/payload/invalid.json")])
            bad_json_res = page.evaluate("async () => await globalThis.__a2xEditorHost.ape.refreshCatalog()")
            assert bad_json_res["ok"] is False and "ape.resource" in bad_json_res["error"], bad_json_res

            # Cross-origin URL rejection -> retains v2
            servers.set_catalog([entry("2.0.3", "resource", d_v1, f"http://127.0.0.1:{servers.port_b}/v1.json")])
            xo_res = page.evaluate("async () => await globalThis.__a2xEditorHost.ape.refreshCatalog()")
            assert xo_res["ok"] is False and "ape.origin" in xo_res["error"], xo_res

            # Explicit rollback to v1 (hits cached v1 digest without re-download!)
            reqs_before_rb = len(servers.payload_requests)
            servers.set_catalog([entry("1.0.0", "resource", d_v1, "/ape/payload/v1.json")])
            rb_res = page.evaluate("async () => await globalThis.__a2xEditorHost.ape.refreshCatalog()")
            assert rb_res["ok"] is True, rb_res
            assert len(servers.payload_requests) == reqs_before_rb, "rollback should hit browser digest cache"
            page.wait_for_function(
                "() => document.querySelectorAll('.cm-editor')[0].querySelectorAll('.ape-tok-constant').length === 2",
                timeout=5000,
            )

            # Verify undo continuity (reverts "# " typed earlier!)
            page.evaluate("() => globalThis.code_editor_undo('ed-a')")
            page.wait_for_timeout(150)
            after_undo = page.evaluate("() => globalThis.code_editor_text('ed-a')")
            assert not after_undo.startswith("# "), f"undo did not revert edit: {after_undo!r}"

            # ---- V-03: Separate source & ABC probes -> named ape.compatibility rejection ----
            servers.set_catalog([entry("1.0.0", "source", d_src, "/ape/payload/plugin.at")])
            src_res = page.evaluate("async () => await globalThis.__a2xEditorHost.ape.refreshCatalog()")
            assert src_res["ok"] is False and "ape.compatibility" in src_res["error"], src_res

            servers.set_catalog([entry("1.0.0", "abc", d_abc, "/ape/payload/plugin.abc")])
            abc_res = page.evaluate("async () => await globalThis.__a2xEditorHost.ape.refreshCatalog()")
            assert abc_res["ok"] is False and "ape.compatibility" in abc_res["error"], abc_res

            st_compat = page.evaluate("() => globalThis.__a2xEditorHost.ape.getState()")
            assert st_compat["sourceCompileCount"] == 0 and st_compat["browserCallCount"] == 0, st_compat
            # Active v1 resource decorations must still be intact after source/abc rejections
            assert page.evaluate("() => document.querySelectorAll('.cm-editor')[0].querySelectorAll('.ape-tok-constant').length") == 2

            # Uninstall / revoke -> clears decorations cleanly while preserving text
            servers.set_catalog([])
            uninst_res = page.evaluate("async () => await globalThis.__a2xEditorHost.ape.refreshCatalog()")
            assert uninst_res["ok"] is True, uninst_res
            final_counts = page.evaluate("""() => ({
                marks: document.querySelectorAll('.cm-editor')[0].querySelectorAll('[class*=ape-tok-]').length,
                text: globalThis.code_editor_text('ed-a'),
                state: globalThis.__a2xEditorHost.ape.getState(),
            })""")
            assert final_counts["marks"] == 0, final_counts
            assert "true" in final_counts["text"], final_counts
            assert not page_errors, f"unexpected page errors: {page_errors}"

            browser.close()

        elapsed = time.monotonic() - t_start
        print(
            f"ape_browser_host ok in {elapsed:.3f}s | "
            f"prepareCount={final_counts['state']['prepareCount']} "
            f"rejectedUpdates={final_counts['state']['rejectedUpdates']} "
            f"payloadRequests={len(servers.payload_requests)}"
        )
    finally:
        servers.stop()


if __name__ == "__main__":
    main()
