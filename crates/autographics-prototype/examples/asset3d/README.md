# AGE 程序化 3D 资产工具

[HM08 身份与换装](IDENTITY.md) 提供可展开的身份种子、五组体型混合、原生面部表演和两种可贴合外衣。从 [Atom 角色](human_identity.age3d.at) 开始。

[P4 人物生产](P4.md) 支持 HM08 参数化人体、可编辑四边形控制网格、独立披风与动态发片、[面部与对白](ACTION.md) 和 [静态模型重拓扑](RETOPO.md)。可直接运行 [P4 示例](human_p4.age3d.at)。

[P3 人物](P3.md) 在同一模板上增加肌肉轮廓与关节体积修正、口腔与独立表情、皮肤与角膜光照、发片与眉睫。可以从 [Atom 配方](human_p3.age3d.at) 开始，旧配方按原设置加载。

[P2 角色管线](P2.md) 从 [Atom 示例](human_p2.age3d.at) 开始。它涵盖程序化皮肤、动态表情、分槽换装、角色 LOD、静态 GLB 清理与测地蒙皮，并提供实机回归脚本。

[Human v1](HUMAN.md) 提供参数化人物、独立指骨和足部 IK。[人物实验场](human_lab.age3d.at) 可以直接预览。Blender 角色的多段动作可导入 [共享动作库](MOTION_LIBRARY.md)。

角色工作流见 [角色制作与验证](CHARACTER.md)。用 [六人实验场](character_lab.age3d.at) 调整体型和工装，用 `mesh-audit` 与 `motion-budget` 诊断 Blender 导出文件。

新项目可以用 [Auto 静态 Atom](ATOM.md) 统一编写世界、实体、材质、骨骼、动画和场景。建议源文件使用 `.age3d.at`。原 JSON 命令和配方继续兼容。

游戏工程可在 [统一实体清单](WORLD.md) 里为每个实体选用配方、GLB 或 glTF。参考 [Relay Dock 混合游戏](../relay/README.md)，使用 `play` 运行游戏，用 `replay` 验证通关、超时和重置。

AI 可以按照 [JSON Schema](../../src/asset3d/recipe.schema.json) 写配方，由 AGE 在本地生成几何、烘焙材质、组装建筑、采样动作并检查实机截图。模型接入只需能写文件、运行 CLI 和读取图片。工具本身不会请求云端模型或下载资源。

## 从工具包开始

Windows 版解压后可双击 `View-Humanoid.cmd`、`View-Quadruped.cmd`、`View-Vehicle.cmd`、`View-Station.cmd` 或 `View-Beacon.cmd`。也可以在工具包根目录打开 PowerShell，运行以下命令。

```powershell
.\age-asset.exe init my-scene.json
.\age-asset.exe validate my-scene.json
.\age-asset.exe view my-scene.json
.\age-asset.exe check my-scene.json review --masks subjects --ssaa 2
.\age-asset.exe check my-scene.json checks
.\age-asset.exe pack my-scene.json my-scene.bundle.json
.\age-asset.exe check my-scene.bundle.json verification --baseline checks
```

- `init` 写出可编辑的天球仪航标样例。只创建新文件。
- `schema` 把完整 JSON Schema 输出到标准输出。工具包附同一份 `recipe.schema.json`。
- `skeleton` 打印拟合后的骨架和动作。`figure` 导出静态示例 GLB，`rig` 给静态 GLB 添加骨架、权重和动画。`bake` 按独立分辨率输出 PBR 三图。参阅[自动绑定和高清贴图](RIGGING.md)。
- `validate` 用 CPU 检查数据、引用、网格、骨架、相机和展开预算。成功时标准输出含 stats、shots 和 size，无需打开显卡。
- `view` 打开 AGE 原生预览。左键拖动环绕，滚轮缩放，空格暂停，Tab 切换镜头，R 恢复当前镜头，Esc 退出。追加 `--smoke` 可验证隐藏窗口一帧呈现。
- `check` 在输出目录里写入各镜头 PNG、供 AI 和 CI 读取的 `report.json`，以及浏览器可打开的 `report.html`。保持报告和 PNG 在同一目录。重复检查会更新同名报告与截图，请为每项资产使用专门的输出目录。
- `check --masks subjects` 按世界镜头的 `subjects` 导出可见实体遮罩。每帧的 `subject_masks` 按实体 ID 给出相对 PNG 路径。使用红通道大于 128 计算覆盖，尺寸见 `mask_size`。开启两倍超采样时遮罩宽高为普通截图的两倍。默认不写遮罩。
- `pack` 合并库、剔除未用定义并重新读取校验，输出紧凑的独立 JSON。可以同时作为游戏运行数据和工具输入。已有不同内容的目的文件不会被覆盖。发布包无需附加截图和检查报告。
- `--baseline` 指向另一份已确认的截图目录。按镜头名和尺寸比较。缺图、尺寸变化或误差过大会失败，基线不会被本次检查更新。

