"""PLAN-1227 Playwright real-browser verification for auto_ape_wasm.wasm + Web Worker + Ed25519.

Verifies in a real Chromium browser against the built Vue/CodeMirror dist:
  - Compiles real highlight.abc and infinite-loop loop.abc with auto-ape.exe.
  - Serves real release auto_ape_wasm.wasm at /ape/auto_ape_wasm.wasm.
  - Signs abc bytes with WebCrypto Ed25519 and verifies via verifyApeEd25519.
  - Executes abc in Web Worker (WebAssembly.instantiate) and verifies .ape-tok-constant
    highlighting on "é = true\n" (abcCallCount >= 1, 0 pageerror).
  - Negative control 1: tampered Ed25519 signature rejected with `ape.trust`,
    preserving active highlight.
  - Negative control 2: infinite-loop loop.abc hits Worker hard timeout (`ape.budget`)
    and terminates Worker without freezing Chromium UI.
"""

import argparse
import hashlib
import http.server
import json
from pathlib import Path
import shutil
import subprocess
import threading
import time
from playwright.sync_api import sync_playwright

HIGHLIGHT_AT = """\
fn main(q str) []int {
    if q == "é = true\\n" {
        return [5, 9, 2]
    }
    return List<int>.new()
}
"""

LOOP_AT = """\
fn main(q str) []int {
    while true {
    }
    return List<int>.new()
}
"""


