---
plan_id: PLAN-284
status: archived
feature_name: "M3.5 Spark A2R 多 Store、实例身份与值绑定"
author: [Codex]
created_at: 2026-12-20
updated_at: 2026-12-20
plan_revision: 1
supersedes_spec_components: [docs/specs/runtime/component-and-store-instances.md, docs/specs/runtime/native-codegen-semantics.md]
new_spec_components: []
touched_goals: []
affects: [auto-ui/compiler, auto-ui/tools]
current_step: 6
total_steps: 6
---

# PLAN-284 · M3.5 Spark A2R 多 Store、实例身份与值绑定

## 0. 变更摘要

接 [UI-283](283-m35-spark-a2r-controls-and-keyboard.md)，修复 Explorer、Config 共用的原生值转换和子组件绑定，重点验证 Config 五种 Store 与带 key 的页面。给 [UI-285](285-m35-spark-a2r-api-and-app-builds.md) 提供稳定的前端类型和接收者。

## 1. 目标

让同一应用内每个组件读取、派发和写回正确的 Store。声明类型和记录字段经过组件属性、事件载荷、列表索引及分支仍能正确使用。key 作为实例身份参与复用和重建，不要求组件模型声明同名字段。

## 2. 架构方案

在现有工程收集、文件编译与 Rust 生成链上保留声明来源、别名和调用位。Store 的共享单位是 App，组件局部状态的归属单位是实例。优先复用现有消息封装和生成器类型表，不新增全局可变运行时注册表。

## 3. 技术栈

Spark ARM64 Linux，Rust，auto-ui-compiler 与 auto-ui-tools，原生消息、serde_json::Value，单仓 auto-ui。

## 4. 需求分析与背景调查

