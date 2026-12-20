# AGE asset3d 角膜材质 V2

2026-12-17 · 适用于 autographics-prototype 的 AGE 原生 GLB 导入、Atom 世界和近景渲染路径。[V15.2 验证记录](../../research/age-human-m1-face-v15-2.md)

## 资产接口

在 glTF 材质的 `extras` 声明布尔值 `age_cornea_v2`。默认为关闭，旧版眼球继续使用原着色路径。显式开启时必须同时启用 `age_eye_optics_v1`、`age_dermis_v1`、`age_skin_closeup_v1`。近景材质需为非金属并具有金属粗糙度纹理，不能同时设置旧人像或毛发图集标志。LOD 各档的 opt-in 标志必须一致。非布尔值、缺失前提和分档冲突会被拒绝。

当前[离线编码器](../../../crates/autographics-prototype/tools/human_m1/face_v152_eye.py)面向已有 V12 眼球图集，中心 (0.04, 0.045)，局部每毫米对应 0.002 UV。V12 对照岛中心为 (0.12, 0.045)。着色器按各轴距中心小于 0.031 识别，生产工具只写第一块，向外留到 0.035 边界。工具检查专用区域没有重叠三角形，拒绝已占用的 ORM 区域。导入器负责标志和依赖，通用导入时不会证明眼球拓扑或 UV 正确。

| 专用岛通道 | 解码范围 | 作用 |
|---|---|---|
| R | 1 + 2.5 R | 虹膜环带增益，保留瞳孔暗部 |
| G | 0.125 + 0.14 G | 角膜中心粗糙度，边缘过渡到 0.52 |
| B | 1 − 0.5 B | 眼白外缘及上下睑遮蔽的系数 |
| A | 1 + 1.5 A | 巩膜增益 |

通道以线性 8 位归一化值解码。眼球以外沿用原有的皮肤遮蔽、粗糙度、薄度与散射含义。保持顶点色所编码的半径、瞳孔和左右标识以及视线 UV。高光由实时灯光、视点和法线求得。角色配置使用[光学配方](../../../crates/autographics-prototype/tools/human_m1/face_v152_eye.at)，不宜直接编辑 ORM 字节。

## 验证与兼容

- [导入器测试](../../../crates/autographics-prototype/src/asset3d/import/tests.rs)覆盖默认关闭、合法开关、错误类型及依赖。对应[着色器](../../../crates/autographics-prototype/src/render3d/lighting_env.wgsl)只在专用图集内读取新参数。
- [光学验证](../../../crates/autographics-prototype/tools/human_m1/test_face_v152_eye.py)核对非眼区、动画及移动灯位。普通 GLB 查看器不实现 AGE 私有材质语义。未将开关推广为 Auto Node 通用 PBR 字段。
