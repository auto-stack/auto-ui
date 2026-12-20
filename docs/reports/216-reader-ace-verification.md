# PLAN-216 实施核验与 Reader 消费回执

本地 master 已交付 `fcaead4fa69628553b1dabcb1c2585ddbf0563c8`，PLAN-216 r1 归档 5/5。

2026-12-20，工作分支 `codex/reader-216`。[计划与验收标准](../plans/archived/216-reader-ace-vue-routes-and-document-surface.md) 与 [独立复核](../reviews/216-reader-ace-vue-routes-and-document-surface.md) 保留历次执行结果。当前交付版本、依赖和 Reader 命令见末节，早期记录按当时进度保留。

## 复建环境与身份

- 工作树 `C:/Users/zhaop/.codex/worktrees/reader-216/auto-ui` 从既有实施头 `82c3869a2` 接续，合并基线 `0a006fd3aafa5a9fd8e1b5f782a1e4a84691d2a8`。同级依赖为归档检出的 AutoLang `d9230278aedffe27cddbb142782753559cfb76d1`、AutoWeb `10db13179af1f1cf35ba9f5ca7d05bd9e37082f0`、AutoDown `84f67df7be8546eaece576146506f46a5fa128b2`。
- 隔离准备根 `D:/autostack/plan-artifacts/plan-216`，下称 `$work`。仅用 dev/test、离线依赖，未改生成物。因共享编译缓存的临时目录失效，首轮构建 115.544 s 失败，进程内清空 RUSTC_WRAPPER 后改用独占 target。先等待其它任务约 251 s，后按授权单任务定向执行。系统同期其他工作树仍有编译，耗时包含争用。未发起统一回归。既有 Rust 警告仍在。
- PowerShell 显式准备命令如下。测试运行以准备输出的准确 exe 作 `--list` 和逐项 `--exact <完整名> --test-threads=1`。脚本进程包含浏览器、服务启动和清理，不在测试中构建项目。

```powershell
$work = 'D:/autostack/plan-artifacts/plan-216'
$env:RUSTC_WRAPPER = ''
$env:CARGO_TARGET_DIR = "$work/target"
$env:AUTO_UI_ACE_VUE = '1'
cargo build --offline --locked -j 1 -p auto-ui-tools --bin auto-ui-tool --features ace-vue
cargo test --offline --locked -j 1 -p auto-ui-tools --lib --features ace-vue --test plan216_ace_vue_ports --test plan124_ace_vue_routes --test plan1072_vue_error_recovery --no-run
cargo test --offline --locked -j 1 -p auto-ui-runtime --lib --features ace-bridge,doc-surface --no-run
```

| 工具提交 | dev 构建秒 | SHA-256 |
| --- | ---: | --- |
| 89c715dde | 728.316 | 536ef9a7379e2daa1dfcbc05e6cc7acbc54c7187cf0f9d4de6938f0cd217608d |
| b0825d14d | 10.679 | 980c1cb7cb9fa5a60b121d9c1b2fefc1a5b57a9b2c5d56a48379be04efb49a8c |
| 79bb6e3a6 | 156.225 | ad48ed5c53e30def67eaccbaec862791508a759ad5b9e3aa252dee927612d315 |
| ae266dfa7 | 94.376 | adda2b338704631d70267402f79f25bd538d8c8a9f5cf11a9d72c4993fc45711 |
| de38397ce | 39.608 | 910b67f2a0a8ace91f02594716ef722a136389237d41e1c118a4f16c3a4aa398 |
| 201637d20 | 87.706 | 8529c2b1c6addf0d8562b4093c7faae312534f8d7adfbe09be576b3b183ae7cd |

## V1 与 V2 定向复验

T-02 前半段的动态函数、转发 TS、端口目标选择、增量刷新与 Store 证据沿用原工作记录。接续复跑现有测试，每行均为含进程退出的秒数，准备 24.217 s。

| 目标 | 发现秒 | 结果与逐项耗时 |
| --- | ---: | --- |
| plan216_ace_vue_ports | 0.170 | 5/5，0.742、1.083、0.647、0.090、0.494 |
| plan124_ace_vue_routes | 0.168 | 3/3，9.705、0.889、0.260 |
| plan1072_vue_error_recovery | 0.172 | 1/1，2.208 |
| auto_ui_tools 库中两个拓扑用例 | 0.402 | 受限 service 通过 0.102。既有 split 用例误期望已退休 VM 的错误，0.126 失败。2799516ea 分别断言已退休 VM 和实际 ACE split 接口返回 7，重新准备 10.406，发现 0.088，2/2，0.094、0.142。CLI 对 localhost、0 端口、https、有路径和非回环地址均拒绝，合计 0.367 |

运行库前次准备 301.738 s，发现 1.460 s，定向 5/5。真实受检 AutoDown 选择送达模型 0.212 s，嵌套滚动所有权 0.087 s，三个 Web 端口检查 0.085、0.089、0.080 s。导入缓存更改后准备 68.866 s，发现 0.097 s，定向 11/11，逐项 0.151、0.073、0.078、0.407、0.076、0.077、0.077、0.125、0.205、0.124、0.170 s，含缓存污染、关联源码改动、Store 绑定与兄弟模块回归。

## V3 页面与文档

将 `crates/auto-ui-tools/tests/fixtures/plan216-document` 和 `plan216-book` 分别复制到新的隔离项目，设置 `AUTO_UI_ACE_VUE=1`。每个项目根下运行 `auto-ui-tool.exe gen-vue <项目绝对路径>`，确认没有错误页，然后在产出目录 `gen/front/vue` 运行 `node <vite/bin/vite.js> build --outDir <预备静态目录> --base ./`。依赖来自离线安装的 Vue/Vite 与 AutoDown engine 的 package.json、dist，engine 的 .dist-stamp 为 `0da7913b16bbc5bc36e88dd4f605f391d1c37a4badf36c7dc025365cf8cd00aa`。离线安装依赖 5.694 s。

- 对照工具 `82c3869a2` 生成 2.661 s、打包 8.410 s，控制器读数为 `[0,0,0,null]`。初始清理耗时过长，两次失败分别 14.500 和 65.432 s。显式关闭 context 后相同缺陷 1.020 s 复现。
- 工具 `89c715dde` 生成 0.783 s、打包 2.316 s。运行 `python -B crates/auto-ui-tools/tests/plan216_document_browser.py <静态目录>`，含进程退出 1.735 s，通过嵌套所有权、迟到锚点、手动滚动不回弹、修订重定位、URL 更换及路由离开再进入的挂载和卸载顺序。
- 工具 `b0825d14d` 生成 0.635 s、打包 9.076 s。同脚本追加 `--book`，含进程退出 1.173 s，真实章节与卡片切换，双击原文选词核对七项定位字段，返回全文。

### Reader 实际消费

使用真实 API 和离线 Chromium。Reader 以具名记录声明详情项，绕开动态字段文本叶编译限制，AutoLang 通用修复不在本回执内。固定 Reader 页面本地资产与后端摘要，逐个校验静态文件。每个格式独占工作目录、浏览器上下文、服务端口及书库。文档业务由 Reader 管理，框架只提供通用挂载通知与定位。