def sha256_hex(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def run_cmd(args):
    proc = subprocess.run([str(a) for a in args], capture_output=True, text=True, timeout=20)
    assert proc.returncode == 0, f"{args} failed: {proc.stderr or proc.stdout}"
    return proc.stdout.strip()


def compile_abc_fixtures(ape_bin: Path, work_dir: Path):
    pkg_root = work_dir / "wasm-abc-fixtures"
    shutil.rmtree(pkg_root, ignore_errors=True)
    pkg_root.mkdir(parents=True, exist_ok=True)

    hi_at = pkg_root / "highlight.at"
    hi_at.write_text(HIGHLIGHT_AT, encoding="utf-8")
    hi_abc = pkg_root / "highlight.abc"
    run_cmd([ape_bin, "compile", hi_at, hi_abc])

    loop_at = pkg_root / "loop.at"
    loop_at.write_text(LOOP_AT, encoding="utf-8")
    loop_abc = pkg_root / "loop.abc"
    run_cmd([ape_bin, "compile", loop_at, loop_abc])

    return {
        "highlight_abc": hi_abc.read_bytes(),
        "loop_abc": loop_abc.read_bytes(),
    }


class WasmApeServer:
    def __init__(self, dist_dir: Path, wasm_path: Path, fixtures: dict):
        self.dist_dir = dist_dir
        self.wasm_bytes = wasm_path.read_bytes()
        self.fixtures = fixtures
        self.lock = threading.Lock()
        self.catalog = {"schema": "ape.remote-catalog/v1", "entries": []}
        self.server = None
        self.port = 0

    def set_catalog(self, entries):
        with self.lock:
            self.catalog = {"schema": "ape.remote-catalog/v1", "entries": entries}

    def start(self):
        parent = self

        class Handler(http.server.SimpleHTTPRequestHandler):
            def __init__(self, *args, **kwargs):
                super().__init__(*args, directory=str(parent.dist_dir), **kwargs)

            def do_GET(self):
                path = self.path.split("?", 1)[0]
                if path == "/ape/catalog.json":
                    with parent.lock:
                        body = json.dumps(parent.catalog).encode("utf-8")
                    ctype = "application/json"
                elif path == "/ape/auto_ape_wasm.wasm":
                    body = parent.wasm_bytes
                    ctype = "application/wasm"
                elif path == "/ape/payload/highlight.abc":
                    body = parent.fixtures["highlight_abc"]
                    ctype = "application/octet-stream"
                elif path == "/ape/payload/loop.abc":
                    body = parent.fixtures["loop_abc"]
                    ctype = "application/octet-stream"
                else:
                    super().do_GET()
                    return
                self.send_response(200)
                self.send_header("Content-Type", ctype)
                self.send_header("Content-Length", str(len(body)))
                self.end_headers()
                self.wfile.write(body)

            def log_message(self, fmt, *args):
                pass

        self.server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        self.port = self.server.server_address[1]
        threading.Thread(target=self.server.serve_forever, daemon=True).start()

    def stop(self):
        if self.server:
            self.server.shutdown()
            self.server.server_close()


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--dist", required=True)
    parser.add_argument("--ape", required=True)
    parser.add_argument("--wasm", required=True)
    parser.add_argument("--work-dir", required=True)
    ns = parser.parse_args()

    t_start = time.monotonic()
    fixtures = compile_abc_fixtures(Path(ns.ape), Path(ns.work_dir))
    srv = WasmApeServer(Path(ns.dist), Path(ns.wasm), fixtures)
    srv.start()

    d_hi = sha256_hex(fixtures["highlight_abc"])
    d_loop = sha256_hex(fixtures["loop_abc"])

    try:
        with sync_playwright() as pw:
            browser = pw.chromium.launch(headless=True)
            page = browser.new_page(viewport={"width": 1280, "height": 800})
            page_errors = []
            page.on("pageerror", lambda e: page_errors.append(str(e)))
            page.add_init_script(
                "globalThis.__AUTO_UI_APE = { catalogUrl: '/ape/catalog.json', wasmUrl: '/ape/auto_ape_wasm.wasm', hostId: 'autoedit' };"
            )
            page.goto(f"http://127.0.0.1:{srv.port}/", wait_until="networkidle", timeout=30000)
            page.wait_for_selector(".cm-editor", timeout=10000)

            # Generate Ed25519 keypair and sign highlight.abc bytes inside WebCrypto
            sig_info = page.evaluate("""async (hexBytes) => {
                const bytes = new Uint8Array(hexBytes.match(/.{2}/g).map(h => parseInt(h, 16)));
                const kp = await crypto.subtle.generateKey({ name: 'Ed25519' }, true, ['sign', 'verify']);
                const rawPub = new Uint8Array(await crypto.subtle.exportKey('raw', kp.publicKey));
                const sig = new Uint8Array(await crypto.subtle.sign('Ed25519', kp.privateKey, bytes));
                const toHex = (u8) => Array.from(u8).map(b => b.toString(16).padStart(2, '0')).join('');
                return { pubkey: toHex(rawPub), signature: toHex(sig) };
            }""", fixtures["highlight_abc"].hex())

            srv.set_catalog([{
                "id": "third.toml.abc",
                "version": "1.0.0",
                "point": "editor.syntax/v1",
                "suffix": ".toml",
                "payload": "abc",
                "digest": d_hi,
                "url": "/ape/payload/highlight.abc",
                "pubkey": sig_info["pubkey"],
                "signature": sig_info["signature"],
            }])

            page.evaluate("""() => {
                const h = globalThis.__a2xEditorHost;
                const v0 = h.EditorView.findFromDOM(document.querySelectorAll('.cm-editor')[0]);
                h.ape.setEditorTarget('ed-a', { path: 'a.toml', lang: 'toml' });
                v0.dispatch({ changes: { from: 0, to: v0.state.doc.length, insert: 'é = true\\n' } });
            }""")
            res_ok = page.evaluate("async () => await globalThis.__a2xEditorHost.ape.refreshCatalog()")
            assert res_ok["ok"] is True, res_ok
            page.wait_for_function(
                "() => document.querySelectorAll('.cm-editor')[0].querySelectorAll('.ape-tok-constant').length === 1",
                timeout=5000,
            )
            st1 = page.evaluate("""() => ({
                text: document.querySelectorAll('.cm-editor')[0].querySelector('.ape-tok-constant')?.textContent,
                state: globalThis.__a2xEditorHost.ape.getState(),
            })""")
            assert st1["text"] == "true", st1
            assert st1["state"]["abcCallCount"] >= 1, st1["state"]

            # Negative control 1: tampered Ed25519 signature rejected with ape.trust; existing highlight preserved
            bad_sig = ("00" if sig_info["signature"][:2] != "00" else "ff") + sig_info["signature"][2:]
            srv.set_catalog([{
                "id": "third.toml.abc",
                "version": "1.0.1",
                "point": "editor.syntax/v1",
                "suffix": ".toml",
                "payload": "abc",
                "digest": d_hi,
                "url": "/ape/payload/highlight.abc",
                "pubkey": sig_info["pubkey"],
                "signature": bad_sig,
            }])
            res_tamper = page.evaluate("async () => await globalThis.__a2xEditorHost.ape.refreshCatalog()")
            assert res_tamper["ok"] is False and "ape.trust" in res_tamper["error"], res_tamper
            assert page.evaluate("() => document.querySelectorAll('.cm-editor')[0].querySelectorAll('.ape-tok-constant').length") == 1

            # Negative control 2: infinite-loop loop.abc terminated by Worker timeout without freezing UI
            srv.set_catalog([{
                "id": "third.toml.abc",
                "version": "1.0.2",
                "point": "editor.syntax/v1",
                "suffix": ".toml",
                "payload": "abc",
                "digest": d_loop,
                "url": "/ape/payload/loop.abc",
            }])
            res_loop = page.evaluate("async () => await globalThis.__a2xEditorHost.ape.refreshCatalog()")
            assert res_loop["ok"] is False and (
                "ape.budget" in res_loop["error"] or "timeout" in res_loop["error"]
            ), res_loop

            # Verify Chromium editor remains responsive after worker.terminate()
            page.evaluate("""() => {
                const h = globalThis.__a2xEditorHost;
                const v0 = h.EditorView.findFromDOM(document.querySelectorAll('.cm-editor')[0]);
                v0.dispatch({ changes: { from: v0.state.doc.length, insert: '# alive' } });
            }""")
            txt = page.evaluate("""() => {
                const h = globalThis.__a2xEditorHost;
                const v0 = h.EditorView.findFromDOM(document.querySelectorAll('.cm-editor')[0]);
                return v0 ? v0.state.doc.toString() : '';
            }""")
            assert "# alive" in txt, txt
            assert not page_errors, f"unexpected page errors: {page_errors}"
            browser.close()

        elapsed = time.monotonic() - t_start
        print(
            f"ape_browser_wasm_abc ok in {elapsed:.3f}s | "
            f"abcCallCount={st1['state']['abcCallCount']} wasmUrl={st1['state']['wasmUrl']}"
        )
    finally:
        srv.stop()


if __name__ == "__main__":
    main()
