# AutoUI PLAN-179 r1 第一次修复独立复审

- review_scope `final`
- verdict `needs_fix`
- reviewer `/root/review179`
- reviewed_commit `1ef4a680239b819913e430222bdc90570eab3e7a`
- worktree `C:/Users/zhaop/.codex/worktrees/ui-179/auto-ui`，分支 `codex/ui-179-native-rust-waits-callbacks`
- r1 主合同读取 SHA256 `279b755d5b5e77d8abc3f1ff2bf3a0a64e309d499076aa74ebcc0a7d649ef591`。依赖与首次独立终审绑定一致。

## AC-02 与 SD-01 阻断

`assign_repeated_child_names` 在 `rust.rs` 约 1891 行预留当前消息名。生成器随后才从 on-only handler、timer 等来源补入变体。首次反例中的显式消息和 model 字段冲突已排除，但同名隐式消息仍未参与预留。

以原双编辑器冲突 fixture 为源，从 `msg {…}` 删去 `FpNoteEditor__2` 声明，保留未声明的零载荷 `.FpNoteEditor__2 -> { .created = 7 }` handler。准备好的真实 Windows 修复工具通过 `generate_ui(rust)` 接受源，1.974 秒输出。编译器在产物第 140 行合成父事件，在第 142 行写出同名第二子件包装，两次分派均引用该名。原样提取枚举以 `rustc --crate-type=lib` 复现 E0428，0.291 秒。对应 `collision-on-only.log`、`collision-on-only-rustc.log`、`collision-on-only/src/front/app.at`。

在所有消息来源加入元数据后再分配重复调用位名称。复审用例须保留显式冲突和 model 冲突控制，另验证未声明 handler 的父事件与第二子件回调均可派发。

## 已通过及待核对项

- AC-01：真实 Windows 合并 scalar 入口重放后，原始发射的后端体、wait wrapper 和前端赋值编译运行成功，输入 3 返回实际 13。生成 2.062 秒，原始片段编译 0.195 秒，运行 0.058 秒。原 split HTTP 请求及失败分支运行 0.189 秒通过。
- AC-02 已有对照：Windows 显式父事件与 model 名冲突的完整生成物构建成功， callback 实际派发 0.151 秒通过。生成 2.442 秒，准备构建 28.554 秒。Linux 同组完整验证在记录时仍运行。
- 两侧 Rust 组各 75 过、2 个已有忽略。Windows 组 0.854 秒，Linux 组 0.539 秒。
- 审查使用已有工具与独立最小编译；实施代码及 Spec 未改动。
