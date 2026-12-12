---
plan_id: PLAN-180
status: archived               # drafting → executing → execution_done → reviewed → archived
feature_name: av-71-gallery-and-dual-lane-reverification
author: []
created_at: 2026-12-10
updated_at: 2026-12-13
plan_revision: 1
depends_on:
  - archived/172-av-backend-and-40-demos-closure
  - auto-os/PLAN-096
  - auto-lang/PLAN-1327

# /auto-plan:review 结束时填写：
supersedes_spec_components: []
new_spec_components: []
touched_goals: []             # 引用 docs/specs/goals.md 的 GOAL-NNN

affects: [auto-ui-runtime, auto-ui-tools, av-gallery]
current_step: 4
total_steps: 4
---

# [PLAN-180] av-71-gallery-and-dual-lane-reverification

## 0. 变更摘要

2026-12-10 r1。正式承接 [PLAN-172](../archived/172-av-backend-and-40-demos-closure.md) 尾注中“转交 `PLAN-173`”的未落盘任务（因 `PLAN-173` 已被 [archive/173-age-3d-window-smooth-steering-and-multi-obstacles.md](173-age-3d-window-smooth-steering-and-multi-obstacles.md) 正式使用，按 `.next-id` 取号 **`PLAN-180`**），把 **AV 全量 71/71 前后对比画廊** 与 **28 应用 A2R 审计** 绑定在同一组冻结发布候选 SHA-256 上收口。

## 1. 目标

在 [AutoOS PLAN-096](../../../../auto-os/docs/plans/archive/096-os-apps-source-cleanup-and-config-backend.md)（独立产品仓清理与 `auto-os-config` 后端收口）与 [AutoLang PLAN-1327](../../../../auto-lang/docs/plans/archive/1327-a2r-codegen-record-pack-and-av-backend-builtins.md)（A2R codegen / `record->A2xDyn` / AV 后端宿主原语）合入后，用同一对锁定指纹的二进制跑通 [PLAN-155](../155-av-startup-screenshot-audit.md) 的 **71/71** AV 启动实窗截图全矩阵（40 demos + 29 apps + 2 host-galleries），交付逐项对照 PLAN-155/PLAN-159 的前后视觉对比画廊，并同步对照双轨结果交接 [AutoLang PLAN-1324](../../../../auto-lang/docs/plans/archive/1324-m2-windows-app-acceptance.md)。

## 2. 架构方案

- **职责边界（不重复造轮子）**：
  - `os-config` 缺口与 App 源码问题由 [AutoOS PLAN-096](../../../../auto-os/docs/plans/archive/096-os-apps-source-cleanup-and-config-backend.md)（及 `PLAN-1324 T-02`）在产品仓主改。
  - `ACE/AV` 后端缺失宿主原语（`json.*`、`http`、`fs.write`、`sys.*`、`auto.env`）与 A2R 前端编译器由 [AutoLang PLAN-1327](../../../../auto-lang/docs/plans/archive/1327-a2r-codegen-record-pack-and-av-backend-builtins.md) / [PLAN-1328](../../../../auto-lang/docs/plans/archive/1328-a2r-module-size-and-compile-time.md) 主改。
  - 本计划在 `auto-ui` 主导：① 候选指纹冻结；② 剩余 2 项 host-gallery（`widgets-gallery` 路由与 `ui-gallery` 模组根）阻塞扫清；③ **71/71 AV 实窗截图 + 前后对比画廊** 生成与人工/脚本复核；④ 与 `auto-os` 28 应用 A2R 审计结果同指纹对照。

## 3. 需求分析与背景调查

- **基线参照**：
  - [PLAN-155](../155-av-startup-screenshot-audit.md)（基线）：36 / 71 出窗（Demo 20/40、App 15/29、Host Gallery 1/2）。
  - [PLAN-159](../archived/159-av-full-matrix-reverification-and-diff.md)：67 / 71 出窗（Demo 39/40、App 27/29、Host Gallery 1/2）。
  - [PLAN-172](../archived/172-av-backend-and-40-demos-closure.md)：Demo 40/40 SHOT + `widgets-gallery` SHOT（页面内容提示 `app::index: module is missing`）；`app/os-config` 因 `auto-os-config-back` 仅注册 17/54 端点与旧 VM 语法而报 404，已明文转出。
- **号段勘误**：`auto-ui` `docs/plans/archive/173-age-3d-window-smooth-steering-and-multi-obstacles.md` 与 `174` 已归档，`175–179` 为 AGE Wave 2 与原生输入计划；故本计划以 `180` 正式立项并在 `docs/plans/README.md` 回链替代旧占位号 `PLAN-173`。

## 4. 详细设计

