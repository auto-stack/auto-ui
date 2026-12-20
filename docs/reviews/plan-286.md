---
plan_id: PLAN-286
verdict: PASS
review_scope: final
reviewed_commit: 561038b1
base_commit: fc1a1622
date: 2026-12-20
reviewer: UI-286 Independent Reviewer (read-only AI review subagent，独立上下文)
plan_revision: 2
---

# PLAN-286 Review · M3 B09 · Linux 图形、缩放与媒体设备

## Verdict: PASS

Bound to implementation commit `561038b1` on branch `codex/ui-286`（worktree `~/.codex/worktrees/ui-286/auto-ui`，base `fc1a1622`；3 个实施提交 `c86d96cb` / `c2c4c508` / `561038b1`）。依赖专树身份已实地核对：`auto-lang 0d6835774a1a`、`auto-web 10db13179af1`、`auto-down 48cd962fbd4a`（分离 HEAD，只读，与计划 §9 及 `frozen/rev.txt` 一致）。

**复核人身份与边界**：本复核由独立 AI reviewer agent 完成，与实施者上下文分离，未采信任何未经验证的口头结论。实际执行：全部证据文件读取、新用例两组运行、计划三条命令重放、`mpv-native` 单特性编译复核、1 格真窗重跑（tiny-skia-s1.0）。未执行：Aunix/V-04、真实 libmpv 解码、Wayland、真实指针输入、其余真窗格重跑（会话中途上锁，见 F6）、任何 `--release` 或 nextest。

## Blocking Issues

*(none)*

## Non-Blocking Findings

1. **F1 · Minor · §9 冻结运行的 mpv 拆分数字与日志不符**（违反证据准确性，不改变结论）。§9 称「mpv_engine 11 通过、4 跳过；mpv_contract 4 通过、12 跳过」。实测 `frozen/f5-new-mpv.log` 与本复核重跑均为：`mpv_engine` 共 11 例 = **7 实通过 + 4 SKIP**；`mpv_contract` 共 15 例 = **2 实通过 + 13 SKIP**（`running 15 tests`，SKIP 行 13 条）。真实解码的未覆盖面比 §9 所述更大（contract 仅 2 例实跑）。重放：`spark/r01/frozen/f5-new-mpv.log`。跟进：T-06 合并报告中更正数字（docs-only），本判定不受影响。
2. **F2 · Minor · `GlyphInstance` 文档与实测行为矛盾**。`crates/auto-ui-runtime/src/ui/desktop_protocol/message.rs:512` 声称字形 `x`/`y` 是「**物理坐标**」，而进程内产者在视口比例 1.0/2.0 下均发**逻辑坐标**（新用例断言相等，§9 开放缺口⑤已自认）。属既有文档/实现张力，被本案测试首次暴露，非本案引入。跟进：措辞对齐或按缺口⑤做设备分辨率像素级核验。
3. **F3 · Minor · 真窗探针 `backend` 是请求值而非观测值**。`examples/plan286_scale_window.rs` 的 `backend` 直接取 `ICED_BACKEND`；GPU 库证据来自 `/proc/<pid>/maps`。wgpu 各格 maps 同时含 `libvulkan_lvp/nouveau/gfxstream` 三种 ICD 垫片，载入列表不能唯一锚定 wgpu 实际选中的适配器（未记录 adapter name）；「硬件」判定依赖 `libnvidia-eglcore/libGLX_nvidia 580.82.09` 在册，方向一致但非强证。tiny-skia=软件为强证（maps 无 GPU 库 + s2.0 仅 14 重绘/4s ≈ 3.5 fps）。跟进：探针补记 `wgpu::Adapter::get_info`。
4. **F4 · Minor · 设备坐标负控不区分「坐标映射拒绝」与「出界拒绝」**。scale 2.0 负控点为 `hit*2`（hit.y≈184 → ≈368 > 240 逻辑面高），落在 320×240 逻辑面之外，故「不命中」不能区分是映射拒绝还是出界。§9 表述「设备坐标按逻辑解读不命中」与实测语义一致（headless 无 device→logical 映射，`set_viewport_scale` 只影响阴影贴片栅格化），作为「输入必须是逻辑坐标」的负控成立；真实指针命中仍留缺口①。
5. **F5 · Trivial · 媒体时间单调断言为恒真**。`stamps.windows(2).all(w[0] <= w[1])` 基于 `Instant` 单调性，永真；不遮蔽实质断言（12 个不同 `bitmap://` 身份 + 暂停持帧 + 换源隔离均真实）。可留原样或删除。
6. **F6 · 流程自报（复核人自身）**。本复核重跑 tiny-skia-s1.0 真窗格时，链式命令启动瞬间 `loginctl …LockedHint` 已翻为 `yes`（启动前首查为 `no`），窗口仍按设计 4 秒自关（rc=0，`scale_factor=1, redraws=51, frames=99, elapsed 4082ms`，与冻结格 42/98/4037ms 同量级）；未发送任何合成输入、未改宿主设置。此后会话保持锁定，其余真窗格不再重跑，仅依赖冻结证据 + 此 1 格重跑。

