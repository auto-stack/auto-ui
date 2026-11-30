# 媒体预览

此示例用 `MediaPlayer` 加载合成 PCM WAV 和 VP8/Opus WebM。
可以查看加载、暂停、播放、定位、损坏文件、过期地址和清空状态，也可以打开第二个独立实例。

从仓库根目录准备并运行产品探针。用本地工具路径替换尖括号：

```text
python tests/product/verify_media_player.py --prepare --backend native --auto-bin <auto> --ui-tool-bin <auto-ui-tool> --ffmpeg <ffmpeg> --out-dir <新目录>
python tests/product/verify_media_player.py --backend native --auto-bin <auto> --ui-tool-bin <auto-ui-tool> --out-dir <同一目录>
```

Windows VM 需要带 ACE Vue 和 mpv-widget 的 debug UI 工具、有效的 AUTO_MPV_LIB，
以及 Python 的 psutil、pywin32 和 Pillow（12.1+）。Vue 将两个命令的 `--backend` 均改为
`vue`，使用不同的输出目录。Vue 预备阶段物化组件并生成未压缩的 development 前端。验证只消费已绑定的工具、片源和生成材料。
Playwright 使用已安装的 Chromium，也可设置 `PLAN090_CHROME_CHANNEL=chrome`
使用已安装的 Chrome。测试通过普通按钮和输入触发控制，观察实际播放、画面、失败和退出重开。
在 Windows native 验证命令增加 --expect-unavailable 可验证缺失 libmpv 的独立启动。
`result.json` 记录材料指纹、用例结果和耗时。缺库对照写入 unavailable-result.json。两端均可用 --check-eof-and-rebind 复验真实结束后定位、旧动作拒绝和新动作对照，结果写入 eof-and-rebind-result.json。

夹具由 FFmpeg 的 `lavfi` 正弦波和纯色源合成。WAV 为 4 秒 PCM s16le，
WebM 为 24 秒 VP8/Opus，12 秒时由红切为蓝。损坏输入是纯文本。创建材料和
运行的完整命令位于 `tests/product/verify_media_player.py`。
