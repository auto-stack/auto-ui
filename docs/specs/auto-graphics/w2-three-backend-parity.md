# AGE Wave 2 的 AV、AC、A2R 场景会话

> PLAN-178 · SD-W2-PAR-01

## 场景入口

`age-scene-player` 和 `age-3d-window` 接受 `--wave2`，允许同一 `view-3d` 同时声明相机控制、可拾取模型、Rapier3D、Billboard 粒子以及蒙皮和 Morph Target。三个专项入口 `--interaction-camera`、`--physics`、`--particles-skinning` 也可选择原生后端。专项源码在三端通过相同的能力检查，原生构建和冷加载均适用。单个入口模块必须有唯一的 `view-3d` 根节点。

命令行播放器通过 `--ac-modules DIR` 或 `--a2r-modules DIR` 编译原生产物，通过 `--ac-load DIR` 或 `--a2r-load DIR` 加载对应预编译模块。播放器报告实际 `backend`，原生端还报告模块的 `module_sha256`。窗口将 `--backend av|ac|a2r` 用于选择执行端，也支持指定已有模块目录。零参数窗口从项目的 `game.json` 读取 `profile: "wave2"` 和后端设置。

## 输入、步进和候选发布

- 拾取先在当前帧按物理像素进行，再把命中布尔值、节点 ID、实例号、命中点、法线和距离发送给受检事件。原生端直接执行各自的编译模块。射线使用当前相机的矩阵和当前物理状态同步后的几何位置。
- Rapier3D 按固定子步推进。每个子步把碰撞和触发事件交给所选后端，再将作者修改的运动学变换应用到下一子步。角色和载具使用同一输入与变换同步路径。联合入口在物理子步派发已声明的 `Life.Tick`，联合会话没有物理世界时每次正步长更新派发一次。三个专项入口保留各自的步进语义。向没有物理世界的会话发送物理命令会返回 `physics.world`。
- 窗口场景有物理世界时，空格用于角色跳跃或车辆刹车，无物理世界的粒子演示用空格发射粒子。两种场景均可按 R 重置。
- 粒子命令先在候选发射器上检查，再通知已声明的 `EmitBurst` 或 `SetEmitterPlaying`。`SetModelPose` 使用共享的 Clip、混合及 Morph 校验。渲染先同步刚体，再追加粒子和蒙皮的批次，最后更新相机并发布帧。
- 无效相机、粒子、蒙皮或物理输入保留最后提交的帧与物理见证。AV 使用事件事务。AC 和 A2R 使用当前原生实例的检查点恢复受检状态及本次修改的资源准入状态。重置从已加载模块和同一资源根恢复初态。
- 蒙皮视觉若需要拾取或刚体，作者应声明独立代理几何。对同一变形模型直接声明拾取或刚体绑定会分别返回 `deformation.pickable` 或 `physics.target`。
- `--interaction-json`、`--physics-json`、`--effects-json` 可记录相关见证。三端对同源、同资产及同输入应提供相同的交互与物理见证，像素最大通道差应不超过 2。

## 冷加载

预编译加载核验模块字节、作者源码身份、符号版本、事件帧及回读投影，并在打开资源时核验冻结资产清单。`<entry>.wave2-textures.json` 记录同一模块 SHA-256 和按发射器 ID 映射的粒子贴图内容摘要。加载和重置校验实际准入的贴图。缺失目录和收据不一致在渲染前失败。测试的编译准备阶段生产 AC 和 A2R 模块，日常对照测试消费预编译文件。

Windows 验证编译 `plan178_w2_three_backend_parity` 测试程序后，设置 `AGE_PLAN178_ARTIFACTS` 为本轮的夹具目录。显式构建阶段分别运行 `prepare_ac_wave2_build_lane` 与 `prepare_a2r_wave2_build_lane`，使用 `--ignored --exact`。AC 构建接收已准备的文本和进程内集合运行时。随后以 `--test-threads=1` 执行常规检查，预编译阶段使用的运行时库环境变量可移除。
