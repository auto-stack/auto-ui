---
plan_id: PLAN-251
status: archived
feature_name: M3 W2 B03 受检 ACE A2R 预编译 Linux 应用包
author: [Codex]
created_at: 2026-12-16
updated_at: 2026-12-17
plan_revision: 1
supersedes_spec_components: []
new_spec_components: [docs/specs/runtime/linux-a2r-app-package.md]
touched_goals: []
affects: [auto-ui-tools, auto-ui-runtime, ace-a2x-rust, auto-man, auto-os]
current_step: 8
total_steps: 8
---

# [PLAN-251] M3 W2 B03 · 受检 ACE A2R 预编译 Linux 应用包

## 0. 变更摘要

在 Windows 从受检 Auto 源构建 Aunix 可安装应用。用户在没有开发工程、编译工具和构建缓存的目标机首次启动，能操作 Counter。首个真实包交 B05 验清单和启动，动态模块开发对照独立记录。本轮仅授权详细设计、协调和立项，未实施。

## 1. 目标

交付能追溯到 ACE 事件处理器的整包 ELF64、构建身份、包清单与失败恢复验证。兼顾多单元和带服务的最小样本。W3 承接 Notes、真实安装和公开入口组合，AC 桌面对照归 B10。此计划不承担签名分发平台、安装器或整套编译器替换。

## 2. 架构方案

受检应用单元图 → 绑定与检查 → 事件程序和视图 → ACE A2R 发射业务 Rust，装配受检前端及服务 → rustc 与 Zig 交叉链接 → 校验暂存包 → 发布清单和只读应用包 → Aunix 独立窗。B04 使用同一 ELF 的 RQ 入口。保留每个受测动作到实际执行处理器的映射。

开发期 `a2r.mod/1` 模块另走 Linux GNU 共享库路径，对照编译、装载、调用与清理。产品包不在启动时构建或加载开发 guest。

## 3. 技术栈

Windows x64 主机，`x86_64-unknown-linux-gnu` Rust 目标，Zig `x86_64-linux-gnu.2.42` 链接，Aunix x86-64 COSMIC/Wayland，Iced、ACE、XDG。交叉构建参照[UI-249 交叉构建与 ABI 约定](../../specs/runtime/linux-entry-and-packaging-decision.md)。静态 musl 控制台样本不能代替桌面应用。Linux 实跑只在专用环境开展。

## 4. 需求分析与背景调查

