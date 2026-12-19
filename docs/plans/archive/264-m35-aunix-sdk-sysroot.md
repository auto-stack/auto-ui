---
plan_id: PLAN-264
status: archived
feature_name: M3.5 X2 · Aunix SDK、目标库与 sysroot 版本化
author: [Codex]
created_at: 2026-12-18
updated_at: 2026-12-19
plan_revision: 1
supersedes_spec_components: []
new_spec_components: []
touched_goals: []
affects: [auto-ui-tools, auto-ui-runtime]
current_step: 7
total_steps: 7
---

# [PLAN-264] M3.5 X2 · Aunix SDK、目标库与 sysroot 版本化

## 0. 变更摘要

把散落在旧计划目录里的 OpenSSL 头库整理为有版本、可离线复核和可重建的目标 SDK。Spark 在交叉链接前验证，Aunix 核实际装载。首份 SDK 与 X1 工具探针并行准备。

## 1. 目标

让同一份目标依赖可被 UI-265 单包和 UI-266 批量构建使用。首次制备列来源，第二次断开远程取件仍能验，任何错代、错架构、缺件或变更在构建接收前被识别。不要引入对开发机固定路径或已归档暂存区的依赖。

## 2. 架构方案

把来源采集、目录导入、离线校验与链接验证拆开。Aunix 输出可核对的系统代际和匹配的开发、运行文件，Spark 只读使用已验副本。Zig 负责基础 GNU 目标，SDK 只补需显式链接的目标库。保持原脚本调用者的参数与诊断可辨认，逐步换用统一校验。

## 3. 技术栈

