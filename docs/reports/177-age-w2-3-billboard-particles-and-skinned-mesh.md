# PLAN-177 r1 交付报告

AGE W2-3 提供确定性 Billboard 粒子、glTF 骨骼蒙皮与 Morph Targets。每个活粒子发射器使用一次实例绘制。挂载及运行期姿态更新共同检查显式 Morph 权重，失败时保留上一有效场景。

| 实测入口 | 结果 |
|---|---|
| 原型／驱动／AV | 38、50、19 项通过，共 107 项。修复版完整并集 263.522 秒，包含测试构建和既有回归。八个 W2-3 用例各在 2.234 秒内执行。 |
| 透明粒子 | 同深度横移后，重叠中心保持 RGBA (138, 22, 189, 255)。透视和正交视角分别覆盖批间与批内排序，每发射器一次绘制。 |
| 动作及变形 | 9 关节原创资产有三档混合像素差。显式 Morph 权重 0→1 改变头部和上躯干轮廓。纯蒙皮模型拒绝非空权重，既有输出哈希一致。 |
| HDR | 双发射器分别触发加色与 Alpha 路径，1.2 秒重复回放 PNG 相同。 |

定向复审已通过。AutoUI 审定实施候选为 `ff4871e3a9dbf3285f127a7abe1ba5d385a312c9`，AutoLang 审定候选为 `7eca9f308a3314fc8e3afa38f40ea2073875c363`。主线快进交付 `auto-ui@15a92881dee6d2922ac96c08154127f17d6f89be` 和 `auto-lang@46542df760e456ef3f6b8b562be3f35e4b2e4417`，重基补丁经逐项比较等价。

## AutoLang 固定组

`ace-source` 的 1,359 项通过，3 项基线诊断复现。原始 `ace-av` 有 2,069 项通过、47 项失败及 374 项未出终态，受本计划影响的 19 项均在原组通过。补跑 235 个非 conformance 未终用例与五个超时用例全部通过。补跑后累计 2,309 项通过、42 项既有诊断或夹具缺失、139 项旧 conformance 未出终态。原始合流命令退出 1。

## Windows 发行

主线构建以 `auto-ui@2bf04cdeaee010442d0042efd2b8f7aee75b13a9` 和 `auto-lang@b66b12c721d261498a3169560650953aea7c23d2` 为输入。两件工具共编译 829.294 秒。播放器复验 3.022 秒。窗口离屏 45 帧冒烟 0.993 秒，384×256、2 draws 和 11 个活粒子。

| 工具 | SHA-256 |
|---|---|
| `age-scene-player.exe` | `1B30A32983BD4FCDF5834F02CA82A856305FA9B43684A59BA24E240D11D4AA51` |
| `age-3d-window.exe` | `63E226B6F1F7530109F8123D04394D2F3BDC10B7E7CAB44140FCF5A34507EAAC` |

[归档计划](../plans/archive/177-age-w2-3-billboard-particles-and-skinned-mesh.md) · [独立复审](../reviews/177-age-w2-3-billboard-particles-and-skinned-mesh.md) · [AutoUI 规范](../specs/auto-graphics/billboard-particles-and-skinned-mesh.md) · [AutoLang 规范](../../../auto-lang/docs/specs/ace-migration/age-w2-3-particles-skinning-av.md)
