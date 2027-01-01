"""Index the original Store samples before compiling their handlers."""

from hashlib import sha256
import json
import os
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

from aace_app_package import resolve_app
from aace_store_package import Reader, lex


EXAMPLES = Path(__file__).resolve().parents[1] / "examples/ui"


class StoreIndex(unittest.TestCase):
    def package(self, directory):
        result = resolve_app(EXAMPLES / directory)
        self.assertEqual(json.loads(json.dumps(result)), result)
        self.assertEqual(set(result["modules"]), set(result["order"]))
        self.assertEqual(result["order"][-1], "app")
        for module in result["modules"].values():
            raw = Path(module["path"]).read_bytes()
            self.assertEqual(module["sha256"], sha256(raw).hexdigest())
            for item in module["declarations"]:
                self.assertIn(item["name"].encode(), raw[item["start"]:item["end"]])
        return result

    def test_calendar_compiles_only_bound_widget_and_helpers(self):
        index = self.package("016-calendar")
        self.assertEqual(set(index["modules"]), {"app", "calendar_store", "date_picker", "date_util"})
        dep = index["dependencies"]["date_picker"]["modules"]
        self.assertIn("date_range_picker", dep)
        for key in ("date_picker", "date_util"):
            self.assertEqual(index["modules"][key]["sha256"], dep[key]["sha256"])
        funcs = index["modules"]["date_util"]["declarations"]
        result = next(f["result"] for f in funcs if f["name"] == "weekday_header")
        self.assertEqual(result, "[]str")
        self.assertEqual(index["endpoints"], [])

    def test_chat_stream_signature_and_endpoint(self):
        index = self.package("017-chat")
        headers = {f["name"]: f for f in index["modules"]["back.api"]["declarations"]}
        self.assertEqual(headers["ChatEvent"]["kind"], "tag")
        self.assertEqual(headers["stream"]["result"], "Stream<ChatEvent>")
        self.assertIn(dict(method="GET", path="/api/stream", function="stream"), index["endpoints"])

    def test_reader_routes_share_store_and_resolve_legacy_sibling(self):
        index = self.package("018-book-reader")
        self.assertEqual(index["routes"], {
            "/": "pages.bookshelf", "/book/:id": "pages.book_detail",
            "/book/:id/chapter/:ch": "pages.reading", "/settings": "pages.settings",
        })
        page = index["modules"]["pages.reading"]
        self.assertEqual(page["imports"]["store"], ["BooksStore"])
        self.assertEqual(index["store"]["module"], "book_store")
        self.assertEqual(page["legacy_imports"], {"fmt": ["pct"]})
        self.assertIn(dict(method="PUT", path="/api/books/:id/progress", function="update_progress"),
                      index["endpoints"])
        self.assertFalse(any(k.startswith("components.") for k in index["modules"]))

    def test_video_routes_bind_native_api(self):
        index = self.package("019-video-app")
        self.assertEqual(index["routes"], {"/": "pages.home", "/watch/:id": "pages.watch"})
        self.assertIn("toggle_like", index["modules"]["pages.watch"]["imports"]["back.api"])

    def test_music_player_resolves_media_package_and_root(self):
        index = self.package("020-music-player")
        self.assertEqual(index["media_root"], "E:\\Music\\")
        self.assertIn("media_player", index["modules"])
        self.assertIn("transport_controls", index["modules"])
        self.assertEqual(index["store"]["module"], "player_store")

    def test_blog_viewer_resolves_root_store_and_routes(self):
        index = self.package("021-blog-viewer")
        self.assertEqual(index["routes"], {"/": "pages.home", "/post/:id": "pages.detail", "/new": "pages.editor"})
        self.assertEqual(index["store"]["module"], "blog_store")
        self.assertIn("store", index["modules"]["app"]["imports"])

    def test_kanban_resolves_board_store_and_drag_props(self):
        index = self.package("022-kanban")
        self.assertEqual(index["routes"], {"/": "pages.board"})
        self.assertEqual(index["store"]["module"], "board_store")

    def test_realworld_resolves_multi_store_and_seven_routes(self):
        index = self.package("023-realworld")
        self.assertEqual(set(index["store"]["modules"]), {"auth_store", "article_store"})
        self.assertEqual(len(index["routes"]), 7)

    def test_charts_resolves_widget_library_subset(self):
        index = self.package("024-charts")
        self.assertEqual(set(index["modules"]),
                         {"app", "line_chart", "bar_chart", "area_chart", "donut_chart", "chart_geom"})
        self.assertEqual(index["store"]["modules"], [])

    def test_sys_monitor_resolves_module_scoped_types_and_sys_ops(self):
        from aace_store_ir import Program
        from aace_store_view import Layout
        index = self.package("025-sys-monitor")
        p = Program(index)
        self.assertIn(("back.api", "ProcInfo"), p.module_types)
        self.assertIn(("types", "ProcInfo"), p.module_types)
        self.assertNotEqual(p.module_types["back.api", "ProcInfo"], p.module_types["types", "ProcInfo"])
        component, inv = Layout(p).emit()
        self.assertIn("alert-dialog", inv["controls"])
        self.assertIn("table-row", inv["controls"])
        self.assertIn("on_right_click:Some(AppMsg::processes_RowCtx", component)
        self.assertIn("pub fn view_mini(", component)

    def test_database_resolves_transitive_packages_and_watch(self):
        from aace_store_ir import Program
        from aace_store_view import Layout
        index = self.package("026-database")
        self.assertTrue({"tree_view", "data_table_view", "pagination_control", "components.browse_data"}
                        .issubset(index["modules"]))
        p = Program(index)
        self.assertIn("data_table_view", p.watches)
        self.assertIn("TreeIcon", p.fragments)
        component, inv = Layout(p).emit()
        self.assertIn("scroll", inv["controls"])
        self.assertIn("DataTableView", inv["controls"])
        self.assertIn("PaginationControl", inv["controls"])

    def test_launcher_resolves_command_palette_and_slot(self):
        from aace_store_ir import Program
        from aace_store_view import Layout
        index = self.package("028-launcher")
        self.assertEqual(set(index["modules"]), {"app", "command_palette", "palette_data", "palette_search"})
        p = Program(index)
        self.assertTrue(p.key_bindings)
        component, inv = Layout(p).emit()
        self.assertEqual(inv["controls"]["CommandPalette"], 1)
        self.assertEqual(inv["controls"]["slot"], 1)
        self.assertIn("Grid view", component)

    def test_file_manager_resolves_session_and_packages(self):
        from aace_store_ir import Program
        from aace_store_view import Layout
        index = self.package("027-file-manager")
        self.assertTrue({"collection_view", "prompt_dialog", "form_field_layout", "search_field", "thumbnail_content"}
                        .issubset(index["modules"]))
        p = Program(index)
        self.assertIn("file:list", p.file_bindings)
        self.assertIn("file:mutate", p.file_bindings)
        self.assertEqual(len(p.storage_bindings), 4)
        self.assertIn("ThumbnailContent", p.fragments)
        component, inv = Layout(p).emit()
        self.assertIn("CollectionView", inv["controls"])
        self.assertIn("SearchField", inv["controls"])

    def test_photo_gallery_resolves_multi_owner_viewport_and_photo_service(self):
        from aace_store_ir import Program
        from aace_store_view import Layout
        index = self.package("029-photo-gallery")
        self.assertTrue({"asset_browser", "image_viewport", "gallery_store", "collection_view", "filter_bar"}
                        .issubset(index["modules"]))
        p = Program(index)
        self.assertIn("tick", p.initial)
        self.assertEqual(p.input_fields["image_viewport_src"][0], "multi")
        component, inv = Layout(p).emit()
        self.assertEqual(inv["controls"]["ImageViewport"], 2)
        self.assertIn("AssetBrowser", inv["controls"])
        self.assertIn("AppMsg::__TickAll", component)

    def test_minesweeper_resolves_dynamic_grid_and_right_click(self):
        from aace_store_ir import Program
        from aace_store_view import Layout
        index = self.package("038-minesweeper")
        p = Program(index)
        component, inv = Layout(p).emit()
        self.assertIn("grid", inv["controls"])
        self.assertIn("on_right_click:Some(AppMsg::Flag(", component)
        self.assertIn('minesweeper_store_cols', component)

    def test_paint_resolves_canvas_and_color_picker(self):
        from aace_store_ir import Program
        from aace_store_view import Layout
        index = self.package("031-paint")
        p = Program(index)
        component, inv = Layout(p).emit()
        self.assertEqual(inv["controls"]["canvas"], 7)
        self.assertEqual(inv["controls"]["ColorPicker"], 1)
        self.assertIn("View::Canvas {", component)
        self.assertIn("ElementHitHandler::new_labeled", component)

    def test_video_player_resolves_media_player_and_web_component(self):
        from aace_store_ir import Program
        from aace_store_view import Layout
        index = self.package("030-video-player")
        p = Program(index)
        self.assertIn("FilePicker", p.web_components)
        component, inv = Layout(p).emit()
        self.assertEqual(inv["controls"]["MediaPlayer"], 1)
        self.assertEqual(inv["controls"]["video"], 1)
        self.assertEqual(inv["controls"]["Playlist"], 1)

    def test_image_viewer_resolves_image_session_and_viewport(self):
        from aace_store_ir import Program
        from aace_store_view import Layout
        index = self.package("031-image-viewer")
        p = Program(index)
        self.assertIn("tick", p.initial)
        component, inv = Layout(p).emit()
        self.assertEqual(inv["controls"]["ImageViewport"], 1)
        self.assertEqual(inv["controls"]["image_surface"], 1)
        self.assertIn("AppMsg::__TickAll", component)

    def test_bad_collection_signature(self):
        for ty in ("[unknown]str", "[-1]int", "Stream<>", "Stream<int"):
            with self.subTest(ty=ty), self.assertRaises(ValueError):
                Reader(lex(ty.encode())).typename()


