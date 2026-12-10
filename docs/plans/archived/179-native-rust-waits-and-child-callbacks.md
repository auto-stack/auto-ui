---
plan_id: PLAN-179
status: archived
feature_name: Native Rust Future 等待与子组件实例回调
author: [codex]
created_at: 2026-12-10
updated_at: 2026-12-10
plan_revision: 1
current_step: 5
total_steps: 5
depends_on: []
supersedes_spec_components: [docs/specs/runtime/component-and-store-instances.md]
new_spec_components: []
touched_goals: []
---

# PLAN-179 Native Rust Future 等待与子组件实例回调

## 0. 变更摘要

OS-062 消费已通过严格后端装配的 Notes 源时，Native Rust UI 发射中的等待表达式及同型编辑器回调导致 Windows 和 Linux 均无法编译。

## 1. 目标

完成用户授权的两项 AutoUI 修复。按现有 Future 契约保持等待顺序、结果及错误传播；同一组件类型的编辑与新建调用位各持自己的绑定和实例状态。由 OS-062 另行消费候选并验收产品。

## 2. 架构方案

从合法 Auto 源导出的 UI IR 到 Rust 生成产物验证完整链路。区分 Native Rust 合并、HTTP 客户端现有 API 适配和确实需要等待的路径，按实际生成函数契约发射。组件事件在生成视图时和对应调用位绑定，实例消息回到该实例及其父回调。

## 3. 技术栈

Auto 源及 UI IR，AutoUI Native Rust 生成器，Rust dev/test，Windows MSVC 与 Linux。诊断及产物归 D:/autostack/plan-artifacts/plan-179/auto-ui。

## 4. 需求分析与背景调查

基线 AutoUI 1b8235a4。入口在 crates/auto-ui-tools/src/rust_ui.rs 和 crates/auto-ui-compiler/src/ui_gen/rust.rs。ast_expr_to_rust 缺 Await 分支；child_callback_bindings 按类型归并。Notes 565cb09 的 app.at 包含 FpNoteEditor 的新建和编辑调用位；notes_store.at 等待点来自合法迁移。已生成的 OS-062 Rust 产物提供原失败对照。现行实例合同见 [组件与 Store 实例](../../specs/runtime/component-and-store-instances.md)。产品证据见 [OS-062](../../../../auto-os/docs/plans/062-linux-native-rqhost-admission.md)。

## 5. 详细设计

源码调用位决定 Rust child 消息、状态和分派，复用既有 callback payload 与父 handler 投影。保持未知绑定的拒绝门和单实例行为。先追踪同步 API 适配与实际 Future 的返回和失败路径，再绑定等待实现。对无法合法发射的等待保留可读诊断。OS-062 的回移另做源码匹配与验证。

### 规范增量

SD-01 更新 docs/specs/runtime/component-and-store-instances.md 的 Native Rust 小节，描述修复实际支持的调用位身份、父消息回调及仍受约束的动态场景，AC-02。等待沿用 Auto Future 合同，AC-01。

## 6. 测试设计

| ID | 实际路径及断言 | 状态 |
|---|---|---|
| V-01 | 原生生成器从同一最小源发射连续 API 等待、成员访问和失败分支。Windows/Linux 编译并运行，断言请求顺序、返回值及失败后分支行为。 | 待测 |
| V-02 | 原生生成器从最小同型编辑器源码发射两个调用位。编译产物分别执行各自消息，断言状态、payload、回调及单实例/无效绑定对照。 | 待测 |
| V-03 | 运行受影响的原生生成及既有单实例 callback 检查，记录源与工具身份。 | 待测 |

## 7. 验收标准

- AC-01 · work · V-01 的合法等待保留原语义、可编译；非法形态保持明确诊断。
- AC-02 · work · V-02 双端核对两实例的绑定和状态，V-03 核对原有行为。
- AC-03 · review · 独立复核固定 revision 及 SD-01。
- AC-04 · merge · 按已审源码落地并回填 OS-062；产品完整回归仍按 OS-062 自身合同。

## 8. 执行步骤

