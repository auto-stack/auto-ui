# AGE P4.2 面部动作和口型

给 `kind: human` 网格加 `action` 和一种面部模式。HM08 使用 [原生表演](IDENTITY.md) 时设置 `base_mesh: {kind: "hm08"}` 和 `native_face: true`。下方示例使用原有 `portrait` 头像。两种模式互斥，均保留 `template: human`、`skin: auto`。空的 `action: {}` 会生成可供运行时驱动的目标。要控制每名角色的说话时刻，请将他们建成不同的世界实体。

```text
mesh(guide) {
    kind: human
    face: {smile: 0, brow: 0}
    portrait: {}
    expressions: {blink_period: 3, smile: 0, brow: 0}
    action: {
        au: {au1_left: 0.38, au12_right: 0.20},
        emotion: {joy: 0.27, surprise: 0.11},
        visemes: [
            {time: 0, viseme: "sil"},
            {time: 0.17, viseme: "pp"},
            {time: 0.30, viseme: "aa", strength: 0.82},
            {time: 0.58, viseme: "e"},
            {time: 0.83, viseme: "ou"},
            {time: 1.08, viseme: "sil"}
        ],
        looping: true,
        gain: 1
    }
}
```

## 调节表情

`au` 使用 FACS 风格的编号。29 个输入参数映射到 24 个面部形变目标，部分动作由多个目标组合近似。该接口适合游戏表演，覆盖范围小于完整的 FACS 编码体系。所有动作强度取 0 至 1，默认 0。左右以角色自身为准。

| 输入 | 效果 |
| --- | --- |
| `au1`、`au1_left`、`au1_right` | 双侧或单侧内眉上提 |
| `au2`、`au2_left`、`au2_right` | 双侧或单侧外眉上提 |
| `au4` | 压眉 |
| `au6`、`au7` | 用眯眼、颊部体积与眼睑收紧近似颧部上提和眼睑紧张 |
| `au9`、`au10` | 皱鼻和上唇提拉，复用鼻唇形变 |
| `au12`、`au12_left`、`au12_right` | 双侧微笑或单独上提嘴角 |
| `au15`、`au16` | 下压嘴角、下拉下唇 |
| `au18`、`au20`、`au22` | 噘嘴、横向拉伸、向前收圆 |
| `au23`、`au24` | 紧唇和抿唇，复用唇压目标 |
| `au25`、`au26`、`au27` | 通过下颌张开与唇形组合，表现分唇、落颌和大幅张口 |
| `au28` | 用下唇内卷和唇压近似吸唇 |
| `au43`、`au45`、`au46_left`、`au46_right` | 双眼闭合、眨眼强度、单眼闭合 |

`au45` 是当前的闭眼强度。周期性眨眼由 `expressions.blink_period` 与 `blink_duration` 驱动。双眼眨眼和单眼闭合共用最大闭合量。压眉、皱眉和唇压会减弱冲突通道。

`emotion` 可混合 `joy`、`sadness`、`anger`、`surprise`、`fear`、`disgust`。各值取 0 至 1，总和大于 1 时按比例缩放。动作单元与情绪先合并，再叠加到基础表演。整体 `gain` 默认 1，设为 0 时保留原有的 `expressions` 和 `performance`。静态 AU 和情绪随配方生成，运行时可传入独立口型轨道。

## 编写口型时间轴

`visemes` 最多保存 32 个关键点。每个关键点必须包含以秒计的 `time` 与 `viseme`，时间范围为 0 至 600 且严格递增。`strength` 默认 1。关键点之间保留当前口型，在下一关键点前最多 85 毫秒平滑过渡。区间外无口型贡献，建议首尾各写一个 `sil`，需要持续保持同一形状时写起止两个点。`looping` 只控制内嵌时间轴，周期取最后一个关键点的时间。

| 标签 | 表演用途 |
| --- | --- |
| `sil` | 静音或休止，不添加发音动作 |
| `pp`、`ff` | 双唇闭合、下唇靠近上切牙 |
| `th`、`dd`、`kk` | 舌尖前伸、舌尖上抬、口内后部发音近似 |
| `ch`、`ss`、`nn`、`rr` | 收圆、窄缝、舌尖上抬或卷舌的近似形状 |
| `aa`、`e`、`ih` | 大开口、横向展开、较窄的前元音 |
| `oh`、`ou` | 中开口圆唇、前突圆唇 |

