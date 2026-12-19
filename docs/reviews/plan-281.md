# UI-281 r1 独立复审

2026-12-20 · review_scope: final · pass

独立上下文 Codex ui_review 只读复核，由实施会话记录。基线与合同 26cb5daf §1～8，交接 6825d6cb，专树 /home/zpm/.codex/worktrees/ui-281/auto-ui，codex/ui-281，reviewed_commit 为 e421373d88cb39a1a97222382d7263f8a6d35447。复核前后专树无未提交改动。依赖 auto-lang feeaa232c、auto-down 48cd962、auto-web 10db131 与消费方 auto-term d758db8。未重复启动测试。

- AC-01 通过。核 projection.rs 与 terminal_pixel_tests.rs。终端 61 过、原诊断忽略 1，新增回归 0.398s。f4 首败与 sc1 错行仍可区分。逐对核对私有 X11 的 AV、A2R 独立窗和 RQ，连续行至 90，上翻后回底截图摘要相同，复制 1234，新 tab 回显 777，关闭后原 shell 回显 991。八次均无遗留，八件工具包摘要逐项相符。时序详见[计划 §9](../plans/archive/281-terminal-bottom-anchor.md)。
- AC-02 与 SD-01 通过。Linux 的终端投影以距底像素写入偏移，观察器仍按顶部坐标算底隙。需说明依赖产品同步刷新行快照。未见未批准延后、绕行或新增未处置告警。旧选区高亮在后续输出后可留在原屏幕坐标，跨输出选区跟随未验。物理桌面、产品总体验收和通用 UI-167 不在本案。AC-03 交合入与清理。
