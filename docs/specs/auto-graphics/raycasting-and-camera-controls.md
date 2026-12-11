# AGE 3D 射线拾取与相机控制

`age3d.interaction-camera.v1` 为 AV 的 `view-3d` 提供拾取和相机控制。场景中的 `primitive3d`、`model3d` 和 `instancedMesh` 可绑定 Bool 属性 `pickable`，缺省为 `false`。

## 射线拾取

调用方传入相对于视口左上角的逻辑像素和当前系统缩放倍数。宿主使用渲染表面的实际物理宽高转换到 wgpu 裁剪空间，使用已发布的视投影矩阵在 `z = 0` 和 `z = 1` 反投影。透视射线以相机位置为原点，正交射线以近面位置为原点。查询只接受近远裁剪面之间的命中。

查询先经过包围盒，再与绘制使用的索引三角面求交。宿主把射线变换到对象局部空间，保留世界距离参数，最终把点和法线转换回世界空间。返回最近命中。等距时以场景行名和实例索引决定顺序。实例索引从零开始，与 `instancedMesh.transform` 的 `i` 对应。每次查询最多处理 65,536 个实例和 500,000 个通过包围盒筛选的三角面。

## 相机控制

每个视口可声明一个 `cameraController3d`。同时声明 `camera3d` 时，由它提供垂直视场角。控制器用当前视口宽高计算纵横比，并更新渲染与拾取共用的相机。

| 模式 | 控制方式 |
|---|---|
| `orbit` | 鼠标拖动绕目标转动，滚轮缩放。支持自动旋转。 |
| `follow` | 追踪坐标或 `target_node`，按阻尼收敛至目标。 |
| `first_person` | 鼠标改变偏航和俯仰，WASD 在水平面移动。 |
| `fly` | 鼠标改变偏航和俯仰，WASD 沿相机轴移动，R/C 升降，Q/E 横滚。 |

自由视角缺省使用指针锁定。左键捕获指针，Esc 或窗口失焦释放。无控制器的视口可独立使用拾取。调整这类视口大小时，宿主提供的默认投影保留垂直视野，水平范围随纵横比变化。控制器在采纳更新前校验配置、输入和相机矩阵。

## 播放入口

- `age-3d-window <project> --interaction-camera` 启动实窗。
- `age-scene-player <project> <output.png> --interaction-camera` 生成离屏帧。依次应用 `--pointer-move X,Y`、`--pointer-down X,Y`、`--pointer-up X,Y`、`--look DX,DY`、`--wheel LINES`、`--keys WASD`、`--lock true`、`--resize WxH`、`--scale FACTOR` 与 `--step SECONDS`。相机步进消耗本次的鼠标增量与滚轮值，按键状态保持到下一次 `--keys`。
- `--interaction-json PATH` 输出当前物理尺寸、缩放倍数、最终相机和按输入顺序排列的拾取结果。无命中或单普通网格命中时，JSON 中的 `instance_id` 为 `null`。