实施树 C:/Users/zhaop/.codex/worktrees/ui-179/auto-ui，分支 codex/ui-179-native-rust-waits-callbacks。AutoUI 主检出持活动计划。

- [x] T-01 · work · 追踪 API 产物、等待语义及子组件生成入口；冻结两条最小复现，AC-01/02。
- [x] T-02 · work · 在真实入口修复两个投影及现有对照，完成 V-01/02 双端证据。
- [x] T-03 · work · 跑受影响检查，冻结实现提交和 SD-01，回到 OS-062 消费。
- [x] T-04 · review · 按 AC-03 复核。
- [x] T-05 · merge · 按 AC-04 落地。

## 9. 复审记录

- 2026-12-10 · stage: new · auto-ui/PLAN-179 r1 · outcome: pass · next: work。已授权修复和双端验证。
- 2026-12-10 · stage: work · T-01。OS-062 原 Windows 工具在最小 `ProbeStore` 与双 `FpNoteEditor` 源上生成成功（2.020 s），生成 Rust 同时含两个 `/* expr */` 和 callback 绑定编译错误。已核实 split HTTP 写入可能先返占位数据，merged 真实委派在返回前完成，且旧代码按组件类型合并回调。
- 2026-12-10 · stage: work · Linux 工具前置。原基线 `--no-default-features` 连到两处未设平台门的 Win32 桌面 placement 符号（196.442 s，rc=101）；限定实际 Win32 placement 分支的提交为 `51cd4fa3`。重建工具 66.510 s，成功。修复候选通过其真实生成入口，从同一最小源生成调用及两个实例消息（应用总墙钟 23.518 s）。生成后的原生编译及运行按 V-01/02 单独记录。
- 2026-12-10 · stage: work · V-01/02。在候选 `938f031d716a5edbb67ccc7332480f4ba464ab0b` 上，Windows MSVC 和 Ubuntu-22.04 WSL 的真实 `generate_ui(rust)` 各输出同一最小 Auto 源的 Rust，全文件差异为三个入口项目名。split HTTP 探针断言 reserve/finish 顺序、响应真实值、HTTP 409 的类型化错误和无效响应后不再发下一请求。实例探针从实际两个按钮读取并派发生成的消息，编辑、新建的计数和回调分别推进。Linux 与 Windows 各 2/2；实例探针 0.042 / 0.161 s，等待探针 0.216 / 0.193 s。等待负控在既有 catch 边界内捕获生成的响应错误。生成产物仍有既有风格诊断与新后缀的命名警告。
- 2026-12-10 · stage: work · V-01/02 准备与重试。首个 Linux 构建报告旧非等待函数的 JSON 占位返回与 `SaveReply` 签名不符（178.272 s），候选末提交保留其旧后台发起语义并补返回型转换。最终 Windows/Linux 工具预备分别 227.066 / 235.158 s，真实生成 3.879 / 42.007 s，生成代码的 Cargo 编译 283.460 / 282.872 s，运行计时见上一条。探针在独立生成目录附加运行断言，使用相同 UI 源内 Iced patch 并以仓库锁播种生成 workspace；此准备追回 OS-062 已知开发 workspace 补丁缺口。Windows 工具前额外等待 11.675 s。日志 `windows-runtime-probe.log`、`linux-runtime-probe.log`、`windows-probe-prep.log`、`candidate-linux-2-probe-prep.log`。
- 2026-12-10 · stage: work · V-03。原生生成器全组两端各 75 过、0 败、2 个既有重型用例忽略；Windows 0.841 s，Linux 1.027 s。Windows/Linux 单独等待发射例 0.238 / 0.075 s，双调用位例 0.166 / 0.108 s，既有单实例例 0.404 / 0.265 s。准备 154.027 / 76.189 s；Windows 固定组前等其他构建 307.801 s；发现、清理未分测。Linux 首轮的双调用测试源使用了不受支持的同一行 model 分隔写法，修成实际语法后复跑通过。编译器测试未受之后的 tools 单路径提交影响。日志 `{windows,linux}-rust-cases.log`。
- 2026-12-10 · stage: work · outcome: execution_done · next: independent review。实施 `45798cd2`、`938f031d` 和 Linux 工具前置 `51cd4fa3`，依赖 AutoLang `76fc458a6e`、AutoDown `6cdc2630`、AutoWeb `60ff12fb`。SD-01 为实施树中的待复核稿。OS-062 固定组合以 AutoUI `2bd97d6d` 回移两项修复，独立验收随 OS-062。
- 2026-12-10 · stage: review · scope: final · outcome: needs_fix · revision r1 · commit `b3ec41bebe7c181eb8007867cbb25313cb917883`。合并 Route A 的 `.wait` 借用后端 i64 函数签名，前端 i32 调用和结果赋值失败。第二个调用位生成的消息可能与父组件声明重名。原有双端运行对照重放通过。T-02/03 重开，修复后复验 AC-01/02 和 SD-01。 [独立复审](../../reviews/179-native-rust-waits-and-child-callbacks-r1.md)
- 2026-12-10 · stage: review · scope: final · outcome: needs_fix · revision r1 · commit `1ef4a680239b819913e430222bdc90570eab3e7a`。第一轮修复在 Windows 通过显式消息重名和合并 int 调用。名称预留仍早于隐式父消息推断，只读显式声明的回归因此遗漏了同一根因。第二轮将分配放到枚举发射前，覆盖显式、隐式消息和字段重名，随后双端重测。 [修复复审](../../reviews/179-native-rust-waits-and-child-callbacks-repair1.md)
- 2026-12-10 · stage: review · scope: final · outcome: needs_fix · revision r1 · commit `482f555b260f2074f424dc7a440050a44c76a732`。第二轮关闭显式/隐式消息冲突。新增真嵌套场景发现 App 投影字段在构造器被重复初始化。前两轮对照将编辑器直接放在 App，未覆盖组装到子面板的根态投影。第三轮纳入实际投影字段，并将隐式消息、自有字段和 App 投影字段合在同一个双端运行反例。 [嵌套字段复审](../../reviews/179-native-rust-waits-and-child-callbacks-repair2.md)
- 2026-12-10 · stage: work · outcome: execution_done · commit `e217f320c53079782d7d15fba889aa62ee30622f`。实际嵌套生成、完整编译、双回调与 split HTTP 各通过，另有真实合并标量委派调用返回 13。Windows 定向工具编译 42.123 s，嵌套生成和编译 3.045 / 29.412 s，回调、等待、合并标量运行分别 0.201、0.230、0.073 s。Linux 工具编译 186.649 s，嵌套生成和编译 28.254 / 127.807 s，运行 0.067、0.267、0.007 s。Linux 生成器组 76 过、2 个既有忽略，准备 166.400 s、运行 1.899 s。Windows 上一修复的 75 过为未受影响对照，第三轮采用直接生成品复测，新排队的重复构建在空等阶段取消。日志在计划 scope 的 `review179/{inherited-linux,targeted-windows}/`。

- 2026-12-10 · stage: review · scope: final · outcome: pass · revision r1 · commit `e217f320c53079782d7d15fba889aa62ee30622f`。独立复放两端的三项运行证据，AC-01/02/03 和 SD-01 通过。AC-04 进入合入。 [独立终审](../../reviews/179-native-rust-waits-and-child-callbacks.md)

- 2026-12-10 · stage: merge · prepared → landed → canonical_verified · AutoUI `master` 快进至 `2d806438183dfdcf7c5e917146fde13071cbeaa9`，受审 `e217f320`。七提交 range-diff 全等，源码和 Spec 逐字核对；Spec blob `374c25017916bdaefdcbfc656638fb37611ead27`。已归档 5/5。OS-062 要消费固定候选及首轮记录，其进展与安装验收继续由 OS-062 持有。

## 10. 待澄清事项

本次等待覆盖直接导入的原生 API 调用。分离模式取得实际 HTTP payload，合并模式要求真实的已完成委派；未可发射的等待保留具名诊断。动态列表逐行状态与一般 Future 局部变量由现有运行合同和已支持形态管理。
