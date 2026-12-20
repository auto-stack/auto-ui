# 1.36 MiB 的雨港如何生成，以及 AGE 的验证结果

2026-12-13 · 本地工程静态核对与 AGE 原生实测

**结论**　Saltline 把几何、表面细节、关节动作、音效的生成规则随页面分发，把展开成本留给启动和渲染阶段。AGE 能采用同一种资产生产方法。本次在 AGE 做了原创可玩的 BREAKWATER，含原生引擎代码及内嵌字体的 Windows EXE 为 6.93 MiB。两者在关卡、素材、镜头和后期实现上有差异，没有逐像素或整款游戏等价的证据。

[运行样例](../../artifacts/breakwater/breakwater.exe) · [ZIP](../../artifacts/breakwater-windows-x64.zip) · [源码及操作说明](../../crates/autographics-prototype/examples/breakwater/README.md) · [实机截图](../../artifacts/breakwater/harbor.png) · [关闭反射](../../artifacts/breakwater/without-reflection.png) · [命中瞬间](../../artifacts/breakwater/action.png)

## 一、文件里有什么

核对对象为本机 `D:\github\saltline-fable-5.2\index.html`，SHA-256 为 `f34e6debbfa7526b72be2daa24595c2f195e102a7aede4f22e59138c99cd6852`。目录里只有 index.html、README.md 和 .git。含 .git 的 30 个文件合计 1,902,689 B。以下行号引用该版本，压缩后的单行很长，可在编辑器内搜表中标记。

| 统计对象 | 字节 | 解释 |
|---|---:|---|
| index.html 全文 | 1,423,569 | 1.358 MiB，含脚本、着色器、样式及 UI |
| Three.js 为主的脚本前段 | 701,818 | 用脚本 IIFE 到 `var oi={min:` 近似划分，包含打包辅助代码 |
| 其余脚本段 | 690,166 | 含玩法、素材生成逻辑、音效和 GLSL |
| 其余页面 | 31,585 | HTML、CSS 与脚本标签等 |
| 本机 Node 25.2 gzip 级别 9 | 446,438 | 压缩模拟，实际传输取决于服务器和客户端 |

第 5–6 行引入 Google Fonts。第 349 行能找到版本 180 以及 WebGLRenderer 的导出映射，第 4733 行实例化渲染器。这里走 WebGL 2。业务段检索没有发现外载 GLB、FBX、图片包或 Base64 素材；程序也确实存在下述具体生成路径。未对线上演示抓包，也没把浏览器、字体缓存或显卡驱动计入页面体积。

在 auto-ui 根目录执行下列命令可复算。脚本只读文本，既不执行第三方游戏也不连接网络。定位标记和配方字段针对该镜像，其他版本应重新确认。

```powershell
node docs/research/saltline-size-audit.mjs D:\github\saltline-fable-5.2\index.html
```

## 二、什么替代了单独的模型和贴图

| 对象 | 文件里保存的形式 | 运行时行为与核对点 |
|---|---|---|
| 场地、工业设施、建筑、背景 | JavaScript 的尺寸、局部坐标、颜色、重复规则和随机种子 | 4180 行 `Wi` 处理盒体倒角及法线，`ot` 生成圆柱及单位 UV，`By` 依材质与层等条件合并静态网格。5442、5449 行组织世界、远景、吊机和船舶 |
| 近景道具与手套 | 挤出轮廓、截面、倒角及子物体参数，配合少量图形标识 | 5928 行起可见挤出、指节造型与 Canvas 标识。6005–6054 行还有近景微划痕、磨损和雨滴的局部法线处理。相机靠近后，轮廓和高光依然能读出来 |
| 角色与动作 | 机械单位的几何、关节层级、绑定权重和状态变量 | 6054 行附近检索 `skinIndex`、`skinWeight`。部件可随骨骼刚性移动，地面单位按步态和地高调整腿部。第一人称手部姿态由插值、呼吸、步态和弹簧响应叠加。此场景没有展示一整套写实人脸、表情、毛发和全身布料资产 |
| 表面 | GLSL 材质函数与参数表 | 4780–4783 行一次输出底色、ORM、高度。5271–5279 行从高度邻域差分求法线。5283 行 `c3` 定义 29 组配方，涉及 27 个函数，`l1` 有 48 个命名材质。5442 行 `Gg` 按需生成、缓存并建立 mipmap |
| 标记与污渍 | Canvas 绘图、字体、文字与种子 | 5283 行附近绘制字体、镂空及磨损，5442 行组织标识图集。远近频率分开控制，避免拿一张大图覆盖整条路 |
| 天气、光照和镜头 | GLSL、渲染目标、相机变换、实例种子 | 4195–4338 行天空、环境光和软影；4344–4733 行 AO、体积光和后期；5483–5650 行水坑与投影反射；5814 行高档约 9,000 条雨线、260 条檐滴和 900 个水花实例 |
| 声音 | JavaScript 合成和事件调度 | 在业务段查找 `AudioContext`、`createBuffer`、`createGain`。合成时再分配声音缓冲 |

