# Linux ACE A2R 预编译整包应用与开发 Guest（PLAN-251 / B03）

> **状态**：已合入并实机验证（2026-12-17，[PLAN-251](../../plans/archive/251-m3-a2r-linux-app-package.md)）。
> **适用范围**：`x86_64-unknown-linux-gnu.2.42`（Aunix 26.05 + COSMIC / Wayland）；承接 [UI-249](linux-entry-and-packaging-decision.md) §3.2 决策。本页同时承载 **SD-01（预编译整包主路径）** 与 **SD-02（`ace_a2r_guest` 跨平台开发模块对照）**。

## Aunix 包与菜单的身份核对

制包与启动共用 `auto_ui_runtime::linux_package`。包内桌面文件只有一个
`[Desktop Entry]`，`Type=Application`、应用 ID、`X-AutoOS-Engine=a2r`
与完整可执行文件名各出现一次且严格匹配。安装时另生成的菜单通过
`--launch-installed` 启动，不可替换包内入口。Aunix x86-64 要求独立发行记录声明
`digest-only-unsigned-m3-w2`，仍须比对摘要。该声明不表示已签名，
Spark ARM64 开发包继续使用独立的目标与发行状态。

## 1. SD-01 · 预编译整包应用规范（生产主路径）

### 1.1 生成链与包布局

- 工具入口：`crates/auto-ui-tools/src/a2r_linux_pkg.rs` + `bin/emit_aunix_a2r_app` + `scripts/build_aunix_a2r_package.py` + `rust_ui.rs` 整包生成器（零 X11 依赖、`x86_64-unknown-linux-gnu` ELF64）。
- 目标机只读目录合同：
  - `bin/<app>`：自包含原生可执行文件，目标机无源码、无 `rustc`/Cargo 缓存、无运行期重编。
  - `share/applications/<app>.desktop`：桌面启动入口（支持 `--render-mode independent|rq`）。
  - `package-manifest.json`：记录 `app_id`、`source_sha256`、`elf_sha256`、`arch`、`abi`、`render_modes`、`services` 与规范源码清单（`CanonicalSourceManifest`）。
  - 外部发布凭据 `<app>.release.json`：交由 AutoOS（[PLAN-099 / B05](../../../../auto-os/docs/specs/release/linux-app-launch.md)）做安装态完整性核对。
- 运行期目录分离：可写状态仅落 `$XDG_CONFIG_HOME/autoos/<app_id>/`、`$XDG_DATA_HOME/autoos/<app_id>/` 与 `$XDG_RUNTIME_DIR/autoos-rq/`；包目录严格只读（实机已验 `chmod -R a-w`）。

### 1.2 实测样本与正反例行为

| 样本 / 用例 | 实测身份（ELF SHA-256） | Aunix 26.05 COSMIC/Wayland 实测结果 |
|---|---|---|
| `autonix-counter` | `b1bd69c77c1ea124f7785d6577ac2799aa2159f0e992c91a9a0b03607702583f` | 空 `HOME` + 只读包 + 无 Cargo/rustc：`independent`（`0 -> 1`，重开 `0`）与 `rq`（`0 -> 1` 点击、`1 -> 2` `ArrowUp`）均通过；`AUTO_UI_ENGINE=a2r` 下不触发动态重编；无显示环境退出码 `101` 明确失败 |
| `inc2`（`.Inc += 2` 控件对照） | `e5fc9cd55a4353b5a284f08a9bd332df404c1cbf4827b0b7f0f5ec725ec6470a` | `ArrowUp` 与点击 `+` 推进 `Counter: 0 -> Counter: 2`（区分于原版 `counter` +1） |
| `autonix-service-counter` | `cf8ff581ced8f5fb0c0bde6608559400d256cf76f7480617b1512a055924e8ba` | 无 `AUTO_SERVICE_URL` 时点击 `Refresh` 具名报错 `ERROR: a2r handler Fetch (a2r.call.2.v1) failed with status -1`（本地 `+` 仍可用）；`AUTO_SERVICE_URL=http://127.0.0.1:19290` 下实发 `GET /status -> 200` 更新界面为 `Service[svc-ok-200] #1` |

- 全组测试后 3 份包内 ELF SHA-256 逐字节不变（包目录零写入）。
- **校验与发布失败回滚（V-04/V-05）**：`emit-aunix-a2r-app verify` 对 10/10 变异件（源清单、ELF、架构、入口、服务、资源、跨清单、缺件）具名拒绝；`--inject-fail link|verify|promote` 回滚保持既有清单与 ELF SHA-256 不变，清理后再次构建恢复成功。

---

## 2. SD-02 · `ace_a2r_guest` 跨平台开发模块合同（对照轨道）

