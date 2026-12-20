# H1.5 与 H1.6 · 头部控制和测量

2026-12-15 · 本轮只用通用三维模型和分组统计。没有使用待审查的角色图片。工程状态见[路线图](../design/autographics/age-human-2-roadmap.md)，输入的用途和发布边界见[资源说明](age-human-m1-sources.md)。

## H1.5　FLAME 2023 Open 表演控制

**表情与姿态已实测，原始身份基待核验。** [官网](https://flame.is.tuebingen.mpg.de/)的 Open 下载地址在当前环境返回登录页。实际使用 [Callable 明确标为 FLAME 2023 Open 的公开几何数据](https://github.com/callabledev/callable-lipsync/blob/08a9b3c6e31ee67f2362f2c4afc4666133f44c82/README.md#L408)。[数据布局](https://github.com/callabledev/callable-lipsync/blob/08a9b3c6e31ee67f2362f2c4afc4666133f44c82/examples/browser/assets/flame.json)中 8,952 点的前 5,023 点属于头模。只读取这一段和完全位于这段内的 9,976 个三角面。忽略附加结构与颜色，未执行发布者的脚本。没有取用其语音、影像、演示动画或其他网络权重。

来源和署名为 FLAME 2023 Open © Max-Planck-Gesellschaft，依据 [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) 与[官网 Open Model 条款](https://flame.is.tuebingen.mpg.de/modellicense.html)。Tianye Li、Timo Bolkart、Michael J. Black、Hao Li、Javier Romero，[Learning a model of facial shape and expression from 4D scans](https://doi.org/10.1145/3130800.3130813)，ACM TOG 2017。AGE 裁掉再分发包附属网格，用 NumPy 以双精度计算静止和四个单项姿态的几何。

[获取脚本](human_m1/head_fetch.py)按对应提交的 Git 对象和 SHA-256 校验数值数据，来源和摘要写入本地 `artifacts/age-human-m1/head/open-report.json`。[计算脚本](human_m1/head_demo.py)使用 100 路表情、36 路关节姿态修正、5 关节回归和线性蒙皮。每次只改变一组输入，其余都回到默认值。以中性姿势为基准计算三维点位移。

| 单项变化 | 全表面 RMS，mm | 最大位移，mm | 复位后最大误差，mm |
|---|---:|---:|---:|
| 下颌绕 X 轴 0.12 rad | 2.833 | 15.249 | 0 |
| 第一个表情系数 1.4 | 1.768 | 8.302 | 0 |
| 双眼绕 Y 轴 0.24 rad | 1.284 | 3.157 | 0 |
| 颈部绕 Y 轴 0.23 rad | 19.828 | 29.619 | 0 |

张口时双眼高权重点的最大位移为 0.000048 mm，改变视线时眼球低权重点的最大位移为 0.000695 mm。高、低分别指双眼蒙皮权重之和大于 0.99、小于 0.01。四组位移向量线性独立。这些数据验证参数响应和复位，不证明眼球与眼睑在任意姿态下都无穿插。

再分发版未包含身份形变基，程序明确拒绝传入身份系数。H1.6 改用 Anny 的同拓扑头部，并将独立测试证据分开存放。任何向 FLAME 拓扑转移所得的身份也要注明来源。

### 后续完整 Open 版复验

[官方转换器](https://github.com/Suraj-Bhor/flame_to_flame_open_converter)区分普通版与 Open 版。获准下载原始 Open 压缩包后，在项目根目录执行以下命令。只使用来自官方的可信文件。脚本独立核对包摘要和内层模型的[外部版本指纹](https://github.com/smk762/argus-mask/blob/main/lam/preflight.py#L17)，限制解码类型并检查数组维度。遇到不同版本应先审查数据。未实测完整 Open 文件，不能据此认定完整模型已可用。

```powershell
$p = 'artifacts/age-human-m1/deps/flame/FLAME2023Open.zip'
python -B docs/research/human_m1/head_open.py $p --sha256 (Get-FileHash -LiteralPath $p -Algorithm SHA256).Hash
if ($LASTEXITCODE -ne 0) { throw 'Open model verification failed' }
python -B crates/autographics-prototype/tools/human_m1/bake.py artifacts/age-human-m1/official-check --full-open --ssaa 2
```

原包验证依次激励 300 个身份轴，核对声明位移、复位、身份矩阵的秩、加上 100 个表情轴后的联合秩和首末通道混合。通过才写入 `head/open-controls.npz` 和 `head/full-open-report.json`，与公开版分开保存。`--full-open` 复核原包模型摘要、探针摘要和身份报告，缺失即停止。该开关只切换动作来源，四个人的身份仍保持 Anny 拟合值，便于在同一批样本上比较动作。

`python -B docs/research/human_m1/head_open_test.py -v` 的 6 项[接口测试](human_m1/head_open_test.py)已通过。输入为公开版表演和内存中的合成身份方向，能识别失活、重复、线性相关、通道错位及复位异常。这些测试不提供原模型验证证据。要复验真实原包，先完成[工作区准备](age-human-m1-results.md#复现)，再执行上方两条 Python 命令。

## H1.6　Anny 原生头部和独立留出

[量体程序](human_m1/head.py)使用 [H1.4 已拟合的四套身体](age-human-m1-body.md)和[中国成人统计摘录](age-human-m1-cn.md)。对照 Anny 0.6.2 的原始 MPFB2 控制面，保持 13,380 点的顺序、米制坐标和 A 姿态。控制头宽、头高、下巴高度、双眼平移、两种鼻宽、下巴前突及鼻垂直缩放共 8 个有界通道。在毫米制五项残差外加入系数幅度惩罚，使用原生头部平移通道保持站姿身高。口型和微笑单独调用 Face Units 的形变目标。

标志点采用零起点的控制网格编号。头宽在原始颅顶区域取横向范围，排除耳廓。头高由头顶至 780 点的垂高近似。下脸长度使用 5072 至 780 的直线距离。瞳距以两侧眼角中点间距近似。鼻宽在鼻翼附近的 8 个对应点上量横宽。选取固定解剖位置能减少搜索到下颌底或颈部的风险。完整顶点组写入 `head-report.json`。这些点位未经人工解剖标注复核，眼角中点与真实瞳孔可能有偏差。

表内数值均为毫米，带符号的误差取模型值减目标值。按 AGE 的静止轴向投影，不对每例做独立眼耳平面重定位。国标留出的面宽和鼻尖深度均不参与拟合，前者用颧弓区域 X 跨度，后者取鼻尖和后脑 Z 差。

| 标识 | 五项拟合最大绝对误差 | 留出面宽误差 | 留出鼻尖至枕后误差 |
|---|---:|---:|---:|
| f1 | 0.051 | +4.53 | −7.83 |
| m1 | 0.044 | +7.05 | +17.79 |
| f2 | 0.050 | +4.17 | −10.23 |
| m2 | 0.039 | +7.24 | +15.07 |

仅对年龄范围匹配的两组与 SizeChina 独立研究的平均头模量值对比。眉间点用 237，鼻根点用 132，耳屏点用 5478、12077 的平均 Z。对照数值来自不同样本群体，不能转述为个体扫描拟合精度。

| 标识 | 面宽误差 | 眉间至枕后误差 | 鼻根至耳屏误差 |
|---|---:|---:|---:|
| f1 | +1.59 | −9.24 | −11.51 |
| m1 | +3.61 | +15.61 | −3.96 |

**实际限制。** 直接拟合的五维在本样例的 1 mm 工程容差内，站姿高度和头颈影响区外位移为零。留出侧面误差可达 17.79 mm。现有五项不能唯一确定前后深度。下一轮应预先定义独立纵深约束并保留新的评估样本，避免用已看过的误差反复调整同一套数据。

## 复现与旧版对照

完成 H1.3、H1.4 并保留 Anny wheel 后，按顺序运行。[验证脚本](human_m1/head_verify.py)检查版本、源几何、拟合回读、姿态复位、控制独立性及 7 个拒绝样例。计算和回读不依赖模型服务。

```powershell
python -B docs/research/human_m1/head_fetch.py
python -B docs/research/human_m1/head_demo.py
python -B docs/research/human_m1/head.py
python -B docs/research/human_m1/head_verify.py
```

工作区 `artifacts/age-human-m1/head/` 生成 `open-probes.npz`、四份 Anny 结果，以及 `open-report.json`、`head-report.json` 和 `head-check.json`。每例检查头颈区 8,742 个三角形在中性、张口和微笑时均无零面积。自交、表情自然程度、融合后尺寸和视觉表现须结合 H1.7、H1.8 另行判断。

原始 MakeHuman 控制点 297 与 5225 的 Z 差为 24.63 mm，旧 HMQ1 同一对顶点仅为 1.29 mm。这个局部轮廓差异说明静止态转换也可能显著改变鼻颏关系，不能只凭四边形点序相同判断原始轮廓得到保留。
