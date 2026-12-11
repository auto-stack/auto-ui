# PLAN-177 r1 独立复审

首轮结论为 `needs_fix`，绑定 `auto-ui@c0dbbc1a4617e32d26543fea62fb8c04a0715039` 与下表同一 AutoLang 候选。播放器实测把近处蓝色 Billboard 横移 3.5 单位，重叠像素由 (138, 22, 189, 255) 变成 (188, 22, 140, 255)。另一反例向无 Morph Targets 的 9 关节 Survey Pilot 发送九项权重，进程成功退出但检查数据中的权重为空。下面是修复版的独立复审。

结论为 **`PASS`**。首轮的 Billboard 横移混合顺序和纯蒙皮 Morph 权重旁路均已关闭。无剩余复审阻断项。

| 仓库 | 复审候选 | 实施父提交及观察时主线 | 批准的 Spec blob |
|---|---|---|---|
| `auto-ui` | `ff4871e3a9dbf3285f127a7abe1ba5d385a312c9` | `647f25efa46821239ef5af146fa632ac57c5a0db` | `d9d1334c31e28979fe56483d393944d76356583b` |
| `auto-lang` | `7eca9f308a3314fc8e3afa38f40ea2073875c363` | `981e1fc9434438ea5ba0241be693d7ab3382757d` | `a9862cb78d9fcceb6b674a0a70402a5b1e431d40` |

两实施树干净，UI `git diff --check` 通过。AutoLang 候选与前轮相同。[验收合同](../plans/archive/177-age-w2-3-billboard-particles-and-skinned-mesh.md)

## AC-02 Billboard 透明排序

有活粒子的透明通道共用视投影 Z 行生成深度排序键。对于当前透视与正交投影，该键的远近关系不随纯横移变化。发射器批使用中心深度，批内按各粒子深度排序，保留每个发射器一次 draw。纯 W1 透明帧保留原距离排序。定向 GPU 用例覆盖透视和正交投影、单发射器批内及两个发射器间的混合。[深度排序](../../crates/autographics-prototype/src/render3d/lighting_env.rs#L1501)

独立解码两个原反例的修复版实际播放器 PNG。蓝色仅移动横坐标后，两帧中心仍为 RGBA `(138, 22, 189, 255)`，均为 2 draws / 2 instances，证明近侧蓝色继续覆盖远侧红色。该行为与新版 UI Spec 一致。[GPU 测试](../../crates/autographics-prototype/tests/plan177_particles_and_skinning.rs#L94)

## AC-03 / AC-05 Morph 覆盖准入与回滚

`Model::pose` 对挂载和运行期更新使用同一验证。显式覆盖最多八项，值必须有限，并匹配每个可见 Morph 节点的目标数量。纯蒙皮模型具名拒绝任何非空覆盖，已通过的姿态同时供 GPU 记录和 JSON 检查数据使用。[模型准入](../../crates/autographics-auto-driver/src/lighting_env_scene/effects.rs#L482)

已核对实物播放器的正控先保存 PNG、effects JSON 和 stats JSON，随后分别输入九项和一项权重。两次退出均为 1，返回 Morph 专属诊断，三个既有文件逐次保持原 SHA-256。Driver 定向用例补齐数量不匹配、超界、非有限和源码声明反例，核对拒绝后发布帧、代次及驻留见证。[回滚用例](../../crates/autographics-auto-driver/tests/plan177_w2_3.rs#L197)

## 复验与合流门

修复候选的原选区复验共 107 项通过，AGP 38、Driver 50、AV 19，零失败或超时。两项单列预编译夹具和 2203 个不在本次选区的 Conformance 用例仍按计划记录。反例实际入口总命令 3.037 秒。复审独立读回像素、统计和诊断，无另行构建或复跑统一测试，未修改实施树。T-09 官方选区、主线复验和发布构建仍待合入阶段执行。
