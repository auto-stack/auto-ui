# AGE 3D P3.5 至 P4.3 实机记录

2026 年 12 月 14 日，在 Windows、NVIDIA GeForce RTX 4060 Ti、Vulkan 上运行 Release 版本。测试用 [Atom 角色配方](../../crates/autographics-prototype/examples/asset3d/human_p4.age3d.at) 和 [生产指南](../../crates/autographics-prototype/examples/asset3d/P4.md) 可复现实机检查。示例设计为风格化成年游戏角色。

[实机对照](../../artifacts/age-p4/delivery/index.html) · [面部特写](../../artifacts/age-p4/delivery/details/index.html) · [三人场景](../../artifacts/age-p4/delivery/crew/report.html) · [自动重拓扑](../../artifacts/age-p4/delivery/retopo/summary.json)

![三种体型与三段独立动作](../../artifacts/age-p4/delivery/crew/motion.png)

## P4.1 控制网格

[HM08 数据与授权](../../crates/autographics-prototype/src/asset3d/human/HM08.md) 记录三个输入版本和重建方法。从原始数据重烘焙，得到与内置资源逐字节一致的 593,492 字节。三种体型的 OBJ 面记录含 UV 索引逐项相同。三个控制面的包围盒高度约 1.626、1.787 和 1.948 米。修改体重和肌肉参数时验证手掌不会脱离手指，内侧腿部不会越过中线。验证静止、行走、挥手、抓握和深蹲的关节矩阵、权重归一与骨序。

| 测量 | 原始级 | 细分级 |
| --- | ---: | ---: |
| 控制点 | 13,380 | 53,514 |
| 四边面 | 13,378 | 53,512 |
| 边 | 26,756 | 107,024 |
| UV 坐标 | 14,517 | 55,784 |
| 边界、非流形、方向冲突与退化面 | 各 0 | 各 0 |

[原始级报告](../../artifacts/age-p4/delivery/body1/report.json) 和 [细分级报告](../../artifacts/age-p4/delivery/subdivision/report.json) 的闭合性只覆盖控制面。运行时会裁去靴内的脚部，动态头像路径还替换上部头颅。等级 0、1、2 近景示例分别绘制 175,310、108,692、57,852 个三角面，含附件和表演几何。近远往返后同一镜头的 PNG 哈希一致。截图按每边两倍采样后缩小，未测量连续游戏帧率。

## 分项结果

- [主场景](../../artifacts/age-p4/delivery/summary.json) 共 43 帧。Atom 和打包后参数的 10 对图像平均绝对误差均为 0。关闭实时披风、发片模拟与 LOD 后，直接渲染与重新导入的 GLB 在 4 个镜头中的最大平均绝对误差低于 0.0003791。文件有 5 段动画、24 个面部形变和 4 个关节修正。风力对照使用固定骨架，披风视角和发片视角的平均绝对误差分别为 0.02421 和 0.01025。
- [细节检查](../../artifacts/age-p4/delivery/details/summary.json) 共 9 帧。验证 4K 原生头部、表演头的中性姿态、六种情绪和单眼闭合。烘焙出三张 4096² 图集。侧面原生头仍有少量发片穿耳，眼睑、唇缘和皮肤高光仍呈风格化效果。皮肤是纹理空间的近似扩散，发片采用导向曲线与覆盖率过滤。
- 使用 Windows 本机离线合成的 4.407 秒对白提取 102 个关键点。示例使用前 32 个关键点，检查从静音到开口元音的变化。宿主可使用完整轨道。该方法根据声学特征估计口型，未测音素识别准确率，未在演示窗口播放声音。
- [外来网格路径](../../artifacts/age-p4/delivery/retopo/check/report.html) 共 2 帧。用 AGE 标准人形移除预置提示，重新展开 UV、推断 22 个标志点并按测地距离绑定。10,556 个三角面转换成 21,568 个四边面和 1,071 个图岛。全四边面输出会增加面数。此样例仅验证标准姿态，缺少覆盖任意扫描件和非人形的推断验证。

## 包体与复验

| 项目 | 字节 |
| --- | ---: |
| 单人 Atom 配方 | 4,100 |
| 打包参数 | 3,146 |
| 三人、展台和世界共五份 Atom 文件 | 9,961 |
| AGE Windows 程序，含共享 HM08 | 15,110,656 |
| Windows 演示压缩包 | 5,992,081 |
| 带骨骼、材质、动画和形变的 GLB | 81,643,540 |

实际开发还要为运行时网格、纹理、形变和渲染目标分配内存。GLB 的展开数据和程序化配方具有不同用途。演示包可脱离源码运行。解压后 `view human_p4.age3d.at --smoke` 成功呈现一帧并退出。三人镜头重渲染的两张 PNG 均与基线逐字节一致。[解压后实机报告](../../artifacts/age-p4/unpacked/check/report.html)。离线审阅包逐项比对 173 个文件，检查 23 个 HTML 页面的本地链接、10 对交互图片与 54 张截图。

`age-3d-window` 已通过离线锁定依赖的编译检查。Windows 下 GPU 测试曾间歇返回 `STATUS_INVALID_HANDLE`。受影响的旧版人形与 P2 测试分别复跑通过。 最终[完整串行回归](../../artifacts/age-p4/serial-tests.txt)共 21 个测试目标，329 项全部通过，未再出现该异常。