```powershell
$reader = 'D:/autostack/.wt/reader-012/auto-reader'
$build = 'D:/autostack/plan-artifacts/plan-012/reader-check'
$case = 'epub'  # 同样执行 txt、md
python -B -u crates/auto-ui-tools/tests/plan216_reader_browser.py $case --reader $reader --binary "$build/target/debug/joint-db44f838-back.exe" --sha256 d920a7cc3873c2bff6deafd938c078f5be9579918892e82ca4d7af379a65d765 --ui "$build/ui-combined" --manifest-sha256 c1c3800cee715b8f3a332f5eecf4f36458f96a9d9ef741e1f64763c2e03a4962 --out-dir "$work/retake/$case"
```

| 组合 | 结果，单位为秒 |
| --- | --- |
| ui-v4 与 current-d3f3724c-back | TXT 2.226、MD 2.203、PDF 3.842。初版核验用错返回按钮及哈希格式，改按文件字节核验。一次 MD 首屏超时 27.282。EPUB 同秒重开 4.249 失败，两个记录创建时间相同，取全局最新误取旧会话 |
| ui-v5 与 fresh-d4c076fd-back | Reader 改为显式 EPUB open 结果。前端清单 874f83d9c60bd40b88395e307726f5ea4e74c4962ba2fc1f7068bfd89175ba9a，服务 05a9b53c767cc2806f8124ec8cc917f50295fbd3dadb704e73abd557c73913ec，消费脚本基于 Reader 92a11c3。EPUB 2.715、TXT 2.488、MD 2.440、PDF 3.103，均含进程退出 |
| ui-combined 与 joint-db44f838-back | Reader 脚本检出 54e41da。EPUB 8.316、TXT 5.549、MD 3.982。EPUB 首次两次阅读断言成立但清理超时 30.611，第二次首屏超时 28.564，第三次完成。原始日志为 v3-joint* |

Reader 侧显式准备记录含 ui-v5 生成 113.243 s，首轮 Rust 布尔取反未通过编译，修正后 fresh 生成 108.532 s、构建 10.975 s。V3 验证书架真实文件选择器、详情、章节、返回与再打开。TXT/MD 原文字节和滚动锚点成立。EPUB 两次不同会话且每次只有一个引擎，iframe 中实读原文，离页后宿主移除。未开启 PDF 开关时导入样本被拒且没有创建记录。开启后 PDF iframe、正文文本层、离页关闭服务会话、设置刷新持久化均成立。独立 Notes 跨应用证据见 Reader 的交付记录。

## V3 桌面实测与边界

### 真实服务与输入

恢复受检的 `AUTO_UI_BACK_TOPOLOGY=service`，要求本地已声明 api.at、有效的 HTTP 回环 IP 与非零端口。服务进程归启动者管理，退出时保留原有受检 split 基址恢复纪律。只有测试证据进程可通过最后一步 `await-page` 在文档已经可见时确认离开，输入管道不能更改预声明的动作。详见 [桌面验证约定](../specs/runtime/ace-route-page-loading.md)。

原型计时记录均含对应原生进程，临时观察不计入十秒内的验收。第一版导入缓存只命中壳，定位到轻量扫描把组件声明识别成名为 `{ package` 的未知模块，同时会去重相同模块不同符号。更改后真实组件仍经注册表校验，缓存只持有已扫描的模块索引，依赖文件、版本和声明仍重新解析。

| 轮次 | 结果及失败边界 |
| --- | --- |
| perf-A1、A2、A3 | 构建 52.807、46.601 s。两个短观察窗口和随后窗口均未正常退出，分别 15.842、13.792、26.770 s。A3 阅读页投影 4172 ms，再查依赖 4071 ms |
| perf-B1、B2 | 构建 41.85 s。首次 33.490 s 退出，阅读页包准备 152 ms。换书 ID 后重编译，222 个单元复用 221 个。第二次总计 80.403 s，帧期限失败 |
| ae266dfa7 与 av-epub1 | 独立缓存，允许预热。首启原文 26.418 s，详情返回 32.644 s。再次启动 10.103 s 接入 WebView，固定帧返回过早，浏览器断连。整体 49.176 s。依赖发现从 6993 ms 降到 1350 ms，其中 project imports 实际命中 10 项，deps 57 ms |
| f4a36a099 与 av-epub2 | 构建 55.273 s。既有退出指令监听与验证管道竞争，89.877 s 超时。改为验证进程独占确认管道，启动前核对模式 |
| de38397ce 与 av-epub3 | 正向原生小样本 3.491 s，缺证据路径 0.569 s，尾随指令 3.008 s，错误消息 2.576 s 正确拒绝。Reader EPUB 两次新进程均在原文可见后才发送返回，冷读 53.439 s、返回 60.187 s，热读 17.624 s、返回 20.677 s，整体 81.627 s。页面和路由无错，各一份引擎，两个不同会话 ID，默认 PDF 导入被拒，EPUB 返回详情后服务仍能查到会话 |
| 不分离的 eager 对照 | 未预构建时载入与全部处理器编译混在一起，91.375 s 期限失败。阅读页总计 500 个单元，单独放入准备阶段 |

原生宿主按现有能力降级 `flex-wrap`，没有据此主张与浏览器像素一致。WebView2 仅限独立用户目录和回环 CDP，读取当前应用真实 native-host.html 的 query、引擎个数和 iframe 原文，核对第一章内容及路由退出。没有向页面写入模型或应用适配器。EPUB 服务端离开后记录仍在，不将其计为服务端会话已删除。

### 显式 AV 预构建

先把样本通过真实服务导入隔离库，以实际 book_id 构造待演练的精确路径。验证端用相同源树、服务版本及书库副本。不同书的 ID 会产生不同路由，重新准备后再验证。以下命令从 Reader 项目根执行。

```powershell
$tool = "$work/tool-201637d20.exe"
$env:ACE_NODE_DESKTOP_ROOT = "$work/provider-new"
& $tool --prepare-rq-provider
$env:ACE_NODE_DESKTOP_PREPARED_RUSTC = (rustc --version)
$env:AUTO_UI_ENGINE = 'ace'
$env:AUTO_AV_LAZY = '0'
$env:AUTO_AV_CACHE_DIAG = '1'
$env:AUTO_AV_CACHE_DIR = "$work/new-route-cache"
& $tool --prepare-av-routes src/front/app.at / "/book/$id/chapter/1" "/book/$id"
```

产出的 AUTO_UI_AV_ROUTES_SHA256 值由准备阶段交给验证者并固定。验证时不要从待验文件自身推导期望摘要。命令不运行应用 Init 和 HTTP 请求，验证时仍逐一恢复、校验受检程序。仅启用有匹配摘要、准备好的 provider 与合法受检 service 的路径。自动化示意如下，实际进程需另行设置临时证据路径和 WebView2 配置。

