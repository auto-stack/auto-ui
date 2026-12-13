# AGE 3D 旗舰赛车 World Tour 体验强化设计（Forza Horizon / NFS 风格）

> **状态**：已完成（2026-12-13）  
> **母路线**：[AGE 3D 旗舰示例可玩化攻坚路线图（Route A）](age-3d-flagship-playability-overhaul.md)  
> **目标游戏**：`age-examples/showcases/ai-3d-games/arcade_rally_3d`  
> **桌面宿主与物理底座**：`auto-ui/crates/autographics-auto-driver`（`age-3d-window`）+ `auto-ui/crates/autographics-prototype`（`agp`）

---

## 1. 竞品调研与核心体验映射（Forza Horizon / Need for Speed）

结合《极限竞速：地平线（Forza Horizon）》与《极品飞车（Need for Speed）》系列的核心爽点，梳理出从当前 F1.7“可跑闭环原型”跃升至商业切片级体验的 8 个关键支柱：

| 支柱 | 竞品参考机制 | 本次架构落地策略 |
|---|---|---|
| 1. **高精度载具资产** | 分体轮拱切口、空气动力学碳纤维套件、独立风挡座舱、多辐轮毂+打孔刹车盘+卡钳 | 升级 `tools/rally/cars/` 为 56 截面 × 36 点 Catmull-Rom 放样、轮拱几何避让、内衬与细节件（≤16,000 tris / ≤16 primitives / 车身 + ≤3,200 tris / 轮毂） |
| 2. **车库 Autovista 展厅与经典车库** | 聚光灯旋转展台、左右切换、参数对比条（速度/加速/操控/刹车）、即刻试驾 | 新增 `garage/` 展厅场景与 `RaceFlow::{Garage, TrackSelect, Racing, Results}`；9 台高区分度车型与专属调校/声浪 |
| 3. **动态发车格随机排位** | 赛前双列错位发车格随机抽签（避免永远孤立领跑或固定位置） | `agp::gameplay3d::racing::grid` 基于 `SplitMix64` 在起跑线后方双列生成发车格，`reset_vehicle` 随机落位 |
| 4. **拟人化 AI 赛车手（Drivatar）** | 多人格风格（精准/激进/防守/莽撞/顺滑/新秀/机会主义/老将/均衡）、走线优化、超车、防守、失误、尾流 | `agp::gameplay3d::racing` Frenet 虚拟载具 + 迭代松弛赛车线 + 曲率/加减速速度曲线 + 多车上下文交互，经 `set_node_pose` 驱动波次 2 物理体 |
| 5. **差异化赛道规模与多地貌世界巡回** | 海岸、峡谷、高架、沙漠、霓虹都市、晴空草原、浮空群岛，按赛道宽窄匹配同场车数 | 7 条世界赛道（5/6/7/8/10 车同场），各自独立生物群落建筑、地面质感、雾效与天空基调 |
| 6. **宽容且富手感的转向调校** | 高速不过度敏感翻车、线性渐进回正与可调灵敏度 | `VehicleHandling` 运行时参数结构 + `arcade_gt()` 恒定侧向加速度限幅 + 三档 `Low / Medium / High`（`T` 键实时切换） |
| 7. **Horizon / NFS 赛场演出与反馈** | 4 视角切换（`C`）、特技连击（漂移/擦肩/超车/飞跃/尾流）、尾流加速、错向警报、起跑灯架、战绩塔 | `RaceDirector` 实时判定 + `IcedSurface` HUD 战绩塔/连击/灯架 + 本地最优圈速持久化 |

---

## 2. 总体架构与跨仓边界

