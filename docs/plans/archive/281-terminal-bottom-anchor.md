---
plan_id: PLAN-281
status: archived
feature_name: C05 终端滚动视口
author: [Codex]
created_at: 2026-12-20
updated_at: 2026-12-20
plan_revision: 1
current_step: 4
total_steps: 4
supersedes_spec_components: [docs/specs/runtime/ace-package-widgets.md]
new_spec_components: []
touched_goals: []
---

# PLAN-281 · C05 输出与滚动视口

## 0. 变更摘要

TERM-029 在 UI-280 合入后逐行复核截图发现首次产生大量历史时没有跟到末行。沿用用户已授的 AutoUI 终端窗口修复、定向验证和本地合入授权，独立专树。

## 1. 目标

在私有 X11 的 AV、A2R 独立窗与 RQ 复核新输出、回看、返回底部与切换 tab。只验 C05 的终端。

## 2. 架构方案

对齐终端的 history、display_offset 与 Iced Scrollable 的锚点。保留输入、滚轮和选区。仅改终端专属逻辑。

## 3. 技术栈

AutoUI、Rust、Iced、AV 与 Linux ARM64 实包。

## 4. 需求分析与背景调查

基线 f0b59f11。见 docs/specs/runtime/ace-package-widgets.md、AutoTerm docs/specs/terminal-scroll-render.md。TERM-029 f4 真实 seq 1 90 后顶端残留旧提示，底部仅有 54～57。再进标签显示倒序重复的行。projection.rs 终端默认顶锚，虚拟高度增长时底部离开视口。167 在途的通用程序化滚动和 AutoPub 不在本案。

## 5. 详细设计

核终端投影与滚动回声，终端初始及实时输出跟随底边，保留用户主动上翻。避免同一行号重绘旧值。不可改测试输入或减少检查。

### 规范增量

SD-01 补充 ace-package-widgets.md 的终端底边、历史与切换边界，AC-01。

## 6. 测试设计

V-01 定向 terminal 组及新增最小回归，专树 locked、offline、进程隔离。V-02 TERM-029 真实窗口逐项观察 seq 1 90 底部、上翻、下翻、切换标签和回到原 shell，核可见 90 和新命令回显、关闭与资源释放。Windows 及 Aunix 交 UI-278 与 OS-102，物理桌面另由产品核。

## 7. 验收标准

AC-01 work · V-01、02 核各态实际内容与选区输入。AC-02 review · 独立审查冻结差异。AC-03 merge · 核 SD 与本地清场。

## 8. 执行步骤

- [✅] T-01 work · 核基线和复现，在终端投影修复，V-01。
- [✅] T-02 work · 接 T-01，V-02 实测和反例，AC-01。
- [✅] T-03 review · 独立复审及 SD-01，AC-02。
- [✅] T-04 merge · 合入规范，归档和守卫清理，AC-03。

## 9. 复审记录

2026-12-20 · stage: merge · archived、cleaned · pass · 6c96900f 归档 4/4。核已合树及三个只读依赖树的提交、进程、状态和链接，逐个通过守卫后移除四树、开发分支及空组。既有 golden_audit 在 UI 树的 crates/auto-ui-runtime/test/ui/terminal_pixel 生成 4 图、115349 字节，随树清理。plan-artifacts/plan-281/auto-ui 删除 32342 文件、26779195433 字节，无链接或使用进程。另有产品在途副本 plan-029/auto-term/final-replay，E2/E3 工具包均逐件核摘要，E3 清单 SHA256 27a21bca6fc1044d1546957a36bcbe1c2dfad1c392fd8497f6bca3f105dcd2ac。实包源摘要、日志和生成代码抽样副本随 TERM-029 清理。无其他本案输出或持有。

2026-12-20 · stage: merge · prepared、landed、canonical_verified · master 224a3f9a → 8755c1c0，range-diff e421373d = 9f0a153c，crates 与 Cargo.lock 一致，复用冻结验证。SD-01 的 SHA256 4df8498d546523c011f1bca74611c6011862eb22be11843c9bda7f2e19e3b80e。产品另以 ae4bba6 重建 E3 验证自身退出态，AutoUI 无新变更。见[交付报告](../../reports/plan-281.md)。

2026-12-20 · stage: review · final pass · e421373d，AC-01、02 与 SD-01 通过，详见[独立复审](../../reviews/plan-281.md)。AC-03 待合入。

2026-12-20 · stage: work · pass · 26cb5daf §1～8，codex/ui-281，/home/zpm/.codex/worktrees/ui-281/auto-ui，冻结 e421373d88cb39a1a97222382d7263f8a6d35447。兄弟 auto-lang feeaa232c、auto-down 48cd962、auto-web 10db131，消费者 auto-term d758db8。先核 S3e 等占用，材料仅在 plan-artifacts 下按 UI-281、TERM-029 隔离。

- V-01 · cargo build --locked --offline -j5 -p auto-ui-tools --features linux-x11 --bin auto-ui-tool --bin emit-aunix-a2r-app 首次 109.353s，修订 18.094s。cargo test --offline --locked -j5 -p auto-ui-runtime --features ace-bridge,linux-x11 --lib --no-run 57.653s，终端 --list 后私有 X11 逐项 --exact，62 项中 61 过、原 terminal_pixel_dump_golden_stats 忽略，12.147s，新增 terminal_history_starts_at_the_live_edge 0.398s，退出 0。锁定可视区原点与 PTY 滚动待处理量。
- V-02 · f4 首次停在 54～57，单改锚点 sc1 首行仍是错位的 89，产品修复预取后才复测。滚动偏移写回按 Linux Iced 底锚计像素，读出保持顶部坐标。TERM-029 的 auto run -r av 及真实 A2R E2 包 launch-dev，各按独立窗、RQ 顺序执行。私有 X11、隔离 Fcitx5 和真实 shell。ok1、2、7、8 窗口归属进程分别 387175、392671、404025、404549，13.464、14.478、17.017、18.070s。seq 1 90 后可见末行，上翻与返回后同一图，再 echo 991。AV 独立 65～90 上翻到 50～76，A2R RQ 回看 43～81，回底后执行命令可见 55～90 和 991。
- ok3、4、9、10 分别 22.591、23.595、26.181、27.483s。拼音实输，拖选复制均从独立剪贴板客户读回 1234。切换到新 shell 输入 777，关闭后回原 pane 继续执行 991。四格均核独立 PID、tty、库映射、窗口终态，客户和所用宿主退出 0，无遗留。复验工具与包的 8 件 SHA256 清单摘要 df4ea615e81ef8dfa8eb8b74947eec4e1abcc2c657218e193a1ee8faf5645ef1，两端校验一致，产品自有副本在 TERM-029/final-replay 随该案处置。仅签私有显示器的实际终端交互，物理桌面另列。

stage: new · r1 · pass · 用户已明确授权本仓 C05 终端与窗口处理。已呈示补充计划和范围，未改通用队列或认领 UI-167。

## 10. 待澄清事项

无新增外部决策。