```powershell
$env:AUTO_UI_AV_ROUTES_SHA256 = $pinnedManifest
$env:AUTO_UI_BACK_TOPOLOGY = 'service'
$env:AUTO_HTTP_BASE = $runningLoopbackService
$env:AUTO_UI_SCRIPT = '5:clickpagemsg:0:CardClick,6:await-page:0:Back'
$env:AUTO_UI_MIN_FRAMES = '8'
# 由验证进程重定向 stdin，在正文核验后发送 ASCII Back + LF 并关闭管道。
& $tool --internal-vm-exec-ace src/front/app.at
```

本次使用 rustc 1.98.0 (88d9e12ae 2026-08-18)，provider 显式准备 0.660 s。Reader 3bc19df 工作树、真实 EPUB、联合后端和 `201637d20` 准备耗时 92.217 s，清单 SHA-256 为 `e1320602e1865d9da5bedea5122488b0b4e8b872c348eb9bb9688f22de0df140`。首个 CDP 连接超时 15.315 s。复测 48 份输入核验 38 ms，壳、书架、阅读页和详情分别 94、292、500 和 241 个单元，均已命中且 lazy_stubs 为 0，分包 280、500、2048、532 ms。接入 WebView2 为 6.532 s，读出原文 6.698 s，原生进程完成 8.537 s，含服务与清理脚本总计 9.408 s，命令 9.948 s。journal.db 在消费前后摘要均为 `e493fcc71b37a391a34f24a7b9e2218b297878e3224a31c87f62eb280f397b28`。这里“只读命中”指不重新编译或写入程序，底层 ManagedStore 仍可能维护锁与 SQLite 日志。

### 并行校验与负控

`74f8e9d692e994946cddcafd230caef54baf9027` 的构建等待空闲内存 37.915 s，准备 103.231 s，工具 SHA-256 为 `ce9be47ceffbede6846d9a98dbd6dcae1064684a6bf6039cafc1aff231c49820`。使用同一预构建清单，设置 `AUTO_UI_AV_PREFETCH=/book/<实际ID>/chapter/1`。工作线程只进行不可变程序的校验，路由实例和 Init 仍在实际导航时创建。

- 错误清单摘要、源码摘要变化、模块表变化、启用惰性模式、包缺失和预取未登记页面逐项拒绝，命令耗时 2.034、0.982、0.477、0.428、0.477、0.814 s，均没有编译回退。
- 首次 CDP 连接时页面尚未列出，15.333 s 失败。同源、同路径匹配保持不变，在连接后等页面就绪。70 ms 步进下，WebView2 目标 4.565 s，原文 4.963 s，进程 6.715 s，完整 8.235 s。常规 20 ms 步进下分别为 3.740、4.041、5.259、6.512 s，两次均复用同一真实书籍 ID、不同服务会话与 WebView 用户目录。
- 常规步进下，清单核验 37 ms，壳 202 ms、书架 382 ms、阅读页 1840 ms，两个页面在导航时均为 `wait_ms=0`。两秒显示预算尚未得到证实。受检运行时仍需做完整程序验证，另有原生窗口首帧、打开服务会话和新 WebView2 的加载成本。需继续测量 OS、Iced 与 WebView2 启动各阶段，不能简单省略程序验证。
- Reader 验证宿主后续改为独立本地端口，`1ee09f867` 改用文档所在页的原点精确匹配 EPUB open 路径。首轮核验脚本计时 9.603 s，外层进程 10.149 s，按超限记录。

## 交付候选与最后一次复演

### 实际依赖和旧回执

工作树计划第 80～84 行和主检出未提交的回执都仅勾选 T-00、T-01。工作树第 102 行仍描述等待语言接口。主检出第 106～139 行记录了接口接入及当时 V3 的三个阻塞。该文件在主检出由其他工作持有，本报告单独记载接续，不修改上述计划或代表评审签字。

- [AutoLang PLAN-1350](../../../auto-lang/docs/plans/archive/1350-checked-vue-web-function-bindings.md) 已归档 5/5，合并 `2e68cc08cd`，归档 `d9230278ae`。实施依赖正是该归档版本。与 AutoLang 当前 `6de0a9ac6a1d2a15828aff71d2506b64ac919d00` 的 `crates/core/src/source/web_imports.rs` 同为 blob `086ece23bd8cf689d92e6dd1a2f7889394578815`，未据此断言两个完整仓库可互换。AutoUI 通过 `ace_web_ports.rs`、`ace_package_sfc.rs` 接入 AgeWebImports。D-1350-01 已有 W3 实证，[债务表](../../../auto-lang/docs/plans/KNOWN-DEBT-AND-RISKS.md) 第 8126 行仍需归属仓回签。D-1350-02 和 03 也未在本分支变更。
- W3 以 `95c35d560` 在四个隔离源目录运行 `gen-vue`，改动真实 TS 导出值，撤去并恢复 `stamp` 的 export。生成分别 0.477、0.547、0.535、0.510 s。正常页面打包 5.189、1.685、1.828 s。真实 Chromium 点击后读数先为 `ts ts 1`，修改后为 `checked checked 1`，移除导出仅 first 页诊断 `source.use-web.signature`，恢复后再次读到 `checked checked 1`。每次离页两个全局注册表均清空，返回后重绑，零页面异常。三个正向运行含进程退出 1.717、1.639、1.534 s。日志在 `$work/t2/r95*`，增量对拍见永久测试 `checked_web_ports_bind_local_and_forwarded_functions`。
- [AutoDown PLAN-087](../../../auto-down/docs/plans/archived/087-autodown-book-reading-profile.md) 的源码和双端交付已归档 5/5。AutoDown `7bb7b35c` 与 AutoUI `9bdbbcf8` 分别是当前依赖和 AutoUI master 的祖先。AutoDown 依赖 `84f67df7` 与核对时 master `48cd962f` 的 `autodown/packages/engine` 子树均为 `95e2024ab2477f4064591a8c81de035c95c6ecf5`，包含 Rust 实现。原生编译依赖 `auto-ui-runtime/Cargo.toml` 指向该目录下 rust。Vue 需要同版 `@autodown/engine/render`，核对的是本次预构建 dist 及真实选区测试，不能沿用旧 dist 的存在性判定。AutoUI master 已有 `render_book_document`，受检 ACE 的选择回传、Vue 导入、文档生命周期和本地 Web 端口接入位于本分支。
- 附加原生套件显式准备 244.769 s，命令为上文 runtime 准备命令增加 `--test plan124_routes`，并设置已准备 provider。运行库定向发现 0.133 s，14/14 通过，逐项 0.247、0.157、0.287、0.126、0.098、0.101、0.730、0.117、0.097、0.117、0.258、0.317、0.209、0.317 s。含确认信号和清单替换拒绝。
- 附加的 `auto-ui-runtime --test plan124_routes` 发现 0.093 s，9/10，通过项 1.564、0.432、2.076、1.362、1.456、2.039、0.466、0.249、0.401 s。失败项 `routed_blog_contract_uses_the_checked_app_backend` 第 574 行读取缺失 articles 页，0.748 s。12 月 13 日旧二进制和本次二进制在相同行分别 2.670、1.068 s 复现。隔离复刻其前端，生成 5.945 s，后端调用返回 future，直接调用 len 或读取记录字段遭拒。仅在隔离样本给调用附加 .wait，4.282 s 后生成真实 articles.vue。该旧测试仍红，未改其断言，也没有以临时样本充当通过。这一项区别于计划指定且通过的 `auto-ui-tools --test plan124_ace_vue_routes`。