角色镜头也用独立预算。4180 行给出世界和近景的默认垂直视场 74° 与 54°，4733 行的合成主路径把近景深度映射到 0–0.05。高档预设还包含 4096² 影图、4× MSAA、24 步体积采样和每轴 0.5 的反射分辨率。低档关掉反射和 AO。实际帧还受动态分辨率及设备降档影响。仓库中旧的 AGE 对照设计把某些 AGE 参数写进了参考项目描述，这里以 HTML 为准。

### Three.js 的蒙皮和资产制作分别承担什么工作

本地 HTML 第 6054 行附近的构造器 `iu` 按预设父子关系和局部偏移建骨。它先把部件顶点放到绑定姿势，再把每个顶点的第一个骨骼索引写为所在部件的骨号，第一项权重赋为 1，其余项为零。`pm` 按材质装配并绑定。机械犬使用 20 个关节并配合地面高度和两段式逆运动学，飞行器使用 13 个关节。手部另有特定姿态间的顶点和法线插值。这里没有展示从任意人体网格推断解剖关节、再为整个人体生成柔性权重的流程。

Three.js 的 [SkinnedMesh](https://threejs.org/docs/pages/SkinnedMesh.html) 接受骨架及逐顶点的 skinIndex、skinWeight。[Skeleton](https://threejs.org/docs/pages/Skeleton.html) 可以计算已知骨骼的逆绑定矩阵。骨骼的位置和顶点受哪些骨影响仍需由制作工具、程序或导入模型提供。[glTF 蒙皮说明](https://github.khronos.org/glTF-Tutorials/gltfTutorial/gltfTutorial_020_Skins.html) 中的 JOINTS_0 和 WEIGHTS_0 表达了相同关系。

AGE 现有的 [GPU 蒙皮着色器](../../crates/autographics-prototype/src/render3d/skinning.wgsl) 支持四项权重。本次增加的 [模板拟合](../../crates/autographics-prototype/src/asset3d/templates.rs) 和 [权重计算](../../crates/autographics-prototype/src/asset3d/binding.rs) 在加载阶段提供这些输入。步骤是选择形体，拟合关节，生成逆绑定与归一化权重，再在每帧更新关节矩阵。游戏可保留配方。需要跨工具交换时可[导出带动画的 GLB](../../crates/autographics-prototype/src/asset3d/rig_glb.rs)。

## 三、把包体、显存和画质分开算

一个由 256 个像素覆盖 5 厘米的织物图案，在未降 mip 的纹理空间里等于 **5,120 texel/m**。512 像素覆盖 25 厘米的金属细节达到 **2,048 texel/m**。一张 4K 图铺满 40 米，平均只有约 102 texel/m。这些数值衡量纹理采样密度，实际可见细节还受投影、滤波、光照、UV 和屏幕分辨率限制。用几米尺度的渗水、锈痕和编号打断重复，才能兼顾特写与远景。

| 原项目画质 | 256² | 512² | 1024² | 2048² | 29 组全生成估算 |
|---|---:|---:|---:|---:|---:|
| High | 5 | 21 | 3 | 0 | 137.69 MiB |
| Ultra | 5 | 21 | 2 | 1 | 185.93 MiB |

沿用第 5442 行记账方式，对每组计算 `边长² × 4 字节 × 3 张图 × 1.34` 再求和。三张常驻图对应底色、ORM 和法线。ORM 将环境遮蔽、粗糙度、金属度依次装入 R、G、B。高度在生成过程中使用。Ultra 里单独升级的是沥青。这是全生成假设的估计值，未统计独立地面图、影图、几何、MSAA、反射、后期及生成中间缓冲，也没有测量实际驻留显存。

**Blender 与这条路线可以组合。** .blend 创作文件可能保留修改器、可编辑数据和打包图像。运行时的 GLB 可以只包含交付时需要的网格、材质引用、骨骼与动画。Blender 也能用几何节点、共享网格、平铺材质和实例。对于规则工业物体，保存少量可重复的参数很划算；有机造型、独特雕刻或需要表演的角色常适合单独制作再混合使用。导出的压缩网格也可能比复杂生成器更小。要比较速度，应固定视角、分辨率和画质，分别测冷启动、显存、上传量、CPU 与 GPU 帧时间。本次没有同一资产的 Blender 对照基准。

## 四、为什么直接让 AI 出一件“高清资产”容易失败

镜像 README 第 12–17 行转述了 Claude Fable 5.2、单次提示、约 8 小时及约 270 万输出 token 等说法，原文也注明未独立验证。仓库没有原始提示、逐步输出或工具轨迹。能核实的是交付物由大量生成代码构成。无法从最终页面确定 AI 具体怎样分工、是否多轮自检、是否用过图片参考。没有用户之前的模型或渲染参数，也不能把清晰度问题归因于某个 AI。

建议先做一个可复现的工业箱体验证，把下面五次出图都固定到同一台相机和相同分辨率。

1. **灰模**　检查近、中、远三个距离的轮廓、厚度、倒角、缝隙和接地关系。灰模就像纸盒时，先补会改变剪影或高光宽度的几何。
2. **材质球与斜光**　给 AI 明确的米制尺寸、贴图覆盖范围和种子，要求同一高度/磨损场派生底色、ORM 和法线。底色按 sRGB 上传，法线和 ORM 走线性数据。旋转灯光检查高光是否随视角移动。
3. **图案分层**　在几厘米尺度检查纤维、划痕和微法线，在几十厘米尺度检查拼缝和磨损，在数米尺度检查水渍、积灰、编号及不规则分布。标记应保留单独的像素预算。
4. **实机补光与运动**　依次启用环境反射、方向阴影、接触遮蔽、湿面反射、雾和调色。移动相机检查远处细线闪烁、法线走样与图案滑动。检查法线 mip 归一化、斜视角过滤、渲染比例和过强的 Bloom。
5. **交付验收**　输出固定机位 PNG、动作帧、资源统计和关闭单项效果的对照帧。只看到一张概念图，无法检验背面、UV、骨骼、遮挡和动作连续性。

可直接给代码模型的实验任务如下。

> 用 AGE 的米制坐标实现一个可复用的雨天设备箱。提供灰模、PBR 和湿面三种模式。保留箱体倒角、边框及门缝的真实几何，紧固件共享网格。用同一个固定种子和高度场生成可平铺底色、ORM 和法线，另外生成编号和大面积污渍。固定在 0.4、2、10 米三个观察距离截图。输出生成时间、共享网格数、材质贴图尺寸和渲染统计。若近景发糊，先逐项检查采样密度、法线、光照和动态分辨率，再决定改哪一项。

## 五、AGE 的可复用改动

AGE 原有 `MeshPipeline`、`LightingEnvFrame`、`MeshStore`、实例化、PMREM、三平面采样、第一人称独立投影、SSAO、Bloom、调色、FXAA 与导航网格均用于这条路线。相同的底层 GPU 能力允许实现相似的算法。Three.js 管理的场景层级、材质变体、深度、批次、动画和后期仍需映射成具体的 AGE 数据和渲染步骤。

| 代码 | 本次补充 | 约束 |
|---|---|---|
| [hard_surface.rs](../../crates/autographics-prototype/src/render3d/hard_surface.rs) | 可复用圆角盒、空心圆柱，输出位置、法线、索引、UV 和缓存键 | 规则硬表面单元，非通用 CAD 内核 |
| [procedural_pbr.rs](../../crates/autographics-prototype/src/render3d/procedural_pbr.rs) | 单套 PBR 支持至 4096²。4K 使用 16 个带边界的分块。CPU 共享 ORM 像素，不默认复制一张 AO | 当前仍同步读回再上传，4K 三张 RGBA8 含 mip 约 256 MiB |
| [AGE 模板与蒙皮](../../crates/autographics-prototype/examples/asset3d/RIGGING.md) | 由静态网格拟合人形、四足或四轮车，柔性顶点最多四权重。可输出动画 GLB | 形体类别和方向需要指定，比例偏差可用关节坐标校正 |
| [lighting_env.rs](../../crates/autographics-prototype/src/render3d/lighting_env.rs) | 相同 ORM 的粗糙度与金属度绑定共享 GPU mip 链，阴影支持 512–4096，可选镜像相机、半分辨率 HDR 颜色及深度目标 | 单一水平反射面，场景须显式标记接收批次；反射天空及不透明 lit 网格，排除近景、透明物、粒子、定制绘制与分簇点光 |
| [lighting_env.wgsl](../../crates/autographics-prototype/src/render3d/lighting_env.wgsl) | 反射面下方裁剪、视角与粗糙度控制反射、动态雨滴波纹、24 步方向阴影采样光束 | 方向光束为表面片元路径，没有还原原项目的整套半分辨率体积后期 |
| [sky.wgsl](../../crates/autographics-prototype/src/render3d/sky.wgsl) | 6 层噪声云，主视角和镜像共用动画时间 | 解析天空上的程序化云层，PMREM 不会逐帧重烘云层 |

这些扩展通过 Rust 的 AGE 核心 API 暴露。调用者应通过 `LightingEnvFrame::admit` 构造，再用 `with_shadow_size`、`with_light_shafts`、`set_clouds`、`set_wet_plane` 以及 `InstancedLitBatch::with_wet_surface` 开启。只靠直接构造旧结构体字面量的仓外代码需要迁移。未增加 Auto 语言和编辑器侧的声明语法。未逐项移植原作的 MSAA、动态画质、动态模糊、敌人 IK、关卡与任务逻辑。样例采用独立设计的潮汐站、能量感应器、机器人动画和清场撤离任务。

## 六、实测与复现

Windows x64 · NVIDIA GeForce RTX 4060 Ti · Vulkan · 1600×900 · 发布构建优化级别 s，去除符号。代码直接调用 AGE，未嵌入网页或加载 Three.js。

| 指标 | 结果 |
|---|---:|
| 8 个 Rust 样例文件，含逻辑、HUD、音效和测试，不含引擎 | 87,358 B |
| 新增外部模型、图片、录音文件 | 0 B |
| 复用仓库内嵌 Fira Mono Medium | 173,516 B |
| 含运行代码和字体的 EXE | 7,261,696 B |
| EXE、说明、字体许可的 ZIP，截图不在包内 | 2,902,183 B |
| 共享网格、生成材质及标识、静态实例 | 6、14、3,029 |
| 初始主视角实例数，包含雨线与近景 | 7,795 |

| 同机位，三轮各 240 帧 | 帧耗时，ms | 中位数 | AGE 3D 统计的绘制次数 |
|---|---|---:|---:|
| 动态平面反射开启 | 4.52 / 4.29 / 4.42 | 4.42 ms | 95 |
| 动态平面反射关闭 | 3.85 / 4.30 / 3.93 | 3.93 ms | 67 |

测试在首帧、着色器创建及 PNG 读回后开始计时，固定机位，只推进视觉时钟，循环末尾等待 GPU 完成，取每轮总耗时除以 240。包含 CPU 组织绘制与 GPU 执行，排除窗口呈现、垂直同步、输入、音频和完整游戏模拟。统计来自 `Render3dStats`，不代表设备所有后期及 UI 调用总数。每轮的执行环境会波动。这里不能推导整局 FPS 或相对 Three.js 快慢。

启动后仍需要显存。仅 2048² 沥青的三张 RGBA8 图含完整 mip 就约 64 MiB，4096² Depth32Float 影图为 64 MiB，800×450 的 RGBA16F 反射图与深度图合计约 4.12 MiB。以上为格式算术，不是驱动实测峰值。空间优势来自参数化和复用。

验证共 30 项，覆盖几何与缓存键 3 项、后期 4 项、程序化烘焙 4 项、PMREM 3 项、近景与光照 3 项、mipmap/采样 3 项、AO/投影/阴影 4 项、反射/天气/ORM 3 项、游戏逻辑 3 项。另做 Windows 隐藏窗口一帧呈现检查和离屏截图。通关测试按实际场景碰撞体模拟输入，未做真人长时间手感或音频试听验收。

用[构建说明](../../crates/autographics-prototype/examples/breakwater/README.md)中的 PowerShell 环境进入独立 workspace，按以下命令复查。单任务链接可减少峰值内存。

```powershell
cargo test -j 1 --locked --lib hard_surface
cargo test -j 1 --locked --release --example breakwater --test wet_plane --test plan220_aaa_postfx --test plan221_procedural_pbr --test plan222_pmrem_ibl --test plan223_ibl_viewmodel_weathering --test plan225_mipmaps_and_anisotropy --test plan230_stage1_aomap_triplanar_viewfov -- --test-threads=1
```