进程返回 0 表示成功，1 表示图像检查未过，2 表示输入、设备、加载或写入错误。先检查返回值，错误详情可看标准错误中的 JSON。每次使用新输出目录可以避免误读上次生成的 PNG。

## 两种完整样例

| 样例 | 适合参考的做法 |
|---|---|
| [beacon.age3d.json](beacon.age3d.json) | 单文件，三个车削截面、复用刻度、实例化金属件与连续旋转 |
| [station.age3d.json](station.age3d.json) | 两个外部库，重复厂房、塔、工作台、湿地反射、程序化云层和四台机器人 |
| [station.lib.json](station.lib.json) | 建筑和材质定义，包含一个用来验证打包剔除的未引用材质 |
| [rover.lib.json](rover.lib.json) | 14 根刚性骨骼、288 个部件实例、scan 和 walk 动作 |
| [humanoid.age3d.json](humanoid.age3d.json) | 检修员，按 T 姿拟合，柔性手臂，挥手动作 |
| [quadruped.age3d.json](quadruped.age3d.json) | 救援犬，四肢交替与尾巴摆动 |
| [vehicle.age3d.json](vehicle.age3d.json) | 四轮车，独立轮组、前轮转向，2K 地面 |
| [crew.age3d.json](crew.age3d.json) | 三名检修员以不同相位行走，共享一份权重和一套 4K 纹理，可双击 `View-Crew.cmd` |

在工具包中，上述源文件位于 `examples` 下，独立配方位于 `bundles` 下。AI 任务模板见 [AI.md](AI.md)。

## 最小配方

```json
{
  "version": 1,
  "seed": 31,
  "meshes": {"unit": {"kind":"bevel","radius":0.07}},
  "materials": {"body": {"preset":"wood_crate","size":256}},
  "root": [
    {"mesh":"unit","material":"body","position":[-1.2,0.5,0],
     "repeat":{"count":3,"step":[1.2,0,0],"yaw":6}}
  ],
  "shots":[{"name":"front","eye":[2,1.9,5.4],"target":[0,0.5,0]}]
}
```

## 配方规则