### V3 联合内容

Reader `bd01b292119dc9efc39993413cd39d7079654a9f` 与 `joint3` 输入逐项核对 src 和 pac.at 共 293 项。PDF 的 manifest.json、pdf-host.css、pdf-host.html、pdf-host.js 四份由 `c02547d` 更新并从 Reader 工作树供给真实服务。pdf.at、reader_pdf/mod.at、sharedio.at 只有换行差异。其余逐字节一致。后续 `7368fb17` 仅调整测试文件，src 与 pac.at 不变。Reader 侧 joint3 的前端生成使用 `79bb6e3a6`，耗时 184.997 s，服务构建 27.413 s，前端打包 30.483 s。

最新运行命令由 AutoUI 工作树执行。用已安装的 Chromium headless shell，复演者可以指定其完整路径。每次采用新的输出目录。

```powershell
$reader = 'D:/autostack/.wt/reader-012/auto-reader'
$build = 'D:/autostack/plan-artifacts/plan-012/reader-check'
$work = 'D:/autostack/plan-artifacts/plan-216'
$bin = "$build/target/debug/joint3-9a71a673-back.exe"
$binarySha = 'f93a1adfbffbea9f76a85366cce430dfe4ed69f93b9cadcdb2993335f63573bb'
$webSha = 'b345010abfd881da03471d8f34ba5be04a44047936a8c069e18776fabc957e86'
$chrome = "$env:LOCALAPPDATA/ms-playwright/chromium_headless_shell-1248/chrome-headless-shell-win64/chrome-headless-shell.exe"
foreach ($case in @('pdf-reopen', 'epub', 'txt', 'md', 'pdf')) {
    python -B -u crates/auto-ui-tools/tests/plan216_reader_browser.py $case --reader $reader --chrome $chrome --binary $bin --sha256 $binarySha --ui "$build/ui-combined3" --manifest-sha256 $webSha --out-dir "$work/web-retake/$case"
    if ($LASTEXITCODE -ne 0) { throw $case }
}
```

| 检查 | 脚本秒 | 含退出秒 | 结果 |
| --- | ---: | ---: | --- |
| pdf-reopen | 6.264 | 6.487 | 原件上传，两次打开，真实画布有尺寸且可见，首篇正文出现，独立会话，两个 iframe 与服务端会话分别释放 |
| epub | 5.653 | 5.865 | 两次读取原文，只有一份引擎，两个独立会话离页后宿主移除，服务记录保留 |
| txt | 7.011 | 7.209 | 两次原文、锚点、返回、默认 PDF 拒绝 |
| md | 5.146 | 5.368 | 两次原文、锚点、返回、默认 PDF 拒绝 |
| pdf | 6.072 | 6.277 | 四条页面路由、PDF 关闭、偏好设置重载 |

旧版错等后端端口的三个 EPUB 日志 `compat3-epub-initial.log`、`compat3-epub-second.log`、`compat3-epub.log` 保留，分别 51.388、6.474、7.424 s。联合版第一次运行 EPUB 等详情、TXT 等正文超时 46.137、7.397 s，PDF 超过预算 13.302 s，MD 6.893 s 通过。明确 Chrome 路径的复验 EPUB 5.403、TXT 5.378、PDF 5.852 s 完成。增加 PDF 重开检查和 EPUB 服务记录读回后见上表。PDF 退出时测试代理记录 Windows 10054 断连，页面未报 JS 错，关闭判据由服务实际返回。Reader 同组 `compat3-txt.log`、`compat3-md.log`、`compatprobe-epub.log`、`combined3-web-routes.log` 分别 6.553、6.024、6.583、7.480 s。详情与正文图为 `run-combined3/detail.png` 和 `run-combined3/pdf.png`，SHA-256 分别为 `41fd701d2ba6a83c9270daa9c6e3c97eb7939604d67fc4a892c863850bcbc415` 和 `51de420a16815922c2f1a503a7c0a083359b14e44e22aab62781465a5314cd21`。旧 route-error.png 仍在，不作为通过图。

### 最新桌面复演

`95c35d560` 是最后一次修改 Rust 代码的提交。构建含等待同一 target 的时间 202.787 s，工具 SHA-256 见下。根路由重新挂载只共享已验证的程序。初次静态夹具不产生可持久化包，0.195 s 被拒。用有状态的受检夹具准备 0.333 s，2.974 s 真实运行 `/ → /other → /`，三个会话为 2、3、4，根程序仅恢复一次，模型重置为 ready，焦点恢复。早期 Reader 清单回放的完整命令 9.638 s，WebView2 目标 6.983 s。

```powershell
$tool = "$work/tool-95c35d560.exe"
$toolSha = 'b04b8ca68f1a0481adddbad692bffebd1d08eba1e6d20d8538b022a5ece4dff5'
$env:ACE_NODE_DESKTOP_ROOT = "$work/perf-provider"
$env:ACE_NODE_DESKTOP_PREPARED_RUSTC = 'rustc 1.98.0 (88d9e12ae 2026-08-18)'
$case = 'crates/auto-ui-tools/tests/plan216_reader_desktop.py'
$fixture = "$work/av-j3"
$routesSha = '3b7d0426df5a4735e8125488653ebcd41bf0429dd638221d27f047f0c55ad8ec'
$shared = @('--reader', $reader, '--fixture', $fixture, '--tool', $tool, '--binary', $bin, '--tool-sha', $toolSha, '--binary-sha', $binarySha)
python -B -u $case verify @shared --out "$work/av-replay-new" --routes-sha $routesSha
```

独立准备时换用全新 `--fixture`，执行 `python -B -u $case prepare @shared`，该操作显式导入真实 EPUB 并编译精确路径，新的书籍 ID 对应独立清单，使用准备步骤打印的摘要。先复建 provider 时同样使用新的目录。每轮验证需新的 `--out`，不在验证内启动编译器。

联合版 AV 预构建 61.769 s，50 个文件，壳、书架、阅读页与详情分别 94、292、530、241 个程序单元，全命中且无惰性存根。两次独立进程的 WebView2 目标分别 2.423、2.725 s，原文可见 2.851、2.924 s，完整命令 5.007、5.228 s。两个 EPUB 会话不同，退出后记录仍可读，默认 PDF 开关关闭。journal.db 前后摘要均为 `2d625a0e87cca0b9e15cab0ca4080b999413423223d3d51d3913e6150ab3a1a5`。永久复演脚本使用该组输入再跑，目标 2.169 s、原文 2.449 s、完整命令 4.192 s。