class StoreFixtures(unittest.TestCase):
    def setUp(self):
        scratch = TemporaryDirectory(dir=os.environ.get("AUTO_PLAN_ARTIFACTS"))
        self.addCleanup(scratch.cleanup)
        self.root = Path(scratch.name)
        self.front = self.root / "src/front"
        (self.front / "pages").mkdir(parents=True)
        (self.root / "pac.at").write_bytes(b'name: "demo"\nversion: "1"\n')
        (self.front / "session.at").write_bytes(b'store Session {}')
        self.page = self.front / "pages/index.at"
        self.page.write_bytes(b'use store: Session\nwidget index {}')
        self.routes('"/" -> use index')

    def routes(self, rules):
        (self.front / "app.at").write_text(
            'use session: Session\nwidget App { routes { ' + rules + ' } }', encoding="utf8")

    def test_only_reachable_page_changes_package_identity(self):
        baseline = resolve_app(self.root)
        (self.front / "pages/spare.at").write_bytes(b'widget spare {}')
        second = resolve_app(self.root)
        self.assertEqual(second["unreferenced"], ["pages.spare"])
        self.assertEqual(baseline["package_sha256"], second["package_sha256"])
        self.page.write_bytes(b'widget index { view { text "changed" } }')
        self.assertNotEqual(baseline["package_sha256"], resolve_app(self.root)["package_sha256"])

    def test_unknown_route_wrong_widget_or_store(self):
        self.routes('"/" -> use missing')
        with self.assertRaisesRegex(ValueError, "unresolved route module"):
            resolve_app(self.root)
        self.routes('"/" -> use index')
        self.page.write_bytes(b'widget Other {}')
        with self.assertRaisesRegex(ValueError, "missing page widget"):
            resolve_app(self.root)
        self.page.write_bytes(b'use store: Other\nwidget index {}')
        with self.assertRaisesRegex(ValueError, "does not export"):
            resolve_app(self.root)

    def test_invalid_or_ambiguous_routes(self):
        for rules in ('"/:id" -> use index "/:name" -> use index',
                      '"/:id/:id" -> use index', '"relative" -> use index', '"//" -> use index'):
            with self.subTest(rules=rules), self.assertRaises(ValueError):
                self.routes('"/" -> use index ' + rules)
                resolve_app(self.root)

    def test_legacy_import_respects_public_interface(self):
        self.page.write_bytes(b'use fmt: pct\nwidget index {}')
        (self.front / "fmt.at").write_bytes(b'fn pct() {}\npub fn other() {}')
        pkg = resolve_app(self.root)
        self.assertEqual(pkg["modules"]["pages.index"]["legacy_imports"], {"fmt": ["pct"]})
        self.page.write_bytes(b'use fmt: missing\nwidget index {}')
        with self.assertRaisesRegex(ValueError, "does not export"):
            resolve_app(self.root)

    def test_duplicate_service_endpoints(self):
        back = self.root / "src/back"
        back.mkdir()
        header = b'#[api(method = "GET", path = "/demo")]\n'
        (back / "api.at").write_bytes(header + b'pub fn a() {}\n' + header + b'pub fn b() {}\n')
        with self.assertRaisesRegex(ValueError, "duplicate endpoint"):
            resolve_app(self.root)

    def test_auto_edit_resolves_dock_layout_actions_and_code_editor(self):
        import aace_store_ir as ir
        import aace_store_view as sv
        pkg = resolve_app(EXAMPLES / "041-auto-edit")
        self.assertTrue(pkg["store"])
        self.assertIn("dock_layout", pkg["modules"])
        self.assertIn("tree_view", pkg["modules"])
        self.assertIn("bps.navigation.filetree.tree_util", pkg["modules"])
        prog = ir.Program(pkg)
        self.assertGreaterEqual(len(prog.actions), 15)
        self.assertGreaterEqual(len(prog.toolbar_items), 10)
        self.assertIn("dock_layout___supplied_slot_names", prog.fields)
        code, _ = sv.Layout(prog).emit()
        self.assertIn("View::CodeEditor", code)
        self.assertIn('"panel-explorer" =>', code)
        self.assertIn('"panel-editor" =>', code)
        self.assertIn('"panel-console" =>', code)

    def test_product_auto_edit_resolves_and_lowers_when_present(self):
        import aace_store_ir as ir
        import aace_store_view as sv
        candidates = [p / "auto-edit/specs/auto-edit" for p in EXAMPLES.parents]
        prod = next((c for c in candidates if c.is_dir()), None)
        if prod is None:
            self.skipTest("sibling auto-edit repo not present")
        pkg = resolve_app(prod)
        self.assertTrue(pkg["store"])
        self.assertIn("back.fsys", pkg["modules"])
        prog = ir.Program(pkg)
        self.assertGreaterEqual(len(prog.units), 600)
        code, _ = sv.Layout(prog).emit()
        self.assertIn("View::CodeEditor", code)

    def test_product_auto_calendar_resolves_and_lowers_when_present(self):
        import aace_store_ir as ir
        import aace_store_view as sv
        candidates = [p / "auto-calendar" for p in EXAMPLES.parents]
        prod = next((c for c in candidates if c.is_dir()), None)
        if prod is None:
            self.skipTest("sibling auto-calendar repo not present")
        pkg = resolve_app(prod)
        self.assertTrue(pkg["store"])
        self.assertIn("back.repository", pkg["modules"])
        self.assertIn("schedule_tasks_panel", pkg["modules"])
        prog = ir.Program(pkg)
        self.assertGreaterEqual(len(prog.units), 500)
        code, _ = sv.Layout(prog).emit()
        self.assertIn("query_cache", code)

    def test_product_auto_jade_resolves_and_lowers_when_present(self):
        import aace_store_ir as ir
        import aace_store_view as sv
        candidates = [p / "auto-jade" for p in EXAMPLES.parents]
        prod = next((c for c in candidates if c.is_dir()), None)
        if prod is None:
            self.skipTest("sibling auto-jade repo not present")
        pkg = resolve_app(prod)
        self.assertTrue(pkg["store"])
        self.assertIn("back.wsys", pkg["modules"])
        self.assertIn("jade_windows", pkg.get("rust_sidecars", {}))
        prog = ir.Program(pkg)
        self.assertGreaterEqual(len(prog.units), 2000)
        self.assertEqual(len(prog.extern_fns), 1)
        code, _ = sv.Layout(prog).emit()
        self.assertIn("View::AutodownEditor", code)
        self.assertIn("View::CodeEditor", code)


if __name__ == "__main__":
    unittest.main()
