# AGE 3D 混合场景

世界实体可直接引用 [.agemotion 与配套 GLB](MOTION_LIBRARY.md)。每个实体单独保存动作、相位和关节偏移。通过 `joint_rotations: {left_eye: [0, 4, 0]}` 在采样、混合和重定向后追加局部 XYZ 角度。子节点、挂接和蒙皮共用调整后的姿态。详见 [人物与足部 IK](HUMAN.md)。

推荐新建 [entities.age3d.at](ATOM.md) 作为入口。下文的 JSON 示范同时展示 Atom 归一化后的字段结构。已有项目可继续使用 `.age3d.json`，两种源格式可以相互引用。

一个 `entities.age3d.json` 可以同时引用程序化配方、GLB 和带外部依赖的 glTF。每个实体有自己的位置、材质选择和播放状态。角色可以拿着另一份配方生成的道具，也可以把导入模型的姿势传给程序化角色。

[独立 Schema](../../src/asset3d/world.schema.json) · [配方与材质](README.md) · [骨架和自动蒙皮](RIGGING.md) · [AI 工作步骤](AI.md)

## 选择输入和交付形式

可直接运行 [Relay Dock](../relay/README.md)。项目里的 `charger` 和 `echo` 共用一个带蒙皮的 GLB。`echo` 覆盖指定材质并设置 `"keep_color_maps":true`，保留原有底色、发光图、透明模式和 UV，再使用程序化法线与 ORM。替换材质的 color 和实体 tint 依次乘到底色上。省略该选项时按完整材质替换。挂在 `charger.hand` 上的提灯来自独立程序化配方。

在既有 AGE 3D 光照项目中，将 `entities.age3d.json` 放在 `main.at` 同级，或放在包含 `game.json` 的工程根目录。前者优先。同名实体使用宿主姿态乘清单局部偏移，沿用宿主的碰撞和拾取代理。独立实体按清单渲染，碰撞与交互由游戏定义。宿主接管相机、灯光和时间，独立查看或检查时使用清单中的镜头和环境。纯 `--instancing` 模式没有光照帧，请使用光照路径。

| 目标 | 输入 | 命令 |
|---|---|---|
| 用参数生成零件、建筑、重复结构或模板角色 | 含 `root` 的 v1 配方 | `age-asset schema`、`validate`、`check`、`pack` |
| 保留美术制作的拓扑、UV、蒙皮、动作和表情 | `.glb` 或 `.gltf`，附本地依赖 | `age-asset validate actor.glb`、`age-asset view actor.glb` |
| 共用模型，在场景中挂接、替换材质、切换或传递动作 | 含 `entities` 的 v1 清单 | `age-asset schema world`、`validate`、`check`、`bundle` |

`pack` 把单份配方和库合成一个 JSON 文件。`bundle` 把混合场景、用到的配方和实际模型依赖写到新目录，保留 glTF 的相对路径，随后重新加载校验。模型和已制作的贴图按文件计入体积。交付时复制整个目录。游戏逻辑、可执行文件和检查报告另计。

## 从零搭建两个联动角色

以下示例假设 `age-asset` 在 PATH 中。使用 Windows 工具包时可把命令名改为 `.\age-asset.exe`。在同一个新工作目录内先生成一份带骨骼和动作的 GLB。

```powershell
age-asset figure humanoid static.glb
age-asset rig humanoid static.glb lead.glb
age-asset validate lead.glb
```

**1. 创建 `peer.age3d.json`。** 第二个角色直接用人形配方。先单独检查它的 `walk` 动作，便于分辨哪个关节的运动来自场景映射。

```json
{
  "version": 1,
  "meshes": {"suit":{"kind":"figure","plan":"humanoid"}},
  "materials": {"cloth":{"color":[1,1,1],"roughness":0.55}},
  "rigs": {"actor":{"template":"humanoid","fit":"suit"}},
  "modules": {
    "worker": {
      "rig":"actor","clip":"walk",
      "parts":[{"mesh":"suit","material":"cloth","skin":"auto"}]
    }
  },
  "root":[{"module":"worker"}],
  "shots":[{"name":"front","eye":[0,1.2,3.3],"target":[0,0.93,0],"fov":38}]
}
```

**2. 创建 `tag.age3d.json`。** 小灯的局部原点位于中心。挂接时用实体的位置调整它和手的距离。

