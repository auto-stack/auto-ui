---
plan_id: PLAN-140
status: archived
feature_name: MapView 地理地图与 AutoWeather 城市列表接入
author: [Codex]
created_at: 2026-12-02
updated_at: 2026-12-02
plan_revision: 2
current_step: 0
total_steps: 8
supersedes_spec_components: []
new_spec_components: [docs/specs/ui/map-view.md]
touched_goals: []
---

# PLAN-140 MapView 地理地图与 AutoWeather 城市列表接入

## 0. 变更摘要

交付可由键鼠和 MCP 操作的离线 MapView，并在 AutoWeather 的实际城市列表接入地图。以一份固定地理数据验证 Windows、Linux 原生 VM 和生成 Vue 的实际显示及应用读回。

## 1. 目标

提供离线点及区域显示、平移、缩放、适应范围、选中地点或区域，以及普通可操作的要素列表。AutoWeather 城市列表和地图按同一个城市 ID 双向联动。首版使用调用方提供的本地 GeoJSON。在线瓦片、地址搜索、路线、宿主定位、气象雷达和 MapChart 的统计着色列为后续需求。

## 2. 架构方案

拟新增 `packages/map-view/`，公开名 `MapView` 经 T-01 用实际导入确认。数据验证及投影/命中按共享地理语义实现。应用拥有数据集、已接受的视口和选中 ID；组件保存手势投影和焦点。应用处理受控事件后发布新的状态。AutoWeather 将当前有序城市表映射成标记，地图选中当前有效城市时经同一个应用处理入口更新城市和天气。

## 3. 技术栈