## Scope & Safety Audit

- 全部变更（`git diff fc1a1622..561038b1`，5 文件 +568/−14）：`Cargo.lock`（+10：`ace-frontend-autoparser` 路径包，`ace-core` 依赖行 + 独立 `[[package]]` 块，无版本变更）、`crates/auto-ui-runtime/Cargo.toml`（+5：`[[example]] plan286_scale_window`，`required-features=["ui-iced"]`）、新 `examples/plan286_scale_window.rs`、新 `tests/plan286_scale_media_lifecycle.rs`、`docs/plans/286-…md`（§6 命令更正 + §9 回执）。**无 src/ 与 docs/specs/ 改动**，SD-01「无新增公共行为」成立。
- **锁条目归属裁定（AC-01①）**：master 检出 `Cargo.lock` 确无该包（grep 计 0），`auto-lang` 专树 `crates/core/Cargo.toml:24` 确以 `path = "../ace-frontend-autoparser"`（optional）引用且 crate 在树内；`locked-fail/` 日志实证 base 上 `--locked` 于任何构建前 `rc=101`。该 10 行锁更正是执行本案验证的最小修复，**属本计划范围**；合并后随分支带入 master，顺带修复 master 同 defect。无需另开计划。
- 新测试/示例无 `std::process::Command`/cargo/rustc 调用（grep 零命中），无隐式构建；无 symlink；未触碰宿主显示/驱动设置。

## Verification Evidence

- **AC-01（V-01）**：`v01-device.txt` 与 §9 逐项相符（会话 9776 X11、Xorg + `nvidia_drv.so` 580.82.09、GB10 `10DE:2E12`、`nvidia_icd`+`lvp_icd` 在册、`HDMI-0 3840x2560@50Hz`、162dpi / `Xft.dpi 192`、scaling 0 / text 1.0、`card0 simple-framebuffer` 未被 Xorg 采用、Noto CJK）。特性分母实测：计划原命令 `--features linux-x11` 两个目标均 `0 tests, 0 benchmarks`（本复核重跑一致）；`plan116_av_media_widget.rs:4` 门 `#![cfg(feature="ace-bridge")]`，`plan116_av_package_media.rs:16` 门 `#![cfg(all(windows, feature="ace-bridge"))]`。`mpv-native` 单特性库编译失败已复现（`cargo check … --features mpv-native` → `rc=101`，`E0432: unresolved import super::widget`（contract.rs:41）+ `widget`（mod.rs:48））；`mpv-widget = ["mpv-gpu","ui-iced"]`、`mpv-gpu=["mpv-native",…]` 链确认第四用例在 mpv-widget 档编译执行。
- **AC-02（V-02/V-03 进程内）**：新测试 328 行逐行审阅 + 本复核运行。断言实质成立：①两档视口比例下 CJK 标签原点=(16,16)、按钮命中点、媒体图像矩形、字形 run 三元组逐项相等（布局产线不随视口比例缩放——若产者错误缩放必然失配，非同义反复）；②逻辑点命中 1 次（消息数与 `component.clicks` 双核）；③12 拍 12 个不同 bitmap 身份（HashSet）；④暂停 6 次重绘持末帧；⑤换源先证旧源消失再证新源唯一；⑥错长/空键发布被拒且代次、在册帧不变；⑦关闭→重开代次从 1 重计、旧帧不复现；⑧无 libmpv 时 `MpvEngine::new()=NoLibrary`、`is_available()=false`。媒体覆盖面为 `media_poster`（静态帧注册表，模块自述「当前环境没有媒体引擎，未在本计划内验证」）——即测试仅覆盖 poster 臂，真实解码留缺口②，与 SD-01「验证既有合同」一致。见 F4/F5 两处弱点。
- **AC-03（真窗 + 降级）**：6 格 `v02-window/r01` 与 §9 表逐项核对一致（scale 1/2；696×552 / 1336×972 物理像素含 56×132 装饰框；42/98、14/98、130/107、124/105、466/99、419/100 重绘/发布帧；tiny-skia maps 零 GPU 库、wgpu 含 `libnvidia-eglcore/libGLX_nvidia 580.82.09`、lvp 含 `libvulkan_lvp/libLLVM 20.1`——见 F3 保留）。截图（tiny-skia-s1.0、wgpu-s2.0 已目验）：中文标签、媒体画面、按钮、实时计数器两档均上屏。负控三件均在档：默认特性无 X11 建窗即败（`r01-default-no-x11`，`rc=101`）、无显示 8ms 败、`WINIT_X11_SCALE_FACTOR=s1.0` 取值错误败（`harness-err/`，脚本笔误已如实标注）。`run-matrix.sh` 启动前自检 `LockedHint=no`。本复核重跑 tiny-skia-s1.0 一格可复现（F6）。
- **AC-04**：见下节缺口裁定；SD-01 成立（无公共行为变更，`docs/specs/runtime/rq-continuous-media.md` 未动且为既有合同）。
- **AC-05**：merge 所有，保持待办。