[S5b](../../../auto-lang/docs/design/strategy/v06-m35-delivery-roadmap.md#s5b) 与 [Spark 原生整包设计 §7.2](../design/autoui/m3-linux-runtime-and-delivery.md#m35-native) 给出交付边界。遵守[原生生成语义](../specs/runtime/native-codegen-semantics.md)及[整包规范 §3、§6、§7](../specs/runtime/linux-a2r-app-package.md)。基线为 auto-ui `a257c045`、auto-lang `05360e463`、auto-down `48cd962f`、Explorer `9324b65a`（同级 auto-get `0b49579e`）、Config `ffb8f9ba` 的 `auto/`、Launcher `326fd8b3`。开工时核对实际采用版本、工作树、锁文件及传递依赖，分清基线和新结果。

- [UI-282](../reports/plan-282.md) 记载 Config 有 36 个 E0609 和 18 个 E0308，涉及 key 和 Modules 与其他 Store 的混用。Explorer 也有 E0308、E0605、E0599、E0277。须重建首因，后端表达式错误交 [PLAN-1413](../../../auto-lang/docs/plans/1413-m35-spark-a2r-app-backend-stdlib.md)，API 签名交 UI-285。
- [Config 根组件](../../../auto-os-config/auto/src/front/app.at) 依赖 Modules，在同一位置随 active_id 重建 DesktopPage、AutoTermPage、DaemonView、ConfigEditor 或 CollectionBrowser。[DesktopPage](../../../auto-os-config/auto/src/front/desktop_page.at) 同用 DesktopCfg 和 Theme。[CollectionBrowser](../../../auto-os-config/auto/src/front/collection_browser.at) 有记录字段 `e.key`、`e.ms_checked[oi]` 和分支事件参数。另核 [Explorer](../../../auto-explorer/src/front/app.at) 的目录项、选择列表与下载组件。
- `crates/auto-ui-tools/src/rust_ui.rs::compile_at_file` 按导入顺序注册别名，`crates/auto-ui-compiler/src/ui_gen/rust.rs::child_store_alias` 有回落到 store 的分支。它们是排查点，需由实际生成物确证。遵守[实例合同 §1～4、§11](../specs/runtime/component-and-store-instances.md) 和 UI-179 的静态子组件回调边界。

## 5. 详细设计

1. 从 `collect_store_decls`、`collect_component_semantics`、`collect_route_store_bindings` 到 `register_store`、`prime_store_field_types`、`canonical_store_name`、`child_store_alias`、`store_field_base` 逐段核对。声明与消费分开，按该文件导入和组件归属选接收者。保留合法单 Store 默认值和显式别名。歧义、未知字段及错误载荷必须拒绝。
2. 构造、视图、Init、处理消息和回写使用相同归属。区分调用位 key、普通记录的 key 及组件声明字段。相同父路径与 key 保持实例状态，换 key 后新实例独立初始化，旧消息不能写入新实例。保留现有无 key 位置语义及未支持动态绑定的拒绝。
3. 在 `coerce_value_to_typed_prop`、`coerce_arg_to_prop_type`、`ast_expr_to_rust` 追踪实参来源。顾及 String、整数、布尔、记录、类型化向量与动态 JSON，按声明转换、只求值一次。保持原生 UI 的安全下标规则，不混用后端 Web 列表越界语义。禁止统一转字符串、默认零、盲目 as 或删除 key。
4. 与 UI-283 及 UI-285 共用 rust.rs、rust_ui.rs，串行修改。只移交经过原样工程核对的前端范围，不改产品源码或宣称整包通过。

### 规范增量

- SD-01 · 修改 `docs/specs/runtime/component-and-store-instances.md`，补明已支持的 Native Rust 多 Store 选择、按 key 重建及跨 App 隔离，保留未支持场景。AC-01、02。
- SD-02 · 修改 `docs/specs/runtime/native-codegen-semantics.md`，补明跨组件记录、事件和索引的已验类型转换与失败行为。AC-03。

## 6. 测试设计

均待执行。在 UI 专树构建 `cargo build --locked --offline -p auto-ui-tools --features linux-x11 --bin emit-aunix-a2r-app`。每个原样项目用 `target/debug/emit-aunix-a2r-app emit --project "$APP" --app-id "$ID" --workspace "$PWD" --package-target spark-arm64-dev --emitter auto --out-crate "$D/app" --json-out "$D/emit.json"`，再用 `cargo check --offline --manifest-path "$D/app/Cargo.toml" --target-dir "$D/target" --message-format=json`。APP 为项目根目录绝对路径。auto-explorer、auto-os-config/auto 和 auto-launcher 依次使用 explorer、config 和 launcher 作为 ID。D 为每个样本的新材料子目录。Launcher 另执行 `cargo build --locked --offline --manifest-path "$D/app/Cargo.toml" --target-dir "$D/target" --bin autonix-launcher`。记录实际 emitter 和 source_sha256，按首因、源位置和生成位置归类，后续编译错误保留原始失败状态。

| 检查 | 设置和可观察结果 |
|---|---|
| V-01 | 构造两个 Store 含同名字段与消息但初值 11 和 29，父和子分别导入。实际生成、编译、派发后仅目标变成 30，重绘仍为 30，第二个 App 仍为 29。覆盖跨 Store 消息、同一 Store 多使用者、单 Store、先后生成两个工程和错误别名。对 Config 五个真实接收者逐一核读写 |
| V-02 | 同一组件 A→A→B，断言 A 的编辑保留、B 采用自身默认值、Init 次数、回写及迟到消息归属。两个同型并列子组件互不污染。对照 `e.key` 确有值，实例 key 不发射成不存在的模型字段 |
| V-03 | 用 Explorer 目录记录与 Config 集合编辑缩例，验证中文、字符串 “007”、数值 7、布尔 false、嵌套记录、空列表、越界和有副作用的索引表达式。点击第二行只改变该项，错误类型和歧义明确拒绝。复测 UI-283 和 UI-179 回调 |
| V-04 | 在 `rust.rs` 测试模块及新建 `crates/auto-ui-tools/tests/plan284_native_bindings.rs` 加入正反例，运行 `cargo test --locked --offline -p auto-ui-compiler --lib` 和 `cargo test --locked --offline -p auto-ui-tools --features linux-x11 --test plan284_native_bindings --test plan283_native_controls --test plan271_spark_a2r_package`。另跑同包同特性 `--lib`，按 [282 复审](../reviews/plan-282.md) 的历史失败逐名比对，重叠项须处理，禁止按数量豁免。核三工程新诊断和 Launcher 链接 |

## 7. 验收标准

- AC-01 · work · V-01 路由、类型和写回一致，跨应用及跨工程隔离。
- AC-02 · work · V-02 确认实例身份、回调与记录 key 三者可区分。
- AC-03 · work · V-03、04 消除两款产品归属本案的前端错误，最小工程运行值通过。API 等待和后端剩余问题逐条交接。
- AC-04 · review · 独立复核真实类型链、负控和规范差异，检查是否吞掉未知字段或共享了错误状态。
- AC-05 · merge · 冻结验证通过，规范、报告、引用、守卫、归档和材料清理完成。

## 8. 执行步骤

实施获批后，在 `~/.codex/worktrees/ui-284/auto-ui`（`codex/ui-284`）开唯一专树，同组依赖用真实检出，不建链接。主检出只做计划簿记。登记 `~/autostack/plan-artifacts/plan-284/auto-ui/`，每轮独立子目录。记录工具和输入哈希、实际执行与排除、首败、重放、退出码及各段耗时。归档按仓规先核路径、守卫、材料归属和留存，再清理。

- [x] T-01 · work · 接 UI-283 合入，在 `compile_at_file` 和真实工程重现 V-01～03，冻结前端诊断清单。AC-01～03。
- [x] T-02 · work · 接 T-01，修 Store 注册、类型表和父子消息写回，落实 V-01。AC-01。
- [x] T-03 · work · 接 T-02，修 `rust.rs` 调用位 key 归属与重建，落实 V-02。AC-02。
- [x] T-04 · work · 接 T-03，修声明到属性和载荷的转换，执行 V-03、04，移交剩余 API 诊断。AC-03。
- [x] T-05 · review · 接 T-04，独立复核并写 `docs/reviews/plan-284.md`。AC-04。
- [x] T-06 · merge · 接 T-05，冻结重验、落实 SD-01、02 和 `docs/reports/plan-284.md`，归档清理并交 UI-285。AC-05。

## 9. 复审记录

2026-12-20 · stage: new · r1 · outcome: pass · 仅规划，未开工。next: work，待执行确认和 UI-283 合入。可与使用独立语言树的 PLAN-1413 并行，记录所用语言提交。

2026-12-20 · stage: review · r1 · outcome: needs_fix · 独立复审（`f407129c`）提出 B-01（`ast_expr_is_string` 未限域 store 别名查询）与 B-02（补齐同型共享/未知别名测试并落盘 V-04 日志）。

2026-12-20 · stage: review · r2 · outcome: pass · `ae8c1718` 修复 B-01/B-02 并落盘全部 V-04 日志（`auto-ui-compiler --lib` 1207/0/2、`plan271` 4/0、`plan283` 5/0、`plan284` 5/0、`tools-lib` 266/10 [7 项严格归属 282 基线 + 3 项隔离重放 3/0]）。`SD-01`/`SD-02` 与 `docs/reviews/plan-284.md` 在 `61d296dd` 快进合入 `master`。

2026-12-20 · stage: merge · archived · Config `325 → 201`（E0609/E0599/E0618/E0605 全部清零），Explorer `161 → 155`，Launcher `0` 错且 `autonix-launcher` 链接通过。见[交付报告](../../reports/plan-284.md)，剩余项移交 UI-285。

## 10. 待澄清事项

T-01 由 UI 编译器负责人区分静态调用位、现有列表实例与未支持的动态多实例。如果需要扩大运行时实例协议，先交最小反例并回到设计，未支持项继续具名拒绝。
