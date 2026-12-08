# PLAN-162: ACE Phase 2 (`SP2-C`) — Lazy Bridge Wiring & Pre-Bridge Skeleton Prep

- **Status**: Completed & Archived
- **Track**: Design 76 (`auto-lang/docs/design/76-ace-demand-driven-streaming-pipeline.md`) / Roadmap — Phase 2 `SP2-C` / `SP2-D`
- **Depends On**: `auto-lang PLAN-1310`, `PLAN-160` (`SP1-B`), `PLAN-161` (`SP1-B2`)
- **Goal**:
  1. Wire `compile_age_package_widget_runtime_lazy(LazyStartup)` and `WidgetProgram::prepare_lazy` into `PackageStateEngine` & `LivePackage` (preserving Invariant I-2 + Phase 1 `ManagedStore` synergy, gated cleanly behind `AUTO_AV_LAZY` default-on).
  2. Eliminate duplicate pre-bridge full-file CST parses of untouched handler bodies in `discover_and_append_front_packages` and `RouteTable::from_root` via `route_candidates_skeleton` (using `auto-lang`'s `scan_module_item_tree` + `stub_untouched_handlers`).
  3. Emit `[ace-lazy]` startup/on-demand diagnostics when `AUTO_AV_CACHE_DIAG=1`.

## Acceptance Checklist

- [x] `ace_package_bridge` unit tests PASS (`cargo test -p auto-ui-runtime --features ace-bridge ace_package_bridge` — 2/2 PASS)
- [x] `ace_route` unit tests PASS (`cargo test -p auto-ui-runtime --features ace-bridge ace_route` — 8/8 PASS)
- [x] `plan111_package_text_input` and `plan143_package_view_compat` PASS (1/1 PASS, 1/1 PASS)
- [ ] Rebuild `release` and `debug` `auto-ui-tool.exe` (`--features ape-av`)
- [x] Plan archived to `docs/plans/archive/`, merged cleanly into `master`, worktree removed
