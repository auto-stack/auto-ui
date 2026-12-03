# 俯视二维组合（topdown2d）与 AGE 图形端口

本文沉淀 **PLAN-058（AV 支持域）** 与 **PLAN-103（AC / A2R 双端波内消费与触碰路由，SD-01）** 的正式交付知识。
- **AV 基线身份**：PLAN-058 r8，auto-ui `c50c5ff3`（SDK auto-lang `0a167f611`，含 PLAN-981 G1/G2/宿主动态世代批）；既有 AV 事实完整保留。
- **AC / A2R 双端签发身份**：PLAN-103 r4，auto-ui 分支 `codex/plan-103-dev`（AC 阶段签发 `2e670dc8` → `IF-AGE-GFX-AC/Topdown2D`；A2R 阶段签发 `93f49c35` → `IF-AGE-GFX-A2R/Topdown2D`；合并后落主）；SDK 两层快照锚定 **auto-lang `534855a917`**（675 base + 1927 overlay，`overlay.json` SHA-256 `c4d1edccc0617a2c…`，含 1105 根选择器、1189 原生 PNG 准入、1191 `root_component` 回执、1193 双端 Topdown PNG/GPU 与 `IF-TOPDOWN-TOUCH-ROUTE`）；A2R 工具链 `rustc 1.98.0 (88d9e12ae 2026-08-18)`。
- 旧 055 研究结论见 `topdown2d-feasibility.md`，其 no-go 结论已由本组合显式新档解除，研究数据不重述。

## 结论及使用边界

**同一份正常 Auto 作者的俯视二维最小组合源（`experimental/autographics-auto-driver/fixtures/plan058/topdown-node/main.at` SHA-256 `d39b786ee9850114…` ＋ `atlas.png` SHA-256 `95a08525ebe48c24…`：1 Player＋2 静态障碍＋2 同定义 `Target` 交互目标＋1 可见非阻挡地面）在 AV、原生 AC（`ac.mod/1`）与真实 A2R→`rustc`（`a2r.mod/1`）三条后端完整可用且零 AutoVM 回退**：
- 无重力四/八向控制（归一化，斜走不快于直走）、单次 `query2d.sweep` 双向停于首次接触（正负轴对称，含 AG023 D-04 负向首次接触修复）、`query2d.segment` 最近交互查询、同 Tick 精灵呈现与真实 wgpu GPU 像素验证、每世界回调 32 credits 共享池（静态与动态双门控）、20 次新 Run 确定性与独立冷包 A→B 恢复。
- 作者面「接触→实例事件派发」（`IF-TOPDOWN-TOUCH-ROUTE`：`instance.dispatch(row: i32, msg: str) -> i32`）已在 AC（`ac.host.table/6`）与 A2R（`a2r.mod/1`）双端实证 A:B = 2:1 实例隔离、未命中零增量与全套具名故障拒绝。

| 消费面 | 支持域 | 入口 |
|---|---|---|
| AGE 包前门（AV/AC/A2R 共用） | `compile_age_package[_with_scenario]`，入口模块 `pkg::mod`；`checked_scene_instances` 解析场景组件实例表 | `ace_core::source::age_package` |
| AGE 执行（AV） | `AgeGfxSession`＋`AgeGfxHost::dispatch_with_ctx`（宿主实现 16 op=13 标量＋3 record；`frame2d.at` 纯值构造不派发） | `ace_av::age_gfx` |
| 原生 AC 执行（`IF-AGE-GFX-AC/Topdown2D`） | `AcAssetModule::build_topdown` / `load_topdown` ＋ `AcAssetGuest::open_topdown` / `tick_with_graphics` / `dispatch_message_with_graphics` / `run_graphics_hook_i32`（`ac.mod/1`、`ac.host.table/5` 图像准入、`ac.host.table/6` 实例派发；显式 `entry_node = Some("Player" \| "Target")`） | `autographics_auto_driver::ac_asset`（底层 `ace_native::acmod::build_root_package_with_node`） |
| 真实 A2R→`rustc` 执行（`IF-AGE-GFX-A2R/Topdown2D`） | `A2rAssetModule::build_topdown` / `load_topdown` ＋ `A2rAssetGuest::open_topdown` / `tick_with_graphics` / `dispatch_message_with_graphics` / `run_graphics_hook_i32`（`a2r.mod/1`、`ace-a2x-rust` 生成 `.rs` → `rustc` cdylib、`a2r.hook.result.v1`、`age.a2r.assets/1`、零 AutoVM） | `autographics_auto_driver::a2r_asset` |
| 离线组合档（无 AGE） | `node2d-lower --profile topdown2d`（profile 30/version 121） | driver CLI |

