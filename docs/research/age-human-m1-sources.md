# H1.1 · AGE M1 输入与交付清单

2026-12-15 · 范围为本地离线拟合、AGE 验证与可携带的示例。把模型文件、代码、纹理和统计来源分开核对。只随样例提供本项目生成的资产和出处说明，禁止把整个缓存或下载页打进游戏。这里记录采用边界，获取和实测状态见[任务表](../design/autographics/age-human-2-roadmap.md)。

| 输入及版本 | 原始出处与条件 | 本轮决定 |
|---|---|---|
| 既有 AGE HM08 / HMQ1 | [MakeHuman a8bc2d54](https://github.com/makehumancommunity/makehuman/blob/a8bc2d54ff0ac92e78ff71431b1023eda42bf482/LICENSE.md) C 节的核心资产为 CC0 1.0。[三个原始数据文件、散列与署名](../../crates/autographics-prototype/src/asset3d/human/HM08.md) | 用已有网格、权重与 UV 作对照。该许可不涵盖应用代码、第三方衣服或材质。 |
| Anny 8f35dc2d | [NAVER 发布树](https://github.com/naver/anny/tree/8f35dc2df1c4062fd2fae86734f9705de50c0c2b) 将 Apache 2.0 代码与 CC0 的 MPFB2 核心资产、Face Units 分开。若分发代码需携带许可证、相关声明、变更说明与适用的 NOTICE。 | 只读本次核对的 CC0 数据，生成派生几何。保留来源及提交号。第三方拓扑和非商业扩展包不在本轮。 |
| FLAME 2023 **Open**，官网 2025-11 发布 | [MPI 官网](https://flame.is.tuebingen.mpg.de/)及[分版本条款的 Open Model License](https://flame.is.tuebingen.mpg.de/modellicense.html)。标识文件为 `flame2023_Open.pkl`。按 [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) 注明作者、许可链接和修改，保留来源，不添加限制。遵循官网对色情、虚假、误导、诽谤内容的限制。 | 只接受来源与版本可核实的 Open 模型。下载时若得到登录页，不能按模型使用。单独的面罩、贴图、拟合脚本以及普通 FLAME 2023 或更早权重均未纳入授权范围。无权重时禁止把其他头模结果标成 FLAME。 |
| [SOMA-X](https://github.com/NVlabs/SOMA-X)、[clad-body](https://github.com/datar-psa/clad-body)、[FaceScape](https://github.com/zhuhao-nju/facescape) | 前两项各自的 Apache 2.0 不扩展至外部模型。FaceScape 的数据限非商业研究。 | 文献对照，不导入代码、数据、训练权重或纹理。 |
| 中国测量标准、论文与公报 | 见[依据索引](../design/autographics/age-human-2-design.md)和 H1.3 的逐项来源。公开可读不代表允许转发整个数据库。 | 只记录有出处的少量汇总事实与定义。保留统计量、量纲、年龄、测量点与适用范围。游戏交付不附原始标准、逐人记录或扫描。 |
| 本地五张 AI 候选图 | 2026-12-14 选角初稿，尚未逐人确认。 | 仅供视觉选角。未用于拟合、量体或交付。 |

实际 Anny 输入为 [PyPI 的 0.6.2](https://pypi.org/project/anny/0.6.2/) 的 `anny-0.6.2-py3-none-any.whl`，SHA-256 为 `bad70bdc2be0dfa9880d60129c3a1339678f08f493184f637dc2825c3e27b8d2`。上表提交号用于查阅上游，重建以 wheel 摘要为准。包内 `data/mpfb2` 的核心数据与 Mika Suominen 的 Face Units 按 CC0 记录。Anny 的程序代码只在离线工具环境使用。

官方原档链接返回了登录页。本次另行核对 [Callable 的公开再分发说明](https://github.com/callabledev/callable-lipsync/blob/08a9b3c6e31ee67f2362f2c4afc4666133f44c82/examples/browser/README.md)与[数据布局](https://github.com/callabledev/callable-lipsync/blob/08a9b3c6e31ee67f2362f2c4afc4666133f44c82/examples/browser/assets/flame.json)。仅取 FLAME 2023 Open 几何与变形数据，Git blob `f82613dfafee5e789bc373a2958fdb59ce129542`，SHA-256 `6bf7806912248fb0902dc461da6ca054428ff04461dd3e2c1705177ef85086ef`。该版本没有原版身份基，不将其当成官方完整包。不使用其音频、推理模型、脚本和贴图。

若使用 FLAME Open 的派生几何，需在相应成果中标明 Max Planck Institute for Intelligent Systems、Li / Bolkart / Black / Li / Romero 的《Learning a model of facial shape and expression from 4D scans》及实际执行的拟合、转移、接合与材质修改。当前清单不授予额外权利。

复核时比对实际使用的输入散列、验证通过的版本和示例交付目录。源码、模型缓存与验证图分别存储。任何新来源先补充清单和使用边界。
