# PLAN-090 T-01 后端与接口探针

2026-11-30，工作树 `D:/autostack/.wt/ui-090/auto-ui`，分支
`codex/ui-090-media-player`，基线 `b436658a8dc860219b1ddf17e8cf6660ba1ce5fb`。
依赖由同组只读检出解析。

| 依赖 | 提交 |
|---|---|
| auto-lang | `0274a41f1eefdf1df366e8e433ce4a4ac88e4016` |
| auto-down | `456c86ac886f9781e56f6153ce9aa41cd59e5c8e` |
| auto-web | `5d974063ba0d44c6052de0432c211595867f9d45` |
| auto-man CLI | `auto 0.1.0+plan-890-verified-r7-t19-116-gc879b3e`，exe SHA-256 `EDDB2CCE50FD8AFE08CD26959C2FE52E090EB833B5C8B9A3F27538B28D947FCF` |

## 媒体源与运行时

020 和 030 的 `pac.at` 均为 `render: "vue"`、`api: "rust"`，按
`AUTO_MEDIA_ROOT` 覆盖其扫描目录。应用继续选择媒体并提供授权 URL。
组件复用 `video`。Native 路径是 Aura 构建 → Iced shader → `MediaContract`
→ libmpv → `VideoUplink`。Vue 路径是生成 SFC → `HTMLMediaElement` → 浏览器回调。
020 的低可见音频视口需要 1×1 非零尺寸。新组件采用每次挂载相互独立的缺省
身份。共享所需的范围和卸载语义由 T-03 的双实例探针关闭。

探针片源由 FFmpeg 7.1 的 `lavfi` 合成，经隔离的支持 HTTP Range 的本地
服务提供。原始文件和运行证据在 `D:/autostack/plan-artifacts/plan-090/t01/`。
仓内不存在旧文档所引的媒体夹具目录，本次片源无用户文件或第三方内容。

| 输入 | 编码 | SHA-256 |
|---|---|---|
| audio.wav | 4 秒，PCM s16le，22050 Hz，单声道 440 Hz | `C0FEEB0631630524AF73D22587DE7C9D74C6DBCA28C70EDED935A990F890B05B` |
| video.webm | 160×90、12fps VP8，1.5 秒时红转蓝，48000 Hz Opus | `ED756CA42078E9797D00DBDC31CD27E7100E25267279981553A48E600C0CBA87` |
| broken.webm | 纯文本 | `7F5FFCD285CD3040A0118629343F591BE1F4C5CA3C74DC68B5DDD046F9A1EC0F` |

## 运行结果

- Windows 源绑定工具以 `cargo build --locked --offline -j 6 -p auto-ui-tools --bin auto-ui-tool --features ace-vue,auto-ui-runtime/mpv-widget` 构建，2m41s，exe 哈希 `F84F653EC858D364B2B873B63992C223AA9E112BAE42074EAD9AF9FC5A397532`。只启用 mpv 的首次构建在基线 ACE 模块条件编译上失败，日志哈希 `9645DA9D563CADC1E0A990C1F238623A1F7821676ACCD73029FAC2D9A9FEC50C`。未开启 mpv-widget 的旧工具能挂窗，媒体没有时钟回灌。
- `python probe.py vm --tool <源绑定工具>` 通过 VM 窗口和 MCP 激活 Audio、Video、Play、Pause、Seek、Broken。音频时长 4 秒，播放位置 1.909 秒，暂停后保持。视频时长 4.008 秒，seek 后回灌 2.75 秒（播放未停），损坏输入返回 `unrecognized file format`。本次退出按钮的 MCP 应答超时，后续 T-02 通过窗口关闭观察到 CLI 退出码 0。基线日志 `vm-baseline-result.log` SHA-256 `15E07ACB4E0F8176FE8C453F7ECFC3BC755D5090DAC31332C8EE214FACDFF765`。
- `python probe.py vue --tool <源绑定工具>` 以正常 Chrome 策略点播放。音频时长 4，实际时钟 >0.5。WebM 时长 4.008，解码宽 160，定位回灌 2.0 秒。暂停前后截图采样，红色区域 RGB 约 (248,36,0) 变为蓝色 (26,35,255)。坏源回灌媒体不可用。相同数字的第二次定位停在 2.752 秒，确认旧的按值去重不满足 V-06。日志 `vue-baseline-result.log` SHA-256 `4986AF7C8759119482E54F5CD5977CEADF9EFFB7483E76FF3E7DB847E3F33896`。
- Windows libmpv `D:/autostack/tools/mpv/libmpv-2.dll`，API `0x20005`，SHA-256 `673E6397920AB64A9C5B3A618F7F16D38854EFE72B58665F1F84E4E873B763A4`。WSL Ubuntu 22.04 有 X11 工具和 WSLg，当前无已安装的 libmpv，系统目录仅提供 0.34.1 的 libmpv1 候选。Linux 产品轨尚未执行。
- Q-01 待通过真实 native 截图评估时间数字、状态文字、定位输入和窄窗布局。

## 执行决定

- 可选 `video.seekRevision` 区分同一时间的不同请求，0 为初值。原 `video` 未指定字段时继续按目标值变化定位。新序号在引擎成功受理前与媒体源绑定。Vue 的时长采用浏览器提供的真值，Native 的时长采用 mpv 属性。
- 按 r2 分开请求的目标秒数和引擎回灌的当前位置。速率按钮内部以整数十分位传入处理器，输出仍为 JSON number，避开 VM 控件事件浮点实参绑定差异。
- T-03 验证库的组合视口、同源换代、双实例、共享和卸载。T-04 至 T-06 保持真实 Windows/Linux/Vue 验收与视觉要求。
