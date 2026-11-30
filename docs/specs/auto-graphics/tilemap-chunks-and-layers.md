# AGE 二维图块地图

PLAN-099 的已交范围是共同引擎与 AGE AV。作者项目由普通 Node 源与工程相对资源组成，使用 `age-map-player <project-dir>` 打开 `main.at` 与同目录模块。在窗口中按空格执行一个世界 Tick。可用 `--gfx-tick <function>` 选择入口模块内的无参 Auto 图形回调。

## 作者与宿主接口

资源模块使用 `let room = map2d.load("maps/room.json")`。从入口导入 `use resources: room`，在 `view-2d` 内声明同一资源的两条 `tilemap` 行。每行必填 `asset`、`layer`、`camera_x`。层号是 0 或 1，`order` 缺省为 0。相机 x 是有符号 32 位世界格，可用常量或引用当前实例的 int 模型字段，如 `.camera_x`。同一地图的两层共享相机，宿主提供竖直起格与视口大小。

共享编译器解析资源原模块、检查名义端口与字段类型，并保留源跨度。宿主通过 `observe_tilemap_rows` 读取 AV 实例字段和同一份声明投影，再校验资源清单与实际 PNG。扩展能力为 `age2d.tilemap.v1`，加载符号为 `age.map2d.load.v1`，名义结果 `TileMapAsset` 的身份字段是原地图文件 SHA-256 文本与原字节数。

## 文件与资源上限

| 项目 | 首版边界 |
| --- | --- |
| JSON 地图 | `version: 1`，源字节至多 4 MiB，`origin` 为 16 格对齐的有符号世界坐标 |
| 数据格 | 64×64、两层，每层 4×4 块。每个 `chunks` 条目用 `layer,x,y` 标识，`cells` 按行优先且恰好 256 项 |
| 单格 | `visual` 为 null 或 `{atlas,tile}`（图集槽位与 0..255 号图块），`solid` 是独立的布尔碰撞位 |
| 图集 | 1..8 张工程相对 PNG。清单钉 `path,sha256,width,height`，尺寸为 16 的倍数且至多 256×256，展开为 RGBA8 的 16×16 切片；单张源文件至多 4 MiB |
| 活动范围 | 最多 4 个去重空间块、8 个带层块、2048 图块 quad。地图独有的 GPU buffer 至多 16 MiB |
| 稳定身份 | 块键为地图 SHA-256、layer、cx、cy、generation。格使用向下整除，负格 -1 属于块 -1 |

Asset 保存原编码与块索引。每 Tick 只解码当前候选需要的新块，其他已在当前代驻留的块可复用。层与块的绘制排序使用层号、order、行、列。第 0 层绘于角色之前，第 1 层绘于角色之后；现有 sprite pipeline 依相同纹理的连续梯次画 instanced quad。

## 同 Tick 与失败语义

候选的视觉和碰撞取同一份地图坐标与块快照。两层固定位合并参与 UI058 segment、sweep、移动及 sprite 发布，缺少图块视觉的实心格仍参与碰撞。地图碰撞返回 ID 为 128 加地图行优先格索引，普通行身份与每回调 32 credits 继续使用 UI058。图块自身只拥有格数据和批绘信息。

候选的 AV 图形回调、CPU 准入和 GPU 纹理检查完成后，才更新已接受 AV 状态及画面。错误的资源、图集身份、块长度、第五空间块、超预算和过时代数按对应 `tilemap.*` 类别拒绝。旧代回调在上传前拒绝。空视口释放驻留块与贴图；关窗释放会话、视图、surface 与该代显式持有的资源。外部显式纹理 pin 释放后资源终止。

## 适用验证

AutoUI 原型与 driver 均有 `plan099_map` 测试。Windows 原生窗口验证与同源 Node 的 AV 实例、GPU 像素及负控在归档计划中记录精确来源和结果。AC 和 A2R 的地图能力由各自的后续波次接收，AG031 独立收联合验收。