- **T-01（候选冻结与基线核对）**：待 `PLAN-096` 与 `PLAN-1327`（及适用的 `PLAN-1328`）合入后，构建并锁定同一组 `--release` / candidate 工具链（`auto.exe`、`auto-ui-tool.exe`、`ui-desktop.exe`），记录各仓提交 SHA、gitlink 及二进制 SHA-256。
- **T-02（`host-gallery` 剩余 2 项收口）**：排查并打通 `host-gallery/widgets-gallery` 内容区 `app::index: module is missing` 与 `host-gallery/ui-gallery` 多示例根装配，确保 2/2 host-gallery 正常渲染。
- **T-03（71/71 AV 全量运行与双轨对照）**：按 [PLAN-155](../155-av-startup-screenshot-audit.md) 矩阵逐项运行 `auto run -r av`（40 demos + 29 apps + 2 host-galleries），保存首屏 PNG、stdout/stderr 日志与 `results.json`/`results.csv`；同时用同一候选跑通 `auto-os` 28 应用 A2R 审计对账。
- **T-04（71/71 前后对比画廊与交接）**：生成 `D:/autostack/plan-artifacts/plan-180/auto-ui/index.html` 与 `report.md`（与 PLAN-155 / PLAN-159 逐项对比截图、视觉状态与首屏耗时），逐张核验（重点包含 `os-config`、`025-sys-monitor`、`031-paint`、`auto-get`、`012-clock`、`jade-edit` 等此前首屏异常或失败项），向 `PLAN-1324` 提交双轨收据后归档。

## 5. 测试设计

- `cargo test --offline -p auto-ui-runtime --features ace-bridge --test av_backend` 与 `ui::ace_a2r_guest` 定向回归。
- 71 项全量隔离运行（独立临时数据目录、进程树与 HWND 核验、关窗无残留进程）。
- `python D:/autostack/auto-os/scripts/tests/test_v_neg_and_ba01.py`（5/5）及 `audit_a2r_apps.py` 对同一候选指纹对账。

## 6. 验收标准

- **AC-01**：锁定单一组二进制 SHA-256 与三仓/子模块提交身份，`auto-ui`、`auto-lang`、`auto-os` 证据同源可复跑。
- **AC-02**：`demo/*` 40/40、`app/*` 29/29、`host-gallery` 2/2 合计 **71/71** 全部完成 `auto run -r av` 实窗启动与首屏截图，`app/os-config` 返回真实模块数据（不再 404）。
- **AC-03**：交付与 PLAN-155/PLAN-159 逐项对比的 **71/71 前后对比画廊**（`index.html`、`report.md`、`results.csv`、`verification.json`），零遗留后台进程。
- **AC-04**：向 `PLAN-1324` 交付双轨核验基线并完成本计划复审归档。

## 7. 执行步骤

- [✅] **T-01** 验证前置依赖（[AutoOS PLAN-096](../../../../auto-os/docs/plans/archive/096-os-apps-source-cleanup-and-config-backend.md) 与 [AutoLang PLAN-1327](../../../../auto-lang/docs/plans/archive/1327-a2r-codegen-record-pack-and-av-backend-builtins.md)）已合入，构建并冻结单一组候选二进制与 SHA-256。
- [✅] **T-02** 解决 `host-gallery/widgets-gallery` 与 `host-gallery/ui-gallery` 剩余启动/路由阻塞。
- [✅] **T-03** 执行 71/71 全量 `auto run -r av` 首屏截图采集，并同指纹对照 28 应用 A2R 审计结果。
- [✅] **T-04** 生成 71/71 前后对比画廊与报告，完成逐项视觉核验、交付 `PLAN-1324` 收据并归档。

### 7.1 冻结记录

2026-12-12 用户确认 r1 采用 PLAN-1324 Windows v12。原件保留，单项阻塞修正另记增量。1324 已归档，双轨收据按其原候选身份回链，由 1336 接收。画廊只跑独立 AV 首屏，不重放桌面派发。工作树 `C:/Users/zhaop/.codex/worktrees/ui-180/auto-ui`。证据根 `D:/autostack/plan-artifacts/plan-180/auto-ui`。

- T-01 在工作树执行 `python -B <证据根>/freeze.py --stage` 返回 0。核对 1322、1323、1326、1327、1328 及 OS-096 均为相应候选祖先。原始清单 SHA-256 `498d1ee9063100a48408adf8309700660831163e9899489d3aae901dc8242c54`。6 仓提交、5 份 Cargo.lock、25 个 gitlink、32 份源码 tar 的 SHA-256 与归档提交均符合原件，详见 identity.json。71 个原入口均有 pac.at。
- auto-lang `dc6dedd2b206b059ca6887a81a7f34f67e585770`
- auto-ui `ae77a0c238afe2dd8d35d8842f89aa52cd27bcb5`
- auto-man `92a1acb710959179a53f352484c145b3bc544395`
- auto-web `2fdcb7aaefca91a6f3f020b2d2f2e804147f2e4c`
- auto-down `84f67df7be8546eaece576146506f46a5fa128b2`
- auto-os `4b9448dd11a3f8770720bfa902e373d018bfc1c6`
- auto-ui-tool.exe SHA-256 `d207573581e5a15a6bf58710e4475a8dd95be113dd5f88f17beb679d345960a5`
- ui-desktop.exe SHA-256 `307e18dda9ffbe72e3b8f908a88847261e8bc1fd9f20852289d92dd63b84f7b3`
- auto.exe SHA-256 `20e3591c98aaf3bad59006cae737a50f076e6b9edc20cfaacdaa319216179f53`