永久脚本另在新目录 `av-j3-bound` 独立执行 prepare，57.771 s，摘要 `33bd768854726efdca65ae21b942b3430d90089ddcfd3c0ef30e7aa6bc2b00a8`。verify 进程 5.109 s，其中目标 2.654 s，实际原文 3.090 s。两秒显示目标仍未达成。未放宽脚本和计划的十秒验收预算。

## 独立复审入口与未过项

本次实施候选为 `0e00bbfdba48451228f6915c62b5350a0f24015c`，包含脚本与 SD-02。此后本报告单独提交。与核对时 AutoUI master `a377e32fe4adcb491f3c9e59899ca6c1a803907a` 分别有 27 和 233 个独有提交。共同修改 `ace_node_desktop.rs`、`ui/mod.rs`、`bin/auto_ui_tool.rs` 及 `tool_ops.rs`。候选的 `git merge-tree --write-tree --name-only master HEAD` 返回 `bb4b79a1b4d31e14fcd7866f1a14a0a06eb5a78e`，无文本冲突。主检出有未提交计划、Cargo.lock 等改动，本分支没有覆盖。合成树尚未编译或投产。

| 门 | 本次证据及仍需处理的事项 |
| --- | --- |
| T-00、01 | 按既有回执完成。V1 与 V2 对应 AC-01、02 的目标测试通过 |
| T-02 | SD-01、SD-02 和 V3 已有实施证据。Reader 具名记录解决当前详情消费，未修改 AutoLang 的动态字段通用规则。受检滚动控制器和文档挂载、真实导入、四路由、EPUB 与 PDF 重开、旧格式、AV EPUB、默认 PDF 关闭均已有复演入口。可提交实施候选供独立复核 |
| T-03 | 未进行。独立上下文需固定候选和依赖，重做 V1 正反例及增量、V2、V3，核查既有失败归因与分支对 master 的差异 |
| T-04 | 未进行。需复审通过后，由主检出持有者协调在途变更，复核合入树、验收合入后提供的工具、更新执行计划与外仓交接，随后才可归档。未推送或发布 |
| 额外边界 | 上文附加博客示例仍红。既有回执记录的 980、105 等非目标测试未在这里重跑。AutoLang D-1350-01 尚未在登记仓正式关闭，EPUB 离开后的服务记录由 Reader 决定清理策略。无统一全仓通过或两秒启动结论 |

## 2026-12-20 首轮复审退回后的复验

[首轮独立回执](../reviews/216-reader-ace-vue-routes-and-document-surface.md) 固定于 `c77758875`。本次修复为 `67f80edea8a78a070f69c7d297501505a61424dd`，测试和 SD-02 为 `15d7cd547650ea5a89cd9f5df7ae66ca6b85798e`。仅供再次独立复核，尚未合入、归档或更改首轮判定。仍使用独立回执固定的 Reader 输入，本节不覆盖其后 Reader 的改动。

本机新工件根为 `C:/Users/zhaop/.codex/worktrees/reader-216/plan-216-artifacts`，下文日志相对其 `round2/`。D 盘首次准备在 43.410 s 后因空间不足链接失败。迁至 C 盘后 dev 工具准备 19.338 s，`tool-67f80edea.exe` SHA256 为 `443431c972e0cb292cf3d4873afe5a198c6a5aace77ba40e1414dc4852e56c5f`。独立准备命令如下。

```powershell
$env:CARGO_TARGET_DIR = 'C:/Users/zhaop/.codex/worktrees/reader-216/plan-216-artifacts/target'
$env:RUSTC_WRAPPER = ''
$env:AUTO_UI_ACE_VUE = '1'
cargo build --offline --locked -j 1 -p auto-ui-tools --bin auto-ui-tool --features ace-vue
cargo test --offline --locked -j 1 -p auto-ui-tools --lib --features ace-vue --test plan124_ace_vue_routes --test plan216_ace_vue_ports --test plan1072_vue_error_recovery --no-run
```

### R1 至 R3，选择目标和导出

按首轮命令在副本逐项生成。`probes.log` 记录 control、vm、default、asi、missing、mixed、forwarded、onlyvm、explicit，分别用时 1.158、0.430、0.533、1.195、0.463、0.485、0.405、0.388、0.466 s。显式 VM、混合大小写、转发及只有 VM 的稳定路径进入 `ace.web-port`。仅默认导出的 mark 和删除导出的对照均进入 `source.use-web.signature`。稳定路径、去除 note 行末分号及显式 Web 的具名导入均成功。所有对照的兄弟页正常。

测试准备三轮 38.137、21.033、17.445 s。按上文设置环境后使用 `target/debug/deps/plan216_ace_vue_ports-566ef000e5b1c1fb.exe` 的 `--list` 发现用例，再按 `--exact <name> --nocapture --test-threads=1` 分别执行。前两轮测试设计修正保留在 `tools.log` 和 `tools2.log`。所有消费者都失败时旧 ext 副本可能留在磁盘，故让兄弟页继续消费同一文件的 stamp，严格核对仍使用的源文件、路由与独立清洁生成结果。纯 TS 正文变化可以没有 SFC 改写，此时核对 ext 字节，仅切换错误页及恢复时要求改写计数。没有清除无人引用的磁盘副本。

`tools3.log` 记录最终 7/7，发现用时 0.030 s，每例用时 0.108 至 2.330 s。新增两例覆盖逐项编辑、诊断、兄弟页、独立清洁对拍、撤销后还原、字符串及注释伪导出。既有 PLAN-124 三例 9.726、0.915、0.244 s，1072 恢复例 2.573 s，工具拓扑及清理四例 0.075 至 0.142 s，均通过。

### R4，V1 浏览器退出

首轮 21.716 s 失败和 3.301 s 重试保留。新增 `python -B -u crates/auto-ui-tools/tests/plan216_web_port_browser.py <static>`，对 `r95edited` 和 `r95restore` 追加 `--prefix checked`。复用原 `D:/autostack/plan-artifacts/plan-216/t2/r95*-static`，另为新工具生成的 control、asi、explicit 独立准备静态输出，分别 2.595、1.793、1.578 s。脚本核对本地、异步和同步调用值，离页后两个注册表清空，返回后重绑再调用，拒绝页面异常。含清理超过十秒仍失败。

调试时曾遇到首页导航超时后关浏览器耗时 70.193 s，以及初版脚本整元素精确匹配 start 失败。改按原入口核对可见内容后，`browser3-r95edited.log` 再次出现断言全过而进程用时 20.803 s 的失败。断言 0.565 s，关闭上下文 0.012 s，`browser.close()` 19.390 s，Playwright 停止 0.015 s，HTTP 退出 0.005 s。已定位到浏览器关闭调用，尚未确定其内部等待原因。

打开 `DEBUG=pw:browser` 记录正常退出，按 r95base、control、asi、explicit、r95edited、r95restore 顺序分别重跑，进程共用 2.092、2.095、1.171、1.073、1.138、0.916 s，见 `browser-final-*.log`。此次关闭浏览器用时 0.030 至 0.995 s。未截断退出流程，仍有偶发超时风险。

