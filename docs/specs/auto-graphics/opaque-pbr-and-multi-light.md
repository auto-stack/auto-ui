# AGE 不透明 PBR 与方向光灯表

`age3d.opaque-pbr.v1` 是静态 3D 场景的显式配置。普通 Auto Node 的 `view-3d` 声明一个 `directionalSet`、一至四盏 `directionalLight`，并为每个 `model3d` 资产实例指定 `pbr`。资料入口沿用 [AGE 静态场景资产与材质导入](scene-assets-and-material-import.md)。不含 PBR 声明的场景继续走既有 [方向光与硬阴影](node3d-directional-light-and-shadow.md) 和静态资产配置。

## 作者接口

- 材质行 `pbrMaterial` 定义线性 RGB `base_color_linear` 与 `emissive`、`metallic`（0–1）、`roughness`（0.04–1）和可选的 `alpha`（默认为 1，只允许 1）。绑定 `pbr: imported` 时使用实际导入图元的基色、金属度和粗糙度，发光为零。具名绑定使用该行的因子。两种方式均支持资产的已准入 sRGB 基色 PNG。
- 每盏灯定义从表面指向光源的 `direction`、线性 `color` 和 `energy`（0–4），数值必须有限，方向必须非零。灯表定义线性 `ambient` 和世界坐标 `eye`。可选的 `shadow_caster` 是从零起算的灯序号。一个场景使用一个投射者、一个 2048² 深度贴图和同一设备。灯表及材质向量使用三分量 Float。
- 普通 Auto 表达式可读实例状态，AV 计算实际数值。编辑或事件先通过共同 Schema、共享 verify、AV 和宿主准入，再发布 GPU 场景。未知材质、缺失绑定、第五盏灯、多个投射者、半透明、法线贴图和不支持的资产材质均有明确错误。非有限值在提交 GPU 场景前拒绝，失败保留原场景和事件状态。

## 渲染与资源

颜色在 GPU 中以线性值计算。GGX 使用 roughness² 作为分布参数，Smith 项按入射和出射分别计算，Fresnel 使用 Schlick 近似，基底反射率从 0.04 随 metallic 插值到基色。环境项为 `ambient · base · (1 − metallic)`，再加发光和灯项。灯项乘入射余弦，阴影可见度仅乘指定投射者。分母最小值为 1e−6，零归一化向量得到零。基色纹理读取在线性域，sRGB 目标在写入时编码一次。

灯表、具名材质数和每批绘制数分别准入。具名材质最多 512 个，绘制实例最多 512 个。可选缓冲为 176 字节灯表加每绘制槽 32 字节，继续共享原网格和纹理身份。热变更复用同一设备的 PBR 管线、网格、已上传贴图和阴影贴图。卸载 PBR 时释放该配置的缓冲和管线。调整大小只重建对应的目标和深度附件。投射范围由场景的网格包围体得出，沿用旧端口 32 单位的半径上限。

## 验证范围

产品入口为 `age-scene-player <项目目录> <输出.png> --pbr`，可在末尾加 `--send EVENT` 运行作者事件后截图。省略 `--pbr` 时按旧配置加载。原型和 driver 的 `plan101_pbr` 用真实 GPU 核对解析 BRDF、独立颜色预期、逐灯贡献、阴影反控、两实例、拒绝恢复、设备世代和资源归还。旧单灯和旧静态资产另保留各自回归 oracle。

此交付覆盖共同实现与 AV 作者运行。AC、A2R 与 AGE 联合验收消费沿各自计划和正式后端验证。
