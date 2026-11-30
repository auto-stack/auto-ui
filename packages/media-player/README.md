# MediaPlayer

`MediaPlayer` 使用受控 `video` 播放授权的音频或视频。它组合视口与
`TransportControls`，通过请求把播放意图交给应用，再显示引擎确认的状态。
`TransportControls` 也可独立使用，由调用方提供实际的时钟、时长和播放能力。

## 使用

在应用的 `pac.at` 声明 `dep media_player`，`path` 指向此目录。使用
`examples/media-preview` 可查看完整的包导入、请求接受与回灌处理。
应用接收请求后应同时核对 `resourceId`、`resourceRevision`、`baseRevision`。
每次接受定位，原子写入 `seekPosition` 并递增 `seekRevision`。同秒数的第二次
定位需要新的序号。显示用的 `currentTime` 来自观察事件。

```auto
MediaPlayer (
    src: .source, resourceId: .mediaId, resourceRevision: .mediaRevision,
    revision: .revision, mediaKind: .mediaKind, paused: .paused,
    volume: .volume, muted: .muted, rate: .rate,
    seekPosition: .seekPosition, seekRevision: .seekRevision,
    onrequested: .Accept($event), onobserved: .Observe($event), onerror: .ReportError($event)
) {}
```

## 属性

| 属性 | 默认 | 含义 |
|---|---|---|
| `src`, `resourceId`, `resourceRevision`, `label` | 空字符串 | 授权 URI、资源身份和显示名称。资源切换时更新身份 |
| `revision` | `0` | 应用控制版本 |
| `mediaKind` | `"video"` | `"audio"` 使用非零尺寸的音频挂载 |
| `paused`, `muted` | `true`, `false` | 播放与静音意图 |
| `volume`, `rate` | `100`, `1.0` | 音量整数 0–100。倍速支持 0.5、1、1.5 和 2 |
| `seekPosition`, `seekRevision` | `0.0`, `0` | 定位秒数和递增请求序号 |
| `sessionKey` | 空字符串 | 空值为每挂载独立。共享挂载使用同一应用及同一状态所有者 |
| `showControls` | `true` | 设为 false 时单独挂载媒体视口 |
| `currentTime`, `duration` | `0.0` | 独立控制条使用的真实位置和时长，单位秒 |
| `seekable`, `disabled` | `false` | 独立控制条的定位能力和禁用状态 |
| `playbackState` | `"idle"` | 独立控制条的实际状态 |

## 事件

事件载荷为 JSON 字符串。每个请求包含 `seq`、`baseRevision`、`action`、
`resourceId` 和 `resourceRevision`。动作 `play` 和 `pause` 无额外值。
`seek`、`volume`、`mute` 和 `rate` 分别携带 `position`、`volume`、
`muted` 和 `rate`。

`observed` 携带资源身份、`state` 和已经从引擎取得的 `currentTime`、
`duration`、`seekable`、`volume`、`muted`、`rate`。
`error` 携带资源身份及 `code` 和 `message`。状态值包括 `idle`、
`loading`、`paused`、`playing`、`ended`、`error` 和 `unavailable`。
未知时长时定位入口禁用。输入框可用 Enter 提交。

## 运行样例

样例目录、准备命令、合成片源和双端运行方式见
[媒体预览样例](../../examples/media-preview/README.md)。
布局与状态参考 [执行与视觉指南](../../docs/design/autoui/common-components-execution-and-visual-guide.md)。

首批验收覆盖 Windows 原生 VM 和 Vue。Windows 需要带 mpv-widget 功能的
UI 工具和可装载的 libmpv。Linux 原生另行验收。
Vue 使用浏览器的媒体策略，直接点击播放进行用户激活。片源可用性取决于
后端和浏览器支持的编码。
