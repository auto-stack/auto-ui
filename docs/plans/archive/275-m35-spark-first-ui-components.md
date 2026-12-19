---
plan_id: PLAN-275
status: archived
feature_name: M3.5 D5 · 普通 UI 组件的 Spark 主开发流程
author: [Codex]
created_at: 2026-12-19
updated_at: 2026-12-19
plan_revision: 1
supersedes_spec_components: []
new_spec_components: []
touched_goals: []
affects: [auto-ui-runtime, auto-ui-tools]
current_step: 6
total_steps: 7
---

# [PLAN-275] M3.5 D5 · 普通 UI 组件的 Spark 主开发流程

## 0. 变更摘要

**交付状态**　r1 已合入 auto-ui master 并归档，AC-01～05 均通过。[开发操作表](../../guides/counter-iteration.md) · [复审](../../reviews/plan-275.md) · [交付与 D7 交接](../../reports/plan-275.md)。T-07 的分机清理以 §9 末尾为准。

**主开发机　DGX Spark · Linux ARM64。** 无头部分即可开始，真实 X11 接 UI-263、AV 接 UI-272、A2R 接 UI-271。Windows 负责同源组件和平台行为，Aunix 核 x86-64 Wayland。与三条在途线共享样本，保留原树和验收归属。

## 1. 目标

从零散平台冒烟推进到一次可重复的组件迭代。使用同一份 Auto 源模拟开发者修改主题和状态交互，核重建、真实点击、错误阻断、恢复和跨平台结果。交付下一位组件开发者可以独立执行的说明和命名回归。

## 2. 架构方案

复用 002-counter 已有业务，新增同一应用内的主题、明暗和计数状态交叉检查。在隔离副本上做极小可逆改动，按 AV 和 A2R 真实入口消费。Windows 同源核业务与控件，Aunix 使用原发行目标。已有 S2 接入、生成工程、独立 RQHost、安装包制作由原计划负责。

## 3. 技术栈

Auto 源与主题、auto-ui-runtime、auto-ui-tools、Iced、受检 AV、真实 A2R 生成工程、X11、Windows 原生窗口、Aunix Wayland。测试按 UI 仓入口执行。无需启动整套 AutoGraphics。

## 4. 需求分析与背景调查

