# AutoUI specifications

This index contains canonical repository-owned contracts for AutoUI runtime
behavior. Production UI implementation ownership remains described in the
language repository's `docs/specs/auto-ui/project.md`.

## Runtime

- [RenderQueue fidelity contract](runtime/rq-fidelity-contract.md) — current wire/font/resource/present behavior, atomic-frame and ACK/fence rules, frozen capability IDs, and named fidelity gaps (PLAN-061).
- [RenderQueue lossless primitives, glyph and resource replay](runtime/rq-render-packets-and-resources.md) — v3 payload (Path/GlyphRun), producer-side SDF shadow patches, content-addressed resource residency, upload budget, capability admission and slot-credit backpressure, with the measured fidelity table and named gaps (PLAN-062).
- [VM route-page loading](runtime/vm-route-page-loading.md) — page imports,
  named diagnostics, store calls and lifecycle behavior for native multi-page apps.

- [LSP explicit AACE project diagnostics](runtime/aace-lsp-diagnostics.md) — opt-in `m4-project-check` backend, snapshot/identity/UTF-16 publication rules, cancellation/cleanup and verified Spark Linux ARM64 scope (PLAN-289).

- [AGE session explicit AACE checked events](runtime/age-checked-events.md) — opt-in `m4-checked-events` source for `AgeSession`, request/response identity binding, pre-schedule checks for argumented sends, candidate switch and body-generation rules, retained executor duties and verified Spark Linux ARM64 scope (PLAN-290, SD-01).

- [ACE route-page loading](runtime/ace-route-page-loading.md) — page modules,
  navigation parameters, history and outlet lifetime for AV and A2Vue.

- [ACE package widgets & desktop launcher routing](runtime/ace-package-widgets.md) —
  checked package widget projection and ACE Iced desktop launcher package-lane
  routing (top-level sibling `.at` units, `resolve_back_api`, `pac.at: photo_root`,
  merged zero-TCP photo sessions, split same-origin proxy/image resolution, RAII
  topology teardown, and `AUTO_UI_ACE_ENTRY_TRACE`) (PLAN-146).

- [Native VM app validation](runtime/native-vm-app-validation.md) — evidence
  required to claim a native VM app was launched, interacted with, failed,
  closed, and reopened.

- [Linux entry & packaging decision](runtime/linux-entry-and-packaging-decision.md) —
  M3 Linux x86-64 NixOS COSMIC/Wayland call-chain audit, whole-package ELF64 vs
  dynamic module decision, standalone/RQHost window boundaries, runtime library
  and ABI requirements, negative controls, direct-AC boundary, and B02–B05
  single-writer interface contracts (PLAN-249).

## Build

- [UI compilation configuration](build/ui-compilation-configuration.md) — the
  stable UI baseline is unconditional; `ui-iced` survives as a compatibility
  alias; real optional product capabilities keep their feature gates (PLAN-018).

- [UI test selection](build/ui-test-selection.md) — the three UI test-selection
  Cargo features are retired; families are compile-visible and run-selected via
  the nextest static boundary with explicit serial/manual admission (PLAN-018).

## Theme scope, publication & examples ownership (PLAN-007 / PLAN-031)

- [Theme scope and publication](ui/theme-scope-and-publication.md) — App/session
  and component-instance theme ownership, identity/revision rules, atomic candidate
  publication with keep-old-on-failure, host/controlled-input priority, local design
  scopes and the dual-end (VM/Iced ↔ Vue) projection boundaries (SD-01).

- [Official theme package](ui/official-theme-package.md) — the single-source
  `packages/themes` package, managed manifest with per-file hashes, named rejection,
  external snapshot fetch and content-digest generation admission (SD-03).

- [Theme tree pilot](ui/theme-tree-pilot.md) — tree-structured theme data
  (`pub theme`), extend composition, mode selection, typed slot references
  and widget-local design objects over the pilot support surface (SD-01/02).

- [Theme app migration](ui/theme-app-migration.md) — the official single-source
  theme families (`packages/themes/`), app adoption form, the delivered batches
  (theme-lab/002/005, then 003/010) and the confirmed per-app successor list (SD-03/04).

- [Examples ownership](ui/examples-ownership.md) — `examples/ui` relocated
  from auto-lang byte-identically; source mapping, dependency resolution and
  preserved test obligations (SD-04).

- [DataTableView](ui/data-table-view.md) — controlled ordering, selection, paging, and Database Studio integration (PLAN-127).

- [DatePicker / DateRangePicker](ui/date-picker.md) — controlled gregorian single-date and range selection with draft/confirm semantics, keyboard grid navigation and the VM/Vue delivery gates (PLAN-128).
- [SearchField / FilterBar](ui/search-filter.md) — controlled live and submit search with single-choice filter groups, draft preservation, IME-safe input and the VM/Vue delivery gates (PLAN-129).
- [FontPicker](ui/font-picker.md) — controlled font catalog search, real font preview through an explicit `fontFamily` binding on both tracks, unavailable/loading failure semantics and the VM/Vue delivery gates (PLAN-130).
- [SearchableSelect](ui/searchable-select.md) — controlled single-select combobox with substring filtering, ID-based selection/clear, IME & keyboard guards, and FormField focus-anchor seam (PLAN-137).
- [FormFieldLayout](ui/form-field.md) — shared form field wrapper with label, description, required/error presentation, validation focus routing, and PromptDialog/PropertyInspector adoption (PLAN-138).
- [ChartWidgets](ui/chart-widgets.md) — official `packages/chart-widgets/` chart library (`ChartFrame`, `BarChart`, `LineChart`, `AreaChart`, `DonutChart`, `chart_geom`) with signed-domain geometry, zero `stylekit` dependency, and `024-charts` + AutoCharts consumer gates (PLAN-139).
- [MapView](ui/map-view.md) — official `packages/map-view/` offline GeoJSON vector map widget (`MapView`, `map_geom`) with hole-aware hit-testing, controlled viewport/selection events, invalid-replacement lock, and AutoWeather city-list integration (PLAN-140).

## Structure closure (PLAN-014)

- [UI structure closure](ui/structure-closure.md) — the four-face module
  layout, single state/resource owners, restored public paths and forbidden
  edges after the PLAN-014 internal-structure closure.

- [UI structure test map](ui/structure-test-map.md) — old-to-new test
  placement mapping with #[test] conservation, directed execution anchors and
  real-consumption evidence pointers (PLAN-014).

## Web consumer boundary (PLAN-890)

[Integration guide](../web-integration.md); [Web canonical source](../../../auto-web/docs/specs/project.md); actual final cohort/gates in the central archived Plan.

## AutoGraphics

- [Topdown 2D composition & AGE graphics ports](auto-graphics/node2d-topdown-composition.md) — `autographics.topdown2d/1` + `autographics.scene/9` render-only layer, AV + native AC (`IF-AGE-GFX-AC/Topdown2D`) + real A2R→`rustc` (`IF-AGE-GFX-A2R/Topdown2D`) same-source contracts, `IF-TOPDOWN-TOUCH-ROUTE` (`age.instance.dispatch.v1`), 1105 root selector, D-04 negative-axis first contact, and AG023 dual-backend cold-bundle recipes (PLAN-058 / PLAN-103).