本节独立记录开发期动态模块宿主 `ace_a2r_guest`（[ace_a2r_guest.rs](../../../crates/auto-ui-runtime/src/ui/ace_a2r_guest.rs)）的跨平台可用范围、异常边界与副本生命周期（不替代 §1 整包交付）：

- **可用平台与产物格式**：解除原 `#[cfg(windows)]` 与 `.a2rmod.dll` 硬编码；Windows 使用 `.dll`，Linux（`x86_64-unknown-linux-gnu`）使用 `.a2rmod.so` + `.a2rmod.rs` + `.a2rmod.json`。
- **只读 `module_dir` 下实例副本生命周期**：Unix 环境下当 `module_dir` 只读时，实例 `dlopen` 副本不再写回包/模块目录，改为隔离写入 `$XDG_RUNTIME_DIR`（`v06_unix_uses_xdg_runtime_dir_when_module_dir_is_read_only` 于 Aunix 26.05 `plan251_linux_a2r_guest` 实机 `3/3` 通过），并在卸载时清理副本，保留包目录零写入。
- **拒绝与异常边界**：错收据、损坏收据、错目标平台、缺导出符号与相同入口不同依赖包在执行调度前具名拒绝并回收已装入状态（Windows `ace_a2r_guest` 8/8 + 1 ignored，`plan251_linux_a2r_guest` Windows 2/2 & Linux 3/3）。

---

## 3. Spark ARM64 开发整包目标隔离（PLAN-271 SD-01，2026-12-19）

- `crates/auto-ui-tools/src/a2r_linux_pkg.rs` 新增显式互斥的 `PackageTarget`（`AunixX86_64` / `SparkArm64Dev`）及 `*_for_target` 系列入口；旧无目标参数入口始终保持 `aunix-x86_64` 语义。
- **`SparkArm64Dev` 身份与隔离**：`arch = "aarch64"`、`abi = "aarch64-unknown-linux-gnu"`、`signature_status = "spark-arm64-dev-unsigned"`，生成工程显式启用 `auto-ui-runtime` 的 `features = ["linux-x11"]`（`AunixX86_64` 保持纯 Wayland）；默认 `verify_package_dir`（`aunix-x86_64`）与 `OS-099` 拒收 ARM64 开发包，反之亦然。
- **`ElfAarch64` 可执行体校验（`rust_ui.rs`）**：检查 ELF64 小端、`EM_AARCH64=0x00b7`、`e_entry != 0`、`PT_LOAD`，且对 `ET_DYN` 强制要求存在 `PT_INTERP`（接受 PIE 可执行体，拒收同架构 `.so` 共享库）；自洽篡改换入 `x86_64` ELF 仍被静态拒收。

**[UI-277 · Counter 构建核验](../../guides/spark-counter-matrix.md)**　不同轮次的同名生成工程预先发射并共用 Cargo target，可能复用旧 ELF。新 build-record 与旧 ELF 一同 finalize 时，原 verify 的文件和清单可以自洽。每轮隔离 target 或只清本案的 `a2r_biz`、`autonix-counter` 之后重建。对当前 Counter 生成器，发布前核 Git 输入、规范源清单、业务 Rust 文件与 ELF 内嵌的两项摘要，验包后核真实子进程和派发值。A→B 需能区别源码与业务变动，恢复 A 应重获原业务。此附加检查限于开发验证，通用包格式、签名语义与发行目标不变。

---

## 4. Spark X1+X2 交叉构建与真实失败回滚（PLAN-265 SD-01，2026-12-19）

- `scripts/build_aunix_a2r_package.py` 在保留 Windows 旧参数兼容的基础上新增 `--toolchain`、`--sdk-sha256`、`--extra-link-lib`、`--target-dir` 及 `--inject-fail release`；非 Windows 宿主强制要求 `--toolchain` 与 `--sdk-sha256`（经 X1 `aunix_cross.py` 与 X2 `aunix_sdk.py` 验证后构造目标环境，严禁继承到宿主 `emit-aunix-a2r-app` 构建）。
- **路径与锁隔离**：`validate_output_paths()` 拒绝根目录、工作区根、交叠目录与符号链接；`build_verified_host_tool()` 从 Cargo JSON 唯一锁定 ARM64 `emit-aunix-a2r-app`；`_relock_generated_crate_offline()` 仅在隔离生成工程内离线更新 `Cargo.lock`，`_audit_lockfile_diff()` 强制核验仅允许新增 `a2r_biz` 与 `autonix-<app_id>`，禁止任何既有依赖版本/来源变更。
- **双宿主同源对照接口（交 X4）**：导出 `build_a2r_package(...) -> dict` 与 `prepare_inc2_variant(...) -> dict`，返回 `source_sha256`、`a2r_lib_rs_sha256`、`elf_sha256`、`manifest_sha256`、`host_tool_sha256`、`elf_info`、`toolchain_fingerprint`、`sdk_manifest_sha256` 及 `lockfile_audit`。
- **真实失败与原子保旧**：Spark 实测 10/10 变异拒绝、跨清单错配拒绝、`--inject-fail link` 编译错误、`--extra-link-lib nonexistent_m35_x3_lib` 真实 `zig-ld` 缺库失败及 `--inject-fail verify|promote|release` 全阶段均保持旧包与旧凭据逐字节一致（`BEFORE_HASH=e2bd7eb3...`）。

