# 媒体预览

此示例用 `MediaPlayer` 加载合成 PCM WAV 和 VP8/Opus WebM。
可以查看加载、暂停、播放、定位、损坏文件和清空状态，也可以打开第二个独立实例。

从仓库根目录准备并运行产品探针。用本地工具路径替换尖括号：

```text
python tests/product/verify_media_player.py --prepare --backend native --auto-bin <auto> --ui-tool-bin <auto-ui-tool> --ffmpeg <ffmpeg> --out-dir <新目录>
python tests/product/verify_media_player.py --backend native --auto-bin <auto> --ui-tool-bin <auto-ui-tool> --out-dir <同一目录>
```

Native 需要设置 `AUTO_MPV_LIB`。Vue 将两个命令的 `--backend` 均改为
`vue`，使用不同的输出目录。Vue 预备阶段物化组件并安装前端依赖。
Playwright 使用已安装的 Chromium，也可设置 `PLAN090_CHROME_CHANNEL=chrome`
使用已安装的 Chrome。测试通过普通按钮和输入触发控制，观察实际播放时间。
`result.json` 记录材料指纹、用例结果和耗时。

夹具由 FFmpeg 的 `lavfi` 正弦波和纯色源合成。WAV 为 4 秒 PCM s16le，
WebM 为 24 秒 VP8/Opus，12 秒时由红切为蓝。损坏输入是纯文本。创建材料和
运行的完整命令位于 `tests/product/verify_media_player.py`。
