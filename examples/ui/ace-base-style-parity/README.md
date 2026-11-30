# ace-base-style-parity

PLAN-132 的同源 Demo：一份 `.at` 源同时经两个正式产品入口装载，用来逐控件对拍
ACE Vue 与 AGE/AV Iced 的基础样式默认值。

| 路由 | 内容 |
|---|---|
| `/` | 默认样本网格：排版、按钮全部 variant/size/禁用、输入控件、容器与展示件 |
| `/overrides` | 同一控件的"默认 / 显式覆盖"对照 |
| `/sheet` | Gallery `/sheet` 页的同源副本（视图体逐字节一致） |

- `src/front/app.at` 的根节点不写任何样式，宿主留边、根画布背景与页面内边距
  都由默认行为决定，样本不能掩盖默认值。
- `inventory.json` 是清单：每个样本一行，绑定路由、标签、规则、两端渲染器；
  由 `crates/auto-ui-runtime/tests/plan132_base_style_inventory.rs` 反向核对。
- 规则表在 `crates/auto-ui-compiler/src/style/base_defaults.rs`；合同见
  `docs/specs/ui/ace-base-style-parity.md`。

## 重跑对拍

```bash
# 1. 构建两个入口（调试档）
cargo build -p auto-ui-runtime --features ace-bridge --example ace_node_desktop_window
cargo build -p auto-ui-tools --features ace-vue --bin auto-ui-tool

# 2. 一条命令：两端各四张 + 四张拼接 + 差异表 + 身份文件
python examples/ui/ace-base-style-parity/tools/shoot.py \
  --demo examples/ui/ace-base-style-parity \
  --window-exe target/debug/examples/ace_node_desktop_window.exe \
  --tool-exe target/debug/auto-ui-tool.exe \
  --out <输出目录> --npm-install
```

`--only iced|vue|report` 可只跑一段。Iced 侧抓的是真实窗口（Win32 `PrintWindow`，
按窗口自身 DPI 取物理尺寸）；Vue 侧用真实的 `auto-ui-tool`（帧协议，
`AUTO_UI_ACE_VUE=1`）生成、`vite build`，再在无头 Edge/Chrome 里拍摄。两端统一取
1600×1100 逻辑视口。Playwright 默认从同级 `auto-lang/packages/auto-forge-ui`
查找，可用 `--playwright <index.mjs>` 或环境变量 `PARITY_PLAYWRIGHT` 指定。

`report/report.md` 里的差异像素比与分块表只用来定位；**数值断言是调色板**：
一端的每个主导色都要在另一端找到各通道差 ≤ 2 的配对色，未配对的颜色逐端列出。
`identity.json` 记录两个可执行文件、Demo 源与每张截图的 SHA-256。