## 组合档与格式（PLAN-058 T-03，旧档零漂移）

- **`autographics.topdown2d/1`**（profile 30/version 121，CLI `topdown2d`）：显式俯视 2D 栈=render-only 感知的 segment/sweep/motion＋character/camera2d/objects/triggers/sprite＋render-only 行表；首个同 assembly 含 query+sprite 的档。
- **`autographics.scene/9`**＝/6 形状＋可选 `layer`（kebab；仅 2D 叶行；缺省=legacy collision）。≤/8 含 `layer`、或旧 profile 载入含 layer 文档→具名拒。旧 5..8 文档 encode/hash 逐字节不变（无 layer 键）。
- **render-only 行**（`behavior_renderonly_v1.at`，0 credit）：可见但永不进查询候选（候选循环跳过；render-only 作 mover/ignore→具名 fault 60）；行仍持真实 AABB。`Descriptor::query_candidates()/is_query_candidate()` 为公共候选视图。
- **兼容守恒**：旧 22 profile/10 冻结 unit/价目/号逐字节不变；104 个旧 generated-* 场景 0 layer；旧 021/022 消费者全绿。守护=`tools/verify_plan058.py --controls`（C1..C6）。

## AGE 作者面与跨后端合同（981 / 1105 / 1189 / 1193）

- **行层事实（G1）**：`shape2d <name> { layer: render-only }`——受检行描述携带 typed `AgeSceneRow.layer`（cpu 面同步 `Symbol("render-only")`）；同一份描述交 AV/AC/A2R。移除该属性⇒行重入碰撞候选（在 AV/AC/A2R 三端均由变异反例验证：`sweep.node==0, t==0.0, start_overlap==true` 使独立轨迹 oracle 变红，恢复后变绿）。
- **Tick 作者面（G2）**：`on Life.Tick` 体支持 hook-local `let`（typed `let q Sweep2D = query2d.sweep(...)`，本执行路径求值一次）与 `if/else`；赋值目标必须是 model 字段（hook-local 只读、分支内绑定不外泄）。
- **根组件选择器（PLAN-1105 / F11 / V-T6..T8）**：`acmod::build_root_package_with_node(..., entry_node: Option<&str>, ...)` 与 A2R 同名参数。`None` 保留既有单组件默认入口（AutoUI 桌面 `ace_ac_guest.rs:load_package` 与 driver `AcTileMapModule::build_hooked` 零回归），遇到多组件入口模块无根名时具名拒 `source.age.component-shape`（零产物、零派发）；Topdown 多组件包（`Player` + `Target`）显式传 `Some("Player")` 或 `Some("Target")`，回执记录 `root_component`；不存在的根名亦具名拒。
- **021 token 纪律（作者形约束）**：回调内第二次 `query2d.*` 使此前绑定的名字失效（语言走查 `source.age.query-token-stale` 具名拒；token 经字段写传播进状态槽——每字段状态函数尾读自身槽，故查询前的字段写须在查询后以达成值重写）。
- **每函数静态准入与动态 32-credit 池**：
  - 静态：AC 与 A2R lowering 均对单函数 gfx 调用点求和，超 32 即具名拒 `lower.age-gfx-credits`（零产物）。
  - 价目：segment 8 / sweep 16 / `instance.dispatch` 1 / 其余服务 1 / 端口字段读 0；每世界回调（Tick）共享池 32：「下一次扣费后累计超过 32 即具名拒绝 `age-gfx.credits`（AC `ST_BUDGET`）、零后续副作用，本回调后续收费调用保持粘性拒绝（`already tripped`）」；`begin_tick()` / `begin_callback()` 重置。record op 一次调用返回完整 `AGE_PORT_FIELDS` 序（Cast2D 7 字段/Sweep2D 8 字段/Image2D 4 字段）。
- **会话事实与判罚**：`AgeGfxCall { tick, callback, query_epoch, credits_used, symbol }` 经 `dispatch_with_ctx` 逐派发到达；callback=世代边界、epoch 槽归零、`query2d.*` 单调推进 epoch（1 基）。**判罚点在宿主车道**：stale query token（fault 13 → `age-gfx.stale-query-token`）与 stale render handle（fault 33 → `age-gfx.stale-render-handle`，如 `frame_after_despawn`）由宿主按事实具名拒（AV/AC/A2R 三端一致）。
- **资源准入（`image2d.png`）**：
  - AV 切片模块级 `let` 不派发，资产 op 在作者调用处运行；
  - **AC（`ac.host.table/5`）与 A2R（`a2r.mod/1`）**：包初始化（`init`）通过 `Image2DFrame` / `IMAGE2D_IDENTITY_RESULT` 准入模块级 `let atlas = image2d.png("assets/atlas.png")` 并冻结到 `*.ac-assets.json` / `*.a2r-assets.json`；作者调用（如 `pub fn load_atlas() i32`、`load_missing()`）同样经原生宿主表 / `a2r.hook.result.v1` 执行。资产路径**工程相对**（asset root=工程根）；缺图拒 `age-gfx.image-missing`、坏 PNG 拒 `age-gfx.image-bad-png`、异哈希有效 PNG / 篡改 manifest 拒闭环失配。
