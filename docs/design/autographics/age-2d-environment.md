# AGE 2D 环境编辑与运行时

## 打开项目

在 AGE Studio 顶部选择 **Environment**，或用下面的命令直接进入环境编辑器。WindRest Haven 的游戏目录也提供 `launch_environment.cmd`。

```powershell
cargo build --release --manifest-path crates/autographics-auto-driver/Cargo.toml --bin age-2d-window --bin age-2d-studio
& .\crates\autographics-auto-driver\target\release\age-2d-studio.exe --project ..\age-examples\games\windrest-haven --environment
```

| 操作 | 方法 |
| --- | --- |
| 切换地图 | 顶部左右箭头。每张地图在本次会话中分别保留未保存的编辑和撤销记录 |
| 浏览 | 中键拖动画面，滚轮缩放 |
| 绘制 | 左侧选植物和圆形或方形笔刷，按 B 后左键拖动 |
| 擦除 | 按 X 后拖动 |
| 局部风区 | 按 W 或选择 Wind。按 N 后拖出矩形，拖动内部移动，拖动四角缩放，按 Delete 删除选中风区 |
| 物件投影 | 按 P 或选择 Props，在画布点选物件或从左侧列表定位。右侧选择 Off、Scene 或 Custom |
| 预览 | 空格暂停或播放风动。底部时间滑杆预览日影变化。按 G 隐藏或显示辅助线 |
| 撤销与重做 | Ctrl+Z 和 Ctrl+Y 操作当前地图的历史。一次画笔、风区拖动或滑杆拖动各记一步 |
| 保存 | Ctrl+S 或 Save environment 一起保存所有已修改地图。保存前若项目文件已在外部变更，编辑器将停止写入 |

保存会更新 `project.json`。从项目目录启动游戏即可加载新配置。独立 EXE 含打包时的资源快照，后续改动需要重新导出。

## 在画布上编辑局部风区

1. 切换到 **Wind**，点击 **Draw region** 后在有草的地方拖出一个矩形。可以从任意角起笔。按 Esc 取消待绘制状态。
2. 在右侧 **Local wind** 调整角度、强度和边缘过渡宽度。箭头指示风向，内框到外框之间为过渡带。调到零强度可以做出避风区域。风速和阵风仍由 **Scene wind** 控制。
3. 点击左侧风区列表可让镜头定位到该区域。重叠处优先应用列表上方的风区，使用 **Raise** 和 **Lower** 调整顺序。选中被覆盖的区域后可以直接拖动它。
4. 打开风动并按 G 隐藏辅助线，观察草叶在风区内外的变化。按 Ctrl+S 保存所有地图上的改动。

## 单独调整一棵树或一栋房子的阴影

1. 切换到 **Props**。悬停时显示黄色外框，点选后显示绿色外框和地面锚点。若物件重叠，可从左侧按名称定位。列表只包含项目中已放置的物件，运行时脚本临时生成的物件不写入项目。
2. **Off** 关闭当前物件的阴影。**Scene** 清除独立设置并跟随场景。**Custom** 复制此时的场景预设，后续调整只影响所选物件。左侧 **Custom** 筛选器可快速找出已有独立设置的物件。
3. 在 **Custom** 中选择阴影类型。Contact 和 Blob 可以调整贴地范围与透明度，Projected 可以调整方向、长度、透明度和柔和度，Combined 同时提供投影和贴地影参数。
4. 开启 **Follow sun** 后拖动下方时间滑杆，观察清晨、正午和夜间的阴影。想改整张地图的预设时，切回 **Brush** 并使用 **Scene shadow**。

## 配置与继承

`environment` 可写在项目根或 `zones.<地图名>` 下。地图级配置整体替换根配置，缺省字段使用引擎默认值。未声明环境的旧项目沿用 `sun_shadow_dir` 和 `multimesh_wind`。以下示例用于一片带野花的草地。

```json
{
  "environment": {
    "ground_tiles": ["grass", "meadow"],
    "replace_scatter": true,
    "seasonal": true,
    "interaction_radius": 0.78,
    "wind": {
      "angle": 12,
      "strength": 0.1,
      "speed": 1.85,
      "gust": 0.4,
      "regions": [
        {"min": [8, 2], "max": [12, 8], "angle": 35, "strength": 0.16, "feather": 1}
      ]
    },
    "shadow": {
      "mode": "combined",
      "angle": 29,
      "length": 0.52,
      "opacity": 0.5,
      "softness": 1,
      "contact_size": 1,
      "contact_opacity": 0.45,
      "follow_sun": true
    },
    "foliage": [
      {"min": [2, 2], "max": [7, 6], "species": "grass", "density": 7, "height": 0.91, "seed": 77},
      {"min": [3, 3], "max": [5, 5], "species": "wildflower", "density": 2, "height": 0.84, "seed": 135}
    ]
  }
}
```

### 植被

- 每笔以世界坐标 `min` 和 `max` 定界。`round` 默认开启椭圆裁剪。`density` 是单位面积的候选簇数，`height` 是草高基准。相同的 `seed`、范围及参数会生成同一批根。可用 `tint` 指定三个线性 RGB 乘数。
- `species` 可用 `grass`、`wildflower`、`reed`、`shrub`。内置图集每种有八个变体。每笔按顺序回放，`erase: true` 只清除已存在的根，后续可重画。
- `replace_scatter` 开启时忽略旧脚本生成的草，避免重复播撒。`ground_tiles` 按地块名及下划线前缀匹配，如 `grass` 包括 `grass_0`，空数组允许自由绘制。地形匹配读取最上层可见 Ground，耕地变化会立即生效。
- 每张地图最多保留 262144 个根，按 8 × 8 世界单位分块。投影高度低于 14 像素时按固定相位减少远景密度。每批最多绘制 32768 个实例，超出时继续分批。
- `interaction_radius` 是角色、NPC 和牲畜拨开叶片的半径，设为零可关闭。离开后由阻尼弹簧恢复，跳跃按离地高度减弱影响。

### 风与投影

- 风向和阴影方向都以屏幕向右为 0 度，顺时针增加。风强以植株高度为单位，速度为弧度每秒，阵风系数为 0 到 1。矩形区域按声明顺序覆盖风向和强度，`feather` 控制向内渐变宽度。列表从上到下对应配置数组从后到前。
- `contact` 根据物体底边生成贴地影，`blob` 生成柔边椭圆，`projected` 按当前帧透明度投影，`combined` 叠加贴地影和投影。物件的 `cast_sun_shadow` 开启场景预设，在物件上直接写 `shadow` 则启用单独预设。
- `length` 是投影长度与物高的比例，`softness` 为 0 时保留硬边。`follow_sun` 开启后以清晨 6 点的角度为起点，正午缩短，傍晚转至另一侧，深夜不画日照投影。

## 无窗口回放

将以下动作保存为 JSON 数组，通过 `age-2d-studio --work-dir <项目> --script <动作文件> --out-dir <输出目录>` 执行。示例只预览。要持久化改动，在最后追加 `{"op":"save_environment"}`。

```json
[
  {"op":"open_project"},
  {"op":"edit_environment","zone":"farm","camera":[0,8.5,14,8.4],"time":1.4,"hour":9},
  {"op":"foliage_stroke","patch":{"min":[2,14],"max":[4,15],"species":"wildflower","seed":77}},
  {"op":"capture_workbench","label":"farm","width":1600,"height":960}
]
```