```json
{
  "version":1,
  "meshes":{"ball":{"kind":"sphere"}},
  "materials":{"glass":{"emission":[0.06,1.8,2.2]}},
  "root":[{"mesh":"ball","material":"glass","scale":[0.14,0.14,0.14]}],
  "shots":[{"name":"lens","eye":[0,0.06,0.3],"target":[0,0,0]}]
}
```

**3. 创建 `entities.age3d.json`。** 左边的 GLB 挥手，右边的配方角色边走边模仿。灯随右边角色的左手移动。相机同时检查两个角色和灯。

```json
{
  "version":1,
  "materials":{"aqua":{"color":[0.7,1,1],"roughness":0.38}},
  "entities":[
    {
      "id":"lead","asset":{"source":"lead.glb"},
      "position":[-1.05,0,0],"clip":"wave"
    },
    {
      "id":"peer","asset":{"source":"peer.age3d.json","seed":17},
      "position":[1.05,0,0],"rig":"actor","clip":"walk","overrides":{"cloth":"aqua"},
      "retarget":{
        "source":"lead","weight":1,
        "bones":{
          "left_upper_arm":"left_upper_arm",
          "left_forearm":"left_forearm",
          "left_hand":"left_hand"
        }
      }
    },
    {
      "id":"tag","asset":{"source":"tag.age3d.json"},
      "attach":{"entity":"peer","bone":"left_hand"},"position":[0.15,0,0.075]
    }
  ],
  "shots":[
    {"name":"start","eye":[0,1.3,4.6],"target":[0,1,0],"fov":38,
     "subjects":["lead","peer","tag"]},
    {"name":"wave","eye":[0,1.3,4.6],"target":[0,1,0],"fov":38,"time":0.7,
     "subjects":["lead","peer","tag"],"motion":true}
  ]
}
```

**4. 检查并打包。** 输出目录 `dist` 必须尚未创建。检查返回值后再运行下一条命令。最终对打包结果使用同名镜头和原始截图作为基线。

```powershell
age-asset validate entities.age3d.json
age-asset view entities.age3d.json
age-asset check entities.age3d.json original
age-asset bundle entities.age3d.json dist
age-asset check dist/entities.age3d.json packed-check --baseline original
```

在源码树的 `crates/autographics-prototype` 目录中，可继续检查混合游戏工程。`play` 和 `replay` 读取项目目录，`check` 读取场景文件。`replay` 使用新的报告目录。

```powershell
age-asset validate examples/relay/entities.age3d.json
age-asset check examples/relay/entities.age3d.json relay-check
age-asset play examples/relay
age-asset replay examples/relay relay-report
```

## 组合规则

- **项目边界**由清单所在目录确定。`asset.source` 使用相对路径和 `/`，最长 260 字节，省略 `./`，不得出现 `..`、反斜线、绝对路径或网络地址。引用单份 `.age3d.json` 配方或 `.glb`、`.gltf` 模型。扩展名使用小写。模型内部的相对 URI 按模型所在目录解析，解析后仍须留在项目内。
- **资产类型**由扩展名决定。若填写 `asset.type`，配方用 `procedural`，模型用 `model`。`asset.seed` 只覆盖所引用配方的种子。多次引用同一来源和种子可以共享资源。每个角色都能有独立的播放时间。
- **分层**时，组合清单只声明实体、共享材质、环境、相机和质量阈值。几何、模块和骨架定义放在各自配方中。清单的 `libraries` 只能引入同目录的材质库。世界使用自己的 `shots` 和 `environment`，单项配方的布景几何仍会加载。可复用角色最好单独保存，不带摄影棚地面或背景墙。
- **坐标和时间**采用米、Y 向上、XYZ 欧拉角度、先缩放再旋转再平移。`phase` 是起始秒数，`speed` 是播放倍率。`speed: 0` 可冻结到指定相位。模型默认绑定姿势，配方默认使用选中的骨架实例动作。显式 `"clip":""` 回到绑定姿势。配方可用 `rig` 选定主骨架，默认取首个骨架实例，同名重复实例取第一个。模型通过导入节点名称挂接。
- **挂接**按父实体变换乘子实体局部变换。填写 `attach.bone` 后，以指定骨骼或模型节点的世界矩阵为父变换。没有骨骼时省略 `bone`，即可挂到实体根。关节名称必须能唯一解析，未命名导入节点使用 `node_索引`。实体顺序可调换，挂接和动作依赖合并后必须无环。
- **动作映射**写在接收方。`retarget.bones` 的键为目标关节名，值为来源关节名。例如 `{"wrist_L":"left_hand"}` 表示目标的 `wrist_L` 跟随来源的 `left_hand`。引擎在共同资产坐标系中取来源相对静止姿势的旋转，换算为目标父坐标系内的局部旋转。`weight` 从 0 到 1，默认 1。保留目标的局部位移、比例、未映射动作与表情。先统一两端模型的轴向和静止姿势，再检查关节扭转与脚底滑动。实体全局位移、手脚接触及 IK 由宿主控制。
- **材质**先查 `overrides` 的槽名，再查 `material` 的整体替代，最后保留原材质。配方槽名为材质 ID，模型槽名为原始名称，缺名时使用 `material_索引` 或 `material_default`。替代材质会覆盖原贴图与 PBR 因子并设为不透明。`tint` 逐通道乘最终颜色，保留顶点色，适合做轻量配色变化。需要模型原有 Alpha 混合时优先使用 `tint`。
- **相机**省略时使用 `overview`。建议明确设置主体、景别和采样时间。`subjects` 是可选的 1–16 个不同实体 ID。`check` 对每个主体单独做深度遮挡检查，`report.json` 的 `shots[].subjects` 记录可见像素数，零像素即失败。`motion:true` 与紧邻的前一张同机位、不同时间截图比较整帧。需要确认某个关节时，另做局部特写，避免其他角色的动作掩盖问题。