- **触碰路由（`IF-TOPDOWN-TOUCH-ROUTE`）**：
  - 签名：`instance.dispatch(row: i32, msg: str) -> i32`（符号 `age.instance.dispatch.v1`，1 credit，`CAP_AGE2D_SCENE`，AC 自动升至 `ac.host.table/6`；未使用 `instance.dispatch` 的模块停留在 `ac.host.table/5`、零额外成本）。
  - 宿主按 `checked_scene_instances(&desc, "app::main", "Player")` 解析行号→实例（如 row 4 `target_a`、row 5 `target_b`）及合法消息集。
  - 支持**两阶段帧**（`on Life.Tick` 32 credits 写 `last_node` → `on RouteTouch` 1 credit 派发或未命中 0 credit）与**单回调**（`on DirectTouch` segment+dispatch ≤32 credits）。
  - 冻结具名故障：`age-gfx.not-an-instance`（非实例行如 row 0）、`age-gfx.bad-instance`（越界行如 row 99）、`age-gfx.bad-message`（未声明消息）、`age-gfx.stale-instance`（过期实例世代）、`age-gfx.credits`（超 32 粘性拒绝）。

## 行为保证（AV / AC / A2R 三端真跑验收）

- **双向 sweep 停于首次接触（含 AG023 D-04 / V-T5）**：`NeutralGfxHost` 对普通场景行与 tile 统一使用 `Collider::clip_pair(near, far) -> (near.min(far), near.max(far))` 并修正对角面法线分支。候选按 mover 半宽 Minkowski 收缩，最近 t 胜、同距保声明序（严格 `<`）；正负轴对称（`-X` 墙 `[-3,-2]×[-1,1]` 位移 `(-4,0)` → `t=0.375`、停 `(-1.5,0)`、法线 `(+1,0)`；`-Y` 墙 `[-1,1]×[-3,-2]` 位移 `(0,-4)` → `t=0.375`、停 `(0,-1.5)`、法线 `(0,+1)`；UI058 `-Y` `wall_b` 停 `y=-1.0`）；停位不动（`t=0`, `start_overlap=true`）。已在 driver、AV、AC、A2R 四层全部实证。
- **segment 最近目标与触碰路由**：裸盒、最近 t、同距小 ordinal；AV 面已证 `use` 实例 `ForNode` 2:1 隔离，AC 与 A2R 双端均已证 `instance.dispatch` 接触触发 `Target` A:B=2:1 隔离、未命中零增量及错实例/广播反例必败。
- **同 Tick 呈现与真实 GPU**：Tick 内 `render2d.spawn/frame`（A2R 完整保留 `"player"` / `"assets/atlas.png"` 字符串实参）与查询/移动同回调发布；AV、AC、A2R 三端均经真实 wgpu `SurfaceRuntime` 验证可见地面、精灵位移、撞墙停稳（T34→T35 移动、T35→T36 静止）与空出像元复原。
- **输入**：`input.x()/y()` 为轴值（−1..=1），对角 ×0.70710677；真实 `play::Input` 键事件管线（焦点门控/OS 抑制重复/相反键抵消/pause 清零）在 AV/AC/A2R 三端实证。
- **生命周期、源变更与冷包**：Run=全新 guest/session（20 次连续 Run 确定性、跨 Run 渲染句柄拒 `bad-token`）；改 Auto 速度 `8.0 → 10.0`（`v2`）在三端均产出不同模块身份、旧包拒载新源，新包实跑出精确 `f32` 轨迹差（Tick 5 `4.8333` vs `4.6667`）；坏源/坏 PNG/异哈希 PNG/篡改 manifest/篡改 DLL/缺图均具名拒，原位修复后同一公开入口下一次 Run 恢复成功。

## AG023 三端消费与冷包配方（AV + AC + A2R）

对照 `age-examples` 基线 `a6232e5` 的三个公开工具（`examples/m3/topdown-2d/tools/{run,verify,package}.py`，其 AV 阶段历史 `--backend ac|a2r` 显式 exit-4 拒绝证据保留为历史），AutoUI 侧交付以下固定版本、命令与冷包格式供 AG023 消费：

