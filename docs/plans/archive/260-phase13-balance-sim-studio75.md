# PLAN-260: Phase 13 Balance Curves, CSV/JSON Sync & Monte Carlo Simulation Workbench (AGE Studio 7.5)

- **Status**: Complete
- **Worktree**: `D:\autostack\auto-ui-p13` (`plan-260`)
- **Design**: [age-2d-phase13-balance-sim-studio75-design.md](../../design/autographics/age-2d-phase13-balance-sim-studio75-design.md)

## Checklist
- [x] `agp::gameplay2d::balance_sim`: `BalanceCurve2d` / `CurveFormula`, RFC-4180 `BalanceTable2d` / `BalanceTableSchema` CSV/TSV <-> JSON sync & validation, SplitMix64 `run_combat_monte_carlo` (reusing `resolve_damage`), 30-day `run_economy_sim` with inflation/bankruptcy alerts + 4 unit tests.
- [x] `window2d`: Scripting 5.0 (`curve_eval`, `sim_combat`, `sim_economy`), `Game2dProjectDoc` P13 presets, `Window2dReport` balance telemetry, Balance & Economy Telemetry Chart overlay + unit test.
- [x] `AGE Studio 7.5`: `SetBalanceCurve`, `SyncBalanceCsvJson`, `RunCombatMonteCarlo`, `RunEconomySim`, `BALANCE & SIM 7.5` left-dock controls, viewport growth curve + 30-day economy polyline chart + unit test.
- [x] Zero-warning tests, `--release` EXEs built & synced, archive plan & `--no-ff` merge to `master`.

## Verification Record
- `cargo test --manifest-path crates/autographics-prototype/Cargo.toml --lib gameplay2d::balance_sim:: -- --test-threads=1`: 4 passed; 0 failed.
- `cargo test --manifest-path crates/autographics-auto-driver/Cargo.toml --lib window2d::tests:: -- --test-threads=1`: 29 passed; 0 failed.
- `cargo test --manifest-path crates/autographics-auto-driver/Cargo.toml --lib studio2d:: -- --test-threads=1`: 23 passed; 0 failed.
- `cargo build --manifest-path crates/autographics-auto-driver/Cargo.toml --release --bin age-2d-window --bin age-2d-studio`: succeeded (`0` new warnings).
