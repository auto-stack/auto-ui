# AGE W2-2 三维物理服务

`age3d.physics-rapier3d.v1` 将 AV 的 `view-3d` 声明映射到每个视口独享的 Rapier 世界。宿主使用 `rapier3d 0.36.1` 的 `f32` 与 `enhanced-determinism` 配置，按场景声明和实例索引的确定顺序创建刚体。图形侧以 `[x, y, z]` 和 `[x, y, z, w]` 交换位置与旋转。

## 声明与同步

| 声明 | 绑定及状态 |
|---|---|
| `physicsWorld3d` | 每视口一个世界。重力默认 `(0, -9.81, 0)`，固定步长默认 `1/60` 秒，有效范围 `[1/240, 1/30]`，每次调用默认最多推进四个子步。 |
| `rigidBody3d` | `target_node` 引用本视口中唯一的 `primitive3d`、`model3d` 或 `instancedMesh`。模式为 `fixed`、`dynamic` 或 `kinematic`。实例行按零基索引展开为刚体。 |
| `collider3d` | `body` 引用刚体声明。形状为 `box`、`sphere`、`capsule`、`cylinder`、`convex_hull` 或 `trimesh`。`is_sensor` 将碰撞体设为触发器。 |
| `characterController3d` | 通过胶囊体查询走坡、上台阶、沿墙滑移和探测地面，发布 `grounded`。 |
| `vehicleController3d` | 将油门、转向和刹车施加在四轮射线悬架上，发布底盘与各轮的位置和旋转。 |

挂载从场景初始变换创建物理对象。固定和运动学对象接受作者变换或显式定位命令。动态对象每个子步结束后发布物理变换。批实例按原索引将矩阵写回现有 GPU 实例缓冲，保留原绘制批次。游戏重启和场景卸载清理整个视口世界。

## 命令、消息与查询

命令输入包括 `ApplyImpulse`、`SetLinearVelocity`、`TeleportBody`、`CharacterMove` 和 `VehicleDrive`。普通图形行的实例索引使用 `-1`。动态刚体动作、角色速度和车辆控制以世界坐标解释，轮架初始位置相对于底盘。

求解器为碰撞起止及传感器穿越派发 `CollisionStart`、`CollisionEnd`、`TriggerEnter` 和 `TriggerExit`。事件绑定携带双方刚体名和实例索引，并按固定子步及稳定的对象顺序消费。射线和球体或胶囊体扫掠查询返回命中的刚体、实例、接触点、法线和行进距离。

单个世界最多包含 4096 个刚体和 8192 个碰撞体，单个三角网格最多 65536 个顶点。场景发布前校验尺度、网格、有限数值、名称和数量。步进与命令拒绝会保留上一份有效状态。