```text
age-examples (内容与构建层)
 ├── tools/rally/                     # 模块化程序化生成包 (mesh, spline, tracks, cars, emit)
 │    ├── cars/loft.py & wheel.py     # 9 台高精跑车 & 专属轮毂 GLB (CC0 原创致敬建模，无商标 Logo)
 │    ├── tracks/                     # 7 条赛道控制点、斜坡倾角与生物群落场景
 │    └── emit.py                     # 输出 game.json + garage/ + src/ + stages/*/main.at
 └── showcases/ai-3d-games/arcade_rally_3d/
      ├── game.json                   # cars[], drivers[], garage{}, stages[].rally.track.samples
      └── assets/cars/*.glb           # 车体与轮毂资产

auto-ui (引擎与宿主层)
 ├── crates/autographics-prototype (agp)
 │    ├── physics3d/vehicle.rs        # VehicleHandling + arcade_gt() + arcade_gear_curve_scaled()
 │    └── gameplay3d/racing/          # RaceTrack, racing_line, speed_profile, AiDriver, grid, standings
 └── crates/autographics-auto-driver
      ├── lighting_env_scene/
      │    ├── physics.rs & wave2.rs  # apply_host_poses() 驱动 wave2 运动学刚体与纯视觉节点
      │    └── racing.rs              # set_vehicle_handling() 与重开持久化
      └── bin/age_3d_window/
           ├── rally.rs               # RallyHudState, SteeringProfile, 2D HUD, Autopilot
           ├── race.rs                # RaceDirector: 随机发车格、AI 调度、特技连击、尾流、战绩塔
           ├── frontend.rs            # RaceFlow (Garage -> TrackSelect -> Racing -> Results) & 资源覆盖
           └── audio.rs               # set_engine_profile(v8/v12/w16/ev, pitch)
```

### 关键技术决策
1. **Wave2 宿主动态驱动**：原有 `rival_1..3` 依赖 `.at` 脚本表达式每子步求值，导致固定匀速且无法避让。改为 `.at` 中放置静态初始姿态，宿主通过 `LightingEnvSession::set_node_pose` 在每帧步进前同步物理 `kinematic` 刚体（`apply_host_poses`）及未绑定刚体的车轮网格（`apply_pose_map`）。保留 Stage 1 `car` 与四传感器名称/坐标，确保 `verify_wave2_gate.py --controls` 零回归。
2. **资源路径覆盖（Resource Overlay）**：为支持 9 台玩家车与随机分配的对手涂装而不复制 `7 × 9` 份 `.at` 源码，在 `mount_session` 读取 `resources.at` 后，通过严格解析替换 `let <binding> = model3d.glb("<path>")` 路径并同步传给 AV / AC / A2R 三端管线。
3. **无真实商标原则**：法拉利 LaFerrari、兰博基尼 Aventador SVJ、布加迪威龙、仰望 U9 Extreme、小米 SU7 Ultra 等车型采用原创致敬轮廓与通用圆形徽标盘，不含受保护商标矢量或文字。
4. **物理限幅与宿主转向预设解耦**：`VehicleHandling::arcade_gt()`（`lat_accel = 30.0`、`steer_gain = 1.35`、`high_speed_steer_scale = 0.45` 及前轮运动学摆角限幅 `1.25×`）已在物理层限制高速侧向加速度与侧翻风险；因此宿主 `SteeringProfile` 对 `Low`/`Medium` 仅保留平滑起手斜坡与适度衰减（`Low`: `atten=0.55, floor=0.40`；`Medium`: `atten=0.45, floor=0.50`），避免与物理限幅双重叠加导致高速推头撞墙，`High` 保留历史值。
5. **Blender 5.3 建模、共享硬点与 3D 场景资产预算（PLAN-212 / PLAN-070）**：
   - 采用本地 Blender 5.3.1 无头建模替代纯 Python 放样，由纯数据文件 `tools/rally/car_specs.py` 统一驱动 Blender 与清单生成器。
   - 新增 `MAX_SCENE_ASSETS = 32` 专用于 3D 已挂载场景 / `interaction-camera` / Wave2 / Wave3 去重 GLB 预算，保留 `MAX_ASSETS = 8` 约束作者器与旧资产门禁及 `MAX_RAW_TOTAL = 32 MiB`。
   - 9 款车型统一底盘硬点（`+Z` 车头、`+Y` 车顶、轮毂 `(±0.88, -0.13, ±1.32)`、半径 `0.35`、地面 `-0.48`、车长 `4.10–4.70` / `|x| <= 1.02` / 顶 `<= 0.82` / 底 `>= -0.42`）、不透明深色座舱玻璃、无内饰、卡钳随轮毂旋转，并在每关 `resources.at` 使用 `racer`/`racer_wheel` 与 `rival_car_k`/`rival_wheel_k` 绑定；默认 `coral_arrow` 严格保留 `arcade_gt()`，AI 对手 `CarPerformance` 缩放夹紧在 `±3%`。