这些标签描述可见口型，多个音素可共用一种形状。发音主要控制下颌、唇部和舌面，保留上半脸动作。静音不会强制关闭由其他表演通道主动张开的嘴。

## 从本地人声提取轨道

使用本地对白录音，建议单人干声并保留短暂静音。输出文件名需尚未存在。

```powershell
.\age-asset.exe visemes speech.wav speech.track.json
```

输入支持单声道或双声道 RIFF/WAVE，8 至 96 kHz，16、24、32 位整型 PCM 或 32 位浮点 PCM。时长大于 0 且不超过 600 秒，文件最大 128 MiB。每个 20 毫秒窗口独立计算去直流后的有效值、过零率和分频带能量。双声道选取能量更高的一侧。算法按相对响度设置静音门限，并压缩连续稳定区间。

这是粗略的声学估计。它不识别文字，也不生成或播放声音。噪声、混响、多人叠声和低声耳语可能造成误判。自动分类仅输出 `sil`、`ss`、`ch`、`ff`、`ih`、`e`、`ou`、`oh`、`aa`、`rr`、`kk`。需要清晰闭唇或卷舌的时刻，建议手工校正。

输出是独立轨道，包含 `duration` 和 `keys`。后者允许 1 至 30,002 个关键点，格式与 `visemes` 相同。轨道 JSON 仅保存定时参数，未嵌入音频。可直接载入长轨道，也可摘选不超过 32 个关键点并将其时间移至片段原点，嵌入配方。

```json
{
  "duration": 0.8,
  "keys": [
    {"time": 0.0, "viseme": "sil"},
    {"time": 0.2, "viseme": "aa", "strength": 0.85},
    {"time": 0.6, "viseme": "sil"}
  ]
}
```

## Rust 接入

以下函数接收已经实例化的世界。单独载入配方时默认实体为 `scene`，多实体工程改用实际 ID。

```rust
use agp::asset3d::{human::action::Track, world::WorldInstance};
use std::sync::Arc;

fn attach_dialogue(world: &mut WorldInstance, json: &[u8]) -> Result<(), String> {
    let track: Track = serde_json::from_slice(json).map_err(|e| e.to_string())?;
    world.set_speech_track("scene", Some(Arc::new(track)))?;
    world.animate(0.0)
}
```

也可以调用 `Track::from_wav(&bytes)`。同一轨道可通过 `Arc` 共享。每帧执行 `world.animate(seconds)`，按实体动作时钟采样，受片段起点、速度和时间偏移影响。绑定轨道不会重置实体时钟。外部轨道覆盖整条内嵌口型时间轴，结束后保持无发音贡献。传入 `None` 恢复内嵌时间轴，`world.reset()` 会清除覆盖。单个程序化场景实例可直接调用 `SceneInstance::set_speech_track`。

`Action::sample(t)` 返回 24 项面部权重。需要组合既有表情和外部采样时，使用 `Action::weights(t, primary, facial, Some(track.sample(t)))`。前三项是眨眼、微笑、抬眉，之后九项为 P3 面部目标。新增目标顺序由 `human::action::CHANNELS` 提供。启用 `anatomy` 后，四个肘膝修正目标排在面部通道之后。

## 导出与验收

`export-figure` 保留静态模板，`rig human` 把配方内嵌口型随每个动作片段写入 GLB 权重轨道，并补采短辅音及过渡时刻。过长的内嵌时间轴只会烘焙当前动作片段覆盖的区间。过密循环可能超过联合动画关键帧预算，此时应降低关键点密度或使用独立轨道。运行时额外绑定的 `Arc<Track>` 不会写入导出的 GLB。

在相同机位依次检查静止、抿唇、张口、圆唇和静音恢复。确认牙弓始终随上下颌、舌面与嘴唇协调，单侧动作只作用在指定一侧。用 `cargo test --offline --locked --test asset3d_action` 检查 WAV 特征、外部曲线、实体采样和重置。该测试使用内存中的短噪声块与静音来验证处理链，实际口型准确性需要对白样本确认。
