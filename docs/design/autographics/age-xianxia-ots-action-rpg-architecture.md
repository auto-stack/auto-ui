# AGE 3D《仙侠秘境》（Xianxia Secret Realm）L2 架构升级设计：类原神清透国风 + 越肩立体动作 RPG

- **文档状态**：Active（L2 架构总设计；Phase 1 随 `PLAN-206` / `PLAN-064` 启动）
- **视觉定位**：**清透国风写意（Genshin-inspired Luminous Stylized PBR）** —— 明快通透天光、浮空云海仙雾、柔和边缘光与清雅玉青/金色系，告别早期“方块拼接 + XZ 平面 2D 挥砍”原型。
- **战斗与视角范式**：**越肩（Over-The-Shoulder, OTS）半第三人称动作战斗**（结合《战神》《黑神话：悟空》《最后生还者》），兼顾近战空中连段、360°/俯仰瞄准施法、御剑自由飞行与立体跳劈/浮空敌人对抗。

---

## 一、现状与核心瓶颈分析

1. **资源准入卡死外部高模（`authoring/assets.rs:694-716`）**：底层着色器 `lighting_env.wgsl` 已预留完整 5 贴图 PBR（`albedo/normal/roughness/metallic/emissive`）与 GPU 蒙皮（`skinning.wgsl`），但安全准入层仍限制为“无贴图纯色、不透明、单面、≤8 资源 / ≤8MB”，导致 Tripo3D / Blender 导出的高精 `.glb` 无法直接加载。
2. **渲染层次缺失**：主光照管线缺少方向光实时阴影（Cascaded/PCF Shadow Map）与地形多材质混合，地面缺少接触阴影与深度感。
3. **视角是简单居中 Orbit，非越肩动作视角**：`camera_controls.rs` 缺少右肩偏移、弹簧臂防穿墙、右键瞄准拉近与 3D 目标锁定。
4. **战斗仍在 XZ 平面**：角色、法术、敌人均缺乏真正 3D 高度空间机动与全向弹道。

---

## 二、3D 资产生成与导入工作流选型（Blender vs Tripo3D vs AI 概念图）

| 途径 | 适用资产类型 | 成本与可用性 | 引擎管线适配（Phase 2 目标） |
| :--- | :--- | :--- | :--- |
| **Tripo3D Web / API** | 主角道袍人物、妖兽/Boss 雕像级高模、复杂灵兽/法宝 | Web 版每月约 **200 免费积分**（非商用）；Pro 约 **\$20/月**（3,000 积分含商用权）；API 按量充值（约 \$0.10–0.40/次，支持支付宝/Stripe） | 直接输出带 PBR 贴图的 `.glb`，通过 Phase 2 管线降面（15k–45k tris）与纹理限幅（≤2048px）后导入 |
| **Blender Headless CLI** | 飞檐仙亭、牌坊山门、石阶栈道、松柏竹林、武器飞剑、碰撞简模、骨骼绑定与权重修整 | **免费开源**（本机目前未安装，安装后可由 AI 编写 Python 脚本无头生成/批量减面/导出标准 `.glb`） | 极适合规则/中式古建与 Tripo3D 模型的二次减面、绑骨、导出动画剪辑 |
| **Nano Banana / 2D 概念图** | 主角/Boss 三视图概念稿、风格化贴图（青石纹、苔藓、符文阵图） | 内置 `image-generator` 立即可用 | 可作为 Tripo3D Image-to-3D 的高清输入底图，大幅提升国风造型一致性 |

### Phase 2 `.glb` 准入契约目标
- 支持 `baseColorTexture`、`metallicRoughnessTexture`、`normalTexture`、`emissiveTexture`（PNG/JPEG 内嵌或伴随资产）。
- 支持 `doubleSided`（披风、飘带、树叶）与 `AlphaMode::Mask`（植被镂空，带 cutoff）及 `AlphaMode::Blend`（半透明剑气/护罩）。
- 资源预算分级：单场景支持最多 32 个材质资产 / 128MiB 几何+纹理预算，单模型顶点数上调至 262k（场景资产）/ 128k（角色/道具），并提供一键 Python/Blender 规范化检查工具。

---

## 三、五阶段渐进式演进路线