依据 [D 路线](../../../../auto-lang/docs/design/strategy/v06-m35-delivery-roadmap.md#d5)、[主机判定](../../../../auto-lang/docs/design/83-spark-native-linux-and-arm64.md#spark-first)、[执行指南](../../../../auto-lang/docs/guides/m35-spark-execution.md#d-work)及[UI 规范](../../specs/README.md)。规划基面为 auto-ui `8510fee7`、auto-lang `8a3944214c`，开工先核主检出最新计划、实际采用提交及依赖，不能把规划时版本当执行结果。

读 [UI 设计 §8](../../design/autoui/m3-linux-runtime-and-delivery.md#spark-first-ui)、[组件和状态](../../specs/runtime/component-and-store-instances.md)、[Linux 入口](../../specs/runtime/linux-entry-and-packaging-decision.md)和 [目标工程](../../../examples/ui/002-counter/src/front/app.at)。[UI-263](263-m35-spark-x11-and-wayland-profiles.md) 已归档，复用已核的特性隔离、X11 交互与 Aunix Wayland 配置。[UI-272](272-m35-spark-av-window-and-rqhost.md) 已交付 AV 窗口与独立宿主，[UI-271](271-m35-spark-a2r-native-package.md) 管 ARM64 生成物和启动器。

现有 App 用内联 +、-、Reset 改 count，ArrowUp/ArrowDown/Home 走绑定，UseAuto、UseSolarized、ToggleMode 改主题及模式。用这两条真实消息路径做交叉验收。Rust ui_counter、浏览器预览、仅解析或截图不证明受检应用业务执行。

用户批准 D 路线和本批立项。分派执行后只写 auto-ui 的本案文件。主检出维护计划，其他仓只读。

## 5. 详细设计

### 5.1 选版与试件

1. 记录 `examples/ui/002-counter/` 的 pac.at、front/app.at 的实际相对位置、主题依赖、工具、语言仓、运行库、锁和启动配置。复用原包，不改共享原件或其他案产物。在本案材料根建原始 A、变体 B、恢复 A 三轮，各有独立预期与结果。先核真正的配置开关和工具路径。
2. 拟在 `crates/auto-ui-runtime/tests/plan275_component_iteration.rs` 编写命名集成测试。查 Cargo 自动发现及 feature，必要时显式登记。调用现有组件模型、消息处理和实际渲染事实，不手写一份等价计数器自证。先核 `crates/auto-ui-runtime/src/ui/iced/p022_stack_click_tests.rs` 和 `crates/auto-ui-runtime/tests/plan250_linux_av_window.rs` 中可复用的输入及观察方式。需要新的观察点时沿用既有测试接口，不能给产品加按计划号返回成功的分支。
3. 变体只在独立源码副本把内联 + 的增量改为 2，保留 ArrowUp 的 Inc 增量 1。按语法位置核改动只命中一次，禁止全局替换两处代码。记录重建和实际消费的源码及生成物身份，不能复用 A 的打包目录代替 B。恢复 A 后哈希应回原值。

### 5.2 可判定的操作序列

| 动作 | 原始 / 恢复 A | 变体 B | 必须保持的状态 |
|---|---|---|---|
| 启动、点 +、按 ArrowUp | 0 → 1 → 2 | 0 → 2 → 3 | 初始 Auto / light，计数标签同步 |
| 点 Solarized、切换明暗 | 2 | 3 | 先 Solarized / light 再 dark；计数不重置，检查真实绑定和至少一个可见样式变化 |
| 按 ArrowDown，再点 Reset | 1 → 0 | 2 → 0 | 主题和明暗保持，核焦点、命中与新标签 |
| 点 Auto，再切换明暗，关闭重开 | Auto / light，0 | Auto / light，0 | 不受旧实例影响，无错误残留或宿主泄漏 |

先把 B 与旧 A 预期配对，必须捕获第一次 + 的差异，再核正确 B。用同一组消息和显示条件比较 AV 与新生成 A2R。先验独立窗口，RQ 复用 S2b/c 已核入口并核受影响事件。对照变更后的控件或主题属性、业务输出和实际可见结果，不能仅比较 PNG 哈希。改动渲染协议或宿主选择时补对应两模式回归。

### 5.3 分机、恢复与交付

- Spark：锁定 X11 真桌面，记录程序和宿主 PID、协议、渲染设备、缩放、后端、产物与有效事件。先验 AV，再以同源 A2R 重建。锁屏或无焦点仅作无头验证；不主动改登录会话，不用虚拟桌面替代实际输入。
- Windows：同版验证 A/B/A 的控件事件和有代表性的缩放场景，记录字体、DPI 和结果，按受影响的系统接口追加 Windows 原生验证。D6 首版只服务语言组，UI 由本仓负责人按 D0 独立回签。
- Aunix：通过已验的 [C 通道](../../../../auto-lang/docs/guides/m35-spark-execution.md#dev-tunnel) 交已核的 x86-64 开发验证候选，按原 Wayland 测试流程验证本次变更的业务动作。原包制备可用之前已验路径或 [UI-265](265-m35-spark-counter-cross-package.md) 交付。错架构在执行前拒绝。确认真实会话、关闭和恢复，禁止以 SSH 返回 0 签发 GUI 通过。不得把 X11 开发版混入发行。
- 输出原始交互序列、变体最小差异、各端命令与实际执行者、重建成本、平台差异和上个已验入口。S2d 的完整组合、双实例、失联恢复与 S2e 的 Notes 验收仍归原路线。

### 规范增量

默认只补开发流程与测试，无产品 SD。把已验入口与平台限制同步到 `docs/design/autoui/m3-linux-runtime-and-delivery.md` §8 和计划索引。若实际改变组件或状态约定，先按用户确认的范围补 SD-01 指向 `docs/specs/runtime/component-and-store-instances.md` 并复审，不能直接改写行为。

设计与排期单列维护。实测后由本案负责人回填 [D 线](../../../../auto-lang/docs/design/strategy/v06-m35-delivery-roadmap.md#d5) 的状态、采用入口、版本和限制。正式采用或归档时再改链接，不能代签上游或其他平台。

## 6. 测试设计

**执行进度见 §8～9。** 下表的预期来自既有合同或独立样本。拟增脚本在实现前不可用。留存首次失败、修复及重放，不以选中、零发现、未执行或条件排除代替通过。

| ID | 输入或操作 | 可核预期与反控 | 验收 |
|---|---|---|---|
| V-01 | 原件与依赖 | 源、主题、两端工具及采用版本可追，未修改共享应用。错误架构被拒 | AC-01 |
| V-02 | 无头 A/B/A | 按 §5.2 逐事件核值与主题，B 配 A 预期可判红，恢复后原件和业务一致 | AC-01 |
| V-03 | Spark AV | 真实 X11 输入、业务值和布局变化可核。无显示失败留档，恢复可重开 | AC-02 |
| V-04 | Spark A2R | Rust 工程确由变体重新生成，真实 ARM64 程序与 AV 行为对齐，重开与清理正常 | AC-02 |
| V-05 | Windows 同源 | 同版键盘与鼠标、代表性缩放、显示与状态检查；错版本记录被拒 | AC-03 |
| V-06 | Aunix Wayland | x86-64 候选、纯 Wayland 真实操作、关闭重开，混入错误架构不执行 | AC-03 |
| V-07 | 可复用交接 | 第二位执行者从清单定位程序、预期和失效条件，能在失败后恢复原版本 | AC-03 |

### 执行与复核

在 Spark 原生 Bash 的本案专树执行，建议组内 `.wt/ui-275/auto-ui`。按[指南 §1](../../../../auto-lang/docs/guides/m35-spark-execution.md)登记材料根，设置 `PLAN_NO=275`、`M35_SCOPE` 和新 `RUN_ID`，初始化 `$P` 及 `run_m35`。Windows 对照在该机同一候选的干净验证树执行，材料归本计划对应仓，不能在 Windows 运行 Linux 或 WSL 用例。

先核源码与入口。前两条只核当前条件，不保证已获得桌面。

```bash
rg -n 'UseSolarized|ToggleMode|ArrowUp|onclick' examples/ui/002-counter/src/front/app.at
rg -n 'linux-x11|ace-bridge|ace-vue' crates/auto-ui-runtime/Cargo.toml crates/auto-ui-tools/Cargo.toml
cargo test --locked -p auto-ui-runtime --lib p022_stack_click_tests -- --test-threads=1
```

确认实际特性已采用且新测试已注册后：

```bash
cargo tree --locked -p auto-ui-tools --features linux-x11 -e features
cargo test --locked -p auto-ui-runtime --features ace-bridge,linux-x11 --test plan275_component_iteration -- --list
cargo test --locked -p auto-ui-runtime --features ace-bridge,linux-x11 --test plan275_component_iteration -- --test-threads=1 --nocapture
```

从 UI-272 §6 取受检启动和独立宿主命令，从 UI-271 §6 取发射、目标构建、校验与启动命令，写明实际采用版本后分别在本案目录运行。目标身份按 `readelf -hW -lW`、进程及包清单核实。Windows 不传 linux-x11，Aunix 按 `scripts/aunix_wayland_suite.py` 原有目标要求运行。真实窗口串行，明确区分 CPU 测试与事件验证。

记录实际命令、完整提交、源码和配置摘要、宿主与目标、实跑键、发现与执行数、首次红、跳过、用时、清理和退出。重负载、批量测试及真实桌面互斥，优先复用同身份已验结果。固定组如有内部 check 或条件过滤，逐层核对。禁止为节省时间降低原样本、需求或预期。

## 7. 验收标准

| ID | 责任 | 通过条件 |
|---|---|---|
| AC-01 | work | V-01、02 能从同一业务源区分内联处理和消息绑定，并证明恢复。 |
| AC-02 | work | V-03、04 两种真实 Spark 入口完成同源开发改动验证。 |
| AC-03 | work | V-05～07 有具名 Windows、Aunix 结果和可用开发/回退说明。 |
| AC-04 | review | 独立从输入追踪到业务和可见结果，排除预览、旧包、错协议和空测试。 |
| AC-05 | merge | 按受影响 UI 测试与实际产品入口核冻结版本，保留 S2/X 与系统部署原义务。 |

## 8. 执行步骤

预定 `plan-275-dev`，一案一实施树，复用已有获准树。禁止目录链接。另一端只验冻结候选。任务系统如有沿用以下 ID，逐项记录执行人、采用提交和证据。实施、独立复审、合入依次交接。

- [x] T-01 · work · 复核 UI-263/272/271 的采用修订、当前工程和可用窗口，建立试件身份（V-01，AC-01）。
- [x] T-02 · work · 接 T-01。先完成无头输入、主题断言、A/B/A 与旧预期反控（V-02，AC-01）。
- [x] T-03 · work · 接 T-02、UI-263 和 UI-272 的已验入口。在 Spark 核 X11 真窗业务与回收（V-03，AC-02）。
- [x] T-04 · work · 接 T-02、UI-271。重建 A2R 变体并与 T-03 实际行为核对（V-04，AC-02）。
- [x] T-05 · work · 接 T-02 后先排 Windows 和 Aunix。接 T-03、04 汇总差异和复验命令，交 D7（V-05～07，AC-03）。
- [x] T-06 · review · 接 T-01～05。独立按 AC-01～04 对实际差异、原始输出和反控复审，检查漏项、跨机身份、格式、告警与规范影响。缺项退回对应任务，§9 记录 reviewer 和冻结提交。
- [ ] T-07 · merge · 接 T-06。按 AC-05 核最终并集、回退与采用入口，沉淀已核规范，修归档链接。对账各机材料、仅保留具名未决项，按仓守卫清理工作树与分支。

## 9. 复审记录

2026-12-19 · stage: new · PLAN-275 r1 · outcome: pass · next: work（T-01）。依据用户批准的 Spark First 分工及本案 §4～8 立项。仅完成静态规划核查。产品实测、跨机交接和独立复审均待执行。

2026-12-19 · stage: work · r1 · Codex 按用户 /goal 接手，专树 `~/.codex/worktrees/ui-275/auto-ui`，`plan-275-dev` 基于 `89b8491e93b688b7c28d21c3434a90499ca89ed0`。只读组内 auto-lang `2a482ac0232924811eaaf6a190bafbf2e69fc23a`，auto-down `48cd962fbd4ada8bdc9411ceaf1e5cdd125aace9`，auto-web `10db13179af1f1cf35ba9f5ca7d05bd9e37082f0`。主检出只记本计划，材料根 `~/autostack/plan-artifacts/plan-275/auto-ui/` 含 owner.json、专用 target、275-r01。首轮 cargo tree 因缺 auto-web 退出 101，补齐只读树后 locked/offline 正常。Spark DGX GB10 AArch64 原生 X11 已解锁，Aunix 经 C 可达。Windows 待 UI 负责人同版回签。UI-263/272/271/265 均已归档，采用节点分别为 b9f8c730、1200e7b7、6370e495、21421864。

### 2026-12-19 · work · V-01～02 与交接决定

- **V-01** · Spark 实机 NVIDIA_DGX_Spark，GB10，Ubuntu 24.04.3，Rust 1.100.1 aarch64-unknown-linux-gnu，UI Cargo.lock `af65e4d8f71a549c0afe112db88eb345ac0b3ea06702ff13a69a6b58ccec5f14`，语言锁 `f5eecabe5c8764389f3123f00075d90bfb179ea9ad05818eb841aaf3ba2024c1`。AutoMan 主检出 `80527ac43d8e6c0eb3b99cf9860edc4cb01862f2`，采用已有 ARM64 debug/auto，文件 SHA-256 `df4e2319c9b8957924dde527f405de2cab18e02b82db719576b5d1043af9064e`，以实际文件和子进程绑定，未重编 AutoMan。开发工具 `cargo build --locked --offline -p auto-ui-tools --features linux-x11 --bin auto-ui-tool --bin emit-aunix-a2r-app`，含 ace-vue、ace-bridge，冷准备 87.94s。首包 A 的默认 x86 验证器拒绝 `unsupported arch aarch64`，rc 1，无启动。错版 40 个 0 在生成试件前拒绝，rc 1（0.02s）。
- **试件** · `scripts/stage_counter_iteration.py` 从 Git 取原始字节，保留 `pac.at`（4eb18e85…）、`../../../packages/themes`（0.2.0，清单 d691c961…，themes.at 329c2d56…），唯一变化是 `src/front/app.at:36` 内联 + 的 1→2，.Inc 不变。A/B/恢复的 app.at 摘要 02a29bf0… / fd9f837e… / 02a29bf0…，完整源码清单 `c1f155e256dc26a52322994d558421a71bf7d73378aaad137aeaf8d7b1780470` / `d61bd849f4b9e3b4cdd640e4b0141e6664c47185b1d277b78fcacfd93cd0b425` / 同 A，生成 a2r_biz/src/lib.rs 为 `3d8dd2bca09dedd1e45eb642a33d738a945d25c989d2959a8dc4c6fe8e01b678` / `9e48de4f706fb22895826e2bb2c509de6b74f7ea490a34fdbd96396498d99af1` / 同 A。除生成注释外仅第 1292 行 a2x_add 操作数有别。
- **V-02** · §6 的 p022_stack_click_tests 5/5（过滤 1050，准备 53.09s，运行 1.64s，整命令 54.83s）。新集成用例首轮发现 1（含编译 42.70s），执行 1 失败（测试 0.34s，整命令 0.66s），模型 Auto/light，根绘制却是 #090e1a。现有单组件路径未把 design 投影给绘制，A2R 在注册目录前同步首次选择且缺少语义画布。按既有 [主题发布合同](../../specs/ui/theme-scope-and-publication.md) 补现有绑定落地，组件和 Store 约定不变。修复后第一版模拟器 1/1（准备和发现 21.17s，执行 5.663820075s，整命令 5.98s）。终版已改为同一 HeadlessSurface 的实际命中与键盘事件，见下。
- **跨机决定** · 用户要求独立复审前通过 Git 交冻结候选，Windows 原生验证后只提交脱敏回签。Windows 不跑 Linux 或 WSL，不使用 D6 语言组，回签前 AC-03、T-05～07 保留。X1 工具指纹 a605934d…；C 已核授权 x86_64 来宾、glibc 2.42、COSMIC Wayland 会话与同源 OpenSSL 3.6.5，来宾登记 `~/plan-artifacts/plan-275/auto-ui`。UI-265 历史 SDK 摘要 2a03c101… 被拒 rc 2，按 UI-264 冻结代际与独立摘要 `74e009a9c3706063eb2a8019dc790bff1d19ee3b550b00eff5aad092d81b832a` 复验 rc 0。17:20 C 通道断开，未以 SSH 或制备成功签发业务通过。

### 2026-12-19 · work · Spark 冻结候选与对端接手

**负责人 Codex，T-01～04 已核，T-05 分端待收，复审未开始。** 复现命令、有效条件及回退见交接分支的 `docs/guides/counter-iteration.md`。执行树和依赖见上。按用户决定推送 `plan-275-dev`，Windows 负责人核交接的完整 Git 提交并只追加本计划 §9 回签。候选采用的 UI 工具 SHA-256 为 `cba64c0c5a49a3fff2d4feb3063a21328fefdb474351be2710ba44e384973651`，maker 为 `1a995c785d94af9c5706c8c62b8623e014cc71c73bbc933cdf4c4f26628ccc6d`。产品验证后仅做 theme_policy.rs 声明换行与试件清单格式、文档收尾。对端须本地重建。保留最终冻结验证给 T-07。

**V-02**　终版同一 HeadlessSurface 按实际文字落点点击、真实键事件经焦点判定，核单次派发、显示状态、绘制文本、根画布 RGB、旧预期及会话关闭。§6 新目标 `inline_increment_and_shortcut_keep_theme_and_restore`，1 发现、1 执行、0 排除。test profile 含发现准备 20.59s，执行 1.178510613s（含清理），执行整命令 1.56s。B 的第一步对照旧值 1 检出 2，键盘保持 +1。错误主题输入沿官方校验器和既有 family/mode 原子发布路径处理。只接入单文件根的字段选择和明暗条件，不改 Store、路由、宿主选择或渲染协议。

**V-03、04 真窗**　Spark GNOME 原生 X11 9776，3840×2560，192 DPI，2×，只在 Active=yes、LockedHint=no 和目标 PID 获焦时操作。独立窗映射 libX11、Vulkan / NVIDIA GB10，RQHost 按现有默认 tiny-skia 软件光栅，窗口属于独立宿主，末窗退出。按操作表 §2 用 libXtst 键鼠，xwd 只取自有客户区。独立窗 960×1360，AV 的 + 在 (588,150)，生成窗在 (355,145)，行距和水平位置有差异。窗口标题和焦点按实际归属跟踪。AV 读取 single_file 入口 completed、engine=av、dispatch_log、ui_apply_text、空 errors。A2R 读 AUTO_A2R_TRACE 的八个 handler、源码与 Rust 摘要及 texts。每帧核画布色与标签。按动作顺序计数 A/恢复为 0,1,2,2,2,1,0,0,0，B 为 0,2,3,3,3,2,0,0,0。空白背景依次 ffffff、fdf6e3、002b36、09090b、ffffff。重开全部为 Auto/light/0，无派发，进程已回收。RQ 只验 B 全序列及重开，S2d/e 仍独立负责。

| 实机手动集成 | 业务 PID / 重开 PID | 执行墙钟秒，分别含启动与关闭 |
|---|---|---|
| AV A、B、恢复 | 2318304 / 2318973，2320344 / 2323378，2324735 / 2327886 | 7.62 / 2.94，8.26 / 2.62，8.05 / 2.43 |
| AV B RQ | 2328257 / 2329567，宿主 2328194 / 2329524 | 11.00 / 4.71 |
| A2R A、B、恢复 | 2333420 / 2333635，2333847 / 2334086，2334176 / 2334688 | 9.22 / 3.94，9.23 / 3.99，9.22 / 4.00 |
| A2R B RQ | 2335617 / 2341211，宿主 2335302 / 2340986 | 12.47 / 6.35 |

**首败与恢复**　无显示环境两条独立入口均拒绝，子进程 101，外层 1，诊断未设置显示端点。会话中途锁屏，等待用户解锁后重开。首轮观察器误以为 AV 子进程共用父 PGID，改以 ACE 入口 PID 核窗，原探针工作进程经路径确认后收回。首批点击释放后过早移出，只登记 Inc/Dec，改为按下、释放各同步并等待 85ms 后收到完整 8 次。A2R RQ 首次在第 6 事件后指针/焦点检查失败，重放完整序列成功。重开有两次失焦，改为首帧稳定后再次核宿主与焦点，复验初值和退出。运行器身份交叉检查起初误要求 RQ 也映射 NVIDIA，核 rqhost.rs 的显式默认后分开判断。窗口记录摘要 `4abfeff428c080418865cf9391d603beb29dca03865fb563ffa00ad79868eb6d`。这些为实机操作与回收耗时，日常新增测试为上方 1 个 Rust 用例。

**包身份与成本**　初次 ARM64 release 准备 130.32s。修复后 debug 工具 23.44s，ARM64 三次发射后分别 locked release 编译 28.82 / 9.28 / 9.02s，逐件 finalize、verify rc 0。用 UI-265 的 build_a2r_package 传同一 host_tool、X1、X2 与独立工作目录，纯 Wayland x86-64 三包制备 110.066 / 12.261 / 12.311s，整命令 134.67s。六份生成锁仅新增 a2r_biz、autonix-counter，核 readelf、Cargo JSON、包清单及外部 release，交叉核验 0.29s。两架构 B 均不同，restored 与 A 的 ELF 相同。

| 架构 | A / restored ELF SHA-256 | B ELF SHA-256 |
|---|---|---|
| AArch64 | `fd6ddb2cb6e244ff6aeded154b606933ce2200541b318093aaff8186ad4047d2` | `7ac9718f08b013f65e0b8180c848b03231cd197381fc0f3cf47f31c3b6841c25` |
| x86-64 | `28c7de2bc25926610c65754221b30ab61dfacf16ba1a45324de5619c72633875` | `c1fd27a1cdf3aea23b1e2d3cde16b18efe16d6d3ea8f7b1cba2fab064fca225e` |

**V-05～07**　Windows 请求 UI-275-win-r01，目标 x86_64-pc-windows-msvc。按操作表 §4 核单项无头用例及同源控件、键盘、焦点、正常与高 DPI，回传 Git 提交。尚无回执，NOT_RUN。Aunix 通道恢复后重新核代际，通过 C 实传验收 14/14 文件，来宾 `accepted/` 三包只读、无编译器，分别核 x86_64 ELF、解释器、ldd、nm、无 X11 直接依赖，真实 `--trace-script` 9 个状态均符合上表（含传输和检查 2.36 / 1.30 / 1.19s）。来宾重启后是 COSMIC greeter，须用户正常登录后补真窗。为启用该目标的既有验证通道，带标题的 Iced 窗口接回与无标题窗相同的可选 MCP 轮询。Spark B 另验此入口，首次首帧未就绪，等待可见快照后 8 次真实组件事件、9 帧、回收通过（1.97s），不能代签 Wayland。开发与回退说明已备。

**相关回归**　专树 `cargo test --locked --offline -p auto-ui-runtime --features ace-bridge,linux-x11 --lib -- native_theme_carrier::tests theme_policy::tests single_file_counter_exposes_and_dispatches_bind_shortcuts tick_wrap_focus_tests p022_stack_click_tests --test-threads=1` 19/19，过滤 1497，准备 49.95s，运行 1.90s，整命令 51.94s。tools 的 plan251_a2r_linux_package 与 plan271_spark_a2r_package 使用 linux-x11 串行 3/3 + 4/4，准备 12.24s，运行 0.30 + 0.33s，整命令 12.97s。cargo check 两工具通过，36.84s。发现与清理未独立计时。构建保留存量告警，runtime lib 从 285 到 284，tools lib 27，未见新增。专树测试准备前查全机占用，探针与其他计划错开，记录的资源等待 12、44、6、4、28s，桌面操作期间另案曾自行启动编译，未用作独占性能证据。收尾声明换行后重放新测试 1/1（准备和发现 18.72s，执行 1.156086578s，整命令 1.53s），cargo check 3.26s 通过。无全量或压力门。原始证据在本案材料根，T-07 对账后释放。

### 2026-12-19 · Windows 原生回签 · UI-275-win-r01

执行者 Codex（Windows），交 W3 · UI-278 复用。冻结候选 `eda3559ac4ec6426122796f54602c1a2eac90b21`，即本回签的直接父提交。Windows 11 Pro 10.0.26300，Rust 1.98.0，`x86_64-pc-windows-msvc`，PowerShell 7，Python 3.14.2。按[操作表 §4](../../guides/counter-iteration.md)在独立验证组 `.wt/ui-275/` 以 LF 检出，五仓均为干净的 detached HEAD。未启用 linux-x11，未跑 Linux、WSL 或全量回归。

| 同级仓 | 采用提交 |
|---|---|
| auto-lang | `2a482ac0232924811eaaf6a190bafbf2e69fc23a` |
| auto-down | `48cd962fbd4ada8bdc9411ceaf1e5cdd125aace9` |
| auto-web | `10db13179af1f1cf35ba9f5ca7d05bd9e37082f0` |
| auto-man | `80527ac43d8e6c0eb3b99cf9860edc4cb01862f2` |

| 输入或工具 | SHA-256 |
|---|---|
| auto-ui Cargo.lock | `af65e4d8f71a549c0afe112db88eb345ac0b3ea06702ff13a69a6b58ccec5f14` |
| auto-lang Cargo.lock | `f5eecabe5c8764389f3123f00075d90bfb179ea9ad05818eb841aaf3ba2024c1` |
| auto-man Cargo.lock | `4bc373caa1cb443e25037e56f5954d307a4cfa6b227c32ccd8e0656747d36d16` |
| samples/inputs.json | `d2f3dd6a680c27e731c53d392d3df95a99d5a49a9b61910b1a886952791f4833` |
| debug/auto-ui-tool.exe | `5c931f2af55352056f21525e1ddde767568e9e8f67faee8df2f9bed82f479215` |
| debug/auto.exe | `3ac2c8cd22161fa16f19c4d4bb163c2e758dae2a7172247b2043fd895e8626e4` |

**身份与反控**　`stage_counter_iteration.py` 首轮 0.210s。以 `6b5ed88c60122a1ba5619888634ca9a2f54a9e3c` 作错误预期，0.126s 在写出前拒绝（rc 1，wrong revision）。换回冻结提交在空目录重建 0.236s（rc 0），清单与独立交接摘要一致。逐项核每轮 7 个文件，A 与 restored 一致。B 仅 `src/front/app.at` 的内联 + 改为加 2，保留 Inc 加 1。入口 SHA-256 为 A/restored `02a29bf0327e5d78a1a3663999520698d95d822f61af797de833f2d2bac5c038`、B `fd9f837ee09deb9766f893c43d84ecc3f52012bb5db0e2d9bdad5be6e0de33fc`。

**原生用例**　`cargo test --locked -p auto-ui-runtime --features ace-bridge --test plan275_component_iteration -- --test-threads=1 --nocapture`，`inline_increment_and_shortcut_keep_theme_and_restore` 发现 1，执行 1，通过 1，忽略和过滤均 0。test profile，离线 --no-run 191.827s，--list 1.608s，执行命令 1.646s，体内含关闭 0.88437s（≤10s），三段合计 195.080s。按指南 dev 构建 UI 工具 105.231s，同一 target 在 auto-man 执行 `cargo build --locked --offline -p auto --bin auto` 108.676s，均 rc 0，保留编译告警。初查另案 Forge 编译，准备检出期间结束，启动前复查空闲，无额外排队。

**真窗结论**　原生 168 DPI（175%）通过。另以仅传入本轮进程的 `__COMPAT_LAYER=DPIUNAWARE` 复跑，窗口报告 96 DPI（100% 逻辑比例），交互通过。唯一活动显示器为 3840×2560，系统始终 168 DPI。兼容轮次由 Windows 放大，字形略模糊。原生 100% 显示器仍为 NOT_RUN，留 W3 在相应桌面复验，不改全局 DPI。未签发 W3 整体验收或 Aunix V-06。

- 以 `auto.exe run -d <试件>/examples/ui/002-counter -r av` 逐个启动。按指南设 ace、merged、500000 帧、120000ms 和逐窗独立的 entry / evidence。核实际 exe、源码、PID、HWND 和前台焦点，逐动作定向点击文字中心或按键。窗口显示“计数器”，Iced 独立客户区物理 840×1190，NVIDIA GeForce RTX 4060 Ti，窗主进程加载 DXGI、D3D12、D3D12Core 和 NVIDIA 驱动。默认内嵌 Inter Regular/Medium/SemiBold，中文走系统回退，具体字族未单独识别。“切换明暗”四字完整，按钮无重叠、裁切或误命中。
- 两轮同一顺序为启动、+、↑、Solarized、切换明暗、↓、Reset、Auto、切换明暗。逐步核 `Counter: n` 与模型。A 和 restored 均为 `0,1,2,2,2,1,0,0,0`，B 为 `0,2,3,3,3,2,0,0,0`，B 首击以旧值 1 对照实际 2 可判错。客户区空白点 (10,10) 依次为 `ffffff ×3 → fdf6e3 → 002b36 ×3 → 09090b → ffffff`。两轮恢复版与 A 的对应标签区域逐像素一致。
- 六条完整序列各 8 次有效派发，依次为 `__age_view_lambda_2, Inc, UseSolarized, ToggleMode, Dec, __age_view_lambda_1, UseAuto, ToggleMode`，无重复。六次重开均为新 PID，Auto 浅色、0、零派发。另在 175% 补核 + 后按 Home，三次各派发一次内联 + 和一次 Reset，A / B / restored 分别为 0→1→0、0→2→0、0→1→0。
- 15 窗均核 `single_file` 从 `loader_entered` 到 `completed`、`engine=av`、空 errors、状态与 text_history。Alt+F4 关闭，rc 均为 0，每次核本轮进程无残留。`sessions[0].closed=false` 是关窗时的快照，[运行时](../../../crates/auto-ui-runtime/src/ui/ace_node_desktop.rs)先等证据线程，再执行 `close_for_shutdown` 并合并返回值。原生 A 首窗待获焦后才输入，B 重开时首次枚举尚未见窗，刷新后核新 PID 再继续。输入期间无失焦，未出现产品首败。

| 真窗现场范围 | 通过 / 执行 / 排除 | 启动至发现窗 (s) | 观察与操作 (s) | 关窗后至退出 (s) | 各次进程用时合计 (s) |
|---|---|---:|---:|---:|---:|
| 175% A/B/restored 与重开 | 6 / 6 / 0 | 8.472 | 116.521 | 0.290 | 125.283 |
| 96 DPI 兼容 A/B/restored 与重开 | 6 / 6 / 0 | 7.022 | 107.942 | 0.738 | 115.701 |
| 175% Home | 3 / 3 / 0 | 3.795 | 42.381 | 0.246 | 46.422 |

现场时间含操作间读图与等焦点，按窗口轮询观测分段，复用上述构建。原始输出仅留本机 `plan-artifacts/plan-275/auto-ui/win-r01/`。15 窗共 69 帧，54 次有效派发。按表序、A/B/restored、各自 sequence 后 reopen 或单独 home、目录内文件名排序，依次拼入相对路径（UTF-8、正斜杠）和文件 SHA-256 原始字节，汇总 SHA-256 为 `ba4d49a7fa9894deb41926f811ca832955fa2e2563536330e1acf9c8cb08c3a3`。

### 2026-12-19 · Aunix 实机与跨机收件

**V-05 / V-07**　核 `52902e765fa3b340a16369d4eaa67142e7b54567` 直接父提交为 eda3559a，仅追加本案 §9。四个依赖提交、三锁、Git 原字节清单和 A/B/A 三个入口逐一一致。Windows 现场数据按以上具名回签接收，原始 69 帧未跨机搬运。第二执行者按操作表重建试件、错提交阻断后恢复正确提交，六条主序列和重开、三条 Home 共 15 窗，6×8 + 3×2 = 54 次派发。原生 175% 和 96 DPI 兼容场景满足本案代表性缩放要求，原生 100% 显示器仍属 W3 / UI-278。

**V-06**　Codex 在 Spark 经 C 复核来宾系统代际 rig5byqh…、x86_64、glibc 2.42。会话 483 是解锁的 seat0 用户 COSMIC Wayland，套接字 wayland-1。三份已验发行目标只读包，在独立 HOME、无 Cargo/rustc、无 DISPLAY 下直启 `bin/autonix-counter --render-mode independent`。复用 aunix_wayland_suite.py 的 discover_runtime_libs、wayland_env、ELF 和禁止 X11 引用检查。核 readelf、ldd、nm、包与外部 release 摘要、libwayland-client、Mesa、wl_surface、焦点、preferred_scale 180/120、逻辑 480×602 与物理 720×903。六次按钮动作通过本窗 MCP 的真实控件路径，↑↓ 使用 wtype 走 Wayland 键盘，非物理鼠标验收。逐事件核 MCP state、可见标签、A2R handler 及双摘要、空白背景。三轮共 24 次有效派发、30 帧，计数和四个背景 RGB 与 Spark 相同，恢复版与 A 的标签区域逐像素一致。

首轮 wl02 三份业务及重开通过，但 Alt+F4 未关闭，回收为 -15，不计正常关闭。wl03 改用本案随机唯一标题匹配 COSMIC 窗口并请求 close，A/B 正常，恢复轮第 5 条 JSON 混入 wl_keyboard 调试行而读证失败。保留原始输出，只剔除插入的完整键盘调试行，再核 JSON 全部值。wl04 逐轮检查 xdg_toplevel.close、新 PID、重开 0/Auto/light、无旧派发、rc 0、零进程残留、包前后核验。A 的 PID 6512/6544，B 6589/6616，恢复 6660/6686，来宾执行含 SSH、制备校验、业务、重开及回收分别 2.62、2.72、2.66s。跨机收件复核 0.30s，wl04 证据汇总 SHA-256 为 `9b410df252604d991d3244bb11531fddfe89c6af191265114edb3b5183f1351c`。仅开发验证，未签发系统安装。

**stage: work · r1 · pass · next: review**　T-01～05、AC-01～03 已满足。冻结树 `plan-275-dev@e080cbf4784dcd37cdfe5dd153e1e2e88ae0e1c4` 保留 Windows 回签原父子链，合并主线 `a4716ca24a2f5fd88dfb4631d0a1599a6402c471`（远端 0a5a02a3）。新增上游差异限 Linux desktop entry、签名状态校验和对应测试、文档，无样本、业务发射逻辑、主题、输入或锁变化。复审核实际差异，合入前在冻结版本重验包和受影响并集。T-07 需分别核对 Spark、来宾和 Windows 清理。

### 2026-12-19 · T-06 最终复审

**stage: review · r1 · final · pass · next: merge**　Codex 在同一会话独立检查 AC-01～04，无另派审查人。复审提交基面 `a4716ca2`，冻结实现 `e080cbf4784dcd37cdfe5dd153e1e2e88ae0e1c4`，初始计划 `89b8491e`，验收表未变。[正式复审](../../reviews/plan-275.md) 单独提交 `a676480f`，已核仅文档。沿用已有主题合同，组件和 Store 语义无变化，无 SD。T-07 接 AC-05，复核合入包、报告、链接与三机清理。

### 2026-12-19 · T-07 合入和归档

**AC-05 通过。** 对 `e080cbf4` 的代码及 §9 的四个依赖，按 §6 的 locked/offline、test profile、单线程重跑下列 UI 并集。机上其他构建结束前分别等待 12s、20s，不计入各命令。发现和清理未分计之处计入整命令。

| 验证 | 发现、执行、排除 | 准备与执行 | 整命令 |
|---|---|---|---|
| plan275_component_iteration | 1 / 1 通过 / 0 | --list 含准备 22.77s，体内含关闭 1.122716073s | 执行命令 1.48s |
| runtime lib，§9 既有 5 个过滤项加 linux_package::tests | 1517 中选 20 / 20 通过 / 1497 过滤 | 27.77s + 1.78s | 29.66s |
| tools 两项 plan251_a2r_linux_package 与 plan271_spark_a2r_package | 3 + 4 / 7 通过 / 0 | 24.75s + 0.31s + 0.33s | 25.50s |
| 同特性两工具 cargo check、cargo build | rc 0、0 | dev，复用准备 | 3.79s、0.36s |

最终 maker SHA-256 为 `a87851bc4b29b5f8684412344355b9b99d395d3f4145d3ab3c1ef09301b282ad`，auto-ui-tool 为 `63640e8416cbdab88a06ba7d85984de6557b3451bb44d893306a1a34b91b034b`。按操作表 §3 的 emit、verify 分别用 spark-arm64-dev、aunix-x86_64 重新发射 A/B/restored 六份。逐件 cmp 主程序、业务源码、两份 Cargo.toml、source-manifest.txt、build-record.json 均同实测件。六个包配各自外部 release 全通过。两架构 B 各用错误目标和 A 的 release 再验，4/4 按预期 rc 1，分别报 unsupported arch 和 manifest_sha256 mismatch。上述发射和验包共 16.76s。入口、依赖和业务生成物未变，复用 §9 的三机真实交互，不重签其他计划。

**合入核对**　主检出审签 `b78e7b38` 已完整包含 Windows 段，专树只按主检出解该计划文件冲突。直接线性 rebase 重放回签遇冲突，已中止并保留原提交。用已包含当前 master 的 `747f901d` 作集成基面，rebase 确认已是最新，前后守卫、干净状态和 SHA 均核过。主检出 `git merge --ff-only plan-275-dev` 落到 `ea6b888b5210d69b81ec759bc2bf39932d0464d9`。原回签是其祖先，除 docs 外与复审树完全一致。交付时设计 §8、操作表、复审的 SHA-256 依次为 `25fa9aa57dbef479c3bd966675ec1e498ee87125ce1caf104c7825703ff8b5ee`、`a52d2c0176af038d5a0fcc6a942d67eb0f2242faa9eed4d1ecf51777d22a2af0`、`5966336867831dac0ddc73b879d2ed632f44d965a830d5c4534eb903c646604e`。设计链接随归档改址，主题与实例合同未改。更新本仓计划索引和 UI-167 引用，D5 跨仓引用交语言仓维护者，见[交付报告](../../reports/plan-275.md)。

### 2026-12-19 · T-07 分机清理

**stage: merge · r1 · archived · cleanup pending**　归档提交 `3a1eeb0d366a33b7a081772148efb151d0715dd0`。交付、复审、规范和本仓归档引用已核。核对 55 个本案相关链接和锚点。报告 SHA-256 为 `767570318e1c6d43f7cec0a894f632f8b62f10ecbc38b594d2fa9329b1c5bbc0`。T-07 仅余 Windows 清理回执，进度 6/7。

- **Spark**　确认分支已合入，依赖为原登记的三个 detached 提交。对 `~/.codex/worktrees/ui-275/{auto-ui,auto-lang,auto-down,auto-web}` 逐树核 Git 归属、干净状态、无忽略输出、Linux check-junctions.sh 和全深度链接扫描，检查进程引用、挂载与目录边界。4 树共 22,121 文件、695,160,003 字节。用 git worktree remove 逐树移除，再删空组及已合入的本地 plan-275-dev。远端同名分支保留 Windows 回签 `52902e76`。
- **材料**　对账命令与输出路径、owner、依赖、链接、占用和挂载。Spark 的 `~/autostack/plan-artifacts/plan-275/auto-ui` 含 275-r01、dev、native、cross 和登记文件，删除 42,607 文件、19,760,205,111 字节（3.475s）。Aunix 的 `~/plan-artifacts/plan-275/auto-ui` 含 source、accepted 和 owner，重算 wl04 汇总与 §9 一致，删除 452 文件、166,797,041 字节（0.017s）。两端无本案散落输出或在用引用，空父目录已移除，复查路径均不存在。在 Spark 的 `plan-artifacts/.retention/policy.json` 记录两项删除。共享工具、主检出与其他计划未清理。
- **Windows 待办**　用户确认 `.wt/ui-275/` 的五棵验证树及 `plan-artifacts/plan-275/auto-ui/win-r01/` 仍在，Spark 无 Windows 文件系统入口。Windows 执行者核对回签已保存、各树身份和状态、材料归属及占用，在 PowerShell 7 对每树执行 `pwsh -NoProfile -File D:/autostack/wt-guard.ps1 <验证树>`，仅对 clean 的本案树执行 git worktree remove。只移除本案材料和空目录，更新本机登记表，回传实际路径、删除量与复查结果。不得覆盖主检出或其他案变更。如有具名保留项，须有 owner、路径、理由和释放条件。收到后只补清理记录与 T-07 计数，保留 archived。

## 10. 待澄清事项

若特性、宿主或打包仍未交，保留首个真实缺口并交 UI-263/272/271 或 X3，先做不依赖它的验证。平台权限和交互窗口由会话负责人安排，缺窗口保留未验。使用 Windows 或 Aunix 旧路径时记录准确身份，禁止以其通过替代 Spark 入口。

### 2026-12-19 · T-05 当时的交接条件（现已满足，结果见 §9）

远端已核 `origin/plan-275-dev` = `eda3559ac4ec6426122796f54602c1a2eac90b21`，冻结后重建原件、B、恢复三目录与实测件逐字节一致（0.04s）。`inputs.json` 的独立 SHA-256 为 `d2f3dd6a680c27e731c53d392d3df95a99d5a49a9b61910b1a886952791f4833`。新 Rust 文件格式检查 0.01s，33 处链接、Bash 片段语法、Python AST 与改动行格式检查 0.35s。须从该提交收 Windows UI-275-win-r01 的 §9 回签，保持本候选不变。主检出只记账，未合产品。

Aunix 上次检查仅 COSMIC greeter，无用户 Wayland socket，`wl01A` 于启动前报 `no unlocked user Wayland session`（0.46s），零 Counter 残留。保留本案来宾 `accepted/` 和 Spark 的 `275-r01`。用户正常登录后，从本案 UI 专树设置 `M35_SCOPE="$HOME/autostack/plan-artifacts/plan-275/auto-ui"`、`export P="$M35_SCOPE/275-r01"`，重核 C、来宾身份和解锁会话，用新轮次执行 `bash "$P/wayland" wl02 A B restored`。该临时探针复用套件环境、真实窗口和控件通道；逐轮核截图、焦点、事件来源、退出和收尾后再判 V-06。证据齐全后才交独立 review。

**V-07 交接自检（2026-12-19）**　已核四个依赖仓远端 master 可取得 §9 的实际提交。用同一已核 ARM64 maker 对 AArch64 与 x86-64 的冻结 B 包分别执行 `verify --package-target <另一目标> --pkg <B> --release <B 凭据>`，均 rc 1 且报 unsupported arch（均 <0.01s）。换正确目标、B 包配原 A 凭据，两者均以 manifest_sha256 mismatch 拒绝（2.14 / 1.80s）。保持 A 凭据，改用各自 restored 包，两者均 rc 0（2.12 / 1.81s），核返回源码、ELF、架构与入口皆同原 A。共 6 项均符合预期，复用现有制备，未启动异构应用。当时尚待收件。后续 Windows 回签和 Aunix 实测均已写入 §9。
