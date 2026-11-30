# MediaPlayer / TransportControls — 通用受控媒体播放

来源：PLAN-090 r3（SD-01/SD-02）。正式包在 packages/media-player/，最小消费例在 examples/media-preview/。020 Music Player 和 030 Video Player 复用包组件，媒体选择、队列、授权地址和控制状态归应用。

## 接口

MediaPlayer 组合现有 video 媒体视口和具名控制条。调用方持有实际控制意图，TransportControls 投影引擎状态、发送请求。独立使用 TransportControls 时，由调用方提供实际观察值。

| 属性 | 类型与默认值 | 语义 |
|---|---|---|
| src、resourceId、resourceRevision、label | str，默认空 | 授权 URI、资源身份和视口标题。URI、ID、资源版本任一变化代表新一代媒体 |
| revision | int = 0 | 调用方控制状态版本 |
| mediaKind | str = "video" | video 或 audio。音频保留可驱动引擎的非零挂载 |
| paused、muted | bool，默认 true、false | 播放和静音意图 |
| volume、rate | int = 100、float = 1.0 | 整数音量 0–100，支持 0.5、1、1.5、2 倍速 |
| seekPosition、seekRevision | float = 0.0、int = 0 | 定位秒数和定位请求版本 |
| sessionKey | str，默认空 | 空值按挂载分配。显式共享限于同一应用、同一受控状态所有者 |
| showControls | bool = true | MediaPlayer 内置控制条显隐 |
| currentTime、duration、seekable | float = 0.0、float = 0.0、bool = false | 独立 TransportControls 的实际位置、时长（秒）与定位能力 |
| playbackState、disabled | str = "idle"、bool = false | 独立 TransportControls 的观察态与禁用开关 |

事件载荷为 JSON 字符串。

- requested 包含 seq、baseRevision、action、resourceId、resourceRevision。play/pause 为独立动作。seek 携带 position（秒），volume 携带整数 volume，mute 携带布尔 muted，rate 携带数值 rate。
- observed 携带当前资源身份、引擎确认的 state，以及在引擎已提供时的 currentTime、duration、seekable、volume、muted、rate。状态值为 idle、loading、paused、playing、ended、error、unavailable。
- error 包含当前资源身份、code、message。无效音量或倍速、非有限定位数值和无效文本定位以 invalid_control 报告。后端的失败和不可用各有明确状态。

## 受控语义和生命周期

应用先校验资源身份和 baseRevision，再应用意图并递增 revision。每次接受定位同时写入 seekPosition 并递增 seekRevision。两次定位到同一秒使用两个版本。普通重绘和观察回灌沿用上一次定位版本。可定位媒体自然结束后仍可接受新的定位请求，保留暂停意图并按实际时钟和画面回灌。旧 video 调用保持可选定位版本字段，省略时沿用原来的目标值比较。

同一媒体归属以 URI、资源 ID、资源版本共同判定。换源或卸载使旧一代回调和纹理失效。缺省实例独立消费媒体和控制状态。显式共享使用同一运行时和受控所有者，移除其中一个视口后仍有引用的会话继续工作。最后一个视口卸载后回收该会话。原生 MCP 控件身份随媒体绑定换代，同代普通重绘保留当前身份。Vue 在换代后使用当前控制绑定。

未知或非正时长、引擎不支持定位、失败或后端不可用时，定位入口禁用。有已知时长时，定位夹取到有效区间。播放、暂停、暂态和结束文案以实际引擎状态为准，加载和错误也有独立可读状态。播放与定位为普通命名控件，输入可用 Enter 提交。窄窗优先保留播放、时间和定位，音量可换行。

## 平台与验证入口

首批支持 Windows 原生 VM 与 Vue 浏览器。Windows 使用带 mpv-widget 的工具和有效 libmpv，Vue 复用 HTMLMediaElement 及浏览器用户激活策略。已验收的最小夹具为 PCM s16le WAV 与 VP8/Opus WebM。片源能否解码取决于当前后端、编码和资源可用性。Linux 原生留待后续实际验收。

正式包导入和两种前端生成路径由 crates/auto-ui-tools/tests/media_player_component.rs 验证。实际控件、播放和生命周期验收入口见 [媒体预览样例](../../../examples/media-preview/README.md)。视觉状态见 [组件执行与视觉指南](../../design/autoui/common-components-execution-and-visual-guide.md)。