1. **空间**。米制、Y 向上、XYZ 欧拉角用度，局部矩阵按缩放、旋转、平移应用。默认位置与旋转为零，缩放为一。几何中心通常位于原点。节点二选一，给出 mesh 和 material 或给出 module。
2. **库与模块**。libraries 按名称读取场景同目录的 JSON。一个库只包含 meshes、materials、rigs 和 modules 中的一项或多项。允许跨库引用，禁止命名冲突和递归模块。模块的 parts 是局部节点列表。把一扇窗做成模块，组合为一开间，再重复生成一栋楼。
3. **重复和种子**。repeat.count 包含第一份。第 i 份沿父空间 step 移动 i 次，turn 绕本地 Y 每份增加相应角度。要做环形阵列，请把部件在子模块内移离轴心，再重复旋转子模块。jitter 与 yaw 是对称的最大位置和角度扰动。repeat.phase 为每份增加的动画秒数。固定 seed 和节点顺序可复现布局。
4. **几何**。支持 box、bevel、tube、cylinder、sphere、cone、capsule、plane、torus、lathe。figure 按米生成三种静态形体，其余基础形状放在单位立方体里。plane 位于 XZ 平面，朝上。capsule 高 1、直径 0.5。lathe 用 2–64 个 [半径, 高度] 点绕 Y 轴旋转，高度严格递增，半径最大 0.5，只有端点允许半径 0。
5. **材质**。颜色用线性 RGB。省略 preset 可指定纯色、粗糙度、金属度及自发光。选用 preset 时，size 控制 64–4096 方形纹理，默认 256。seed 覆盖场景种子，wear 和 bump 控制磨损与法线。tint 在烘焙阶段应用，color 在实例阶段相乘。粗糙度和金属度也作为对应贴图倍率。同一场景内相同烘焙参数只生成一次，允许多种实例颜色。uv 是二维平铺次数，正数 triplanar 启用按世界位置投影，二者择一。运动件优先使用局部 UV。湿地需同时给表面 material 设置 wet=true 并在 environment 中提供 wet_y、正的 wet_strength。反射对应一个水平面。
6. **骨骼**。一个 module 可填 rig 和默认 clip，实例可覆盖 clip 或通过 phase 调整相位。带 bone 的 part 可以是单件或完整子模块。绑定矩阵从父到子累乘，父骨骼必须先声明。局部骨骼 offset 以父关节为原点。每个 rig 最多 128 骨、64 段动画。可用 template + fit 拟合骨架。直接网格部件用 skin 选择自动、平滑或刚性权重，一个顶点最多四个权重。skin 与 bone 互斥。
7. **轨道**。duration 以秒计，loop 默认开启。swing 用 amplitude 表示摆角，spin 做连续旋转，translate 做根节点平移。cycles 表示整段的周期数，轨道 phase 为初相角度。keyframes 与 translate_keys 使用按时间递增的 [秒,数值] 数组，用平滑 Hermite 插值。平移只允许根节点。走路样例为原地循环，游戏负责位移与碰撞。
8. **相机与质量**。分辨率默认 1280×720。shots 有 1–32 项，name 唯一且不区分大小写。motion=true 必须紧随同一 eye、target 和 fov 的不同时间帧。检测时锁定天气时间，避免将云和水波误判为角色动作。使用单一角色的同机位测试可以避免其他运动部件掩盖问题。

### 自动检查如何判断

| 指标 | 默认值 | 测量方法 |
|---|---:|---|
| 几何可见性 | 至少一个像素 | 在另一次深度测试中用白色几何和黑色背景计数，含地面，不含天空 |
| max_black_fraction | 0.97 | RGB 都不高于 6 的像素比例上限 |
| max_clipped_fraction | 0.35 | RGB 都不低于 250 的像素比例上限 |
| min_edge_fraction | 0.002 | 相邻像素亮度差至少 12 的水平与垂直边比例下限 |
| min_motion_fraction | 0.001 | 要求动作时，任意颜色通道变化至少 8 的像素比例下限 |
| max_baseline_mae | 0.04 | 指定基线时，逐像素逐通道的平均绝对误差除以 255 |

可在顶层 quality 按需覆盖各阈值。上述指标能发现空图、过曝、丢动作和回归等常见问题，无法判断艺术风格、局部穿插或动作是否符合设计。报告应结合特写和全景审核，接受基线前需确认画面符合目标。不同显卡或驱动间应以容差比较，不要求 PNG 哈希一致。

## 预算与运行成本

配方及库源文件合计上限 2 MiB，最多 16 个同级库，每类最多 128 个定义，模块嵌套深度最多 24。场景最多 65,536 个网格实例、16,384 根骨骼、2,048 个批次和 1,200 万个实例化三角形。相同网格按内容键共享，单批最多 16,384 个实例。PBR 纹理三图含完整 mip 链预算 256 MiB。该估算不含深度、阴影、后期和烘焙临时缓冲。

配方体积只反映分发数据。当前 GPU 烘焙仍有同步读回和上传成本，应在加载时完成。渲染帧重用已有网格和材质，CPU 更新骨骼挂接的实例变换和蒙皮矩阵，AGE 渲染器提交该帧的实例数据。独立权重合计上限为 100 万顶点。不同姿态的蒙皮实例独立占用批次。