### R5，Reader 详情跳转

保留首轮 9.288 s 等 iframe 超时及 7.793 s 通过。沿用首轮 `plan216_reader_browser.py pdf` 的 frozen-reader、joint3 后端、ui-combined3 和双摘要，输出目录逐次隔离。原入口两次进程用时 7.649、6.345 s，四路由、导入、打开与关闭、偏好重载均通过。

另复制冻结的 Reader 测试入口观察导航、按钮状态和请求。首次 `pdf-trace.log` 首页 goto 已超时，进程 20.988 s，尚未到达详情页。`pdf-trace2.log` 复跑 9.778 s 通过。相对观察起点，目录 1.380 s 返回 200，继续按钮 1.766 s 已启用，点击 1.805 s 返回，catalog 请求 1.819 s 返回 200，章节导航 4.070 s，PDF open 4.117 s 返回 200，iframe 4.149 s 导航，close 5.068 s 返回 200。该次目录正常且按钮可用，但点击至 iframe 已用 2.344 s，未能确定首轮 3500 ms 等待超时的唯一原因。未延长等待或改动产品入口。

## 2026-12-20 二审退回后的浏览器及 SD-02 复验

[二审回执](../reviews/216-reader-ace-vue-routes-and-document-surface.md) 固定于 `781ed0733`。原 headless shell 首轮 r95base 94.312 s、control 33.626 s 的失败和原样重测均保留。该次改动只涉及浏览器测试及 SD-02。对照 `independent-cbde2e8d1/forwardonly` 的实物，纯转发报 `source.use-web.signature` 并指向 desktop-only 的 `greet.vm.at`，直接导入和作为本地单元加载的混合端口可报 `ace.web-port`。未改编译器和既有输入。

沿用上节 C 盘工件根，新日志在 `round3/`。使用离线完整 Chromium 1248，Playwright 以 headless 方式启动，无持久化用户目录。脚本核验安装目录和运行版本 `156.0.8078.4`，Windows 还核对可执行文件 SHA256 `7f08161bbeb2853ffe1780a9ded4985087f52efb9725d7d8207aabdd42f7cfb9`。传入旧 headless shell 在启动前拒绝，0.748 s。按二审六个预制静态目录逐一运行，以下为单例命令。未传 `--chrome` 时仍选用 Playwright 安装的完整 Chromium 并作相同校验。

```powershell
$env:DEBUG = 'pw:browser'
$chrome = "$env:LOCALAPPDATA/ms-playwright/chromium-1248/chrome-win64/chrome.exe"
python -B -u crates/auto-ui-tools/tests/plan216_web_port_browser.py $static --chrome $chrome
```

`r95base`、`r95edited`、`r95restore` 取 `D:/autostack/plan-artifacts/plan-216/t2/<name>-static`，后两者加 `--prefix checked`。control、asi、explicit 取 C 盘工件根下 `round2/<name>-static`。本次脚本与 SD-02 为 `1c70fcf2c3fa1951e584eee29970be3f41c15524`。

完整浏览器会请求页面中声明但六个目录均缺少的 `/favicon.ico`。起初 r95base 失败两次，6.456、2.442 s。`http-r95base.log` 确认仅该请求返回 404。独立静态服务现只在这个文件缺失时返回 204，保留原有图标和其他所有请求的真实结果。端口只绑定回环地址，服务以同一进程的线程运行，关闭时等待请求线程和服务线程退出。控制台和页面错误仍拒绝，并增加 HTTP 错误、主页 200、完整单词及返回后完整值校验。页面等待仍为 3000 ms，脚本总计超过十秒失败。测试不改动任何预制文件。

| 预制输入 | 串行进程秒 | 其中 browser.close 秒 | 无路径参数再验进程秒 |
| --- | ---: | ---: | ---: |
| r95base | 2.646 | 1.164 | 6.372 |
| control | 2.100 | 0.547 | 1.997 |
| asi | 1.786 | 0.376 | — |
| explicit | 1.557 | 0.164 | — |
| r95edited | 1.446 | 0.093 | — |
| r95restore | 1.420 | 0.151 | — |

`times.txt` 记录从启动 Python 到进程退出的耗时。以上八次均在 `serial-*.log` 或 `default-*.log` 读到 web start、ts 1、ts ts 1 或对应 checked 值。两个注册表初始各有相同的两个符号，离开后均为空，返回后按原符号重绑并重新调用，errors 为空。Playwright 日志均有正常关闭、exitCode=0、signal=null、临时目录清理完成，无强杀。脚本在浏览器关闭后还计入驱动停止和 HTTP 服务退出。

补充失败与限制如下，均保留原日志。

- 无页面的独立上下文 `empty.log` 进程 9.685 s，关闭浏览器 7.612 s，其中约 1.027 s 用于临时目录清理。早期服务改动后的 `ports-r95base.log` 断言通过但进程 12.599 s，脚本 11.040 s，浏览器关闭 4.241 s，按原时限判失败。
- 另取 control 的隔离副本，故意不复制样式或字体。准备分别 0.091、0.206 s。缺少样式时 `no-css.log` 记录 index.css 404，未读到 start，进程 4.138 s 后返回非零。缺字体的探查 `no-font.log` 在请求字体前首页导航已超时，HTTP 服务在上下文关闭后才记录首次 GET 并遇到 10053。进程 22.313 s，其中正常关闭 17.517 s。此次超时不能作为字体反例通过的证据。
- 六个正式样本及两个默认入口已完整复验。切换到同版完整浏览器也不能保证每次调度和退出都在十秒内，尚无证据能确定 Windows 偶发等待的唯一原因。保留二审判定，R4 交独立复核，未修改计划、主检出或合入状态。

## 2026-12-20 三审退回后的资源检查，R4 仍阻塞

[三审回执](../reviews/216-reader-ace-vue-routes-and-document-surface.md) 为 `abb8f7eed`，原始 asi 进程超时 121.475 s 的日志继续保留。以下为本轮实查，记录在上节工件根的 `round4/`。脚本改动 `4ef7374575891377223c9cf9faaf39994127c4b0`。三审中 R1～R3、R5 及 SD-02 的结论不变。

