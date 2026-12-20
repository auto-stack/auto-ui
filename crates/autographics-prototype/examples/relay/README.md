# Relay Dock · 能量中继站

[手写 Atom 清单](relay.age3d.at) 和 [原始 JSON 清单](entities.age3d.json) 描述同一场景。使用 `age-asset play examples/relay/relay.age3d.at` 可以直接运行 Atom 版本。前者还示范了在同一工程混用 Atom 和 JSON 配方。整工程迁移见 [Atom 指南](../asset3d/ATOM.md)。

在 30 秒内操控救援犬收集三颗悬浮晶体，再回到左上角的橙色充电机器人旁。第一次移动才开始计时。靠近晶体时自动收集，三颗集齐后机器人会挥手。

| 按键 | 操作 |
|---|---|
| WASD 或方向键 | 移动 |
| 空格 | 暂停或继续 |
| R | 从头开始 |
| Esc | 退出 |

在 Windows 工具包中双击 `Play-Relay.cmd`。源码工程从 `crates/autographics-prototype` 目录构建。

```powershell
cargo build --release --locked -j 1 --bin age-asset
.\target\release\age-asset.exe play examples/relay
```

## 工程结构

- [实体清单](entities.age3d.json) 决定每个对象使用哪种来源。未写 type 时按扩展名识别。几何、材质、骨架和动画使用同一个 AGE 光照与深度通道。
- [游戏规则](relay.json) 指定玩家、目标、计时和场地边界。[游戏循环](game.rs) 与 [HUD](hud.rs) 编入工具中的示例播放器。玩家和道具交互使用 XZ 平面上的距离判定。机械装置和布景没有做全场刚体物理。
- `scout` 从 [四足配方](assets/scout.age3d.json) 生成模型、骨骼和权重。开始和停止移动会在 walk 和 idle 之间平滑切换。
- `charger` 与 `echo` 共享 [GLB 模型](assets/charger.glb)，含九根骨骼、三张内嵌 PNG 和两个片段。第二台保留面屏与发光图，改用程序化材质的法线、粗糙度和金属度，跟随第一台的手臂姿态。
- `signal` 用 [提灯配方](assets/lamp.age3d.json) 生成，挂在 GLB 的 hand 关节上。拾取物复用 [glTF](assets/crystal.gltf) 和外部 BIN、PNG。三个底座共享一份 [程序化配方](assets/pad.age3d.json)。
- 传统模型由本工程的 [生成脚本](tools/make_assets.py) 写成标准 glTF 2.0。游戏加载成品文件，运行不需要 Python 或 Blender。可以用 Blender 导出的同格式模型替换它们。替换后需核对节点、骨骼、动画片段和材质名称与项目引用一致。
- [平台](assets/deck.age3d.json) 由参数化几何、模块和可复用材质构成。编辑配方后重新运行即可查看。

## 验证和交付

在工具包目录运行以下命令，输出使用新目录。镜头检查会单独验证清单中 subjects 指定的可见实体。回放按 60 Hz 仿真步长向游戏循环提供方向输入，记录三个收集点、通关和超时，并检查重开状态。回放和实际游戏共用移动、碰撞、动画、HUD 与渲染代码。

```powershell
.\age-asset.exe validate examples/relay/entities.age3d.json
.\age-asset.exe check examples/relay/entities.age3d.json shots
.\age-asset.exe bundle examples/relay/entities.age3d.json release
.\age-asset.exe check release/entities.age3d.json verification --baseline shots
Copy-Item -LiteralPath examples/relay/relay.json -Destination release
.\age-asset.exe replay release run-01
.\age-asset.exe play release
```

`bundle` 仅包含实体清单、用到的紧凑配方及模型依赖。外部 glTF 文件保持相对路径。游戏逻辑、规则和可执行文件另行交付。修改模型内容、坐标轴或动作后，检查近景贴图、挂点、脚部接地和转场。已通过的技术指标无法判断这些美术细节。