---

## 3. 数据契约（`game.json` Schema 扩展）

- **`cars[]`** & **`default_car`**：
  ```json
  {
    "id": "laferrari",
    "name": "LaFerrari Tribute",
    "maker": "Maranello",
    "class": "S2",
    "model": "assets/cars/laferrari.glb",
    "wheel": "assets/cars/laferrari-wheel.glb",
    "color": [0.85, 0.08, 0.08],
    "stats": { "power_hp": 950, "zero_100_s": 2.6, "top_speed_kmh_real": 350, "weight_kg": 1365, "drivetrain": "RWD" },
    "ratings": { "speed": 9.3, "accel": 9.4, "handling": 9.2, "braking": 9.3 },
    "handling": { "cruise_speed": 46.0, "top_speed": 50.0, "boost_speed": 53.0, "aero_limit": 55.0, "accel_mult": 1.08 },
    "audio": { "engine": "v12", "pitch": 1.15 }
  }
  ```
- **`drivers[]`**：9 名预设车手（`id`, `name`, `style`, `skill`, `aggression`, `consistency`, `line_precision`, `defense`, `draft`, `reaction`, `late_push`, `color`）。
- **`garage`**：`{ "project": "garage", "turntable_speed": 0.45 }`。
- **`stages[].rally`**：新增 `field_size`、`ai_rivals: bool`、`respawn_drop`（默认 `6.0`）、`biome`、`grid: { first_row_gap, row_spacing, lateral, stagger }` 与 `track.samples`（256 点 `[x, y, z, bank, half_width]`）。

---

## 4. 分期计划总表

| 阶段 | auto-ui Plan | age-examples Plan | 核心交付 |
|---|---|---|---|
| 1 | **PLAN-210** (已归档) | — | `VehicleHandling` + `arcade_gt()`、三档转向灵敏度（`T` 键切换）、`rally.rs` 模块拆出 |
| 2 | **PLAN-211** (已归档) | **PLAN-069** (已归档) | `agp::gameplay3d::racing` AI 赛车手内核、`set_node_pose` Wave2 生效、随机发车格、9 名风格化 AI、6/6/4 车同场、`rally/` 包重构 |
| 3 | **PLAN-212** (已归档) | **PLAN-070** (已归档) | 56×36 高精车体与轮毂生成器（9 款车型）、Resource Overlay、分车调校、V8/V12/W16/EV 分型声浪 |
| 4 | **PLAN-213** (已归档) | **PLAN-071** (已归档) | `garage/` 旋转展厅、`RaceFlow` 前端状态机（选车/选赛道/难度/结算） |
| 5 | **PLAN-214** (已归档) | **PLAN-072** (已归档) | 新增 4 条世界赛道（沙漠 8 车、霓虹都市 10 车、晴空草原 7 车、浮空群岛 5 车）与通用跌落复位 |
| 6 | **PLAN-215** (已归档) | **PLAN-073** (已归档) | 4 视角切换、实时战绩塔、错向警报、尾流、特技连击系统、起跑灯架、撞击火花、本地记录持久化与 World Tour 总门禁 |

---

## 5. 验收策略

- **单元测试**：`agp`（`physics3d::vehicle`、`gameplay3d::racing`）与 `autographics-auto-driver`（`lighting_env_scene`、`age-3d-window`）全部针对性测试零警告通过。
- **跨端一致性门禁**：每期改动均须确保 `verify_wave2_gate.py --controls`（AV/AC/A2R 15 态零像素差）绿灯。
- **可玩性与性能门禁**：Release 编译 `age-3d-window.exe`；`verify_f1_rally_playable.py`（前 3 阶段）及最终 `verify_f1_rally_world_tour.py`（全部 7 条赛道、10 车同场 `avg_frame_ms < 16.6`、Easy 难度 7 赛道 Autopilot 均拿第 1 且 0 重生、Normal 难度进前半区、9 台车车库巡检与流程冒烟）全部通过，并对每期生成截图逐张人工/视觉审查。