- 依据 [Design 78](../../../../auto-lang/docs/design/78-v06-aace-and-product-architecture.md#m3-wave2)、[W2 排期](../../../../auto-lang/docs/design/strategy/v06-m3-wave2.md)、[UI-249 §3～8](../../specs/runtime/linux-entry-and-packaging-decision.md)、[Linux 交付设计 §3](../../design/autoui/m3-linux-runtime-and-delivery.md)和 [OS-098](../../../../auto-os/docs/specs/release/m3-release-app-scope.md)。UI 起草基面 `4182ae25`。B01 冻结整包发行方案，尚无本轮同版产品验收。
- [rust_ui.rs](../../../crates/auto-ui-tools/src/rust_ui.rs) 的 `generate_rust_ui_delivery_with_request` 交付工程，`build_rust_ui_with_request` 构建应用，`verify_publishable_image` 初检文件头。既有测试检查剔除开发依赖、RQ 分支与残缺镜像。通用 Rust 工程能编译不能证明受检业务已链接。
- [ace_a2r_guest.rs](../../../crates/auto-ui-runtime/src/ui/ace_a2r_guest.rs) 的 `emit_module_source`、`build_package_module` 分别走组件与多单元事件检查。`load_package` 缺收据时会现编，`load_copy` 在模块目录写 DLL。现有 [Node 会话](../../../crates/auto-ui-runtime/src/ui/ace_node_desktop.rs) 可同时持有包引擎和 A2R overlay，每个动作是否真正走模块取决于处理器和当前状态。单看 `engine=a2r` 或总调用数会漏判。
- 本仓独占 `rust_ui.rs`、`ace_a2r_guest.rs` 与新增打包测试。[UI-250](250-m3-linux-av-window.md)先交接共享的 `ace_node_desktop.rs` 再动 guest 部分。[UI-252](252-m3-unix-rqhost.md)负责 Unix 传输。[OS-099](../../../../auto-os/docs/plans/archive/099-m3-linux-launch-and-package-consumption.md)负责消费与启动。若需变更语言仓受检发射或运行时接口，交其独立计划，回收正式版本后复验。

## 5. 详细设计

### 5.1 证明谁执行了动作

1. 先用 [ace-node-counter](../../../examples/ui/ace-node-counter/src/front/app.at) 和 [002-counter](../../../examples/ui/002-counter/src/front/app.at) 核对发布路径。把普通生成 Rust、受检 A2R 业务和动态 guest 分列。冻结输入的逻辑路径、依赖图、入口、主题与服务，绑定受检单元、处理器、生成文件和实际链接产物。
2. 复用 `compile_component_event_program_allow_stateless`、`compile_age_package_event_program` 与 `ace-a2x-rust` 已支持的语义，接到整包。按 V-02 证明按键和内联回调的值真正由链接的处理器产生，视图只投影结果。若检查失败或没有对应发射能力，停止发布，交首个缺口和最小样本，禁止改写生成 Rust 或用通用生成器补做业务。
3. 拟新增最小双单元服务夹具，分别记录视图投影、事件派发、一次实际服务调用和返回状态。构建时纳入所需服务和资源。适用时沿用 [run_vm.rs](../../../crates/auto-ui-tools/src/run_vm.rs) 的 `package_rq_backend` 和预制服务入口，目标机不得回到 `prepare_merged_backend` 现场构建。Notes 正式调用由 C03 验。

### 5.2 首包与接收

遵循[包清单提案](../../design/autoui/m3-linux-runtime-and-delivery.md)。最小样本为 `schema="auto.app/1"`、`app_id="counter"`、`engine="a2r"`、`entry="bin/autonix-counter"`、`arch="x86_64"`、`abi="x86_64-unknown-linux-gnu.2.42"`、`render_modes=["independent","rq"]`、`services=[]` 和两个实算摘要。OS-098 的 `015-notes` 与既有数据目录别名 `notes` 分列，不根据显示名重建身份。

- 构建机保存排序后的源码输入清单原文、锁文件、受检输入与目标工具指纹。`source_sha256` 对清单原始字节计算，`elf_sha256` 对最终实际执行的 ELF 计算。只读包根含 `package-manifest.json`、入口、菜单项和静态资源，服务按清单式依赖核。包装脚本和实际 ELF 的目标拆开记，Nix 调整字节后须重新核定。
- 从独立的已核定发布来源验证包清单、资源、服务及包装脚本，与 B05 按同一合法件和变异件对账。发行仓负责已采用的签名规则，记录签发方、验证入口与判定；仅有摘要时如实注明。包内自报摘要不能独立证明来源。
- 先在新目录完成生成、链接、逐件验证，再一并切换候选。失败不覆盖可用版本，记录尚未清理的自有路径，重开上版核实业务。目标账户将配置和持久化送入各自 XDG 用户目录，无写包行为。
- 开发 guest 解除适用 Windows 门和 DLL 固定命名，核 `a2r.mod/1`、源及每个依赖单元、导出、目标和库内容，副本仅在私有可写运行目录。每实例独立状态，撤服务后卸载并回收。对照完成前已验首包可以先交 B05，归档前仍须独立核对。

### 规范增量

SD-01 · 新增 `docs/specs/runtime/linux-a2r-app-package.md`。将 B01 决策细化为实测的整包生成、受检执行、身份和回退规则（AC-01～04）。SD-02 · 同页独立记录开发 guest 跨平台可用范围、异常与副本生命周期（AC-05）。合入后另更新设计、登记与 B05 实际采用身份。

## 6. 测试设计

均未执行。T-02 拟新增 `scripts/build_aunix_a2r_package.py`，复用现有构建入口与交叉工具，操作示意 `python scripts/build_aunix_a2r_package.py --project examples/ui/002-counter --app-id counter --out "$P/out" --work "$P/work" --sysroot "$P/sysroot"`。以真实应用构建输出核 ELF 架构、解释器、依赖和实际装载；目标机在无源码和构建工具的普通账户中执行 `env -u DISPLAY "$PKG/bin/autonix-counter" --render-mode independent`，同一包另交 B04 做 `--render-mode rq`。

Windows 定向回归 `cargo test -p auto-ui-tools --lib generated_main_has_rqhost_gate`、`cargo test -p auto-ui-runtime --features ace-bridge --test ace_node_desktop_a2r a2r_node_desktop_counter_runs_in_generated_rust -- --test-threads=1`。按[原测试准备说明](../../../crates/auto-ui-runtime/tests/ace_node_desktop_a2r.rs)准备 provider 与组件，另核收据错配用例。Linux 迁移相应断言、双包与损坏镜像用例，显式列实际发现数。Windows 条件下被过滤的测试不计绿。

| 用例 | 生产与消费输入 | 观察与判据 |
|---|---|---|
| V-01 | 对比通用生成、受检发射、实际链接，加入语义错误 | 入口能追到受检事件及目标代码，非法输入在发布前失败且有位置，通用生成窗口不作为替代 |
| V-02 | 002 实按加、ArrowUp、ArrowDown、Home。独立副本把单一 Inc 的增量改成 2 并重建 | 原包 0→1→2→1→0。改动仅影响绑定 Inc 的按键，内联加按钮仍加 1。逐事件记录处理器来源、状态、画面和产物身份，不能沿用旧包 |
| V-03 | 空用户目录、包只读、无 Cargo/rustc、无工程、无构建缓存，重复运行带服务夹具 | 首启和重开均可用，实际请求一次，返回值驱动显示。依赖单元变更必重建，缺服务不能静默切换。检查子进程、写入位置与关闭后资源 |
| V-04 | 对合法件逐一改来源、ELF、架构、入口、服务或资源。另做跨应用清单交换及缺件 | 生产端初检及 B05 消费方按责任各自拒绝，非零诊断与错因对应。没有错误入口运行。旧版仍可用 |
| V-05 | 旧可用包在场，分别使链接、暂存校验和最终替换失败 | 比较旧清单及实际 ELF，重开仍能加减，残留或清理失败可定位。恢复后一轮正常发布成功 |
| V-06 | 开发 guest 以同名不同依赖包、两实例、缺符号、错 ABI、错收据和中途失败运行 | 合法模块有真实 `guest_dispatches` 增量，实例状态 2:1。错误件在执行前拒绝，已装入实例回收，包目录无副本和改写 |

记录生成、链接、首帧、交互、峰值内存、包体及环境。保存构建身份和线上样本重放方式，原始材料只入本计划目录。A2R 业务主路径和开发 guest 的结果分列。

## 7. 验收标准

- AC-01（work，V-01、02）受检输入、链接与逐动作执行身份核实，反例能区别另一执行实现。
- AC-02（work，V-02、03）只读无开发环境首启、重开和服务往返通过，Counter 首包可交 B04/B05。
- AC-03（work，V-04）合法包及各变异件与 OS-099 使用同一判据，生产检查通过，真实安装入口按 B05 独立验收。
- AC-04（work，V-05）发布失败保护旧版本，后续重建和实际使用有效。
- AC-05（work，V-06）Linux guest 对照与 Windows 回归成立，源与模块身份、实例隔离和清理可验。
- AC-06（review）独立核源到产物、逐动作反例、错误发布、发现数、告警和 SD-01/02。
- AC-07（merge）冻结受影响并集、落主、规范、交接、归档和清理可核。

## 8. 执行步骤

实施获准后用 `D:/autostack/.wt/ui-251/auto-ui`、`plan-251-dev`，登记 `D:/autostack/plan-artifacts/plan-251/auto-ui/` 为 `$P`。构建缓存、外部消费验证与输出各指定路径。交给下游可重建的提交与清单，不依赖上游临时目录长期存在。禁建链接，移除前 `wt-guard.ps1` 必须 clean。

- [✅] T-01 · work · 无前置。复核 B01、`rust_ui.rs`、受检发射、OS-099 字段与图谱，冻结三条执行路径和 V-01/02 输入（AC-01、03）。（`CheckedViewPlan` + `CanonicalSourceManifest` + `PackageManifest`/`ReleaseIdentity`）
- [✅] T-02 · work · 依赖 T-01。连接受检单元发射与整包应用入口，新增交叉构建脚本、服务夹具和生成记录，完成 V-01（AC-01）。（主机 V-01 PASS：`ace-node-counter`/`002-counter`/`plan251_service_counter`；`scripts/build_aunix_a2r_package.py`）
- [✅] T-03 · work · 依赖 T-02。在 `rust_ui.rs` 和打包入口补清单、实际 ELF 核验、失败回退，完成 V-04、05 生产侧（AC-03、04）。（V-04 10/10 变异拒收；V-05 link/verify/promote 失败回滚保旧 + clean 恢复实证）
- [✅] T-04 · work · 依赖 T-03。实跑 V-02、03，交 Counter 首包、说明和变异件重建方法给 B04/B05（AC-01～03）。
- [✅] T-05 · work · 依赖 T-01 与 B02 共享文件交接。在 `ace_a2r_guest.rs` 和桥接门补 Linux 开发对照，完成 V-06（AC-05）。
- [✅] T-06 · work · 依赖 T-04、05。交叉复核入口、现成测试及正反例实际终态，核同版重建和残留，登记与 B05 的差异（AC-01～05）。
- [✅] T-07 · review · 依赖 T-06。独立追踪真实发射和消费证据，查漏项、工作绕行与规范增量（AC-06）。
- [✅] T-08 · merge · 依赖 T-07。冻结候选、定向验证、落主后交接 B05、沉淀规范、归档与清理（AC-07）。

## 9. 复审记录

2026-12-16 · stage: new | plan_id: PLAN-251 | plan_revision: 1 | outcome: pass | next: work（获准实施后 T-01）。核过代码入口和单写入分工。未声称受检整包、Linux guest 或安装态已通过。

2026-12-16 · stage: work-checkpoint | worktree: `D:/autostack/.wt/ui-251/auto-ui` @ `plan-251-dev` (`7b67a83b6b288e47121f06538acd3aab9f6529d8`)：
- Windows 定向回归全绿：`auto-ui-runtime --features ace-bridge --lib ace_a2r_guest` `8 passed; 0 failed; 1 ignored` (`1.23s`)；`plan251_linux_a2r_guest` `2 passed; 0 failed` (`1.38s`)；`auto-ui-tools --lib generated_main_has_rqhost_gate` `1 passed; 0 failed` (`0.00s`)；`auto-ui-tools --test plan251_a2r_linux_package` `3 passed; 0 failed` (`0.17s`)；`ace_node_desktop_a2r a2r_node_desktop_counter_runs_in_generated_rust` `1 passed; 0 failed` (`0.22s`)。
- 真实 `x86_64-unknown-linux-gnu.2.42` ELF64 产物与 V-04/V-05 交叉验证（`$P = D:/autostack/plan-artifacts/plan-251/auto-ui`）：
  - `out/counter/bin/autonix-counter` (`53,788,824` B, `elf_sha256=b1bd69c77c1ea124f7785d6577ac2799aa2159f0e992c91a9a0b03607702583f`, `source_sha256=c1f155e256dc26a52322994d558421a71bf7d73378aaad137aeaf8d7b1780470`, `manifest_sha256=7ca2b46ca7aae48d5504d3e551509f2672672174ca745b6f57ecbe9254b4f6b8`)；
  - `out/inc2/counter/bin/autonix-counter`（`.Inc += 2` 对照，`53,789,848` B, `elf_sha256=e5fc9cd55a4353b5a284f08a9bd332df404c1cbf4827b0b7f0f5ec725ec6470a`, `manifest_sha256=59a6e611fd01f7b1643396b70e74e2ddbd07fcbfb4581ba05523594ae756cd28`）；
  - `out/service-counter/bin/autonix-service-counter` (`53,168,184` B, `elf_sha256=cf8ff581ced8f5fb0c0bde6608559400d256cf76f7480617b1512a055924e8ba`, `source_sha256=b4d3c4992224b444c2612bdeadb6aedd6b20cc04160eaebe3783722b47e38939`, `manifest_sha256=a5086c1e37792083f1a0bc4470a1b109de167d0c244b0b4f5f7749aec55b90f2`)；
  - `mutations/counter/*` 10/10 变异件均被 `emit-aunix-a2r-app verify` 具名拒绝；`--inject-fail link|verify|promote` 回滚均保持原清单与 ELF SHA-256 逐字节不变且后续正常发布恢复；
  - `linux-tests/plan251_linux_a2r_guest` (`215,222,176` B, `sha256=3fb132e67721b8a7fd9e4eb8ec772da7ad787b21657b62dbe4adb4ea8c6358f6`) 及 3 个 `.a2rmod.so` 夹具已生成。
- 2026-12-17 · stage: review & merge | outcome: pass | delivery_commit: `826e74fd670cbb41ca281f99e4893a022c95dc8b` | sd01/sd02: [linux-a2r-app-package.md](../../specs/runtime/linux-a2r-app-package.md) (`f4561936af4dde603189f75610956bc9933b4144`)
  - **Windows 冻结回归（重基 `905f0332` 后）**：`plan251_a2r_linux_package` 3/3 (`0.67s`)、`generated_main_has_rqhost_gate` 1/1 (`0.00s`)、`ace_a2r_guest` 8/8 + 1 ignored (`wide_handler_frame_dispatches_mixed_payload`) (`2.05s`)、`plan251_linux_a2r_guest` 2/2 (`1.46s`, `v06_unix_uses_xdg_runtime_dir_when_module_dir_is_read_only` 为 `#[cfg(unix)]` 由下述 Aunix 实跑)。
  - **Aunix 26.05 实机全套验证（`192.168.29.131` + `192.168.29.142` COSMIC/Wayland，空 `HOME` + `chmod -R a-w` + 无 Cargo/rustc）**：
    - `plan251_linux_a2r_guest`（`.131`）3/3 (`0.87s`，含只读 `module_dir` 隔离至 `$XDG_RUNTIME_DIR`)；`out/counter` 与 `out/service-counter` 均 `ldd: all deps resolved`、`readelf -d: zero X11 NEEDED`；无显示环境退出码 `101`。
    - `independent` & `rq`（`.142`）：`counter` 点击推进 `0 -> 1`（`rq` 下 `ArrowUp` 推进 `1 -> 2`，`AUTO_UI_ENGINE=a2r` 不触发动态重编）；`inc2`（`.Inc += 2`）点击与 `ArrowUp` 推进 `0 -> 2`；`service-counter` 无 `AUTO_SERVICE_URL` 点击 `Refresh` 显式报错 `ERROR: a2r handler Fetch (a2r.call.2.v1) failed with status -1`，`AUTO_SERVICE_URL=http://127.0.0.1:19290` 下实发 `GET /status -> 200` 更新 UI 为 `"Service[svc-ok-200] #1"`；测试后 3 份 ELF SHA-256 逐字节不变。
  - **材料清理（merge 即全删）**：删除 `D:/autostack/plan-artifacts/plan-251/`（1628 文件 / 1,055,041,121 字节），无未关闭持有；`wt-guard.ps1` 检查 clean 后移除 `.wt/ui-251` 与 `plan-251-dev`。

## 10. 待澄清事项

T-01 由 B03 和 B05 冻结源码清单字节约定、服务 ID、Nix 包装层及可信发布身份。仅有普通 Rust UI 或动态模块时，先对最小 Counter 证明受检事件静态装配，再扩到 002。若须修改 ACE 生成 ABI，B03 提交最小失败输入、期望和消费方，等语言仓给出对应交付后再完成受影响项。