### Phase 1（当前执行：`PLAN-206` / `PLAN-064`）：越肩视角与全 3D 立体战斗底座
- **引擎底座（`LightingEnvSession` / `wave3.rs` / `interaction.rs`）**：
  - 新增 `camera_ots_offset`（右肩视角偏移，主角居画面左 1/3，中心准星直指右肩前方射线）、`camera_distance_override`（自由调节/瞄准拉近臂长）、`camera_terrain_clearance`（弹簧臂防地形穿地）、FOV 动态切换。
- **全向鼠标控制（`age-3d-window.rs`）**：
  - 为 Action 模式开启与 CS FPS 同级的高可靠指针捕获（`DeviceEvents::Always` + `CursorMoved` 回中双通道兜底，支持鼠标/触控板/RDP）、`Esc` 两段式释放与方向键视角兜底。
  - `[RMB]` 按住进入**越肩法术瞄准（OTS Aim）**，紧缩焦距与灵敏度；`[MMB]` / `[Tab]` 切换 **3D 目标锁定（Lock-On）**。
- **御剑飞行与 3D 立体战斗（`action.rs`）**：
  - 地面疾跑 + 跳跃 + **二段云步跳** + `[F]` 切换 **御剑自由飞行**（`W/S` 沿 3D 摄像机视角方向前后俯仰飞行，`Space` 爬升，`Ctrl/C` 降落，`Shift` 剑气加速）。
  - **全向 3D 法术系统**（`1/2/3` 切换，`RMB/E` 朝准星 3D 射线任意方向发射）：
    1. `[1] 灵剑气斩（Celestial Bolt）`：高速全向剑气弹，锁定状态下带轻微追踪；
    2. `[2] 万剑归宗（Sword Barrage）`：3 道扇形追踪飞剑齐射；
    3. `[3] 破穹剑诀（Skybreaker Lance）`：高伤穿透激光剑枪，命中可将空中敌人击落破防。
  - **立体敌人与二阶段空中 Boss**：`AerialWisp`（4.5m–11.5m 高空盘旋、俯冲扑击与高空灵弹齐射）、`LeapingStalker`（地面高速包抄 + 抛物线高跳扑杀）、`SkyBoss`（一阶段地面蓄力跳跃震击 + 猩红新星；HP < 60% 进入二阶段**御空升天**，盘旋高空俯射与空降重击）。
  - **3D 空中/地面近战连段与完美闪避**：近战斩击按 3D 球域判定支持空战，`[Q]` 在敌人蓄力末段或弹幕临近时触发**完美闪避**（短瞬顿帧 + 回复 30 灵力）。

### Phase 2：高精 PBR GLB 管线、实时阴影与 Blender/Tripo3D 资产落地
- 解禁 `assets.rs` 与 `render3d` 的完整 PBR 贴图加载（albedo/normal/roughness-metallic/emissive、`doubleSided`、`alphaMask`）。
- 接入方向光实时阴影贴图（CSM/PCF Shadow Map），解决漂浮感。
- 提供 `tools/import_xianxia_glb.py`（结合 Blender CLI 自动减面/居中/贴图烘焙）导入首批 Tripo3D/Blender 国风主角、Boss、飞剑、山门古亭模型。

### Phase 3：骨骼动画状态机、动作顿帧、破防与刀光拖尾
- 打通 `.glb` 多动画剪辑状态机与交叉混合（`Idle / Run / Sprint / Jump / DoubleJump / SwordFly / Combo1-3 / Cast / Dodge / Hit / Stagger / Death`）。
- 增加敌人架势/破防条（Stagger Gauge）、真实 Hitstop 顿帧、摄像机微震与动态刀光丝带（Ribbon Trail）。

### Phase 4：清透国风写意渲染、多图层地形与风动植被
- 在 `lighting_env.wgsl` 增加风格化国风选项：可调柔和边缘光（Rim Light）、亮部通透高光与空气透视，保持接近《原神》的明快仙境质感。
- 增加地形高度/坡度混合（草甸、青石、山岩、苔痕）、GPU 实例化风动松柏竹林与灵草、以及多层漂浮体积云海。

### Phase 5：多区大秘境串联与多阶段空地协同 Boss 战
- 构建“山门云阶 → 翠竹剑坪 → 凌霄祭坛”立体大地图无缝推进、法宝装备切换与完整音效/音乐氛围。
