# PLAN-185 r1 独立复审

- 复审范围为最终源码候选。独立复审由本聊天既有的复审代理执行，生产修订由执行者另行提交。
- 计划快照 `4b8eed44`，AutoUI 实施 `0add3f51`，AutoWeb `3393b82`，Notes 回归 `2cb1986`。AutoUI 以 `d5c01953` 为基础。
- 结论为 **needs_fix**。该结论绑定以上提交。PLAN-1332 已在 AutoLang 本地主分支交付。

## 验收核对

| 验收 | 发现 |
| --- | --- |
| AC-01 | Windows/Linux 最小复现通过环境、JSON、SQLite 双连接与回滚、完整毫秒时间以及出站 HTTP。 |
| AC-02 | 双端上传、Range 与 HEAD 通过。AV 9/10，017-chat 拒绝 `pub`，对照基线在同一 323..326 区间得到同一诊断。 |
| AC-03 | 双端非法装配和流式拒绝通过。独立 HTTP 入口可能误用合并产物的收据，影响旧服务复用门。 |
| AC-04 | Windows Notes 同源回归 3/3。正式产品重放用时 830.035 秒。坏写确认 `SaveDraft` 到达终态、模型报告错误或冲突且 SQLite 保留旧记录。 |

## 复审发现

1. 两种后端共用生成成员。现存独立 HTTP 服务为 A 时，把项目源更新为 B 并准备合并库，B 的收据能让 HTTP 复用门接受仍在监听的 A。验收须拒绝合并收据用于 HTTP 复用，保留普通 HTTP 收据的检查。
2. 需将本地 Rust 合并、拒绝行为和现有拓扑边界写入正式规范 `docs/specs/runtime/ace-package-widgets.md`。
3. 新增 Windows 最小探针的进程总长为 19.436 秒，工具构建另计。记录受检源码和库准备的耗时，以及实际会话验证的耗时。

派生复现日志位于 OS-062 材料 scope 的 `notes-followup`。文件为 `windows-plan185-final-named-actions.log`、`windows-plan185-stream-guard-time.txt`、`linux-plan185-av-regression.log` 和 `linux-plan185-av-demo-baseline.log`。

## 合入依赖

AutoUI PLAN-182、183、184 和 AutoLang PLAN-1329 的目标分支交付仍待确认。AutoWeb 的候选提交也尚未进其 `master`。依赖交付后应重新绑定实际组合并核对各仓落地等价性。

---

## PLAN-185 r2 复审收口（2026-12-12）

- 复审范围：`auto-web` `8254ff1..dab82d5`（`ui-185/auto-web`）与 `auto-ui` `61d5bb16..4633e7fd`（`ui-185/auto-ui`，随后追加 `PLAN-182..185` 归档文档提交）。
- **结论：r1 全部 3 项发现及 r2 发现已收口，待最终文档提交确认 PASS。**
  1. **收据隔离（r1 #1）**：已由 `auto-web` `316675e` / `dcb35a6` / `9c00312` 关闭（`BackendOutput::Merged` 写 `merged-generation.json` 含 `"merged_backend": true`，`backend_generation_matches` 拒绝用合并收据复用独立 HTTP 服务；`merged_receipts_preserve_only_fresh_http_reuse` 在 Windows/Linux 通过）。
  2. **`merged.rs` 模块声明补齐（r2 #1）**：已由 `auto-web` `dab82d5` 修复，`generate_merged_rs` 为 `merged.rs` 声明 `mod __auto_api_scope;`、`mod __auto_web_provider;` 与 `rust_sidecar` 模块，`api_gen` 57/57（1 ignored）在 Windows 与 WSL2 `AutoOS-062-Linux` 双端通过。
  3. **正式规范与探针耗时（r1 #2/#3）**：`docs/specs/runtime/ace-package-widgets.md` 已记录运行时选择、流式拒绝、进程内释放及收据边界；探针准备/运行耗时已在 `docs/plans/archive/185-checked-merged-rust-backend.md` §9 拆解。
  4. **上游交付与归档（r1 合入依赖 & r2 #2/#4）**：`auto-lang/PLAN-1329` 已合入 `auto-lang/master`（`8976c2d30c`），`PLAN-1332` 已合入（`4da79be94d`），`PLAN-181` 已合入 `auto-ui/master`（`61d5bb16`）；`PLAN-182..185` 已完成 `PLAN-1327` rebase 对齐并迁移至 `docs/plans/archive/`。
