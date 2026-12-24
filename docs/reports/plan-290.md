---
plan_id: PLAN-290
status: delivered
implementation_commit: 9e8b5db7d10f5359cb3077b06360f2c9f245f5a3
review_commit: 0bc3794b8f51667e81f403dc088b1ae710d43332
base_commit: c1dac758a93417128e12bbf999325df7a6db0882
date: 2026-12-24
---

# PLAN-290 交付报告 · M4 · AGE 会话接入 AACE 受检事件

## 摘要

UI-290 完成 `AgeSession` 对语言仓 1450 受检事件（`M4CE/1`）的实际采用。会话可显式选择受检事件来源：打开、候选更新与重开时按正文代取受检结果并绑定同一份模块表；带参发送在入队前按受检签名检查，拒绝带作者文件位置且无副作用。未选择来源的会话保持默认 RACE 路径不变，执行始终是会话原有的 ACE AV 调度。Spark Linux ARM64 上以真实 Gen1 生产方验过 AGE Counter `(7,7) → (12,5)`、多实例与组件定向隔离、错产物与禁用生产方、坏编辑保旧与修复后拒收旧事件。独立终审 pass，见[复审](../reviews/plan-290.md)、[归档计划](../plans/archive/290-m4-aace-age-checked-events.md)与 SD-01 [`age-checked-events.md`](../specs/runtime/age-checked-events.md)。

## 交付改动

- `crates/age-ace-session/src/age_session_core.rs`：`CheckedEventSource`/`CheckedScope`/`CheckedComponent`/`CheckedMessage`/`CheckedSlot`/`AgeDispatchTicket`；`open_checked`、`open_modules_checked`、`attach_checked`、`checked_events`、`event_backend`、`dispatch_ticket`、`send_args_with_ticket`；`send_args`、`send_args_to`、`send_args_to_component` 的入队前检查；`update_module_checked`、`commit_modules`、`restart` 把受检结果绑到新正文代。核心文件无新增外部依赖，driver 的 `include!` 不受影响。
- `crates/age-ace-session/src/checked_events.rs`（新增）：`M4CE/1` 命令客户端 `M4CheckedEvents` 与 `CheckedIdentity`。
- `crates/age-ace-session/src/lib.rs`、`Cargo.toml`、`Cargo.lock`：模块声明；`serde_json` 记为直接依赖，锁文件 +1 行。
- `crates/age-ace-session/tests/m4_aace_checked_events.rs`（新增）：真实生产方用例 10 条，`AUTO_UI_M4_AACE=1` 显式启用。
- `docs/specs/runtime/age-checked-events.md`（新增）、`docs/specs/README.md`：SD-01 与规范入口。

## 输入、采用与身份

- 实现提交 `9e8b5db7`（变基前 `921c38cc`，`git range-diff` 等价），SD-01 `5981f6ea`，工作记录 `ad8123af`，复审 `0bc3794b`（变基前 `911ae0bd`）；`auto-ui/master` 自 `c1dac758` 快进。
- 固定同级只读依赖：auto-lang `aace-dev@80670887db`（含 1450 `3282820921`）、auto-parser `c72274c`、auto-web `f5ea253`、auto-down `c4c9e89`。
- 生产方：`plan-artifacts/ui-plan-290/gen1-1`，`ACE_PREPARE_GEN1_COMPILE_ONLY=1` 制备；身份 compiler `f3ab8b1571c0…`、package `7582693d8cb3…`、checker `m4ce-event/1`。工具 `m4-checked-events` sha256 `bd879ae2aec7ff3daa052947b3436176a7754044871be9073dcd2fe5acfe445d`。

## 验证结果与耗时

Spark Linux ARM64、`rustc 1.100.1`、dev/test 档。合入基线 `c1dac758` 相对工作基线只有文档改动，实现与依赖逐字节一致，复用工作期与复审证据。

| 范围 | 结果 | 墙钟 | 来源 |
|---|---|---:|---|
| `--test m4_aace_checked_events`（启用） | 10 passed / 0 failed / 0 skipped | 33.067s（含重编约 26s，测试 6.37s） | work `7e986e9d` |
| 同上（复审复跑） | 10 passed | 24.752s | review `921c38cc` |
| 1297 事件 + `s3` + 1297 重载 | 15 + 3 + 14 passed | 2.768s（work）/ 0.538s（review） | 两轮 |
| 整包 `-p age-ace-session` | 71 passed | 11.823s（work）/ 7.347s（review） | 两轮 |
| 整包，未启用 | 71 passed，新用例返回并注明 | 0.901s | work |
| 启用但缺 `M4CE_TOOL` | FAILED（`AUTO_UI_M4_AACE=1 requires M4CE_TOOL`） | — | review |

新用例逐例实测均 ≤10 s，最慢 `ui290_v03_bad_edit_…` 6.365 s；逐例表见归档计划 §9 与复审。首轮与配平记录保留在 §9。`age-ace-session` 自身零警告；原制备目录校验和在各轮前后一致，`/tmp` 无 `ui290-*` 残留。

反例要点：`Add(int)` 改为 `Add(text)` 时进程内编译放行，受检会话由生产方拒于 `app.main[180..183]`，旧正文继续可用；身份对调与改写包指纹在 `identity` 阶段拒绝；打开后禁用或篡改制备件时更新被拒、旧签名仍生效。

## 保留职责、未验与边界

- AACE 只做检查；编译、原子提交与执行仍由 ACE AV 承担。无参发送、`tick*`、异步完成消息与 `stage_modules` 不做受检前置检查。
- `float/double` 载荷生产方不支持；组件发射与运行属 UI-291；Windows/Aunix 未验，归 M8.5。通用会话协议与后端整体迁移不在本案范围。
- 复审非阻塞注记 R-01～R-05（未重算快照 BLAKE3、跨进程共用 `state_root` 未加防护等）见复审，交 1454 联合冻结时一并核对。