1. **固定依赖与工件身份**（执行目录 `experimental/autographics-auto-driver`）：
   - SDK 校验：`python -I tools/prepare_sdk.py --verify-only`（须 PASS `675 base + 1927 overlay`，锚定 `auto-lang 534855a917`）。
   - AC 运行时支持库（仅预编译阶段需要，自 `auto-lang 534855a917` 以 `--profile runtime-dev` 构建 `ac_text_runtime.lib`）：通过 `ACE_TEXT_RUNTIME_LIB` 传入。
   - A2R 编译器（仅预编译阶段需要）：`rustc 1.98.0 (88d9e12ae 2026-08-18)`。
2. **AV 消费配方（PLAN-058 r8 原封保留）**：
   - 编译 `compile_age_package_with_scenario` → `AgeGfxSession::new(provider)` + `AgeGfxHost::dispatch_with_ctx`；离线档 `node2d-lower --profile topdown2d`；永久用例 `plan058_t04_*`、`plan058_t05_*`、`node_topdown2d_flow`、`tools/verify_plan058.py --controls`。
3. **AC 消费配方（`IF-AGE-GFX-AC/Topdown2D`，`ac.mod/1` + `ac.host.table/5..6`）**：
   - 预编译（显式构建阶段，产出 `.acmod.dll` / `.acmod.json` / `.ac-assets.json` + `manifest.json`）：
     `ACE_TEXT_RUNTIME_LIB=<ac_text_runtime.lib> PLAN103_AC_PREBUILT=<ac_dir> cargo test --locked --offline --test plan103_t03_ac_full p103_prepare_ac_modules -- --ignored --nocapture`
   - 零编译日常验收（每项 ≤10s，零 `rustc`，零 AutoVM）：
     `PLAN103_AC_PREBUILT=<ac_dir> cargo test --locked --offline --test plan103_t03_ac_full -- --test-threads=1 --nocapture`
   - 1105 根选择器与桌面/驱动原生入口回归：
     `ACE_TEXT_RUNTIME_LIB=<ac_text_runtime.lib> cargo test --locked --offline --test plan103_f11_ac_asset -- --test-threads=1 --nocapture`
     `cargo test -p auto-ui-runtime --features ace-bridge --test ace_node_desktop_ac --locked --offline -- --test-threads=1`
4. **A2R 消费配方（`IF-AGE-GFX-A2R/Topdown2D`，`a2r.mod/1` + `a2r.hook.result.v1` + `age.a2r.assets/1`）**：
   - 预编译（真实 `ace-a2x-rust` 生成 `.rs` → `rustc` 编译 cdylib，产出 `.a2rmod.dll` / `.a2rmod.json` / `.a2r-assets.json` + `manifest.json`）：
     `PLAN103_A2R_PREBUILT=<a2r_dir> cargo test --locked --offline --test plan103_t04_a2r_full p103_prepare_a2r_modules -- --ignored --nocapture`
   - 零编译日常验收（每项 ≤10s，零 `rustc`，零 AutoVM）：
     `PLAN103_A2R_PREBUILT=<a2r_dir> cargo test --locked --offline --test plan103_t04_a2r_full -- --test-threads=1 --nocapture`
5. **双后端冷包 ZIP 与无生产仓 B 端实测（`autographics.plan103.cold-bundle/1`）**：
   - 打包并提取至隔离目录 `B-ac` / `B-a2r` 实测（含 `verify_plan058.py --controls` 6/6 与 `dual-backend-receipt.json`）：
     `python -I tools/verify_plan103_dual_backend.py --ac-prebuilt <ac_dir> --a2r-prebuilt <a2r_dir> --out <out_dir> --package --verify-b --controls`
   - 冷包布局：仅含 `project/{fixtures/main.at,assets/atlas.png}`、`modules/<name>/{main.*mod.dll,main.*mod.json,main.*-assets.json}`、`modules/manifest.json` 与 `package.json`（A2R 冷包**零 `.rs` 中间文件**、零生产仓、零 target、零网络）；坏资源/篡改校验失败后原位修复，同一公开入口下一次运行直接恢复。

## 未证边界

- `age-examples` 仓自身 `examples/m3/topdown-2d/tools/{run,verify,package}.py` 将 `--backend ac|a2r` 从历史 exit-4 切换至上述双端配方后的消费仓实跑（归 AG023 计划消费方在其仓内执行）；
- OS 消息泵→winit→Play 边界（运行时窗口域，PLAN-098 已验，本组合不重述）；
- `render2d.frame` 的资源名仅字面透传（G4 语义已由 981 钉死，资源身份深化归后续）；
- `1068/T-04` 跨计划整项收尾与 `1105` 历史 AC-03 补审继续由 `auto-lang/PLAN-1068` 独立跟踪。