### 本复核实际运行（HEAD `561038b1`，热构建另计）

| 命令 | 结果 | 计时 |
|---|---|---|
| `cargo test --locked --offline -p auto-ui-runtime --test plan286_scale_media_lifecycle -- --nocapture --test-threads=1` | 3/3 通过 | 0.40s（wall 0.74s） |
| `cargo test --locked --offline -p auto-ui-runtime --features mpv-widget --test plan286_scale_media_lifecycle --test mpv_engine --test mpv_contract -- --nocapture --test-threads=1` | 4/4 + 11（7实+4SKIP）+ 15（2实+13SKIP） | 0.37s + 0s + 0s |
| 计划原命令（linux-x11） | 0/0 + 0/0 | — |
| 修正命令（linux-x11,ace-bridge） | 2/0 通过 | 0.37s / 0s |
| `auto-ui-tools media_player_component` | 1/1 通过 | 1.39s（wall 24.9s 含编译） |
| `cargo check … --features mpv-native`（单特性） | rc=101，E0432 ×2 | — |
| 真窗 tiny-skia-s1.0 重跑 | scale=1，51 重绘/99 帧 | 4082ms 自关 |

### 新用例计时表（≤10s 达标；前 3 行 = 本复核实测 / 冻结值）

| 用例 | 默认特性 | mpv-widget 档 |
|---|---|---|
| two_scales_keep_logical_cjk_layout_image_and_hit | 0.289s / 0.271s | 0.271s / 0.267s |
| media_advances_pauses_and_switches_source | 0.029s / 0.023s | 0.010s / 0.010s |
| bad_source_close_and_reopen_leave_only_the_live_frame | 0.085s / 0.088s | 0.083s / 0.088s |
| missing_media_engine_is_a_handleable_unavailable（mpv-native 门控） | 未编译 | 0.000s / 0.000s |

冻结证据（`frozen/`，`c86d96cb`）与本复核重跑在结果结构与 per-case 数字上一致；F1 所指 §9 拆分口误不影响冻结日志本身的正确性。

## 开放缺口裁定（AC-04 · 逐项）

| 缺口 | 裁定 | 理由 |
|---|---|---|
| ① 真实指针命中真窗 | **接受开放** | UI-279 指南禁止向宿主发合成键鼠；进程内命中已双核覆盖，真窗 `clicks=0` 如实记录。属「未触达业务」。 |
| ② 真实 libmpv 解码 | **接受开放** | 本机无 libmpv/ffmpeg，SKIP 即 `MpvEngine` 合同的缺失降级分支本身（NoLibrary 已测）；坏源/换源/关闭重载等 13 例待 Aunix 实机（与 V-04 同车）。属「缺件」。 |
| ③ Spark 嵌套 Wayland | **接受开放** | 无 weston/Xvfb 且无 sudo，不可执行；V-04 定义在 Aunix Wayland 侧。 |
| ④ V-04 Aunix（含 `plan116_av_package_media` 6 例与两种窗口模式） | **接受开放** | 计划原文即将 V-04 定义为 Windows 侧回验，非 Spark 任务；本会话不可达。AC-03 要求「目标设备覆盖明确」已由 §9 表显式分列满足。 |
| ⑤ 设备分辨率字形栅格化 | **接受开放** | 进程内产者发逻辑坐标（与 message.rs 文档矛盾 → F2），像素级比对待设备分辨率核验；真窗截图已证两档中文上屏。 |

五项均属计划 §6 自定规则「无样本、缺件或未触达业务保持待验」与 AC-04「未解决的必验缺口保持开放」的允许范围；Spark 侧必验项（两档布局/命中、poster 生命周期、坏源/关闭重开、NoLibrary 降级、真窗 6 格矩阵与三件负控）已全部执行并复核。无一项属于「缺席即必须阻塞」的必验项。

## 文档增量

无规范变更提案：`docs/specs/` 未动，SD-01 维持既有 `rq-continuous-media.md` 合同。计划侧变更 = §6 命令分母更正 + §9 回执（含开放缺口清单），已随 `561038b1` 入库。建议 T-06 合并报告顺带更正 F1 数字（docs-only）。

## Pending Closeout Gates（AC-05 · merge）

1. 合并报告 `docs/reports/plan-286.md`：载明 F1 更正后的 mpv 拆分（engine 7实+4SKIP，contract 2实+13SKIP）、F3 证据语义、开放缺口①–⑤ 与 D06 能力表交接。
2. 排期引用更新（wave-4 / m3-m35-execution）与 V-04 Aunix 回验排期。
3. 归档、专树与材料归属守卫检查、清理。

## VERDICT

**PASS** — 新测试与示例实现即所证、全数通过且均远低于 10s、无隐式构建；计划命令分母错误与两项原失败（锁缺失、mpv-native 编译）均以原始日志与独立重放证实并给出最小修复；真窗 6 格矩阵、负控与设备指纹证据链完整。6 项 findings 均 Minor/Trivial，不动摇验收；开放缺口逐项判定为合规待验。唯一需在合并前落实的后续动作是 F1 的 docs-only 数字更正。
