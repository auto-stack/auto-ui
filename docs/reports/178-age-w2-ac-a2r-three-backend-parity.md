# PLAN-178 r1 交付报告

AGE Wave 2 的拾取、相机控制、Rapier3D、粒子和骨骼混合现可由同一 Auto 工程在 AV、AC 和 A2R 上执行。两种编译后端都在装载前校验源绑定的场景描述和 ABI，执行编译后的事件。三端共用会话中的相机、物理、粒子与渲染逻辑。AC 状态根和 A2R 模块静态变量都支持拒绝帧回滚，包括事件实际拥有的字符串、列表和记录。

| 验证 | 结果 |
|---|---|
| Wave 2 交互、物理和动画 | 同一输入序列在三端得到相同的命中、物理触发、粒子和骨骼见证。像素最大通道差 0，合同上限为 2。 |
| 原生制品和会话 | 验证缺失目录、制品版本和投影篡改、资源纹理绑定、仅专用入口拒绝混合源、畸形物理绑定、拒绝帧后的原生状态和重启。持续接受 512 个事件后检查实际拥有的状态。 |
| 语言与图形回归 | 实施并集共 117 项通过，含语言 27、Driver 52、图形原型 38。功能修复重跑 13 项，最新合入候选再通过 26 项 AV、1 项 A2R、12 项 lowering 与 7 项 Driver。 |

独立复审通过，冻结候选为 `auto-ui@f5393d7186958e75771181e6b1100e3bfc819c03` 和 `auto-lang@8e6743ed513fb91e5fb369d6ab5c9de70929c070`。首次主线快进到 `auto-ui@684046b21253cf564ca57a93ce505fb3bff21b97` 和 `auto-lang@e45f8b12e36ff46f1db7d62999a7c3757771a0dc`。重基补丁逐项等价，首次合入的规范 Git blob 为 `0b7d70ee9195cab3728296378ae34e348e8c7dfb` 和 `c852a6d7df8662eb06b0b8e3faffe8c7b1332029`。

主线复验发现联合窗口把物理场景的空格交给粒子演示。修订版按场景能力分派，保留角色跳跃、车辆刹车、无物理场景的粒子发射，以及 R 重置。回归验证耗时 0.080 秒。AutoUI 发行输入为 `0d9b4501c495850874ffcba1e2639ed678cb2936`，补充审定后的 UI 规范 Git blob 为 `d8019dcc831d57628bff27663dc5e2c968ab0617`。

## AutoLang 固定组

同一冻结候选的六组原始合流耗时 2177.864 秒，退出 1。固定组准备 1137.524 秒，补准备 C、Python 和 Rust provider 90.591 秒。执行保留原断言和 1800 秒期限。

| 固定组 | 原始结果 |
|---|---|
| `ace-source` | 1,359 通过，3 项已存在的主线诊断。 |
| `ace-av` | 2,097 通过，21 失败，373 未出终态。其中 26 项受影响的 AGE 用例和 21 项 C/Python 桥接用例通过。 |
| `ace-native` | 529 通过，1 项捕获闭包诊断。与当次基线的 6 个相关源和夹具 blob 相同。 |
| `ace-a2x` | 672 通过，1 项 Python UDP 接收断言失败。Wave 2 A2R 用例通过。 |
| `ace-lowering` / `ace-stdlib` | 分别 12 项和 2 项通过。 |

精确回放后，AV 定时断言、两项 SQLite 检查和 Python UDP 通过。SQLite 的 AC `__chkstk` 诊断在同基线复现。对 373 项原先缺终态的用例按原归档和限额补跑，329 项通过，2 项重现已有集合元素类型诊断，42 项旧 conformance 仍缺终态。42 项均在本计划的 AGE 验收范围之外，固定组的原始失败和覆盖缺口继续保留。后续 AutoPub 主线变更影响共享编译器代码，因此在快进候选重新实测本节上方列出的 Wave 2 语言、原生准入与宿主检查。

## Windows 主线复验与发行

主仓测试构建 465.234 秒，AC 和 A2R 制品准备分别 1.061 秒、1.718 秒，七项定向实测全部通过，最长 3.619 秒。发行构建 495.388 秒，输入为 `auto-ui@0d9b4501c495850874ffcba1e2639ed678cb2936` 和 `auto-lang@e45f8b12e36ff46f1db7d62999a7c3757771a0dc`。

| 发行工具 | SHA-256 |
|---|---|
| `age-scene-player.exe` | `0AAEF3405B437F4A97B246E0D45D6C25A3869D16EA7F14850A8AFDD32C084414` |
| `age-3d-window.exe` | `DAB2354AAF73F16FC53FDE54441AF340E6722AC8B8ABDE82C4EF1CC612C7B6EE` |

联合和物理专项各跑三端播放器与三端 20 帧窗口。联合 PNG 和三种 JSON 见证在三后端逐字节相同，专项 PNG 与物理见证也逐字节相同。联合 PNG SHA-256 为 `6febee33ba4cb6363eeffa3b5612edbebb471a0cbfb2b5b9085cfebee35e4b2e`，物理专项为 `420adaefdfd39c7b6fab0e41af1e099eee1ae94cb0308df8a03af5f6030cf07a`。播放器和窗口均对三种后端拒绝专项入口下的混合源，且没有创建输出。

三份项目根下的 `game.json` 分别选择 AV、AC、A2R，直接执行各自目录中的发行窗口且无任何命令行参数。三个系统窗体分别在 1.292、1.755 和 2.329 秒内出现，随后正常关闭。首次 AV 测试把贴图留在 `src`，触发预期的项目根缺图诊断，按资源根规则放置后通过。AC 编译使用主仓 `auto-lang/target/age-wave2-inprocess/runtime-artifacts.json` 中的已核验支持库。

[归档计划](../plans/archive/178-age-w2-ac-a2r-three-backend-parity.md) · [独立复审](../reviews/178-age-w2-ac-a2r-three-backend-parity.md) · [AutoUI 规范](../specs/auto-graphics/w2-three-backend-parity.md) · [AutoLang 规范](../../../auto-lang/docs/specs/ace-migration/age-w2-ac-a2r-parity.md)