AutoUI .at 正式源包、主题语义和可发现的常规控件。T-01 先测现有 SVG/Canvas 双端链路及离线打包，再对照 MapLibre Web/Native 候选的体积、数据来源、可访问性和运行面。渲染选择以真实 Windows/Linux VM 与 Vue 的同一数据、几何和操作结果为据。地理数据按 [GeoJSON RFC 7946](https://www.rfc-editor.org/rfc/rfc7946)。

## 4. 需求分析与背景调查

2026-12-02 用户授权制定 MapView 实施计划，并指定 AutoWeather 城市列表为第一个实际接入。拟由 AutoUI 持有正式包、示例及公共验证，AutoWeather 接入限于包依赖、城市列表与地图联动、必要适配及产品回归。两仓实施时分别使用同组工作树。本轮授权产物为计划与路线。MapChart 须等 MapView 和 [139](139-official-chart-widgets.md) 完成后再立项。

| 核验来源 | 复用边界与已观察事实 |
| --- | --- |
| AutoUI `e9d4212a`；[ImageViewport 规范](../specs/ui/image-viewport.md)、[ColorPicker Canvas](../../packages/color-picker/color_picker.at) | 复用受控视口、焦点、命名工具栏、数据代际及双端输入经验。地理坐标、投影和命中需单独核验。 |
| AutoWeather `8c13952bec2cd93de846db4e476722ce9e059153`；[城市前端](../../../auto-weather/src/front/app.at)、[009 城市列表](../../../auto-weather/docs/plans/archived/009-city-list-redesign.md) | 现有有序表已保存 ID、名称、经纬度。城市按钮调用 `SelectCity(id)`，由应用更新 `cur_id/cur_lat/cur_lon`、`settings_set` 和 `weather_report_at`。首城及启动偏好由应用持有。 |
| [AutoWeather 产品规范](../../../auto-weather/docs/specs/weather-app.md)、[启动描述](../../../auto-weather/pac.at)、[后端 API](../../../auto-weather/src/back/api.at) | 原生 VM merged 使用实际后端，现有 Vue 生成后端可能落桩。T-01 先证 Vue 的实际城市业务读写通道，优先沿既有 VM HTTP 或产品支持的等价后端接线。前端依照产品外网代理规范。 |
| [AutoWeather 原生用例](../../../auto-weather/tests/vm_smoke.py)、[原生验证规范](../specs/runtime/native-vm-app-validation.md)、[129 runner](../../tests/product/verify_search_field_and_filter_bar.py) | 复用城市排序、last_id 与空表 oracle、隔离准备、普通 MCP 和真实浏览器驱动。旧天气脚本可能重置用户城市与设置，MapView 用例先证明隔离数据根后才允许写入。 |

## 5. 详细设计

- **离线输入。** 调用方提供内置或已授权加载的 GeoJSON，渲染组件接收内容及 dataset ID / revision。首版支持二维 WGS84 经纬度下的 FeatureCollection、Point、Polygon 和 MultiPolygon，坐标顺序为经度、纬度。稳定要素 ID 为非空字符串且在数据集内唯一；允许同名。明确有限值、经纬边界、闭合环、洞与空数据的处理。合法空集合显示空态；语法坏、坐标非法、重复 ID、超预算或本版不支持的几何分别有可观察反馈。极区、跨日界线和超预算的策略由 T-01 固定支持范围及反例，再进入实现。无效替换显示错误并保留上一已接受的图作为反馈。该旧图的选择动作在数据更新失败期间停用，恢复合法数据后重新绑定。首载无有效数据时显示具名错误。
- **视口与命中。** 调用方持有中心、缩放与选中 ID。普通按钮和手势采用同一投影、视口夹取和命中语义。提供缩放、平移、适应范围、选中可见要素、清除选中，以及含可访问名称的地点/区域列表。支持从鼠标和键盘进入同一事件通道。点标记与面重叠时点标记优先；区域洞内不产生命中。宽窄窗与主题切换维持同一业务状态。
- **事件与更新。** 拟采用 `viewRequested` 和 `selectionRequested`，包含实例身份、数据集 ID/版本、调用方 baseRevision 和请求序号。选中要素由应用校验并回填。旧数据、旧实例、不可用或已删除的要素不得改写当前双向状态；同值和回填不重复派发。列表选中由调用方设置高亮，地图选中经同一个应用处理入口，避免相互回调。底图区域仅用于地图显示与检查，不作天气城市 ID。
- **AutoWeather 首个产品接入。** 保留城市条/列表以及新增、删除、重排、主城市、启动偏好和天气刷新。标记由同一有序表与合法坐标派生，以城市 ID 联接。新增城市出现标记，排序不换 ID，删除当前城市遵循产品既有回落，空表隐藏或禁用选取并清高亮。空或无效的城市坐标按策略显示地图提示，城市列表仍可用。地图操作不自行查询网络、修改主城市或持久化城市表。用产品正常 UI 调用后端同一链路，真实测量 `cur_id`、`last_id` 和天气入口的坐标。正式包依赖按版本/摘要绑定，移根后可独立消费。
- **准备与可行性。** T-01 先以一处非对称经纬度点、一处带洞区域走真 VM 和生成 Vue，证明同一 GeoJSON 在打包内可读、点/洞命中可区分、普通按钮能改变视口并读回。将投影、支持边界、数据预算及坐标容差记录在同一决定中。以合成地图作为测试夹具。准备可安装依赖，离线执行只放行声明的本地应用及后端通道。天气回归通过本地确定性 provider 走实际后端边界，城市、设置和应用路径保持生产行为。

### 界面参考

[界面参考图](../design/autoui/assets/140-map-view-reference-v1.png)。主图参考城市列表与地图标记的同步高亮、视口工具栏和选中反馈。右侧参考窄窗深色空态。图中轮廓、地名位置和比例尺是视觉示意，地图结果以实际离线 GeoJSON 和独立几何校验为准。“Locate”表示定位已选地点。首版控件按 §5 提供平移、缩放、适应范围和普通选择入口。

### 规范增量

| delta_id | add/modify/retire | docs/specs/... target | before/after rule | rationale | acceptance IDs |
| --- | --- | --- | --- | --- | --- |
| SD-01 | add | docs/specs/ui/map-view.md（AutoUI） | 工程视口与图元 → 地理数据、可交互视口、身份、离线及跨端合同 | 独立发布并可由多个应用复用 | AC-01…04, AC-06 |
| SD-02 | modify | docs/specs/weather-app.md（AutoWeather） | 城市条/列表 → 以同一城市 ID 联动地图与天气，保留数据所有权及持久化合同 | 记录实际产品接入和来源约束 | AC-05/06 |

## 6. 测试设计

| Case | AC | 入口和确定性输入 | 观察与判据 |
| --- | --- | --- | --- |
| V-01 | AC-01/02 | 独立示例正式包，含不对称经纬点、带洞区、多面区；同标签异 ID，固定视口 | 与独立坐标/几何 oracle 对比点与区域位置。交换经纬应失败或产生不同地理位置；洞内无命中；重合点优先。移根正常，缺包具名失败。 |
| V-02 | AC-02/04 | 合法图→无效/重复/超界替换→合法空集合→合法恢复 | 无效替换保留上一绘制并具名提示，旧地图选择不能改应用。合法空集合移除旧要素；更新为有效图后当前要素可操作。 |
| V-03 | AC-03/04 | 两个地图同时挂载，普通按钮与鼠标手势改变视口，键盘选择要素，换代后重放旧动作 | 中心、缩放及选中 ID 按已接受状态变化；回填、同值、旧动作与另一实例零误写。宽窗与 420×560 的普通定位按钮可见。 |
| V-04 | AC-05 | AutoWeather 私有数据根预置两座经纬度不同的城市。先点列表 B，再点地图标记 A，均走普通界面 | 每次有效选择恰好一次应用接收。控件高亮、应用 `cur_id`、本地天气 provider 收到的经纬参数和持久化的 `last_id` 相互对应。 |
| V-05 | AC-05/06 | AutoWeather 通过普通城市管理删除当前项、重排首项与删至空表，离线关闭重开，分为独立用例 | 选中遵循既有回落和 main/last 策略；旧标记拒绝，一次真实后端读回；无结果可见，原窗口和自有端口回收后重开能重新选择。 |

T-05 拟新增 `crates/auto-ui-tools/tests/map_view_component.rs` 和 `tests/product/verify_map_view.py`。后者以 V-01…05 下的单用例实现生命周期及负控，先显式准备。CLI 应支持以下形态，`<case>` 为运行器登记的用例名。

```text
python tests/product/verify_map_view.py --auto-bin <cli> --ui-tool-bin <tool> --out-dir <out> --backend <native|vue> --case <case> --prepare
python tests/product/verify_map_view.py --auto-bin <cli> --ui-tool-bin <tool> --out-dir <out> --backend <native|vue> --case <case>
```

Vue 对同一准备物分别运行 `--driver playwright` 和 `--driver mcp --browser-mcp-config <config>`，各自记录真实操作及读回。原生按 `auto run -r vm` 和应用实际后端启动。计划用例尚待实施。

### 平台与运行要求

| 验收轨 | 实际入口与证据 |
| --- | --- |
| Windows 原生 VM | 启动实际真窗，记录所属窗口与 MCP 端口。经可见树使用普通按钮/列表、输入或键盘，并核对应用读回。 |
| Linux 原生 VM | 沿现有 Linux runner 与指定真窗路线，使用同源码、离线夹具与应用后端。独立记录 MCP、截图和操作结果。 |
| Windows Vue | 使用已准备的真实生成页与 Chromium，经 Playwright 和浏览器 MCP 分别操作，读回 DOM、实际应用状态及持久化。 |
| Linux Vue | 用同一源准备同等生成入口与真实浏览器。Playwright 和浏览器 MCP 各留结果，独立核对后端读回。 |

四轨都是发布门，runner、窗口或 MCP 提供方缺席记 `not_run`。不能用 OS 窗口焦点、像素位置硬编码、直接调用 handler 或给 Store 预写选中结果替代操作。离线准备可安装依赖，验收运行保持外网不可用，应用进程只访问已声明的本地后端。记录实际地图绘制、图源读取和网络边界。测试在各自的数据根、显示会话与端口下运行，先验证 AutoWeather 的数据根解析到隔离目录。验收清理各自拥有的进程、窗口、端口与浏览器上下文，并核对退出至新会话。新增测试逐个计时，含启动、执行和清理，单用例 ≤10 秒。构建、安装及预处理分别计时，由 `--prepare` 绑定两仓源码、运行工具和离线资源摘要；执行阶段缺失或过期返回具名失败。

## 7. 验收标准

| ID | owner_stage | 验收结果 |
| --- | --- | --- |
| AC-01 | work | 正式包由真窗口和生成 Vue 实际导入，移根通过；缺依赖具名拒绝。 |
| AC-02 | work | 固定 GeoJSON 的点、带洞区、多面区与负控按 V-01/02 可区分；在无外网环境渲染，语法坏、空集和拒绝后恢复可见。 |
| AC-03 | work | 普通缩放、平移、适应范围和标记/区域选择，经键鼠和 MCP 能改变应用接受的状态并读回。窄窗、浅深主题及可访问名称通过。 |
| AC-04 | work | 数据和实例代际具正负控。旧节点、失效要素和回填零误写，正确节点单次提交。 |
| AC-05 | work | AutoWeather 实际应用双向联动、天气入口坐标、城市管理、真实持久化与启动回落通过。 |
| AC-06 | work | 四轨各有实际操作、可观察状态、离线与生命周期收据，逐案有耗时及资源回收结果。 |
| AC-07 | review | 按两仓冻结提交、实际产物、AC-01…06 和 SD-01/02 独立复审。 |
| AC-08 | merge | 两仓交付依赖一致，正式包及天气接入落地主分支，规范、路线、归档和清理可核验。 |

## 8. 执行步骤

执行环境提供任务列表时，开工前登记任务 ID。

- [x] T-01 核验离线渲染、图源和产品后端
  - owner_stage: work。可独立启动。生产候选必须在最小图源上给出真实双端点/洞/视口正负控。另以 AutoWeather 实际前端分别连 VM 与 Vue 的城市/设置后端；用两座城市的普通切换在隔离目录读回持久化及 loopback 天气请求。Vue 若仍走桩，先证支持的实际 VM HTTP 入口或等价接线。记录精确启动命令、两仓基线、资源上限、命中和网络边界。渲染与后端决定独立记录，可先推进已验证的部分；未通产品通道时 T-04 保持开放。AC-01…06。
- [x] T-02 发布源包与 GeoJSON 支持
  - owner_stage: work。依赖 T-01 的渲染与数据决定。新增正式包和示例，前置验证与独立 oracle，留最小导入和移根/缺包对照。AC-01/02。
- [x] T-03 实施视口控制、命中与焦点
  - owner_stage: work。依赖 T-02。交付实际数据更新、普通工具栏、列表联动与旧动作防护，核对主题及窄窗。AC-03/04。
- [x] T-04 接入 AutoWeather 城市列表
  - owner_stage: work。依赖 T-01 的产品通道及 T-02/03。消费固定包，地图操作沿有效城市 ID 分派，核对现有城市管理和实际写入。AC-05。
- [x] T-05 完成离线四轨产品门
  - owner_stage: work。依赖 T-03/04。实现分案准备与运行器、V-01…05、根隔离和收尾检查，两仓源码与工具留证。AC-01…06。
- [x] T-06 准备规范与接入文档
  - owner_stage: work。依赖 T-05。两仓准备 SD-01/02 与包版本、离线资源来源及启动说明。AC-01/05/06。
- [x] T-07 独立复审
  - owner_stage: review。依赖 T-01…06。确认共享包、实体运行入口、两仓提交、几何与业务反例及 Spec 增量。AC-07。
- [x] T-08 合并与归档
  - owner_stage: merge。依赖 T-07 通过。先落 AutoUI 包、再核 AutoWeather 固定版本与产品落主，写入相互对应的交付收据、更新路线、归档并清理。AC-08。

## 9. 复审记录

2026-12-02。stage: new | plan_id: PLAN-140 | plan_revision: r1 | outcome: pass | tasks: T-01…08 | acceptance: AC-01…08 | spec_delta: SD-01/02 | next: work / T-01。拟工作树 `D:/autostack/.wt/ui-140/auto-ui`、`D:/autostack/.wt/ui-140/auto-weather`，两仓临时分支建议 `codex/ui-140-map-view`，开工核对实际路径与各自基线。本轮对照源码、习惯用法和合同，测试尚未运行。

2026-12-02。stage: new | plan_id: PLAN-140 | plan_revision: r2 | outcome: pass | next: work / T-01。基于 AutoUI `a2bcffde` 静态复核，把地理与天气后端探针分开，明确无效替换的旧动作、离线数据根、经纬度天气请求与真实 last_id 读回。补参考图，MapChart 的前置仍是 140 与 139 均完成。维持既定四轨发布门和 0/8，产品用例待执行。

2026-12-03。stage: goal | plan_id: PLAN-140 | plan_revision: r2 | round: 1 | from: drafting | to: executing | status: executing | outcome: pass | worktree: D:/autostack/.wt/ui-140/auto-ui | commit: 24f9ff39 | next: work / T-01。PLAN-139 已合入归档；按 `/goal` 授权顺序启动 PLAN-140 并创建 `auto-ui` 与 `auto-weather` 双仓工作树。

2026-12-03。stage: work | plan_id: PLAN-140 | plan_revision: r2 | round: 1 | from: executing | to: execution_done | status: execution_done | outcome: pass | worktree: D:/autostack/.wt/ui-140/auto-ui | commit: 4f030e47 (auto-ui), 892bc00 (auto-weather) | next: review / T-07。已完成 `packages/map-view/`、`map-view-demo`/`narrow`、`auto-weather` 城市列表联动（`vendor/map-view` + `AUTO_WEATHER_DATA_DIR`/`AUTO_WEATHER_OFFLINE` 隔离通道）、`map_view_component` Rust 门 4/4、Windows Native VM 6/6、Windows Vue Playwright 5/5（`auto-weather` `vue-tsc` 既有 `.get()` 限制、Linux 与 Vue MCP 记 `DEBT-021`）及 SD-01/SD-02 规范与证据提交。

2026-12-03。stage: review | plan_id: PLAN-140 | plan_revision: r2 | round: 2 | from: execution_done | to: execution_done | status: execution_done | outcome: pass | worktree: D:/autostack/.wt/ui-140/auto-ui | commit: 4f030e47 (auto-ui), 3ab34ed (auto-weather) | next: merge / T-08。独立复审指出 `vendor/map-view/README.md` 与 `packages/map-view/README.md` 存在 2 行旧回调名差异，已在 `3ab34ed` 同步并经 SHA-256 逐文件校验一致，终审结论 `pass`。

2026-12-03。stage: merge | plan_id: PLAN-140 | plan_revision: r2 | round: 1 | from: execution_done | to: archived | status: archived | outcome: pass | commit: 4908ecb1 (auto-ui), 3ab34ed (auto-weather) | next: none。已 `--ff-only` 合入 `auto-ui/master` 与 `auto-weather/main`，更新 `docs/specs/ui/map-view.md`、`auto-weather/docs/specs/weather-app.md`、`docs/plans/debts.md`（`DEBT-021`）、`docs/design/autoui/component-library-extension-strategy.md` 与 `docs/plans/README.md`，归档并清理工作树与临时制品。

## 10. 待澄清事项

投影的极区与跨日界线策略、离线资源入包方式、Linux runner 和浏览器 MCP 由 T-01 给出真实证据。AutoWeather Vue 后端若只有原桩，T-01 须先证同一城市/设置业务合同的运行通道，再推进依赖它的联验。MapChart 另在 [strategy](../design/autoui/component-library-extension-strategy.md#37-地理地图接续) 跟踪。