---

## 5. 批量候选编排、独立核验与原子切换（PLAN-266 SD-02，2026-12-19）

- 新增 `scripts/build_aunix_batch.py`（输入 schema `auto.aunix-batch-inputs/1`，输出 `auto.aunix-batch-manifest/1` 与索引 `auto.aunix-batch-current/1`）：仅编排 `prepare_tools_bundle()` 与 `build_a2r_package()`（共享校验后 ARM64 `host_tool`），禁止输入 JSON 携带任意命令字段（`cmd`/`command`/`shell`/`exec`/`script`/`args`），核对各仓 `HEAD` 与 `Cargo.lock` SHA-256 及唯一 `app_id`。
- **整批门禁与原子保旧**：`--only <id>` 仅作诊断且禁止发布；整批模式下任一 `required: true` 项失败即拒写 `current.json`（已由 `cand-gen1` `tools-checked-av` 失败与真实 `015-notes` 失败双证）；`verify_batch_candidate()` 逐件独立重算子清单与 `.release.json` SHA-256；`atomic_switch_current()` 在 `promote` 与 `index` 故障时完整保留原 `current.json`（`BEFORE_CUR=3dfa0963...`）。
- **Spark 实测基准**：冷全量 `751.16s`（`tools-normal=228.59s`、`tools-checked-av=325.88s`、`counter=105.13s`、`service-counter=11.31s`），温复用 `cand-gen1-r2` `31.95s`（`430.2 MB`），温无改动 `cand-warm` `26.53s`，仅改 Counter `cand-inc2` `15.03s`（`377.0 MB`）。
- **如实阻断边界**：`examples/ui/015-notes` 受检发射实测返回 `source.age.component-unsupported: model has no field 'store'. Declare the store in the same package unit.` 且 `auto-os` 未在 Spark 检出（`015-notes/pac.at` 仍含 Windows `npm_deps` 绝对路径），按合同记录为真实阻断项，未删依赖或以 Counter 替代。

## 6. UI-276 · 多单元 `rust-ui` 发射通道与 AutoOS `ui-desktop` 启动合同（2026-12-19）

作为已归档 `UI-266`（X4）的 fix-forward 沉淀（`auto-ui` 合入 `c1eb2d36`）：

- **双发射器与 `Auto` 回退合同**：`emit-aunix-a2r-app emit` 与 `build_aunix_a2r_package.py` / `build_aunix_batch.py` 支持 `--emitter <auto|checked-a2r|rust-ui>`（默认 `auto`）及 `--json-out <path>`（防止 `rust_ui` 进度日志污染 stdout JSON）。
  - `checked-a2r` 路径完全保留（`002-counter` 与 `plan251_service_counter` 字节级一致），显式 `--emitter checked-a2r` 对多单元 `store`、未解析组件包或缺少 ACE handler 等不支持应用始终拒绝且绝不静默回退到 `rust-ui`。
  - `auto` 仅在受检发射返回 `should_auto_fallback_to_rust_ui`（`crates/auto-ui-tools/src/a2r_linux_pkg.rs`）涵盖的四类原因时回退到纯内存 `rust_ui` 发射器（`emit_rust_ui_linux_crate_for_target`）：`source.age.component-unsupported`、`source.unsupported`、`source.age.component-package-unresolved` 及 `a2r.emit: button ... references missing ACE handler`。不改写源工程目录，且将 `src/back` 纳入 `collect_canonical_source_manifest`（后端变更直接刷新 `source_sha256` 与 `a2r_lib_rs_sha256`）。
  - **证据分层（UI-285，SD-02）**：发射（`emit` rc=0）、离线检查（`cargo check --offline`）、离线链接与 ELF64 AArch64 核验（`cargo build --locked --offline` + `readelf -h` + `sha256sum`）、离窗 API 运行探针（V-02）以及产品独立窗/RQ 真窗和后台服务部署（如 Explorer `AUTO_GET_DAEMON`、Config `libautoterm_engine.so`）须分别记录，前者不得替代后者。
