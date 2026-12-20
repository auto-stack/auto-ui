# PLAN-285 交付报告 · M3.5 Spark A2R API 等待适配与双应用编译验收

- **状态**：已合入并归档（2026-12-20）
- **实施提交**：`0cff70ea`（`codex/ui-285`，基线 `bf7b0578`；评审与规范提交 `77e4c17f`；快进合入 `auto-ui` `master`）
- **独立复审**：[plan-285.md](../reviews/plan-285.md) — `PASS`（0 阻断项）
- **规范增量**：
  - SD-01：[native-codegen-semantics.md](../specs/runtime/native-codegen-semantics.md)
  - SD-02：[linux-a2r-app-package.md](../specs/runtime/linux-a2r-app-package.md) §6

## 1. 基线与实际采用版本

PLAN-285 §4 规划基线为 `auto-ui@a257c045`、`auto-lang@05360e463`。本案最终汇合 UI-283、PLAN-1413、UI-284 后实际采用：

| 仓库 | SHA | 改动 |
|---|---|---|
| `auto-ui`（实施仓） | `bf7b0578` → `0cff70ea` → `77e4c17f` | 仅本案 5 个代码/测试文件 + 评审/规范/报告/归档 |
| `auto-lang` | `73ed430ba`（含 PLAN-1413） | 仅最终收尾更新 S5b 路线图状态 |
| `auto-down` | `48cd962` | 只读 |
| `auto-web` | `10db131` | 只读 |
| `auto-explorer` | `9324b65` | 只读（未修改） |
| `auto-get` | `0b49579` | 只读（未修改） |
| `auto-os-config`（`auto/`） | `ffb8f9b` | 只读（未修改） |
| `auto-launcher` | `326fd8b` | 只读（未修改） |

冻结构建工具：`emit-aunix-a2r-app`（`--features linux-x11`），SHA-256 = `0f120813f237c20ab049cbca7b9074ddd5516fa8c6d2e1119480170e72dfff35`。

## 2. 主要改动

- **`crates/auto-ui-runtime/src/native_term.rs`（新增）+ `src/lib.rs`**：提供 `engine_{spawn,free,write_line,interrupt,resize,rows,is_exited}`（每次调用动态读取 `process_default_terminal_host_provider()`，未注册时回退至 `TerminalUiProvider::new(auto_terminal_core::shared())`，无外部引擎动态库时失败关闭返回 `0`/`false`/`-1`/`true`/空 `Vec`；导出 `TerminalHostProvider`）、`fs_ext`、`fs_walk`（迭代遍历、跳过符号链接、60,000 项上限）、`image_thumb`（A2R 返回空串，Explorer 由 `Env.track() == "vm"` 门控）与 `process_spawn`。
- **`crates/auto-ui-tools/src/rust_ui.rs`**：打通 Route A 真实 `api_impl` 与伴生模块预处理（`prepare_back_source_for_route_a`、`post_process_route_a_rs`、固定点依赖解析、`List<T>` 转换、`mod Term` 接线）；保留 `PLAN-681 T-02` 标量 `i64` ABI 委派，同时为 `pub type` / `Vec<T>` / `List<T>` 端点补齐 `__auto_wait_*` 委派。
- **`crates/auto-ui-compiler/src/ui_gen/rust.rs`**：隔离 `widget.handlers` 与 `widget.lifecycle` 匹配臂局部表（消除 `e`/`m`/`g`/`sm`/`r`/`parts` 跨臂污染）、修正 `scan_stmts_no_union` 中 `for` 作用域保存顺序及 `Block`/`Is`/`Expr::If` 递归、补齐 `fs`/`file`/`image`/`process` 降层与显式 `str`/`int` 索引转换、`Expr::Array` 裸 `Ident` 元素 `.clone()`、以及以 AST 遍历 `stmts_call_self_variant` 替代 `format!("{stmts:?}")`。
- **`crates/auto-ui-tools/tests/plan285_native_api.rs`（新增）**：5 项进程内快测（无嵌套 Cargo/rustc），覆盖 `native_term` 失败关闭与生命周期、`fs_ext`/`fs_walk` 跳符号链接、Explorer/Config 形态 Route A 与顺序 `.wait` 契约、`checked-a2r` 多单元拒收与后端变更刷新。