Python 3 标准库、Nix 已采用的系统配置及包输出、OpenSSL、X1 目标包装、readelf 和 SHA-256。 [执行指南](../../../auto-lang/docs/guides/m35-spark-execution.md#cross)给出两机交接与命令约定。所有拟增入口在完成对应任务前保持未执行。

## 4. 需求分析与背景调查

依据 [v0.6 总路线](../../../auto-lang/docs/roadmap-v0.6.md#v06-m35)、[Design 83](../../../auto-lang/docs/design/83-spark-native-linux-and-arm64.md#cross)、[X2 排期](../../../auto-lang/docs/design/strategy/v06-m35-delivery-roadmap.md#x2)、[UI 设计](../design/autoui/m3-linux-runtime-and-delivery.md#m35-cross)和[发行入口](../specs/runtime/linux-entry-and-packaging-decision.md)、[UI-153 §11](../specs/runtime/rq-fidelity-contract.md)与[X1](../../../auto-lang/docs/plans/1386-m35-spark-cross-toolchain.md)。规划基面 auto-ui `58e9dc58` 和 auto-lang `a335a06856`，采用时重新核对。

读 `scripts/prepare_autoui_linux.py` 的 `ensure_openssl_sysroot`。现状按 ssl.h、两个无版本库和元数据是否存在命中缓存，开发头从 store 通配首项取，运行库来自当前系统 nix-ld。多代包并存会取错。对照 `scripts/build_aunix_a2r_package.py` 的 `cross_env`，两边都依赖 include 与 lib。不要假定旧缓存仍存在或仍与目标一致。

**接手条件**　可独立核来源和导入器。1379 交机器后在 Spark 复验，X1 交首份工具接口后合验真实链接。先独占原准备脚本中 SDK 取用部分，交清后由 UI-266 接管其余工具层。UI-265 只消费公开模块。 按[共享文件分工](../../../auto-lang/docs/design/strategy/v06-m35-delivery-roadmap.md#writers)交接。用户已批准规划，实施分派后仅改 auto-ui 本案范围。外仓依赖按实际采用提交只读核对，需改动时交责任仓。

## 5. 详细设计

### 5.1 确认头库来源

1. 记录目标 `uname -m`、系统版本与 `readlink -f /run/current-system`。由 Aunix 负责人给出当前采用的 Nix 配置、锁和 OpenSSL 实际运行输出。先解出 `/run/current-system/sw/share/nix-ld/lib/` 下 ssl 和 crypto 的来源，再从该版本的包输出或同一锁定求值确认 dev。核版本、配置、多输出关联与需要的架构相关头文件。禁止以排序、名称相似或第一份文件冒充同源。
2. 确认需要的头和库可在本项目范围使用。仅收集批准的目标材料和来源元数据。首版拟定 `source.json` 列目标、代际、锁摘要、包版本、dev/lib 输出及对应关系、实际路径与文件摘要。来源无法证明时保留待核缺口，联系人为 Aunix 构建负责人。优先离线交付，不默认联系脚本内置主机。
3. 记录当前依赖图中哪些包实际使用目标 OpenSSL。没有引用的应用不强制添加链接。其它 C 库、.pc 或额外生成头按首个真实缺口纳入同样清单，禁止将整个 Nix store 或宿主 /usr 复制成 SDK。

### 5.2 导入和校验

拟增 `scripts/aunix_sdk.py`。`import --source DIR --out DIR` 只读核提供的来源及正文，在新目录生成 `include/openssl/`、`lib/libssl.so.3`、`lib/libcrypto.so.3` 与同内容的 .so 链接名副本。收齐必要的生成头。实际 SONAME 有变更时先回报兼容问题。导入时解析并校验批准的来源边界，输出使用普通文件。拒绝越界、重名、大小写折叠冲突和目录链接。

- `sysroot-manifest.json` 用[共同格式](../../../auto-lang/docs/guides/m35-spark-execution.md#cross)，对每个材料按规范相对路径排序保存长度、SHA-256 与来源。记录 dev/lib、架构、SONAME、NEEDED 与符号需求。清单不哈希自己，最终清单摘要由批准的来源记录独立保存。移机后不用原绝对路径寻址。
- `verify --sysroot DIR --sdk-sha256 HEX` 按独立预期先验清单，再重验目录集合、所有内容、两份链接名、头库版本关系与 ELF。代际另按本轮预定目标记录比对。仅更新清单无法批准被换过的文件。新导入或缓存失效均不得删除旧可用目录。缓存按目标、来源、清单及模式版本分开。
- 在 `ensure_openssl_sysroot` 保留旧入口兼容层，区分原 Windows 受控取件与新离线模式。后者无有效输入直接失败并说明重建步骤，不自动 SSH、不静默复用 plan-153。旧元数据不足时提示重新核验，不把它升格为新格式。X4 接手前发布实际函数名、参数与错误码。

### 5.3 证明实际链接

使用 X1 验过的 cc 编译使用 `openssl/ssl.h` 的极小 C 程序。调用 `TLS_method`、`SSL_CTX_new`、`SSL_CTX_free` 和 `OpenSSL_version_num`，无网络连接。输出编译与运行版本和上下文创建结果。显式 include、lib，核依赖文件、实际链接跟踪、两个 SONAME 与实际解析来源。为 Cargo 消费者输出按目标限定的 OpenSSL 目录，若需 pkg-config，限定目标 LIBDIR 和实际前缀并验证解析结果。不可全局允许交叉搜索或混入宿主库。

Aunix 按正常目标装载环境运行。核解析出的 store 路径、版本及结果与来源记录一致。不能临时加入开发机库搜索路径来消除缺件。另做错误开关或缺库的独立反例。

**下游交接**　交 UI-265、266 可重建来源、清单格式、独立摘要校验、链接样例与失败分类。先交已验离线格式，后补 Aunix 装载签收。正式消费者按所采用来源重建自己的副本。 合入后同步[联合排期](../../../auto-lang/docs/design/strategy/v06-m35-delivery-roadmap.md#x2)的状态、提交和归档入口，跨仓引用交语言路线负责人同步。

### 规范增量

下列是拟沉淀内容。review 核实交付范围后才填写前置元数据。仅补实测而未改变合同的部分记原因，不用规划结果替代当前事实。

| delta_id | add/modify/retire | target | before/after | rationale | acceptance IDs |
|---|---|---|---|---|---|
| SD-01 | modify | `docs/specs/runtime/linux-entry-and-packaging-decision.md` | 临时 sysroot → 有来源和代际的离线目标依赖 | 明确新旧入口及可重建范围 | AC-01、AC-02 |
| SD-02 | modify | `docs/specs/runtime/rq-fidelity-contract.md` | 既有发行准备 → 增加版本校验与装载核查 | 维持 Wayland 与实际目标 ABI | AC-02、AC-03 |

## 6. 测试设计

**全部待执行。** work 逐项给出正反控和原始结果，review 独立核对，merge 验冻结输入与实际影响并集。所有计量都注明平台、准备、发现、运行和清理范围。

| ID | 输入与路径 | 预期及能识别的错误 | 验收 |
|---|---|---|---|
| V-01 | 同一 Aunix 代际的 dev 与 lib，另混入其它代际 dev | 来源一致方可导入。版本号相同但来源不符仍拒绝 | AC-01 |
| V-02 | 全新目录导入和移机复验，取件端不可用 | 路径无绑定，断开采集仍可验。缺 SDK 不发起 SSH 或隐式下载 | AC-01 |
| V-03 | 分别改非 ssl.h 的头、无版本 .so 和清单，另造错 ELF | 指出路径和拒绝原因。清单与库同改也不通过原独立摘要 | AC-02 |
| V-04 | 缺生成头、路径越界、同名冲突与旧缓存 | 导入拒绝，旧良品摘要不变。陈旧元数据不能免检 | AC-02 |
| V-05 | X1 和 SDK 真实交叉链接，另给错误宿主搜索目录 | 实际取目标头库，目标 ELF 含预期符号依赖，无 ARM 路径污染，错件被拦截 | AC-03 |
| V-06 | Aunix 使用当前代际装载并运行，变更批准代际后重验 | 上下文建立且版本匹配。目标代际改变须重新核来源与兼容性，不能沿用旧收据 | AC-03 |

### 操作顺序

在获准的 Spark 原生 Bash 会话、本案专树根目录，先按[指南 §1](../../../auto-lang/docs/guides/m35-spark-execution.md)设置已登记的 `M35_SCOPE`、`PLAN_NO=264` 与新一轮 `RUN_ID`，执行初始化段定义 `P` 和 `run_m35`。先从 Aunix 独立核对来源记录，SDK_SOURCE 是已登记的离线输入根。SDK_SHA256 取自核准的独立记录。首次生成时先由接收者核来源及预期，再单独执行 verify。以下新增命令在 T-02～04 实现。

```bash
run_m35 tests python3 -B -m unittest discover -s scripts -p 'test_aunix_sdk.py' -v
run_m35 import python3 -B scripts/aunix_sdk.py import --source "$SDK_SOURCE" --out "$P/sdk"
run_m35 digest sha256sum "$P/sdk/sysroot-manifest.json"
run_m35 verify python3 -B scripts/aunix_sdk.py verify --sysroot "$P/sdk" --sdk-sha256 "$SDK_SHA256"
run_m35 ssl readelf -hW -dW --version-info "$P/sdk/lib/libssl.so.3"
run_m35 crypto readelf -hW -dW --version-info "$P/sdk/lib/libcrypto.so.3"
run_m35 probe python3 -B scripts/aunix_sdk.py probe --sysroot "$P/sdk" --sdk-sha256 "$SDK_SHA256" --toolchain "$TC" --out "$P/link"
```

在 Aunix 另起已登记轮次核实际收件。对已核来源的探针检查依赖解析，运行 `run_m35 openssl "$PAYLOAD/bin/openssl-probe"` 并核 stdout、stderr 和退出。若 UI 打包尚未接入，直接用模块专测证明目标环境增量，再由 X3 重验消费。

专测须有真实发现数和逐项断言。对旧脚本兼容层只在隔离副本模拟取件和失败，复核 `--help`、旧参数和原始诊断，已有 Windows 参考按同版比对。

按 UI 本仓受影响用例复验，图形交互独占窗口。 Windows 只验自身与获准交叉制备，不在 Windows 或 WSL 执行 Linux 用例。

## 7. 验收标准

| ID | owner_stage | 通过条件 |
|---|---|---|
| AC-01 | work | V-01、V-02 交可追溯、可重建、可搬迁的离线 SDK 和来源对应记录。 |
| AC-02 | work | V-03、V-04 全部拒绝，缓存按内容验，旧可用目录与旧调用入口保留。 |
| AC-03 | work | V-05、V-06 证明实际链接与实际装载来源，X3/X4 能复用同一校验。 |
| AC-04 | review | 复查非主头文件、两套库名、代际、错误 ELF 和清单重写负控。核无隐式取件与仓外固定缓存。 |
| AC-05 | merge | 冻结版本重放导入、校验、链接与消费，确认 UI-266 已接管脚本并向 X3 提供重建方法，落实旧材料去向。 |

## 8. 执行步骤

一案一树，预定 `plan-264-dev`。分组参考 `D:/autostack/.wt/ui-264/auto-ui` 或宿主已关联的本案专树，Spark 采用经核实的对应原生检出。已有实施树不重复创建。主检出维护本文件。登记 `D:/autostack/plan-artifacts/plan-264/` 与远端实际路径，区分仓名，沿用下列任务 ID。

- [x] T-01 · work · 核两份脚本与 Aunix 提供的输出对应关系，拟定 source 和 manifest 实例。准备 V-01，向 X3/X4 固定字段。
- [x] T-02 · work · 接 T-01。实现离线导入、相对目录和来源校验，跨目录重放 V-01、V-02，核 AC-01。
- [x] T-03 · work · 接 T-02。加入独立摘要、文件集合、路径与 ELF 拒绝测试，接原 SDK 取用，核 V-03、V-04 和 AC-02，交共享脚本的冻结提交与写入权。若复审退回先协调写入者。
- [x] T-04 · work · 接 T-03 和 X1 工具。实现 probe，核真实头路径、链接映射和污染反控，完成 V-05。
- [x] T-05 · work · 接 T-04。Aunix 装载，跑 V-06 和实际消费者读取，核 AC-03，记录换代更新与恢复方法。
- [x] T-06 · review · 接 T-01～T-05。独立复核 AC-01、AC-02、AC-03、AC-04、从输入到真实消费者的证据、反控、平台排除、警告与遗漏。失败退回对应工作项，记录复审提交和 SD 结论。
- [x] T-07 · merge · 接 T-06。按 AC-05 验冻结并集、核合入身份及下游接收，沉淀规范、修归档链接、对账材料和受保护工作树，按本仓守卫与批量台账办理。

## 9. 复审记录

2026-12-18 · stage: new · PLAN-264 r1 · outcome: pass · next: work（先做来源核查，X1 未交付时继续离线反控）。已核对计划结构、任务和验收对应关系、跨仓引用与 Bash 示例语法。未连接 Spark，未执行产品测试。按[指南 §4](../../../auto-lang/docs/guides/m35-spark-execution.md)记录后续任务和未验项。

2026-12-18 · stage: work (T-01～T-03 offline importer/verifier/compat) · host: DGX Spark (`aarch64-unknown-linux-gnu`) · branch: `plan-264-dev` @ `c888d49a0a4eb4a556d259db2be0875a68e63638` · worktree: `/home/zpm/github/.wt/ui-264/auto-ui` · scope: `/home/zpm/github/plan-artifacts/plan-264/264-r01/` · status: blocked on real Aunix SDK source & X1 live link (T-01..T-05 remain open, AC-01..AC-03 unchecked):
- Delivered in `plan-264-dev`:
  1. `scripts/aunix_sdk.py` (`import`, `verify`, `probe`, `target_env` / `sdk_env`): validates `source.json` generation & `derivation_id` matching between `dev_output` and `lib_output`, rejects symlinks / traversal / case-folding collisions / missing headers (`ssl.h`, `opensslv.h`, `configuration.h`) / wrong ELF arch / unexpected `DT_SONAME`, performs atomic staging preserving any pre-existing working `out_dir`, writes sorted `sysroot-manifest.json` without self-hash, verifies against independent `--sdk-sha256` before any execution, and rejects host `/usr/include` or `aarch64` header contamination in `probe_sdk_link`.
  2. `scripts/prepare_autoui_linux.py`: added offline verification compat layer in `ensure_openssl_sysroot(...)` plus `--sdk-sha256` / `--offline-sdk` CLI flags; offline mode never invokes `ssh`/`scp` and rejects legacy `plan-153` metadata without `schema_version == 1`, while preserving Windows 2-arg legacy callers.
  3. `scripts/test_aunix_sdk.py`: offline unit & V-01..V-04 negative-control suite using synthetic ELF64 `ET_DYN` shared libraries parseable by GNU `readelf`.
- Verified (after final edit on `c888d49a`):
  - `python3 -B -m unittest discover -s scripts -p 'test_aunix_sdk.py' -v`: **14/14 PASS** (`0.053s`, 0 skipped, 0 failed; covers V-01 generation/derivation mismatch, `readelf -hW -dW` x86-64 + `SONAME libssl.so.3` check, V-02 relocated verify after source removal & mocked zero-SSH `ensure_openssl_sysroot`, V-03 tampered `evp.h` / unversioned `libssl.so` / joint manifest rewrite / `EM_AARCH64` ELF / wrong `SONAME`, V-04 missing `configuration.h` & traversal/symlink/case-collision preserving old valid `out_dir` & legacy `plan-153` rejection, host `/usr/include` guard, and `target_env` `os.environ` isolation).
  - `python3 -B scripts/prepare_autoui_linux.py --help`: exit `0` (`--sdk-sha256`, `--offline-sdk`, `--sysroot` present).
  - Synthetic CLI roundtrip (`aunix_sdk.py import` -> `sha256sum` -> `aunix_sdk.py verify` -> `readelf -hW -dW`): exit `0` (`manifest_sha256=af2f2103512d9485e5fab04ffd30176731e8f5af91f85ce6e3f83e59445996c5`, `system_generation=aunix-gen-2411-42`).
- **Exact external blockers preventing T-01..T-05 completion** (zero fabricated OpenSSL binaries):
  1. Real Aunix OpenSSL `source.json` + dev/lib bundle (Aunix SSH `192.168.29.131:22` timed out).
  2. Real Spark ARM64 `zig` + Rust `x86_64-unknown-linux-gnu` target (`PLAN-1386`) needed for live V-05 link probe and V-06 Aunix load.
- **Next unblock actions**: Supply approved Aunix OpenSSL bundle (`--source`), run `aunix_sdk.py import` + `verify` against real Aunix files, and run `aunix_sdk.py probe` (V-05) once `PLAN-1386` has ARM64 `zig` + `x86_64-unknown-linux-gnu`.

2026-12-19 · stage: work (T-01～T-05 / V-01～V-06 / AC-01～AC-03 **PASS** with real Aunix OpenSSL 3.6.5 SDK) · host: DGX Spark (`aarch64`, `zig 0.17.1`, `plan-1386-dev@605efd4a2`) → Aunix (`visus`, `Linux x86_64`, `glibc 2.42`, C tunnel) · branch: `plan-264-dev` @ `0a133619d0db7d1d3dc8490969c70f69618ba7d1` (previous: `7e90c0b0`) · Spark scope: `/home/zpm/github/plan-artifacts/plan-264/264-r02/` · Aunix scope: `~/plan-artifacts/plan-264/auto-ui/r02-*/` · outcome: **AC-01 / AC-02 / AC-03 PASS** (T-06 review & T-07 merge remain open):
- **Real Aunix OpenSSL 3.6.5 provenance**（经 `nix-store -q --outputs` 与 `openssl.pc` 双重核对同源）：
  - `system_generation`: `/nix/store/rig5byqhf47sgywip89qxqxb13adjyc5-nixos-system-nixos-26.05.19800101.dirty`
  - `nix_lock_sha256` (`/etc/nixos/flake.lock`): `9ee8fa51e5e8ccbee56177339e9c2934f9383dd2cb848e108f3d930d1b3af675`
  - `derivation_id`: `/nix/store/hd73dkpv6dx8qyq3yl4jv8iyi9955vr8-openssl-3.6.5.drv`
  - `dev_output`: `/nix/store/7l09089ahshxjx4js3zswqk6azhx6ccq-openssl-3.6.5-dev`（142 headers under `include/openssl/`）
  - `lib_output`: `/nix/store/kysvfcf8d8v26rr32xfqji8ri2lczlqk-openssl-3.6.5`（`libssl.so.3` / `libcrypto.so.3`，`/run/current-system/sw/share/nix-ld/lib/` 实指目标）
  - 导出 `source-aunix/`：144 业务文件 + `source.json` = 145 普通文件，**0 symlink**。
- **Code update in `0a133619` (`scripts/aunix_sdk.py`)**：`probe_sdk_link` 输出编译期与运行期双版本（`compile_ver` / `runtime_ver`），追加 `-MD -MF` 头文件污染门禁（拒 `/usr/include` 与 `aarch64-linux-gnu`，同时不误报 Zig 安装目录名 `zig-aarch64-linux-0.17.1`），并因 Zig 0.17.1 不支持 `-Wl,-t` 改用 `-v` 捕获并校验 `ld.lld` 对 `<sdk>/lib/libssl.so` 与 `<sdk>/lib/libcrypto.so` 的显式链接；新增 CLI `--extra-include-dir`。`test_aunix_sdk.py`：**14/14 PASS**（`0.049s`）。
- **V-01～V-04 真实包验证（Spark 离线）**：
  - `V-01` 正控 `import`：PASS，`files_count=146`（含两个 `.so` 副本），`SDK_SHA256=74e009a9c3706063eb2a8019dc790bff1d19ee3b550b00eff5aad092d81b832a`。
  - `V-01` 真实同版本异 derivation 反控（替换为 Aunix 上另一 3.6.5 dev `/nix/store/yn3q72z4mvpvh60giyahjczv3gn4xvar-openssl-3.6.5-dev` / `pplsyfbxh5vlg384bd2h8khxjjiyhsky-openssl-3.6.5.drv`）：`rc=2`，`[provenance] dev_output and lib_output come from different derivations`，零输出目录。
  - `V-02` 搬迁复验 `sdk-reloc/`：`aunix_sdk.py verify` PASS；`prepare_autoui_linux.ensure_openssl_sysroot(..., offline=True, sdk_sha256=..., expected_generation=...)` PASS（零 SSH，`openssl_version=3.6.5`, `146` files）。
  - `readelf`：`libssl.so.3` 与 `libcrypto.so.3` 均为 ELF64 `ET_DYN` `x86_64`，`SONAME` 精确匹配，`NEEDED` 为 `libdl.so.2` / `libpthread.so.0` / `libc.so.6`（`libssl.so.3` 另含 `libcrypto.so.3`）。
  - `V-03` 篡改 `include/openssl/evp.h`：`rc=2`、`[file_digest]` 拒绝。
  - `V-06` 代际变更反控（`--expected-generation .../nixos-system-other`）：`rc=2`、`[generation]` 拒绝。
- **V-05 Spark 交叉链接探针（X1 `a605934d...` + X2 `74e009a9...`）**：
  - 正控：`probe_sha256=6f76329826843c3c9c5b77526cfd29a8909b94e0665cc1da66d94d72cfaf7f6b`，`arch=x86_64`，`NEEDED=['libssl.so.3', 'libcrypto.so.3', 'libc.so.6', 'ld-linux-x86-64.so.2']`，`max_glibc=2.36`；depfile 共 `68` 个 OpenSSL 头文件全部位于 `264-r02/sdk/include/openssl/`；`ld.lld` 追踪含 `-l:.../264-r02/sdk/lib/libssl.so -l:.../264-r02/sdk/lib/libcrypto.so`。
  - 污染反控（`--extra-include-dir /usr/include`）：`rc=2`、`[host_contamination]` 拒绝。
- **V-06 Aunix 默认环境装载与运行（无 `LD_LIBRARY_PATH` 覆盖）**：
  - `rsync` → `sha256sum -c` → `mv -T incoming accepted` → `timeout 30 ./accepted/probe`：`rc=0`，stderr 为空，stdout = **`compile_ver=0x30600050 runtime_ver=0x30600050 ctx=1`**。
  - `LD_DEBUG=libs`（因 NixOS `nix-ld` 由 `NIX_LD_LIBRARY_PATH=/run/current-system/sw/share/nix-ld/lib` 解析，普通 `ldd` 不读该变量）确认运行期实际装载 `/run/current-system/sw/share/nix-ld/lib/libssl.so.3` 与 `libcrypto.so.3`，二者 `readlink -f` 均指向 `/nix/store/kysvfcf8d8v26rr32xfqji8ri2lczlqk-openssl-3.6.5/lib/`。
- **材料留存**：保留 `264-r02/sdk` 与 `264-r02/link` 供 `T-06` 复审及下游 X3/X4（`UI-265`、`UI-266`）消费。

2026-12-19 · stage: review & merge (T-06 / T-07 **PASS**, archived) · merged SHA: `2e78d054d6ce4daf42bbaab02346ee377e628f09` (`--no-ff` from `plan-264-dev@0a133619d0db7d1d3dc8490969c70f69618ba7d1`):
- **T-06 独立复审（AC-01～AC-04）**：
  - `git diff --stat $(git merge-base master plan-264-dev)..plan-264-dev` 仅含 `scripts/aunix_sdk.py`、`scripts/prepare_autoui_linux.py`、`scripts/test_aunix_sdk.py`（`1352` 新增 / `2` 删除）；`.wt/ui-264` 0 symlink，4 个兄弟仓 worktree 均为 clean。
  - `test_aunix_sdk.py`：**14/14 PASS**（`0.049s`）；`prepare_autoui_linux.py --help` 确认 `--sysroot`、`--sdk-sha256`、`--offline-sdk`。
- **T-07 冻结重放、规范沉淀与清理（AC-05）**：
  - 合入后 `auto-ui` `master@2e78d054` 复跑 `test_aunix_sdk.py`：**14/14 PASS**（`0.050s`）。
  - 使用已合入的 `auto-lang` `master` `scripts/aunix_cross.py` 在临时目录 `/tmp/verify-264-frozen` 完成全新 `configure` → `aunix_sdk.py import` → `verify` → `probe` 冻结重放：**PASS**（`fingerprint=a605934d470ff7bd857a610c0b740f395f6de2e5f99a6e43b0cab7587f53c6c8`，`manifest_sha256=74e009a9c3706063eb2a8019dc790bff1d19ee3b550b00eff5aad092d81b832a`，`146` files，`probe_sha256=7d1fee2172b84fface287f08d45030771b171259d25ec8e93ecbfd868d878584`，`NEEDED=['libssl.so.3', 'libcrypto.so.3', 'libc.so.6', 'ld-linux-x86-64.so.2']`，`max_glibc=2.36`，显式 `-l:<sdk>/lib/lib{ssl,crypto}.so`）；`/tmp/verify-264-frozen` 已随退出销毁。
  - 规范沉淀：`SD-01` → [linux-entry-and-packaging-decision.md](../../specs/runtime/linux-entry-and-packaging-decision.md)；`SD-02` → [rq-fidelity-contract.md](../../specs/runtime/rq-fidelity-contract.md)。
  - 清理记录：已移除 `/home/zpm/github/.wt/ui-264/`（主工作树 + 4 个 clean detached 兄弟仓，0 symlink）、删除分支 `plan-264-dev`、清理 Spark `/home/zpm/github/plan-artifacts/plan-264/` 与 Aunix `~/plan-artifacts/plan-264/`。`prepare_autoui_linux.py` SDK 取用接口写入权已释放给 `UI-266`。

## 10. 待澄清事项

匹配开发输出和允许的材料交付位置由当前 Aunix 代际决定。若没有可证明同源的 dev 输出，交 Aunix 构建负责人补齐，先保留导入器与负控，不能以近似版本签收。