### 7.2 两座画廊与双轨预检

- T-02 原 v12 `auto run -r av`，widgets-gallery r1 3.046s 出窗但内容为 app::index 缺失，trace 为 single_file。v12 通过入口同级单元决定是否走 package。AutoOS 工作树 `codex/plan-180-host-gallery` 5a0adff 仅把首页从 src/front/pages/index.at 移到 src/front/index.at，Git R100。r2 首窗 9.204s 恢复正文，关窗后有一个退出中的子进程被提前终止。ui-gallery 首次 45s 未出窗，完整 v12 组装后 r3 首窗 44.535s，有同类回收记录。两项增加关窗后原进程树 6s 有界等待再核查，保留真实故障记录。
- widgets-gallery r5 独立数据、OpenGL、同版工具，首窗 8.165s，首屏 11.334s。已核验 组件标题、70 Widgets、搜索与导航。主进程退出 0、子进程自行结束、残留 0。PNG SHA-256 `a7eef3e06c859ce63a7d08e19bf2f935c5133ed1c897d69464eb3c75c630ac7f`。
- ui-gallery r4 独立数据、OpenGL、同版工具，首窗 27.995s，首屏 31.064s。已核验 示例列表、002-counter 的嵌入视口和计数器。主进程退出 0、子进程自行结束、残留 0。PNG SHA-256 `a9df8f35985a058fcd36bdfca49ead3f8d08b74eccbeafd4fa6e8767e10c20b1`。
- 冻结提交的 AutoOS 工作树执行 `python -B scripts/tests/test_v_neg_and_ba01.py --candidate-dir <v12/install> --json-out <证据根>/negative1.json`，5/5。A2R 的 verify_repos 和 app_inputs 通过全部 28 个入口预检。T-03、T-04 仍在执行，Vue 金样按同一文件的新路径复核。

### 7.2 2026-12-13 · 双轨复验进展

- 取得用户确认，159 原始留存已缺失。仅用归档列明的 67 项出窗和 4 项失败分别对账，逐项留空 159 图片与耗时，明确资料缺失。155 留存图按原 CSV 核 SHA-256，展示 155 和本轮实拍。index.html、report.md、results.csv、verification.json 由证据根 report.py 生成。
- A2R 对账 28/28。AutoOS 冻结工作树执行 python -B scripts/tests/audit_a2r_apps.py，候选为 v12/install，显式 repo-pins.json、app-pins.json、host-commit 4b9448dd11a3f8770720bfa902e373d018bfc1c6，原 240s 上限。audit1 17/28，未通过项含隔离档 sccache、JadeEdit 工作区超限和设置冷编译超时。后续仅用 --only 补缺，隔离中文工作区、清空 RUSTC_WRAPPER，audit2 2/2、audit3 6/9、audit4 2/3、audit5 1/1。Tetris 冷编译超时重放 26.404s，日历零帧重放 42.926s，Notes 两次冷编译超时后 156.955s。每轮结束 input_readback=verified，三工具相同，五份 report.json 的 SHA256 前十二位依次为 405431080878、0f18e9638888、34929a6c6587、3ad3f2257740、e2d23f03cbca。未把 AutoScape 计入 A2R。
- AV 示例首屏 40/40 已核图，均按公开 auto run -r av。增量 5c185baa 仅动 6 个示例，原始 SHA 与修复 SHA 逐文件核对，见 demo-delta.json。Notes 修复搜索和数组所有权、Reader 修正标题类型、Database 对可选整数做显式回退。Chat、RealWorld 与 File Manager 使用现有 desktop_api 选择 AV 桌面后端，保留 Web 端 Rust。Chat 保留原 GET /api/stream，以 Stream<ChatEvent> 声明避免被解释成 Future<Stream<ChatEvent>>，r7 首屏可见联系人与对话。App 中 AutoGet 按原测试脚本构建和启动独立下载服务，回环 4247、PID 9376、服务 SHA256 dc789bed60b26d689e8a63c494d4065e7b876daab09757ed0ba4e4130430bfb9，r6 9.059s 无错误条，关闭后按夹具终止服务并核 PID 回收。设置后端冷编译两次超过 540s，相册首屏存在扫描错误，均未计通过。