- 完整 Chromium 1248 的 Playwright 启动参数已禁用代理、后台联网、同步和更新，使用本机唯一临时 profile。本轮将相关开关明写在脚本中，另禁用 GPU 着色器磁盘缓存并单列首次导航计时。通过 `about:blank` 观察原始启动和尝试启用 `NetworkServiceInProcess` 的两次独立进程，耗时 1.554 和 1.135 s。两次均有独立的 network.mojom.NetworkService 进程，故没有采用该实验开关。
- 先在仅有 CPU 预检的版本上用三审的 asi 原命令实跑。03:10:05 +08:00 开始，驱动启动期全机 CPU 91.0%。浏览器启动含身份校验 7.055 s，首次导航 3.004 s 超时，3.176 s 的断言阶段未达到业务值。03:10:17 请求关闭，03:10:20 本地服务才记录首次 GET，写回时客户端已断开，10053。03:10:47 Playwright 自行请求强制结束，03:11:44 进程退出，关闭浏览器共 87.208 s。驱动退出 0.027 s，服务回收 0.010 s。完整进程 98.571 s，**失败**，见 `gated-asi.log`。预约窗口已用尽，本轮其余五例未运行。
- 03:10:24 记录的系统可用物理内存为 1,885,835,264 字节，CPU 91.5%，另有七个 cargo、六个 rustc、一个 rust-lld 和一个 cargo-nextest。03:11:43 可用内存进一步降至 1,301,651,456 字节。现场实有资源紧张，尚不能由此确定 Chromium 卡住的唯一原因。没有操作其他任务。
- 为避免在明显过载的本机继续启动浏览器，最终版本将 Windows 预检设为驱动启动期间全机 CPU 至少 95% 或启动浏览器前可用物理内存低于 2 GiB 时输出 `BLOCKED`、退出 75。采用两个系统计数器快照，无等待或重试，计时含驱动及本地服务回收。这是本机测试入口的资源门槛，不改变产品运行要求。任何非零退出均不能算通过。
- `preflight-controls.log` 中饱和 CPU、低可用内存、普通资源和边界四项模拟输入按预期分别返回 75、75、0、0，独立进程 0.366 s。03:11:54 对预检执行只拒绝的入口核对，配置旧 shell 以免意外启动浏览器。实测全机 CPU 89.1%、仅余 683,384,832 字节，在检查可执行文件之前即返回 75，进程 1.408 s，见 `refused-guard.log`。此次未执行页面断言。

沿用上节六项输入和同一命令，在其他构建不占满本机的时段逐项复查，必须包含正常关闭与清理。保留单例十秒、页面三秒和原有断言。当前未取得最终预检版本的六项通过证据，不能签收 AC-04。

## 2026-12-20 T-04 合成版本与复建

本节是交付核对。文中的旧版通过、失败和阻塞记录保留原时点的结论。实施工具源码为 `94fe5f56634c79bb8cb0881ba301b846bbce9d90`，此后仅更新测试脚本和文档。交付前复核头 `51c2ece97d368f71e3bc6bee1d2f11ed509966a9`。见 [独立复核](../reviews/216-reader-ace-vue-routes-and-document-surface.md) 末节。

### 变基与合同

- 受审实施头 `ad71c991c`，最终复审记录 `7cf10af70`，原链保存在本地 `refs/plan-recovery/216-reviewed-r1`。相对于 `0a006fd3a` 的计划提交变基至主干 `c6efaccf0`。重放 39 个非合并提交，保留主干窗口主题和窗口开启前的验证输入校验。`git range-diff` 第 18、19、22 项只有上下文变化。重放完成时的树 `01cd737ca8c9fbbaf844fe482d4aedb5e6411525` 与变基前 `git merge-tree` 预演精确相同。39 个文件中 35 个与原审完全相同，另四个重合路径是 `ace_node_desktop.rs`、`ui/mod.rs`、`bin/auto_ui_tool.rs`、`tool_ops.rs`。
- 保留主检出原有两条 12 月 13 日及首次过载的执行记录。验收条款 §0～8 规范化摘要保持 `1e84c16ecf6da9829e386f8a2fff87f2439ed7e6b5f499250c4e0e03f22810bb`。三份正式合同均与受审文件一致。核对 Git 规范内容的 SHA-256 如下。

| 合同 | SHA-256 |
| --- | --- |
| [路由页](../specs/runtime/ace-route-page-loading.md) | `0beaa94799c2c3aaf695310c96342fca9117bb78c3663345c93b7b89f76f122a` |
| [包组件](../specs/runtime/ace-package-widgets.md) | `84039c5a97f11a11ec246a45ac33310b71f030d6bf4a4fe2d59a70ddf9348f4f` |
| [AutoDown 选区](../specs/ui/autodown-reading.md) | `9af3903153b86c38836a2e51179fb57b5a0fb66970b43bf190436bfae0035359` |

### 精确依赖与工具

在单独的 C 盘目录以 `git archive` 平铺四个同级检出。AutoUI 使用上述源码头，AutoWeb 和 AutoDown 使用本报告开头两个固定版本。AutoLang 固定 `1dfc38494c9fbc8087a56a4410f9ed5400b8b4e9`。原受审依赖 `d9230278ae` 缺少主干 UI980 使用的进程内接口，准备 62.097 s 报 E0425。`6de0a9ac6a` 已引入新的本地包 `ace-source-ast`，与仓库原锁冲突，1.451 s 失败。只在隔离副本通过离线元数据定位差异，恢复 Git 原锁，选择上游引入新包前的正式提交。未修改主检出 Cargo.lock，不保证其他浮动依赖组合能用相同锁复建。

本次使用 rustc 1.98.0 (88d9e12ae 2026-08-18)。工具准备 824.334 s，沿用 dev/test，单任务离线构建，存在既有 Rust 警告。工具 `tool-94fe5f566.exe` SHA-256 为 `1559f541fe05c16d6d8813e55b73cdcb28a0e1b7651adc4f061fc236ebec201a`，仓库原锁为 `af65e4d8f71a549c0afe112db88eb345ac0b3ea06702ff13a69a6b58ccec5f14`。新工具按 [主干 UI980 边界](../specs/runtime/linux-av-session.md) 注册进程内提供者，身份随二进制固定。`--prepare-rq-provider` 不产生磁盘库。验证预制 AV 时仍需显式提供非空 `ACE_NODE_DESKTOP_PREPARED_RUSTC`，本次使用上述实际编译器标识。该条件不能独立验证编译器身份。Linux 指定目录另有 `ensure_ui980_provider_at` 合同。

```powershell
$stack = 'C:/Users/zhaop/.codex/ui216-land'
$d = 'C:/Users/zhaop/.codex/worktrees/reader-216/plan-216-artifacts/landing'
$env:AUTO_LANG_ROOT = "$stack/auto-lang"
$env:AUTO_WEB_ROOT = "$stack/auto-web"
$env:AUTO_UI_ACE_VUE = '1'
$env:RUSTC_WRAPPER = ''
$env:CARGO_TARGET_DIR = "$d/target"
Set-Location "$stack/auto-ui"
cargo build --offline --locked -j 1 -p auto-ui-tools --bin auto-ui-tool --features ace-vue
cargo test --offline --locked -j 1 -p auto-ui-tools --lib --features ace-vue --test plan124_ace_vue_routes --test plan216_ace_vue_ports --test plan1072_vue_error_recovery --no-run
cargo test --offline --locked -j 1 -p auto-ui-runtime --lib --features ace-bridge,doc-surface --no-run
```

### 定向复核