## 3. 冻结 V-01 离线构建与 ARM64 ELF64 收据

所有样本均在独立全新目录串行执行 `emit → cargo check --offline → cargo build --locked --offline → LC_ALL=C readelf -h → sha256sum`，无共享 `target-dir`、无 `route A inactive` 标记：

| 样本 | emitter（请求 → 实际） | `source_sha256` | `a2r_lib_rs_sha256`（== `src/main.rs`） | `Cargo.lock` SHA-256 | ELF64 DYN AArch64 二进制 SHA-256 |
|---|---|---|---|---|---|
| `explorer-auto` | `auto` → `rust-ui` | `6c265a883c51a6998885f3022e775bab6aad3d1740fac8c8938d9f549c4bf418` | `7ae08c78f8e0abbcfe809602da1e4b74bad964f461882c5b45880a27949f362f` | `578677bd19e5fbb7cbdb4f1fd08bf92f40607c39f954e34ff72352f374c66ff8` | `f0a2a8eea34dfd0c3df907cff905876e0b71e3219fee7594d301f4ad96a2198e` |
| `explorer-rust-ui` | `rust-ui` → `rust-ui` | `6c265a883c51a6998885f3022e775bab6aad3d1740fac8c8938d9f549c4bf418` | `7ae08c78f8e0abbcfe809602da1e4b74bad964f461882c5b45880a27949f362f` | `578677bd19e5fbb7cbdb4f1fd08bf92f40607c39f954e34ff72352f374c66ff8` | `707f533138af5e5f8e58ebcbf9003325ae79fbbac43b1a4c43dd3cd31ed93163` |
| `config-auto` | `auto` → `rust-ui` | `c1f39e59e69b7db799e204c0a5b4e411cb6a835508eb672841527c35b0e4a291` | `47fe3c6b876b9c8fd75ae4ac15e6f056062db2bd023b2cea78310ceba37379b3` | `5bab2146381ffd64028d31ad7850f2a99e23eec5da77e628c706e6665dd6edb6` | `2c5725568cac1a63b6ffa8bbb96d084d5b135e95c5675ce0489e35cedb5e7206` |
| `config-rust-ui` | `rust-ui` → `rust-ui` | `c1f39e59e69b7db799e204c0a5b4e411cb6a835508eb672841527c35b0e4a291` | `47fe3c6b876b9c8fd75ae4ac15e6f056062db2bd023b2cea78310ceba37379b3` | `5bab2146381ffd64028d31ad7850f2a99e23eec5da77e628c706e6665dd6edb6` | `032adf841b3fabb4d69088da77cc4e618da13f52aaba5c4901c915fba14fa8ea` |
| `launcher-auto` | `auto` → `rust-ui` | `4ecf2e7b1366c974b844d4f5e1041d053cb7be757bbcfb5ce770856da31da59a` | `61e9d863f299b58593f59cf9eaf3f442b1380ab9c0c0bdf00b59a8533bc82d16` | `2585a0b2571c379f3457f9630f21a5f720cd56d1c44e106b0cf39c5a54147221` | `6fcec87a60881f13b2d7588b9c8d6a6e9a997ba6e0dc05795197de974ca61187` |

