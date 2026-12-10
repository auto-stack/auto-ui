# AutoUI PLAN-179 r1 独立终审

- review_scope `final`
- verdict `needs_fix`
- reviewer `/root/review179`，独立执行复审上下文。
- reviewed_commit `b3ec41bebe7c181eb8007867cbb25313cb917883`，代码末提交 `938f031d716a5edbb67ccc7332480f4ba464ab0b`。
- worktree `C:/Users/zhaop/.codex/worktrees/ui-179/auto-ui`，分支 `codex/ui-179-native-rust-waits-callbacks`，实现基线计划登记提交 `ac035356`。
- 合同 `D:/autostack/auto-ui/docs/plans/179-native-rust-waits-and-child-callbacks.md` 的 r1 已有授权快照，读取时 SHA256 `d9bec7f35db36842212994fbe611b6a0a739ba098de9fa0ccccee3230a45adf5`。
- 依赖确认 AutoLang `76fc458a6ea1878ac38eb82c5bf8a42abe96ad25`、AutoDown `6cdc26304a4c5273a33fe8ab7b13cd5729fd8207`、AutoWeb `60ff12fbaaf1d86a3855f9db62eefcee2edc7c64`。

## 阻断项

1. AC-01，合并模式的真实同步委派从 `.wait` 直接暴露后端 Rust 宽度。最小输入是原生 store 的 `int` state 与消息参数 `seed int`，执行 `.saved_version = reserve(seed).wait`，后端真实 POST `reserve(seed int) int { return seed + 10 }`。`AUTO_VM_MERGE` 未设置时，真实 Windows `generate_ui(rust)` 1.896 秒报告成功。产物第 236、260 行使用 i32，301、305 行的等待别名仍为 i64→i64。提取原始声明、调用和实际 Rust 委派体编译，Windows 0.110 秒和 WSL 0.086 秒各得两条 E0308，分别是实参和结果。入口涉及 `crates/auto-ui-tools/src/rust_ui.rs` 的合并 Route A wait alias 和 `crates/auto-ui-compiler/src/ui_gen/rust.rs` 的等待发射。重审要求从合并路真实调用经现有 ABI 转换取值，前端类型正确，实测 seed 3 得到 13，保持已有 split 顺序和错误分支。确实没有可用合并委派时，保留能定位端点及模式的拒绝。原有结构返回 split fixture 切到无真实委派的默认 merged 后，当前还会发出未声明的两个 `__auto_wait_*` 调用。证据 `merged-scalar*`、`merged*` 和 `linux-rustc.log`。
2. AC-02 与 SD-01，第二个静态调用位的合成变体名可能撞合法 parent 消息。原双编辑器 fixture 添加 `msg FpNoteEditor__2` 和独立父 handler 后，真实 Windows 生成 6.569 秒报告成功，`AppMsg` 第 140、142 行同时出现无载荷 `FpNoteEditor__2` 与 `FpNoteEditor__2(FpNoteEditorMsg)`，派发臂、具名消息和第二个按钮也同时指向这个拼写。提取原始枚举编译，Windows 0.108 秒和 WSL 0.076 秒均为 E0428。根因 `register_child_call_site` 按同型计数拼接名称，生成前没有为父消息、其他子组件及保留分派名消歧。重审要求保留合法父消息及其可调用性，两个子调用位仍独立命中回调和状态，并验证生成字段的命名不与其他字段碰撞。证据 `collision*` 和 `linux-rustc.log`。

## 证据范围

- 使用既有、已准备的生成物测试二进制重新执行原有两例。Windows 回调 0.192 秒、split 等待 0.225 秒，均通过。Ubuntu WSL 回调 0.137 秒、split 等待 0.215 秒，均通过。未触发新的统一准备或构建。本次反例仅独立运行实际生成入口和小型 Rust 编译。
- 既有原生生成器回归记录 Windows/Linux 各 75 过、2 忽略继续作为未受影响对照。此次发现使 AC-01、AC-02 和 SD-01 无法获终审通过，AC-04 待修复后的终审。
- 范围为 PLAN-179。OS-062 已记录的 Notes 132 条整产品编译问题另归对应计划。
