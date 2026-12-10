# AutoUI PLAN-179 r1 第二次修复独立复审

- review_scope `final`
- verdict `needs_fix`
- reviewer `/root/review179`
- reviewed_commit `482f555b260f2074f424dc7a440050a44c76a732`
- worktree `C:/Users/zhaop/.codex/worktrees/ui-179/auto-ui`，分支 `codex/ui-179-native-rust-waits-callbacks`
- r1 主合同读取 SHA256 `bd307d7a2e2dead0766766ba4c9b41712c9213b5fb50e0abcc35756ff376d2f9`。依赖与首次独立终审绑定一致。

## AC-02 与 SD-01 阻断

第二次修复已把变体预留移到 `generate_msg_enum` 前，覆盖显式、on-only、定时器和生命周期变体生成。字段预留涵盖本件 model/prop、store 别名、可提升的动态子件字段、子件与路由页基名。固定系统字段拼写与重复调用位的数字后缀不交叠。非 App 组件还会导入 App 的根状态字段，该名称集合来自 `ROOT_STATE_FIELDS`，当前未参与预留。

真实 Linux 工具在 24.458 秒通过 App-first 原生源的 `generate_ui(rust)`。根 `App` 的 model 声明 `fp_note_editor__2 int`，同时包含 `TwinPanel`，后者有两个静态 `FpNoteEditor`。生成的 `TwinPanel` 构造器在第 211、212 行连续初始化 `fp_note_editor__2: FpNoteEditor::default(),` 与 `fp_note_editor__2: 0,`。原样提取生成 struct 和构造器，补两个不影响该判断的类型桩，以 Linux `rustc --crate-type lib` 复现 E0062（0.281 秒，退出码 1）。代码路径为 `assign_repeated_child_names` 与 Native Rust 非 App 组件的 App 状态初始化。证据 `collision-inherited-field/src/front/app.at`、`collision-inherited-field.log`、`collision-inherited-field-extract.rs`、`collision-inherited-field-rustc.log`。

非 App 组件分配重复调用位前须保留将被投影的 App 根状态字段名。最小回归应检查两个字段各保留一个独立类型和初始化器，继承的 `i32` 与第二个子组件的状态和回调均可用。继续运行原显式/隐式消息以及 model 名冲突用例。

## 已通过及待核对项

- Linux 本次修复的隐式父事件/字段冲突实际应用生成、构建、回调重放与 split HTTP 错误分支通过。生成 24.832 秒，编译 132.854 秒，回调 0.037 秒，split 等待 0.269 秒。
- Linux 本次修复的合并标量真实生成片段编译运行通过。生成 26.187 秒，编译 0.368 秒，结果运行 0.008 秒。
- Windows 第一轮修复的显式冲突与 split/merged 用例仍为已核实证据；第二轮修复 Windows 验证开始准备。已确认字段冲突足以维持终审不通过。
- 审查使用已有工具与独立最小编译，实施代码与 Spec 未改动。
