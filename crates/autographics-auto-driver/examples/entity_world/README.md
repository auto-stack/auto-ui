# AGE 3D 游戏窗口中的实体

从 `crates/autographics-auto-driver` 运行示例。

```powershell
cargo run --bin age-3d-window -- examples/entity_world --backend av --postfx
```

两座风向仪共用一份 `vane.age3d.json`。左侧的 `west` 替换 `main.at` 中的同名方块，右侧的 `east` 独立放置。两者有各自的起始相位。中间的机器人来自 `assets/charger.glb`，旋转关节带动 `hand_r` 上的 `assets/crystal.gltf`。晶体的网格和颜色贴图分别存放在 `crystal.bin` 和 `crystal.png`。这些文件由仓库的 `crates/autographics-prototype/examples/relay/tools/make_assets.py` 生成。整个场景共用游戏的相机、灯光、后处理和深度缓冲。

窗口先查找 `main.at` 所在目录，再查找工程根目录。推荐使用 [`entities.age3d.at`](../entity_atom/entities.age3d.at)，也支持 `entities.age3d.atom`、`entities.age3d.json5` 和本例的 `entities.age3d.json`。每个目录只放一个入口。若同一目录有多个入口，窗口会列出冲突文件并停止加载。资源路径相对选中的实体清单解析。没有清单时保留原场景。纯 `--instancing` 模式没有光照管线，使用本示例时选择 `--postfx`。

另有一个[只用文本描述资产的 Atom 工程](../entity_atom/README.md)。两套示例各自独立，可直接运行。

同名单体节点仍负责碰撞和拾取。渲染变换按“宿主姿态 × 清单局部变换”计算，替换时可用局部变换对齐模型轴心。独立实体默认使用清单变换。调用 `LightingEnvSession::set_node_pose` 或 `set_view_space_pose` 后，下一次场景更新会应用新姿态。通过 `play_entity_clip("west", "rock", 0.18)` 切换片段，淡入时间的单位是秒。可用 `entity_transform` 和 `entity_joint` 查询更新后的世界矩阵。

以下命令分别验证窗口离屏输出，以及同名替换、姿态更新、片段切换、缩放窗口、网格缓存和重置。

```powershell
cargo run --bin age-3d-window -- examples/entity_world --backend av --postfx --size 960x540 --smoke-frames 24 --smoke-out target/vane.png
cargo test --lib entity_world_shares_the_host_frame_and_retains_meshes
```
