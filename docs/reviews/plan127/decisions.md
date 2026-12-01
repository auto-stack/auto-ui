# PLAN-127 T-01

## Baseline and entry points

- AutoUI e3aca9f7. Read-only dependency heads were AutoLang 65153b7c, AutoDown 456c86ac, AutoWeb 5d974063, and AutoMan 30891a5e. Installed debug executables were used for discovery. The executable SHA-256 digests are in the probe log. Final acceptance requires tools bound to the source under test.
- Vue resolves the app's pac.at dependencies. VM resolves widget-scoped use paths. The probe package imports a sibling PaginationControl. The existing datatable registration can coexist because this package uses the table primitives.
- Two rows named "Same" have IDs r10 and r2. Pressing the header writes "App sort amount". Selecting the second row writes "App selected r2". The nested PaginationControl drives "App page 2". These are all rendered application state.

| Entry | Preparation | Observed result |
|---|---|---|
| Windows native | Isolated 420×560 app and both dependency packages. Ran auto run -r vm. | 2.09 s. Owned titled window, three application readbacks, exit 0 and port released. Fixed list exposed 256 of 300 initial controls. |
| Windows Vue | auto gen -p, pnpm install --prefer-offline, pnpm exec vite build --mode development --minify false. Vite build 2.41 s. | Playwright 1.672 s including serving and browser cleanup. Three app readbacks, two Same cells, 420×560 screenshot, 300 fixed-list controls and tail selection. |
| Linux native and Vue | VMware installed. No guests running. Configured guests identified as CachyOS and Omarchy. | The project's self-built guest route is unverified. It needs the project guest, prepared tools, display, and browser MCP. |

The first native run used an incorrect relative package path and could not render the child. The corrected path produced the positive control. A later native fixed-list probe timed out waiting for the initial 256 controls to reduce further. Native tail selection was unverified. Vue rendered all 300 controls. Ship the planned ordinary paging path. Keep dual-backend fixed-row virtualization open for follow-up.

## Implementation decisions

Ordinary table headers and a button in each row's first cell expose sort and selection. A keyed subtree carries the mount identity and a generation representing changes to the action inputs. Handlers recheck the generation and current inputs before emitting requests. The owner retains authoritative sort, rows, page and selection. Ordinary redraw and reopen must show distinct identity behavior. A stale-action control must hold revision fixed, update row content, and compare the old action with a fresh one.

For 026, choose the active source, filter, apply typed field ordering with stable record ID for ties, then slice. Assert the actual ordered IDs across pages and switch table scope before replaying an old action. Playwright and browser MCP need separate evidence.

Raw evidence at D:/autostack/plan-artifacts/plan-127/t01.
SHA-256 native-report.json 4a1a7edc051a06d3c4613549f7fd883dbc67e5a88b949f13873ea9fcf2def183.
SHA-256 vue-report.json 5af8cf4b1c3a6ad61efc30a011835317bc06edb17404870e2de773cfaf1eba9d.
