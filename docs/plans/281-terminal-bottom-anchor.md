---
plan_id: PLAN-281
status: drafting
feature_name: C05 终端滚动视口
author: [Codex]
created_at: 2026-12-20
updated_at: 2026-12-20
plan_revision: 1
current_step: 0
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

- [ ] T-01 work · 核基线和复现，在终端投影修复，V-01。
- [ ] T-02 work · 接 T-01，V-02 实测和反例，AC-01。
- [ ] T-03 review · 独立复审及 SD-01，AC-02。
- [ ] T-04 merge · 合入规范，归档和守卫清理，AC-03。

## 9. 复审记录

stage: new · r1 · pass · 用户已明确授权本仓 C05 终端与窗口处理。已呈示补充计划和范围，未改通用队列或认领 UI-167。

## 10. 待澄清事项

无新增外部决策。