### 7.3 2026-12-13 · Windows 交付与范围

- 实际输入由 inventory.json 加 input-deltas.json 共同确定。原始 result.json 的 entry_sha256 来自冻结登记，不能独立代表实际源码。verify-final.py 对照执行目录、最终源码、截图、工具和收据时间，8 个变动入口分别为 6 个示例、Widgets 首页和 Photos。其余 63 项无这批源码调整。v12 未替换，也未重复 1324 桌面注册派发。
- AV 71/71（40、29、2），首屏均有 HWND、对应 PID、完成轨迹、正常退出与图像复核，未借强杀过门。设置 r8 外部后端实际注册，merged，12.971 s 见主题、透明度、壁纸策略。相册 r13 使用 c152385 上独立的 photos-v12-only.patch（1bcf9de989e15966afe0f6f40bf4ef9b2015ce09e7b9f8f8ce950cea8cfbde4d），显式 auto:back: 路径和 split，39.612 s 见透明渐变、蓝色和日落山景。该补丁仅是 v12 的 AV 输入，产品源保留相对 API 和 Vue 兼容性，正式会话路径已由 AutoMan 377830b 承担。A2R 28/28 采用既有审计输入，未用 AV 增量冒充。同候选首屏证据交已归档 1324 的承接计划 AutoLang 1336。
- 012-clock 表盘和日期、025-sys-monitor 实际读数及进程表、031-paint 画布及调色板、014-weather 城市和预报均已核图。日历外部凭据、独立编辑器未连接提示等按原图记录，不扩大业务结论。155 原图 36 张，159 仅归档状态 67+4，用户同意保留缺图和缺时长。
- 既有 av_backend 测试在 v12 源有重名，临时应用已落主 f03ccbc7 的去重后 12/13，唯一失败 015-notes；b85565fd 修复标签所有权，原失败 all_12_demo_backends_load_on_av 1/1（1.78 s），r8 同示例实际出窗及 GET 成功。恢复原测试源后复现重名，未将其计绿。ace_a2r_guest 8/8（1.98 s，复核 2.37 s），原条件排除 1。额外 Vue 历史金样前后均失败，87 个输出中相同的 32 个与旧金样不符。迁移后 38482619 只变更首页路径及聚合次序的兼容处理，旧断言值全部不变，前后实测 87 项长度和哈希及合计 1837571 / bcf98877ac7e8a16 相同。独立记录旧差异，不将金样计通过。
- D:/autostack/plan-artifacts/plan-180/auto-ui 下 index.html SHA256 92d8bcedc669d7bb0407453ddd4c58ff20786452ecffe4aed5b64c8560cc37f2，report.md a0eaafa07008043c153241df5373076bbf21f15708ef92888feed053ddf469dd，results.csv aa0ae90d95c5edd1ec1115529aa5775d9a46c49231ff4c777c4ee8a5e5e46e78，verification.json 95790b7a9fd2a0e208f22ab755877a71c2944b4cc87fd17751d729c927e5fb62，input-deltas.json 201f9a6d37da346b4bffc5cfc924eaa68346a1123643d790415b8c5a915268d7。

## 8. 复审记录

2026-12-13 r1 · final pass · [独立复核](../../reviews/180-av-71-gallery-and-dual-lane-reverification-review.md)，复核提交 0e5f8d9a。适用范围仅 v12 Windows 双轨。示例与位置调整未改变公共 API，规范增量为空。

2026-12-10 · `stage: new | plan_id: auto-ui/PLAN-180 | plan_revision: 1 | status: drafting`。承接 PLAN-172 的 `PLAN-173` 占位转交（避让已归档 3D `PLAN-173`），依赖 `auto-os/PLAN-096` 与 `auto-lang/PLAN-1327`。

2026-12-13 · AutoUI master 3b5c94b4 与 AutoOS main 723913a 已合入。正式复审先于两次合入，主计划 reviewed 簿记因并发 index.lock 重试，提交 959de279。遗留 Vue 金样记入 debts.md。

## 9. 历史澄清事项

- `012-clock`、`025-sys-monitor`、`031-paint`、`014-weather` 在 PLAN-155 的纯前端首屏显示异常是否已在 `PLAN-159` 后全部恢复，将在 T-03/T-04 视觉核验中逐张确认并记录。

2026-12-11 · AutoOS PLAN-096 r1 已交接冻结组合 `61f24aa3476745c502f498bfd8a43c9448aded0c`、已安装 Windows 候选 `1327-f` 及双轨抽验。候选的安装清单覆盖 5,728 文件，Notes 上传、Todo 状态和设置混合终端有实测。T-01 的本计划全量组合依赖仍按自己的验收逐项核对。见 [096 Windows 候选交接](D:/autostack/plan-artifacts/plan-096/096-windows-release-handoff.md)。