两个 test 准备进程分别 68.863 和 428.132 s。使用输出的测试程序先 `--list`，再逐项 `--exact <name> --nocapture --test-threads=1`，实跑 23 项全部通过。详见 `$d/test-{tools,runtime}/summary.log`。各用例墙钟含清理和进程退出，未拆出单独清理时间。机器同时有其他仓编译任务，本次只做定向复核，未运行统一全仓回归。

| 模块 | 实跑 / 发现 | 发现秒 | 用例合计秒 | 单例最长秒 |
| --- | ---: | ---: | ---: | ---: |
| 工具拓扑和清理 | 4 / 277 | 0.602 | 0.718 | 0.372 |
| 原 1072 诊断恢复 | 1 / 1 | 0.234 | 2.875 | 2.875 |
| 原 124 路由 | 3 / 3 | 1.486 | 13.751 | 12.157，原样图库用例 |
| 216 受检端口与路由 | 7 / 7 | 0.257 | 9.896 | 2.899 |
| 运行库选择、滚动、信号、缓存和 Web 端口 | 8 / 1568 | 0.926 | 0.675 | 0.133 |

- V1 以新工具重建 12 份正反例共 8.879 s，六个正常输入单独打包共 12.795 s。54 份静态文件与独立复审通过的六例逐字节相同，沿用其全部浏览器证据。独立复审者另做 12 项生成对照。
- V3 文档、书籍分别生成 0.775、0.695 s。静态准备 1.902、13.668 s。书籍曾因缺 lowlight 和错误的 Vite 所在目录先后失败 1.452、0.088 s，复制既有 PLAN-087 离线消费依赖 29.983 s 后使用已固定的 Vite。输出 9 和 63 份静态资源与原审相同。
- 原 shell 下文档首次导航超时，56.890 s；书籍读到内容但退出超时，43.325 s，均计失败。`cbc9c9e29` 复用前述完整 Chromium、容量预检及静态服务，保留内容与 2000 ms 等待条件，明确检查完整退出十秒上限。文档通过 3.999 s，书籍先行过载 1.247 s 退出 75，后于独立窗口 1.676 s 通过。运行日志 `full-document.log`、`full2-book.log`。

### Reader 复验与交接

新工具消费原 `joint3`，对照 Reader `7368fb17b7c446729b068daeeea1358b75add642`。302 项输入差异仅本报告前文列出的四份 PDF 宿主资源，运行服务仍从固定 Reader 的 `src/assets/engine-assets` 提供它们。新生成 232.955 s，Vue 的 24 份源文件与旧版全同。前端最初缺少项目级 lowlight，准备失败 12.123 s。恢复该项目离线依赖 8.853 s 后打包 17.559 s，产生 67 份文件，与原 69 份开发件有九项差异，保留作模式对照。随后按原开发入口显式设置 `NODE_ENV=development`，继续使用同一 `prepare_reader_ui.mjs` 和 Vite 5.4.21。准备 24.401 s，输出 69 个文件。逐一校验清单，64 个相同，另五个仅 Vue `__file` 字段包含不同本地目录，计 13 处。只在内存比对这些路径，测试使用原始输出。

- Reader PDF 原入口先遇到旧 shell 完成业务后关闭超时 63.928 s，再遇到完整浏览器首次导航超时 62.314 s，均失败。`51c2ece97` 将完整 Chromium 1248 身份和主机容量检查前置，不改 Reader 产品脚本、页面等待、端口和业务断言。显式传入旧 shell 0.552 s 即拒绝。使用实际新站点复验导入、四页、PDF 画布和关闭、偏好重载，6.662 s 通过。代理退出时记录连接重置 10054，浏览器正常退出并完成清理。
- AV 桌面以新工具、全新缓存运行 `plan216_reader_desktop.py prepare`，默认关闭 PDF 时上传明确拒绝，导入真实 EPUB 并编译具体路由，总计 109.859 s。固定 50 份输入，路由清单 SHA-256 为 `b0067ffc59c3a8d7b82bb215c34c8b81c34f746d591c1d1619f8dcbfbb40734b`。`verify` 新进程以四个预制包命中，三次路由切换无错误。WebView2 目标 3.670 s、原文 3.889 s，整项含清理 6.328 s。退出后 Reader 仍有对应 EPUB 会话记录。两秒显示目标未达到，保留为 Reader 性能边界。
- 本轮重建后的 Web 站点抽验 PDF 主入口。EPUB 两次打开、PDF 重开、TXT 与 MD 沿用同源受审产品的原始证据。AutoUI 的验收不代表后来 Reader 产品的新默认开关、Notes 业务或双端验收已完成。Reader 另以相同工具身份核查实际交付版本。

以下从含最终测试脚本的 AutoUI 检出复验，先承接上文的 `$d` 和环境变量，输出目录须为新目录。前端准备使用 `node "$reader/tests/product/prepare_reader_ui.mjs" "$d/projects/joint3/gen/front/vue" "$d/ui-joint3-dev" "$d/projects/node_modules"`，已有准备件时直接验证。独立日志见 `$d/reviewed-full-pdf.log`、`$d/av-verify.log`、`$d/av-verify/evidence.json` 和 `$d/times.log`。

```powershell
$tool = "$d/tool-94fe5f566.exe"
$toolSha = '1559f541fe05c16d6d8813e55b73cdcb28a0e1b7651adc4f061fc236ebec201a'
$reader = "$d/projects/reader-7368"
$bin = 'D:/autostack/plan-artifacts/plan-012/reader-check/target/debug/joint3-9a71a673-back.exe'
$binarySha = 'f93a1adfbffbea9f76a85366cce430dfe4ed69f93b9cadcdb2993335f63573bb'
$webSha = 'a44256256f72eb0d56bb25d54efd9cf7b509d05e4661c0443880fd5d3aaa1c69'
$chrome = "$env:LOCALAPPDATA/ms-playwright/chromium-1248/chrome-win64/chrome.exe"
python -B -u crates/auto-ui-tools/tests/plan216_reader_browser.py pdf --reader $reader --chrome $chrome --binary $bin --sha256 $binarySha --ui "$d/ui-joint3-dev" --manifest-sha256 $webSha --out-dir "$d/replay-pdf"
$env:ACE_NODE_DESKTOP_ROOT = "$d/isolated-provider"
$env:ACE_NODE_DESKTOP_PREPARED_RUSTC = 'rustc 1.98.0 (88d9e12ae 2026-08-18)'
$routes = 'b0067ffc59c3a8d7b82bb215c34c8b81c34f746d591c1d1619f8dcbfbb40734b'
python -B -u crates/auto-ui-tools/tests/plan216_reader_desktop.py verify --reader $reader --fixture "$d/av-epub" --tool $tool --tool-sha $toolSha --binary $bin --binary-sha $binarySha --routes-sha $routes --out "$d/replay-epub"
```

补充签收为 `319c81ca48a60276dd1c223e0dba715a833036d5`。独立文档 1.596 s、AutoDown 1.456 s、Reader PDF 5.812 s 均通过，另保留 PDF 预检过载 0.641 s 退出 75。脚本变更未修改应用、依赖包和断言。合入和归档身份见计划 §9。