## 支持范围与资源预算

| 范围 | 上限和注意事项 |
|---|---|
| 场景清单 | 1–2048 个实体，最多 256 种来源和种子组合。ID 为 1–64 个英文字母、数字、下划线或连字符，区分大小写 |
| 配方和库 | 每份文档与自身同级库合计不超过 2 MiB。单份最多 16 个库，每种定义最多 128 项 |
| 混合渲染 | 最多 65,536 个实例、2,048 批、16,384 个骨骼、300 万唯一三角形、1,200 万展开三角形、100 万蒙皮顶点 |
| 单个导入模型 | JSON 4 MiB，原始依赖共 128 MiB，最多 32 个 buffer、64 张图片、512 个节点、100 万顶点、300 万索引。仅支持三角形和非稀疏访问器 |
| 蒙皮与动画 | 每个 skin 最多 128 个关节，每顶点最多四个权重。最多 28 个形变目标，形变数据上限 96 MiB。最多 16 个片段、128 个通道、8,192 个通道采样点。支持 LINEAR、STEP。导出时将曲线烘焙为线性采样，应用负缩放并检查重复节点名 |
| 纹理 | PNG/JPEG 每边最多 4096。支持内嵌图像与外部本地文件。同一材质采用共同 UV 集和变换。独立 AO 会合入粗糙度贴图的 R 通道。模型贴图与程序化 PBR 各有 256 MiB 含 mip 估算预算 |
| 交付 | 最多 4,096 条路径、512 MiB。避免文件名仅有大小写差别。模型依赖若在载入后被改写，重新载入后再打包 |

直接 `view` 已有动画的模型可以保留多节点层级。`rig` 给静态 GLB 新建骨架时另有单根、单网格和单位变换要求，见 [RIGGING.md](RIGGING.md)。压缩网格、数据 URI、外链网络资源和不支持的必需扩展需要在导出阶段转换为上述本地格式。

## Rust 宿主接入

`World::load` 在 CPU 解析依赖和拓扑。使用已有设备创建渲染器，或调用 `World::instantiate` 复用宿主的 `MeshStore`。可变状态由 `WorldInstance` 持有。下面的例子对应前面的三个实体，时间单位为秒。

```rust
use agp::{asset3d::world::World, renderer::device::GpuDevice};

fn preview(gpu: &GpuDevice, target: &wgpu::TextureView, format: wgpu::TextureFormat)
    -> Result<(), String>
{
    let world = World::load("entities.age3d.json")?;
    let mut renderer = world.renderer(gpu, format)?;
    renderer.instance.play("lead", "walk", 0.0, 0.25)?;
    let mut shot = world.shots()[0].clone();
    shot.time = 0.2;
    renderer.render(gpu, target, world.size(), &shot)?;
    let _hand = renderer.instance.joint("peer", "left_hand")?;
    Ok(())
}
```

宿主每帧调用 `set_transform(id, local)` 后，用 `animate(seconds)` 刷新姿势，再查询 `transform`、`joint` 或读取 `batches()`。采用 `renderer.render` 时会按 `shot.time` 自动刷新。`play(id, clip, now, fade)` 支持秒级过渡，可在过渡中途重新切换。`World::stats()` 暴露资源、动作和关节清单，`World::bundle` 返回新目录中通过重新加载检查的入口路径。