- `auto` 与 `rust-ui` 源码一致性：`diff -u` 确认 **Explorer `auto == rust-ui`**、**Config `auto == rust-ui`** 逐字节一致。
- **报错收口曲线**：Explorer `177 → 148 → 90 → 60 → 44 → 17 → 7 → 4 → 1 → 0`；Config `325 → 201 → 83 → 69 → 38 → 35 → 3 → 1 → 0`；Launcher 保持 `0`。
- **负控**：
  - `explorer --emitter checked-a2r`：`rc=1`（`source.age.component-package-unresolved`），无 `emit.json`、无回退。
  - `config --emitter checked-a2r`：`rc=1`（`source.age.component-unsupported`），无 `emit.json`、无回退。
  - `002-counter --emitter checked-a2r`：`rc=0`（`"emitter": "checked-a2r"`，9 handlers / 3 cells / 1 text）。
  - 后端变更刷新夹具：`src/back/api.at` 返回值 `"alpha" → "beta"` 后，`source_sha256`（`bb167371... → 6ffdbb98...`）与 `a2r_lib_rs_sha256`（`51ccd97c... → 43f5ed15...`）同步变更。

## 4. V-02 真实运行探针与 V-03 回归

- **V-02（独立临时 crate 编译运行，`v02/run3.log`）**：
  - `freshness: alpha -> beta`：PASS。
  - Explorer `api_impl`：`fs_list` 与 `fs_text` 在隔离临时目录读出真实中文文件名与内容，两次顺序调用参数单次求值（`tags 17, 29`）；缺 `AUTO_GET_DAEMON` 返回 `{"ok":false,"error":"service_unconfigured","message":""}`。
  - Config `api_impl`：`setCellText` 仅修改目标行/列（`items[1].val = "42"`）；`system_info`（`ok=false`）与 `fetchModulesRaw`（`ok=false err="Failed to load modules: bad response"`）区分错误路径；`termSpawn` 无引擎动态库时失败关闭返回 `0`，注入 `TerminalHostProvider` 后完成 `termSpawn → termRows(80x24) → termFree → double-free(false)`。
- **V-03**：
  - `auto-ui-compiler --lib`：**1207 passed, 0 failed, 2 ignored**（1.26s）。
  - `plan271_spark_a2r_package`：**4/4**；`plan283_native_controls`：**5/5**；`plan284_native_bindings`：**5/5**；`plan285_native_api`：**5/5**。
  - `auto-ui-tools --features linux-x11 --lib`：并行跑 263 passed / 13 failed / 4 ignored；按精确测试名对比 [plan-282.md](../reviews/plan-282.md) 11 项基线——**3 项历史失败已转绿**，8 项仍为基线无关失败，5 项并行环境竞争失败（`merged_api_client_route_a_wins_for_scalar_contract`、`review738_r5_lock_binding_state_machine`、`review751_empty_lock_identity_matrix`、`test_gen_015_notes_rust`、`test_incremental_parse_failure_semantics`）**单独重放均 1/1 通过**（0 新增回归）。

## 5. 产品方接手条件（独立窗 / RQ 真窗）

本案仅关闭 **A2R 离线发射、检查、链接与离窗 API 探针**；以下运行态仍由各产品仓单独验收：

- **Explorer（`auto-explorer`）**：
  1. 在目标机拉起 X11/Wayland 独立窗与 RQ Host，复验列表/预览/导航/右键菜单/快捷键。
  2. 下载全链路须提供真实 `AUTO_GET_DAEMON` 服务（未配置时返回 `service_unconfigured`）。
  3. 确认产品采用的 `auto-ui` 修订涵盖本案合入提交。
- **Config（`auto-os-config/auto`）**：
  1. 在目标机拉起 X11/Wayland 独立窗与 RQ Host，复验多 Store 页面切换与表单编辑保存。
  2. 真实 PTY 终端会话须由产品部署 `libautoterm_engine.so`（或设置 `AUTOTERM_ENGINE_DLL`）；未部署时 `engine_spawn` 失败关闭返回 `0`。
  3. 真实系统/模块管理操作须连接运行中的 `autoos` daemon。
- **后续技术债（非阻断）**：`rust_ui.rs`（`download_cards`）与 `rust.rs`（`groupOfModule`、`fs_delete`）的定点特化改写建议后续泛化；`process_spawn` 文档与非阻塞 `.spawn()` 语义待后续对齐。
