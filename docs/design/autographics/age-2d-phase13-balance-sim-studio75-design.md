# AGE 2D Phase 13 架构设计：数值平衡、数据双向同步与全流程仿真工作台 (`Studio 7.5`)

- **状态**: 已冻结（Phase 13 基准规范）
- **关联路线图**: [age-2d-godot-parity-roadmap.md](./age-2d-godot-parity-roadmap.md)
- **实施计划**: `PLAN-260` (`auto-ui`), `PLAN-130..132` (`age-examples`)

---

## 1. 架构决策冻结 (`D-2D-43` .. `D-2D-47`)

### `D-2D-43`：参数化成长与经济曲线 (`BalanceCurve2d`)
- 定义 `CurveFormula`（`Linear | Power | Exponential | Logarithmic | Piecewise`）与 `BalanceCurve2d`（`id`, `name`, `x_min`, `x_max`, `formula`, `monotonic_non_decreasing`）。
- 提供 `evaluate(x)`、`sample_series(steps)` 与 `validate()`（校验范围有效性、有限数值输出与单调性契约），供战斗难度缩放、作物收益、等级成长与脚本实时查询共享。

### `D-2D-44`：无外部重依赖的 RFC-4180 CSV/TSV ↔ JSON 双向同步与 Schema 强校验
- 定义 `BalanceFieldType::{Int, Float, Bool, Str}`、`BalanceColumnSchema`（`name`, `field_type`, `required`, `min`, `max`, `allowed_values`）、`BalanceTableSchema`（`primary_key`, `columns`）与 `BalanceTable2d`。
- 纯标准库实现引号/逗号/转义安全的 RFC-4180 `from_csv` / `to_csv`、`from_delimited`（支持 TSV / Excel 制表符导出）以及 `from_json_records` / `to_json_records`，在双向转换前执行主键唯一性、类型转换、区间上下界与枚举白名单校验。

### `D-2D-45`：确定性 SplitMix64 蒙特卡洛战斗批量仿真 (`run_combat_monte_carlo`)
- 直接复用 Phase 11 的 `StatBlock2d` 与 `resolve_damage(&DamageRequest)`，按指定试次 `trials`（如 1,000 局）在无头确定性状态中以固定种子高速对决，避免热循环分配与非确定性漂移。
- 统计 `win_rate`、`avg_ttk_sec`、`p50_ttk_sec`、`p95_ttk_sec`、`avg_player_hp_remaining_pct`、`avg_dps`、`crit_ratio`、`ttk_histogram` 及自动失衡告警（如胜率过高/过低、TTK 过快秒杀或过慢刮痧）。

### `D-2D-46`：30 天日级经济流通与通胀/破产告警仿真 (`run_economy_sim`)
- 定义 `EconomySourceSink`（日基础流入/消耗、`curve_id`、线性日增量、`is_inflow`）与 `EconomySimConfig`（`days`, `starting_gold`, `inflation_peak_multiplier`, `deflation_floor_gold`, `max_sink_ratio`）。
- 逐日积分生成 `daily_series: Vec<EconomyDaySample>`，计算 `final_gold`、`peak_gold`、`min_gold`、`total_inflow`、`total_outflow`、`net_sink_ratio`，并触发可定位的 `INFLATION_ALERT` 与 `DEFLATION_BANKRUPTCY_ALERT`。

### `D-2D-47`：Scripting 5.0 平衡指令、运行时监控图与 `AGE Studio 7.5`
- `window2d` Scripting 5.0 新增 `curve_eval|<curve_id>|<x>|<kv_key>`、`sim_combat|<preset_id>|<trials>`、`sim_economy|<preset_id>|<days>`，并在游戏窗口叠加绘制胜率条、30 天金币走势折线及红绿平衡态徽章。
- `age-2d-studio` 升级至 **AGE Studio 7.5**：左停靠栏新增 `BALANCE & SIM 7.5` 面板与快捷按钮（`Sim1k` / `Econ30d` / `CSV<>JSON`），中心视口左下/右下渲染实时成长曲线与 30 天经济折线图；支持 P7–P13 全量 18 项商业回归脚本联动验收。
