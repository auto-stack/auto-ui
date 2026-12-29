"""Fast schema and link-input checks for the ac.static/1 desktop host."""
import hashlib
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

from bindings import Getter
import static_bindings as sb


def receipt():
    def entry(ordinal, name, payload, params):
        return dict(kind="handler" if name else "init", ordinal=ordinal, msg=name,
                    symbol=f"acmod.call.{ordinal}.v1", payload=payload,
                    params=["i64", *params], result=["i32"])

    return dict(
        abi="ac.static/1",
        build=dict(profile="release", backend="cranelift", opt_level="speed",
                   target="x86_64-pc-windows-msvc"),
        storage_exports=["ac_rt_storage_get", "ac_rt_storage_set", "ac_rt_storage_version"],
        context_exports=["ac_rt_context_enter", "ac_rt_context_leave", "ac_rt_context_drop"],
        state=dict(abi="ac.state/1", size=96, align=8, dirty_bytes=1,
                   dirty_entry="acmod.state.dirty.v1", release_entry="acmod.state.release.v1",
                   size_entry="acmod.state.size.v1"),
        # The bitmap uses receipt order, not field export numbers or UI order.
        cells=[dict(name=n, type=t, width=w, field_entry=f"acmod.field.{i + 10}.v1")
               for i, (n, t, w) in enumerate([("ac_result_str", "str", 16),
                                             ("dark_mode", "bool", 4), ("raw", "Str", 16)])],
        entries=[entry(0, None, [], []), entry(4, "Changed", ["str"], ["i64", "i32"]),
                 entry(3, "AcRead_label", [], [])],
    )


def generate(r):
    return sb.generate(r, 'input { oninput: .Changed } storage.set("saved", .raw)',
                       {"raw": "String", "dark_mode": "bool"}, {"Changed": ["String"]},
                       [Getter("label", "String", '.raw + " .dark_mode"')])


class StaticBindings(unittest.TestCase):
    def test_direct_calls_and_dirty_order(self):
        parts = generate(receipt())
        self.assertIn('fn raw_4(p0:i64, p1:i64, p2:i32)', parts["host"])
        self.assertIn('AC_DEPENDENCIES: &[[u8;ac_static::DIRTY_BYTES]] = &[[4]]', parts["host"])
        self.assertIn('read_string(2)', parts["on"])
        self.assertIn('last_input_text()', parts["on"])
        self.assertIn('read_string(0)', parts["getters"])
        self.assertIn('fn open_at(', parts["getters"])
        self.assertIn('fn context_enter(root:i64)', parts["host"])
        self.assertNotIn("libloading", parts["host"])
        self.assertNotIn(".dll", parts["host"])

    def test_wrong_identity_frame_field_or_bitmap_is_rejected(self):
        for key, value in [
            ("abi", "ac.mod/1"), ("build.profile", "dev"), ("module", {}),
            ("context_exports", []), ("context_exports.1", "ac_rt_context_drop"),
            ("storage_exports", []), ("state.dirty_bytes", 2), ("state.align", 4),
            ("cells.1.width", 16), ("cells.1.field_entry", "acmod.field.10.v1"),
            ("entries.1.params", ["i64", "i32"]), ("entries.1.payload", ["bool"]),
            ("entries.1.symbol", "acmod.call.3.v1"),
        ]:
            with self.subTest(key=key):
                r = receipt()
                target = r
                *parents, name = key.split(".")
                for part in parents:
                    target = target[int(part) if part.isdigit() else part]
                target[int(name) if name.isdigit() else name] = value
                with self.assertRaises(ValueError):
                    generate(r)

    def test_link_order_integrity_and_spaces(self):
        with TemporaryDirectory(prefix="static guest ") as tmp:
            folder = Path(tmp).resolve()
            rsp = folder / "args.rsp"
            files = ["first file.obj", "runtime.lib"]
            r = receipt()
            r["link"] = dict(objects=files[:1], libraries=files[1:],
                             sha256={f: hashlib.sha256(f.encode()).hexdigest() for f in files})
            for f in files:
                (folder / f).write_bytes(f.encode())
            self.assertEqual(sb.link_args(r, folder, rsp), ["@" + str(rsp)])
            self.assertEqual(rsp.read_text(encoding="utf8").splitlines(),
                             ["-Clink-arg=" + str(folder / f) for f in files])
            (folder / files[1]).write_bytes(b"changed")
            with self.assertRaisesRegex(ValueError, "hash mismatch"):
                sb.link_args(r, folder, rsp)
            r["link"]["objects"] = ["../outside.obj"]
            r["link"]["sha256"]["../outside.obj"] = r["link"]["sha256"].pop(files[0])
            with self.assertRaisesRegex(ValueError, "nonlocal"):
                sb.link_args(r, folder, rsp)


if __name__ == "__main__":
    unittest.main()