- **Linux `RenderBase::Rq` 失败关闭**：`crates/auto-ui-tools/src/rust_ui.rs` 以 `#[cfg(not(target_os = "linux"))]` 保护 `ensure_rqhost_ready()`，确保预编译 Linux 包在缺少独立 `rqhost` 时以 `rc=1` 失败关闭（`No such file or directory`），绝不自递归孵化。
- **共享 `target-dir` 防陈旧二进制守卫**：`cargo_build_linux_bin()` 在 `cargo build` 前删除顶层 `target_dir/<triple>/release/<bin_name>` 并 `touch src/main.rs`（保留 `deps/`），防止同名生成包复用陈旧产物。
- **真实验证口径**：
  - `auto-os/apps/auto-notes`（`78d2b4a`）经默认 `--emitter auto` → `rust-ui` 产出纯 Wayland x86-64 `autonix-notes`（`elf_sha256: 1ac42b8c9c9e2a2f9a4b750511911e85e012a83bbc6e6e5bf4e639c99e02fd86`，`source_sha256: 4bbb821cc41c679f0c08d3d74c3555beb7e7e6084e30817f376b05844b17dead`，0 X11 `NEEDED`）；整批 `ui-276-notes-r01`（`tools-checked-av` + `counter` + `notes` 均 `required: true`）全绿（`batch_manifest_sha256: 19f19d54...`）。
  - `auto-os` `ui-desktop`（零改动 `auto-os`）X1+X2 交叉构建为纯 Wayland ELF64 x86-64（`17c26867...`，0 X11 `NEEDED`，`max_glibc=2.39`）。
  - Aunix `session 240` 纯 COSMIC Wayland 实测：`tamper_negative`（`rc=1`，`elf_sha256 mismatch` 零启动）、`absent_rqhost_notes`（`rc=1`，`5050ms` 失败关闭）、`counter`（`independent` + `rq` 首帧 `HostLost` EOF `4ms` `app_rc=0`）、`notes`（`independent` 初始化 `NOTES_DATA_DIR/inbox.db` + `rq` 首帧含 18x18 位图缓存 `HostLost` EOF `7ms` `app_rc=0`）、`readonly_sha_unchanged=true`、`zero_lingering=true`。
- **已知债务记录**：`examples/ui/015-notes` 较 `auto-os/apps/auto-notes` 陈旧分叉；防陈旧守卫启用后暴露其 `rust-ui` 代码生成存在 45 处编译错误（如 `candidates_visible` 返回型不匹配、`tag_contains`/`tag_trim` 缺失、`self.label`/`self.placeholder` 借用移动）。真实 AutoOS 应用 `auto-os/apps/auto-notes` 已完全打通，示例仓 `015-notes` 待后续同步或代码生成修复。

## 7. Linux rust-ui 原生侧车（UI-280，PLAN-1445 SD-03 增补）

`emit-aunix-a2r-app emit --emitter rust-ui` 读取 pac.at 的 rust_sidecar。
模块源须为工程下的普通文件，拒绝绝对路径、上级回退、缺失文件和路径中的符号链接。
模块源码纳入 source_manifest 与 source_sha256。生成器先写主程序和 Cargo.toml，
再注入侧车模块与依赖。构建记录的 a2r_lib_rs_sha256 对应注入后的 src/main.rs。

相对 Cargo 路径依赖相对于生成 crate 解析。生成目录应满足应用声明的依赖布局。

**随包附加动态库身份绑定（PLAN-1445 SD-03）**：
- `a2r_linux_pkg` 的 `finalize` / `verify` / `launch-dev` 将包内 `lib/*.so` 的 `{path, arch, abi, sha256}` 记入 `package-manifest.json` 的 `native_libs` 并纳入外部 `ReleaseIdentity`，同时在生成工程编译期注入 `.rodata` 常量 `AUTO_LINUX_NATIVE_LIBS`（默认空表，零影响无侧车包）。
- 制包态启动（`launch-dev` 与直接执行二进制）在任何 `dlopen` 与 PTY 产生前校验实际加载的侧车 `.so` 摘要同时匹配清单与 `.rodata` 钉，且拒绝 `AUTOTERM_ENGINE_DLL` 等覆盖变量绕过；任一替换、缺失、错版、错清单或连带伪造组合均以 `rc=1` 失败关闭。
- 无侧车包（空 `native_libs`）、Config（`EngineService` 仅在 `<exe>/../package-manifest.json` 存在时强制校验）及既有 Windows 路径完全兼容。Spark ARM64 开发包仍为未签名目标（`spark-arm64-dev-unsigned`），本绑定仅保证版本一致性。C05 消费条件见 [AutoTerm 入口规范](../../../../auto-term/docs/specs/app-unified-entry.md)。
