---
plan_id: PLAN-216
plan_revision: 1
review_scope: final
stage: review
outcome: pass
reviewer: Codex /root/independent216
date: 2026-12-20
branch: codex/reader-216
base: 0a006fd3aafa5a9fd8e1b5f782a1e4a84691d2a8
reviewed_commit: ad71c991c1493037c4040545760c4a3cb197f003
supersedes_spec_components: [docs/specs/runtime/ace-route-page-loading.md, docs/specs/runtime/ace-package-widgets.md, docs/specs/ui/autodown-reading.md]
new_spec_components: []
touched_goals: []
---

# PLAN-216 r1 独立复核

**最终复核通过，可进入 T-04。** 末节记录资源恢复后完成的六项实际复演与合入边界。以下按时间保留历次退回、阻塞和原始证据。

## 2026-12-20 首轮复核 · needs_fix

**退回 T-02，暂缓合入。** AC-01 的目标选择与导出检查存在三个可复现反例。AC-02 通过，AC-03 的产品路径已有成功复演，首次 PDF 超时仍需查明。AC-04 未通过，AC-05 留给合入负责人。保留 T-00、01，共 2/5。

我是独立于实施者的复核上下文，在 `C:/Users/zhaop/.codex/worktrees/reader-216/auto-ui` 对上述干净提交复核。最后 Rust 提交为 `95c35d560eb527725dc3261adf12ff6760aedcb8`，随后仅测试、合同与报告。该复核文件单独提交。共享[计划](../plans/archived/216-reader-ace-vue-routes-and-document-surface.md)在主检出另有未提交记录，未改其 §9 或状态。复核时主检出计划 SHA-256 为 `9f086cedc12808559cc547d4ee13eb037322b749766f26b3a593909c4f329fbc`。两份计划取 §0 起至 §9 前，换行统一 LF，勾选还原为空，按 UTF-8 算 SHA-256 都是 `1e84c16ecf6da9829e386f8a2fff87f2439ed7e6b5f499250c4e0e03f22810bb`。本次接受[实施核验](../reports/216-reader-ace-verification.md)作为 T-02 送审材料。

## 退回原因和复现

在 `crates/auto-ui-runtime/src/ui/ace_web_ports.rs`、`ace_package_sfc/checked_widgets.rs` 核对解析与实际 SFC。下列耗时包含建目录、复制样本、源投影与回读，保留输出。三个反例都能生成兄弟页 other，进程退出码都为 0。验收须读路由、页面与 ext。

| 编号 | AC-01、SD-02 预期与实测 | 修复与复查 |
| --- | --- | --- |
| R1 | 显式引用 `greet.vm.at` 应具名拒绝。0.4854355 s 后 first.vue 含 `a2x_str_concat(a2x_str_lit("vm "), p0_name)`。稳定路径对照 0.4466928 s 仅带 Web 值。 | `locate` 的 plain 分支接受桌面文件。按 Web 目标统一校验直引和转发，含 Windows 大小写及只有 VM 文件的场景，保留稳定路径、显式 Web 和本地函数。 |
| R2 | 将具名 mark 改为仅默认导出，页面应报 `source.use-web.signature`。0.4996139 s 后 ext 仅有 `export default function mark`，SFC 却发出 `import { mark as ace_web_0 } from '@/ext/src/front/stamp.ts'`。直接撤销 export 对照 0.4234634 s 正确报错。 | `parse_ts_export` 跳过 default 后误认具名导出，生成器只会发具名 import。拒绝这类无对应具名符号的声明，同时测试同文件其他合法具名出口。 |
| R3 | 只去掉 note 字符串声明行末分号，下一行仍是合法的具名异步导出。0.4409353 s 后错误页称 stamp is not exported by this module。 | 检查 `opens_statement` 对换行声明的判断，保留字符串与注释中伪 export 的拒绝。三例都应加入永久测试，检查增量、撤回、恢复、兄弟页及清洁对拍。 |

以下为最小重放。基准输入等同于 `crates/auto-ui-tools/tests/plan216_ace_vue_ports.rs` 的 `portal()`，stamp.ts 少一行无效注释。无本地工件时按该函数和 FIRST、GREET_WEB、GREET_VM、STAMP_TS 还原 pac.at 与 src。仅使用已有工具投影，未编译宿主、打包或编辑生成物。

```powershell
$work = 'D:/autostack/plan-artifacts/plan-216'
$tool = "$work/tool-95c35d560.exe"
$env:AUTO_UI_ACE_VUE = '1'
$review = Join-Path $work ([guid]::NewGuid().ToString())
foreach ($probe in 'control','vm','default','asi','missing') {
    $dir = "$review/$probe"
    New-Item -ItemType Directory -Path $dir | Out-Null
    Copy-Item -LiteralPath "$work/t2/r95base/pac.at","$work/t2/r95base/src" -Destination $dir -Recurse
    $first = "$dir/src/front/pages/first.at"
    $stamp = "$dir/src/front/stamp.ts"
    $ts = Get-Content -Raw -LiteralPath $stamp
    switch ($probe) {
        'vm' {
            $lines = 'use.web greet from "src/front/ports/greet.vm.at"', 'use.web stamp, mark from "src/front/stamp.ts"'
            (Get-Content -Raw -LiteralPath $first).Replace('use.web greet, stamp, mark from "src/front/ports/greet.at"', ($lines -join "`n")) | Set-Content -LiteralPath $first -Encoding utf8 -NoNewline
        }
        'default' { $ts.Replace('export function mark(', 'export default function mark(') | Set-Content -LiteralPath $stamp -Encoding utf8 -NoNewline }
        'asi' { $ts.Replace("string';", "string'") | Set-Content -LiteralPath $stamp -Encoding utf8 -NoNewline }
        'missing' { $ts.Replace('export function mark(', 'function mark(') | Set-Content -LiteralPath $stamp -Encoding utf8 -NoNewline }
    }
    & $tool gen-vue $dir
    Get-ChildItem "$dir/gen/front/vue/src/pages"
    Select-String -Path "$dir/gen/front/vue/src/pages/*.vue" -SimpleMatch -Pattern '"vm "', '"web "', '{ mark as ace_web_', 'data-ace-route-error'
}
```

## 本轮实测与边界

依赖沿用实施报告，AutoLang `d9230278aedffe27cddbb142782753559cfb76d1`、AutoWeb `10db13179af1f1cf35ba9f5ca7d05bd9e37082f0`、AutoDown `84f67df7be8546eaece576146506f46a5fa128b2`。工件根为上文 $work，本轮输出为其 `independent-747de6a9e/` 下的 times.txt、probes.log、各用例日志、截图和 AV evidence.json。未运行统一回归，无队列等待。已有测试与 dev 构建耗时见实施报告，本次没有编译。复用 `target/debug/deps` 下按报告准备的 test 产物。先 `--list`，再逐项 `--exact <完整名> --test-threads=1`。表中秒数含进程启动、清理和退出，清理未单测。模块总计含散列核验、发现、断言和日志。仅下方明确列出的范围成立，早于桌面改动的 Vue 用例不证明整棵候选或合入树重新编译成功。

| test 二进制 | 通过 / 未选 | 发现秒 | 逐例秒与实际断言 | 总秒 |
| --- | --- | --- | --- | --- |
| plan216_ace_vue_ports-566ef000e5b1c1fb | 5 / 0 | 0.1928144 | checked_store_is_shared_by_consumers_and_absent_from_independent_page 0.9295866，壳和别名、未知 Store 隔离与恢复。checked_web_ports_bind_local_and_forwarded_functions 1.3940574，受检挂起、错参、冲突、缺失与越界、恢复、端口和 TS 更新、增量与清洁对拍。independent_route_dispatches_checked_text_payloads 0.6346134，存储与字符串消息。orphan_store_still_fails_package_admission 0.1001259，拒绝孤立 Store。routed_text_reads_keep_the_checked_http_descriptors 0.6006186，GET 和 PATCH 描述 | 4.0786486 |
| plan124_ace_vue_routes-e59579116a643da2 | 3 / 0 | 0.2466385 | 原图库 9.3520865，路由诊断和恢复 0.9265538，独立组件与包身份 0.2665349 | 10.9170705 |
| auto_ui_runtime-ff4a5e78a3ac9c35 | 8 / 1557 | 0.0781420 | awaited_page_signals_are_bounded_and_cannot_choose_another_action 0.0671299，确认管道受限。checked_book_surface_delivers_the_original_selection_and_target 0.1289158，原文选区。checked_scroll_pane_masks_nested_anchors_and_preserves_the_request 0.0744519，嵌套所有权。prepared_routes_reject_substitution_before_opening_the_store 0.0763721，清单替换。active_project_modules_revalidate_source_scope_and_reject_bad_indices 0.0750286，缓存。names_what_a_checked_call_cannot_carry 0.0763954、reads_the_shapes_a_checked_call_carries 0.0781314、scans_only_function_imports 0.0776996，签名正反例与导入形态 | 1.0222677 |
| auto_ui_tools-37ed970de27ea923 | 4 / 271 | 0.4312711 | service_topology_admits_only_a_live_loopback_with_a_contract 0.0716671，契约与回环地址。topology_selection_is_explicit_and_named 0.1394417，旧 VM 拒绝及 split 响应 7。PLAN-146 trace 和拓扑清理 0.0898539、0.0904906 | 1.0538398 |
| plan1072_vue_error_recovery-136d89a1f24cac23 | 1 / 0 | 0.1868414 | 冷生成失败、保留和恢复 2.3348407 | 2.6486357 |

各项按独立 Python 进程计时。相同的 `python -B -u`、工具、浏览器、服务、清单与参数见实施报告“交付候选与最后一次复演”。Reader 取 `7368fb17b7c446729b068daeeea1358b75add642`。浏览器使用该提交 `git archive` 的 tests 和 src/assets/engine-assets，提取 0.3707199 s，避开 Reader 在途编辑。桌面使用原固定路径、预备 provider 与 av-j3 清单，未调用 prepare。核对工具、joint3 后端、ui-combined3.json 与 av-routes-v1.json 的 SHA-256 分别为 `b04b8ca68f1a0481adddbad692bffebd1d08eba1e6d20d8538b022a5ece4dff5`、`f93a1adfbffbea9f76a85366cce430dfe4ed69f93b9cadcdb2993335f63573bb`、`b345010abfd881da03471d8f34ba5be04a44047936a8c069e18776fabc957e86`、`3b7d0426df5a4735e8125488653ebcd41bf0429dd638221d27f047f0c55ad8ec`。Vue 站点来自报告所列 79bb6e3a6，桌面与上面反例直接使用 95c35d560。浏览器、桌面首轮串行 12 次总计 70.0297659 s，10 过、2 失败，原样再做 2 次如下。

| 范围 | 实测含退出秒 | 判据和结果 |
| --- | --- | --- |
| V1，t2/run.py r95base | 21.7158177 失败，重跑 3.3006474 通过 | 两次均读到 web start、ts 1、ts ts 1，离开后两个注册表为空，返回重绑。首次 errors 为空后仍等到脚本计时 21.44 才退出。**R4** 违反新增用例十秒门。为关闭上下文、浏览器及 HTTP 子进程分阶段计时，查明拖延并保留首次记录，再按相同断言、含清理复查。 |
| V1，t2/r95-run.py r95edited 和 r95restore | 1.2883267、1.4877517 | 都读到 checked checked 1。删除导出的失败样本另见上文。 |
| V2，static3.py，独立日志目录 | 1.7432495 | 复用 T-01 三页静态件，跨页 0→1→2，设置 large 返回仍为 2，刷新仍为 large。与本次 Rust 增量用例互补。 |
| plan216_document_browser.py，document 和 book | 1.3736881、1.0693627 | 复用 r216-current/static 和 r216-087/r216-book/static 加 --book。嵌套滚动、锚点和 URL 替换及离页事件顺序通过，AutoDown 卡片选区七字段和返回全文通过。 |
| V3，plan216_reader_browser.py pdf-reopen | 7.1277883 | 原件上传，两次可见画布和正文，单 iframe，两个不同会话均确认释放。 |
| 同脚本 epub、txt、md | 5.5064957、7.8789886、6.2729386 | 默认 PDF 拒绝。真实文件字节相同，详情、正文、返回和再开通过。TXT/MD 有滚动锚点，EPUB 每次单引擎，离页宿主移除，两个服务记录仍可查。 |
| 同脚本 pdf | 9.2881850 失败，重跑 7.7926656 通过 | **R5** 第一次在 Reader verify_pdf_product.py:130 等 iframe 超过 3500 ms，日志仍在详情页且无 JS 异常。复跑四路由、正文、关闭、设置重载通过。保留两次结果，复核详情按钮就绪和跳转是否存在偶发失败。代理在断连时曾打印 10053/10054，未据此判断页面成功。 |
| V3，plan216_reader_desktop.py verify | 5.2250708 | 清单 50 文件，94/292/530/241 个单元全命中，无惰性存根。WebView2 2.8824755 s，EPUB 原文 3.0634331 s，单引擎，返回详情无错误，服务仍有记录。journal.db 前后 SHA-256 相同。两秒显示未达成，不是本计划 AC。 |

## 合同、既有失败与移交

- [SD-01](../specs/runtime/ace-route-page-loading.md) 的 Store 可达性与错误隔离同 `generate_route_file` 及 V2 相符。计划 §6 指定的 124 为 tools 测试，3/3。另一个 runtime 的 `plan124_routes::routed_blog_contract_uses_the_checked_app_backend` 不单独阻塞本计划。查阅两份旧、新运行日志和隔离投影，均在 574 行无 articles。夹具对 future 取 len、读字段，投影已具名报错。该夹具无 Web 端口；实施报告中的 .wait 对照只用于定位。这里保留失败，未复跑、未修改断言，也未声称全仓通过。980、105 等非目标套件同样未跑。
- [SD-02](../specs/runtime/ace-package-widgets.md) 的生命周期、滚动、服务约束有实证，Web 目标与检查仍受 R1～R3 阻塞。当前差异还包含 AV 验证接口、复用缓存和[AutoDown 选区合同](../specs/ui/autodown-reading.md)。后者在原计划头未列出，三份真实路径已列在本复核头。交付前由计划持有者同步规范清单，核定额外桌面验证和 Reader-014 选区范围。无 specs.json、设计或路线状态写入。
- master 为 `a377e32fe4adcb491f3c9e59899ca6c1a803907a`，双方独有 233 / 28 提交。共同触及 ace_node_desktop.rs、ui/mod.rs、bin/auto_ui_tool.rs 及 tool_ops.rs。合入前需复核合成树、重建并验证实际消费工具，按 Reader 012 再验。Reader 的 Notes、双端 PDF 业务与 EPUB 服务记录回收策略由 Reader 负责。当前无合入、发布或归档授权结论。

## 2026-12-20 第二轮复核 · needs_fix

复核人仍为独立上下文 Codex /root/independent216，分支、路径、合并基线、r1 合同指纹与依赖版本同首轮。主检出计划 SHA-256 未变。首轮退回对象为 `747de6a9ea925ad16ec8911d86f68d32abf76db1`，文档提交为 `c77758875eb1f93f1f23c78ae0e0008747bf0771`。本轮冻结干净提交 `cbde2e8d1220c383752d5a676ce20facb6679374`。对照修复 `67f80edea8a78a070f69c7d297501505a61424dd`、永久用例与 SD-02 `15d7cd547650ea5a89cd9f5df7ae66ca6b85798e` 以及[实施报告末节](../reports/216-reader-ace-verification.md)。

**R1～R3 的原始反例及 R5 已通过。R4 仍阻塞 AC-04。** AC-01 的目标选择、导出检查与实际动态值已复演，AC-02 保留通过，AC-03 复核限首轮冻结产品。新增浏览器脚本在两个输入中超过每例 10 秒。T-02 仍需修复测试，T-03 尚未签收，T-04、AC-05 暂缓。保留 2/5，未改共享计划。master 仍为 a377e32fe，双方独有 233 / 32 提交。

### 本轮精确复演

`$storage` 为 `C:/Users/zhaop/.codex/worktrees/reader-216/plan-216-artifacts`。本轮日志在其 `independent-cbde2e8d1`，实施工件在 `round2`。工具 `tool-67f80edea.exe` 的 SHA-256 为 `443431c972e0cb292cf3d4873afe5a198c6a5aace77ba40e1414dc4852e56c5f`，本轮 test 二进制 `target/debug/deps/plan216_ace_vue_ports-566ef000e5b1c1fb.exe` 为 `09119e062279fcad20486e7bec9d9e5f8201b0c0cc5e305cc5bf2916b883badd`。使用已准备 dev/test 工件，无宿主编译、统一回归或排队。以下均为秒，含各自清理和退出，未单列的清理没有独立计时。

- 将首轮最小命令的工具指向本次工具。control、vm、default、asi、missing 分别 0.5522400、0.3882990、0.4089080、0.4977651、0.4379054。显式 VM 被 ace.web-port 拒绝，默认导出和缺失导出正确报 source.use-web.signature。无分号和正常对照都产生正确的具名导入。兄弟页全部保留。两份正常 first.vue 的摘要均与实施者预制输入匹配。
- 逐项执行测试后 7/7 通过，未排除。发现 0.0120552，模块 7.9761035。按首轮命令执行共享 Store 0.7696282、受检端口 1.1141825、独立消息 0.7198945、孤立 Store 0.1254236、文本 HTTP 0.6595450。新增 `checked_web_ports_refuse_desktop_adapters_on_direct_and_forwarded_imports` 2.1892806，`checked_web_ports_require_named_exports_and_accept_semicolon_free_modules` 2.2775384。核了混合大小写、仅桌面、显式 Web、默认与具名共存、伪导出、单页诊断、使用中的 ext 副本、增量对拍与撤销。未据此主张清理未被引用的历史 ext 文件。
- R5 用首轮 frozen-reader、joint3 与 ui-combined3 原双摘要运行 `plan216_reader_browser.py`。3/3 通过，合计 21.8670866。pdf 9.1677064，真实导入、详情、正文、关闭和设置恢复。pdf-reopen 6.8183800，两个画布及会话分别关闭。epub 5.8761849，两次原文和返回，独立会话的记录仍可查。退出时代理有 10054 断连。实施方观测中目录成功、按钮可用、点击到 iframe 2.344 s。本次未复现首轮停在详情页的问题，未延长等待，不能推断首轮超时的唯一原因。
- 原 124、1072、拓扑、AV、TXT/MD、文档和选区沿用首轮及实施报告的对应范围，本轮未重跑。旧博客归因不变。Reader 本轮工作树已到 `b8433f65` 且部分前端字节有变化。此处只复核首轮固定输入，新 Reader 和 AutoUI 合入树的消费仍需另验。

### R4 仍需处理

`DEBUG=pw:browser`，用 `python -B -u crates/auto-ui-tools/tests/plan216_web_port_browser.py <static>`。旧 r95 三个样本在首轮 $work/t2 下，新 control、asi、explicit 在 $storage/round2 下，目录均以 -static 结尾。r95edited 和 r95restore 加 `--prefix checked`。无构建、无脚本注入。验证本地、异步、同步值，离页清空两个表，返回重绑并调用。六个进程总计 132.6598685，四过两失败，重做失败项共 2.1589462。

| 输入 | 含退出首测秒 | 浏览器关闭秒 | 原样重测 |
| --- | ---: | ---: | --- |
| r95base | 94.3124933 失败 | 90.180070 | 1.0937417 通过，关闭 0.046955 |
| control | 33.6258860 失败 | 29.703760 | 1.0343930 通过，关闭 0.046757 |
| asi | 1.3871265 通过 | 0.041301 | 未重跑 |
| explicit | 1.2313290 通过 | 0.085181 | 未重跑 |
| r95edited | 1.0364051 通过 | 0.051022 | 未重跑 |
| r95restore | 0.9985043 通过 | 0.063649 | 未重跑 |

两个首测均在首页 `Page.goto` 等待 DOMContentLoaded 超过 3000 ms，尚未读到业务值。断言阶段 3.229762、3.145227，关闭上下文 0.006837、0.041993，耗时主要在 Chromium headless shell 1248 的 browser.close()。r95base 进入关闭 30 s 后 Playwright 请求强制结束，约 60 s 后才退出。同期有其他工作树的 ace-abi 构建等任务，不能据此认定因果。两次复跑均在正常清理后通过，保留首次失败。按 auto-plan-review 引用的 test-discipline，新增脚本的超时需要修复，单纯重跑未改变浏览器启动或退出路径。

建议实施者显式选择已安装的独立离线浏览器，例如同版本 `chromium-1248/chrome-win64/chrome.exe`，核验身份、使用独立上下文并完整回收。保留断言、时限和清理计时，复核这两个输入与编辑恢复对照。禁止用强杀后不计清理或放宽时限换取通过。

### SD-02 勘误

当前实现对两种转发都正确拒绝，但诊断有差异。首轮样本将 greet 单独从 greet.at 引入，stamp、mark 改从 `src/front/ports/other.at` 引入。新建 other.web.at，仅含 `use.web stamp, mark from "src/front/ports/greet.vm.at"`。本次 0.5326766 s 得到 source.use-web.signature 且明确写出 desktop-only .vm.at，兄弟页正常。将转发目标改回 src/front/stamp.ts，0.4546082 s 生成两页。纯转发经过 `resolve_name` 的 Unresolved，混合本地与转发端口再次作为单元处理时才会给 ace.web-port。本差异不构成 VM 误入 Web。请把 SD-02 的 “Direct and forwarded imports ... before adapter selection.” 精确改为以下文字，或者统一实现并复核两条路径。

> The Web resolver rejects direct and forwarded references to desktop-only .vm.at files, including mixed-case spellings. Direct imports report ace.web-port. A forwarding-only port reports source.use-web.signature with the rejected path and reason. A port also loaded as a local unit can report ace.web-port.

## 2026-12-20 第三轮复核 · needs_fix

独立复核人为 Codex /root/independent216。上轮回执提交 `781ed073312ef108d1e06d4da331aa53de2a2730`。本轮冻结干净提交 `339803ea9d01abf7730d646066a79e8555f4baa1`，复核 `1c70fcf2c3fa1951e584eee29970be3f41c15524` 的浏览器测试与 SD-02 勘误和[报告末节](../reports/216-reader-ace-verification.md)。分支、基线和依赖同上。工作树内计划 §0～8 的指纹仍为首轮值。未操作主检出。产品源码自 67f80edea 未变；本轮仅跟进 R4 与纯转发诊断。

**两个上轮失败样本已通过。R4 的 asi 用例在本轮仍超时，暂缓合入。** AC-01 端口语义、AC-02、AC-03 冻结产品与 R5 保留前两轮证据。AC-04 仍缺有效的浏览器计时结果，T-02、03 待修复与复核，AC-05 留待 T-04。未重做 124、216 Rust、AV、Reader、文档或其他既有回归，未编译、未启动统一回归。仅文档提交。

### 诊断与工具

沿用第二轮 $storage，下列本轮产物在 `independent-339803ea9`。工具和 216 测试程序摘要均与第二轮一致。按原最小命令复核纯转发 VM、正常转发、control、vm、default、asi、missing，7/7 符合预期。含准备、生成和读回依次为 0.9756456、0.7344814、0.6460851、0.5554085、0.5784723、0.9608937、0.8362591 秒，保留目录。直引拒绝 ace.web-port，纯转发拒绝 source.use-web.signature 并报告 desktop-only 路径。SD-02 勘误已与实物一致。正常 control、asi 的 first.vue 与预制输入 SHA-256 同为 `7979142b16a999184598d841b16ecfe0f49d761e6153bc0a8a33a16be6db81a2`。原 R1～R3 都未复现。

### R4 浏览器实测

`crates/auto-ui-tools/tests/plan216_web_port_browser.py` 使用完整 Chromium 1248。复核路径、版本 156.0.8078.4 和 SHA-256 `7f08161bbeb2853ffe1780a9ded4985087f52efb9725d7d8207aabdd42f7cfb9`。服务仅为不存在的 favicon.ico 返回 204，仍检查 HTTP 错误、控制台、页面异常和挂载行为。没有增加页面或全程时限。启动前两段资源观察约 23.6、22.6 秒，期间 CPU 多次 100%，磁盘队列最高观察到 15。03:05:19 +08:00 启动前可用物理内存约 5 GB，磁盘队列 1。同期有其他工作树的 ace-abi/AV 准备与 lang-018-t05 nextest。不能将超时唯一归因于并发。

按实施报告命令依序单独执行，完整进程含等待与清理。传入旧 headless shell 的负控在 1.7916227 秒按预期拒绝。标准六项本轮实跑 3 项，2 通过、1 失败，explicit、r95edited、r95restore 未跑。下列时间单位为秒。

| 输入 | 断言 | 关闭上下文 | 关闭浏览器 | 完整进程 | 结果 |
| --- | ---: | ---: | ---: | ---: | --- |
| r95base | 0.823873 | 0.012612 | 1.585077 | 3.9004931 | 本地、同步异步值、离开释放和重绑都通过 |
| control | 0.696185 | 0.016218 | 7.485229 | 9.5714041 | 相同断言，正常退出 |
| asi | 3.492991 | 0.013637 | 116.403220 | 121.4751684 | 首次 Page.goto 等待 DOMContentLoaded 超过 3000 ms，未到达端口断言 |

三次正式运行共 134.9715119 秒，含旧浏览器反例和核对共 137.0434227 秒。前两项均读到 web start、ts 1、ts ts 1、两个注册表清空、返回重绑后 ts 1，errors 为空。asi 的静态服务没有记录到首个 GET。Playwright 在关闭阶段 30 秒后请求强制结束，进程直到 03:07:37 才退出，随后清理目录，驱动停止 0.024252 秒，服务关闭 0.043716 秒。未人工终止任何进程。

复现用 `$env:DEBUG = 'pw:browser'`，再执行 `python -B -u crates/auto-ui-tools/tests/plan216_web_port_browser.py "$storage/round2/asi-static" --chrome "$env:LOCALAPPDATA/ms-playwright/chromium-1248/chrome-win64/chrome.exe"`。见 `web-asi.log`。报告的六例通过和开发中旧失败均保留。此次失败发生在浏览器加载前，不能据此判定无分号导出再次失效。按新增用例十秒门退回 R4。建议隔离高负载时段，对照同一浏览器的空白页和原静态目录，追踪冷启动、首次回环请求和关闭等待，核验进程回收，再按相同输入和判据独立复核。

## 2026-12-20 第四轮复核 · blocked

本轮冻结干净提交 `ad71c991c1493037c4040545760c4a3cb197f003`，上轮审查文档为 `abb8f7eedb062f6101cc34a303f599d5452ebdba`。独立复核人 Codex /root/independent216 在同一专用树检查 `4ef7374575891377223c9cf9faaf39994127c4b0` 与[报告末节](../reports/216-reader-ace-verification.md)。唯一程序差异为浏览器测试脚本。计划、产品源码、输入、工具与 SD-01、SD-02 沿用前轮。未改动主检出。

**R4、AC-04 因机器资源阻塞，暂缓签收和合入。** 只运行一次正式入口，r95base 预检退出 75。无浏览器启动，无产品断言执行，六个场景均未取得本次通过证据。control、asi、explicit、r95edited、r95restore 未调用，遵循本次遇阻即停止的指示。保留 AC-01～03 既有范围和全部历史失败。T-02、03 仍待复验，AC-05、T-04 未执行。未编译、未运行统一回归。

### 预检与证据

检查 `crates/auto-ui-tools/tests/plan216_web_port_browser.py` 的 host_cpu、available_memory、require_capacity 及 run。Windows 下以 Playwright 驱动启动前后的系统时间差计算 CPU 占用。占用至少 95% 或可用物理内存不足 2 GiB 即在启动 Chromium 前拒绝。该路径仍执行 pw.stop 和静态服务关闭、等待线程退出。脚本未改动单例十秒与页面三秒时限，保留内容、注册表、错误和资源回收断言。仅增加首次导航分段及浏览器离线启动参数。查阅实施人 round4 的 preflight-controls.log，满载、低内存、正常、边界模拟结果分别为 75、75、0、0。本轮没有把模拟或拒绝当作浏览器通过。

- 预约时段为 03:21:25～03:23:00 +08:00。03:21:33 首次系统采样 CPU 为 100%。03:22:04～03:22:34 仅观察机器约 30 秒，CPU 最低约 99.55%。当时另有 autographics-auto-driver、lang-018-t05 的 ace-abi 和 auto-scape 构建。现场未停止其他任务。
- 03:22:41 使用 `$env:DEBUG = 'pw:browser'` 和第三轮命令，输入改为 `$work/t2/r95base-static`，浏览器仍指定完整 Chromium 1248。正式入口采样 CPU 100.0%，可用物理内存 5,374,865,408 字节，触发 CPU 条件。驱动启动 0.694231 秒，停止 0.029812 秒，服务回收 0.015594 秒。脚本 0.761705 秒，含 Python 进程退出 1.164156 秒。日志在 `$storage/independent-ad71c991c/host.log`、`web-r95base.log` 和 `times.txt`。
- 上轮独立 asi 超时 121.4751684 秒，实施者仅 CPU 预检时 asi 仍超时 98.571 秒。新预检此次只证实过载时确实拒绝，尚不能证明原超时已消除。在有足够资源的独立窗口，以同一冻结脚本、六个预制目录、浏览器身份和原始断言复核导航、清理与逐项完整耗时，再判断 AC-04。

## 2026-12-20 资源恢复后续审 · final pass

独立复核人 Codex /root/independent216，复核对象仍为 `ad71c991c1493037c4040545760c4a3cb197f003`。执行树 `74e6140e9e781ca719cf45a134876cb1031983d5` 相比受审头仅多第四轮审查文档。分支、基线、依赖、SD 清单及前述 r1 合同指纹不变。master 的计划更新保留了此前受阻事实和同一六项要求。没有改动主检出或合入代码。

**R4、AC-04 已通过，可进入 T-04。** 六个独立场景各有一次实际浏览器执行，全部在 10 秒内完成。两个窗口使用同一脚本、同一 Chromium 身份、原六个静态目录和同一命令。计划按单例计时，未要求六个独立进程在同一时间窗启动。仅接续预检未启动的场景，未重跑已执行的通过项。历史失败和两次资源阻塞均保留。此结论不保证任意系统负载下都能如期完成。

### 复演记录

脚本 `crates/auto-ui-tools/tests/plan216_web_port_browser.py` 的 SHA-256 为 `d7ed51a325844c5fdbaebcbf43b0ae8256b8b7e846fbd971278e4c03df22a21f`。命令及完整 Chromium 1248 版本、SHA-256 同第三轮，编辑和恢复样本加 `--prefix checked`。使用预制目录，无编译或统一回归。目录时间均早于两窗口，每个目录 9 个文件。六组静态输入清单 `independent-ad71c991c-rest/artifacts.txt` 的 SHA-256 为 `1285be610bba4837629992aabb5725b02ed101f6926fc3ab8309371a53d77ac0`。逐目录按文件全路径排序，以相对正斜杠路径、空格、小写 SHA-256 为一行，LF 连接后按 UTF-8 取摘要。对照、无分号和旧基准输出相同，编辑与恢复输出相同。实际源差异及错误拒绝另见二、三轮投影和增量测试。

- 03:34:58～03:35:04，日志在 $storage 的 `independent-ad71c991c-next`，两项通过后 asi 预检测得 CPU 95.7%、可用 2,262,749,184 字节，0.9773061 秒退出 75。未启动该浏览器，随即停下。三次调用共 5.181209 秒。第四轮首次 r95base 的拒绝仍见上文。
- 03:42:48 复查 CPU 72.18%，可用 3,463,917,568 字节。03:43:00～03:43:07 在 $storage 的 `independent-ad71c991c-rest` 记录剩余四项，4/4 通过，6.9004456 秒。两窗口均保留 times.txt 和各 web-*.log，未把窗口间隔计入用例，也没有独立的测试发现环节。静态清单及完整退出日志交叉核对另用 0.4218941 秒。

| 样本 | CPU | 可用字节 | 首次导航秒 | 断言阶段秒 | 关闭浏览器秒 | 含清理和进程退出秒 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| r95base | 75.1% | 3517300736 | 0.117507 | 0.610954 | 0.145309 | 2.2268468 |
| control | 82.3% | 2558431232 | 0.092616 | 0.629241 | 0.236541 | 1.9051138 |
| asi | 64.7% | 2598985728 | 0.119251 | 0.562414 | 0.130699 | 2.0528666 |
| explicit | 62.8% | 3277651968 | 0.079570 | 0.478995 | 0.186323 | 1.4606820 |
| r95edited | 90.4% | 2923761664 | 0.106074 | 0.575626 | 0.106238 | 1.6151953 |
| r95restore | 85.8% | 2736033792 | 0.084143 | 0.536684 | 0.152530 | 1.7060245 |

导航计入断言。各次均经真实点击读到 web start、ts 1、ts ts 1 或对应的 checked 值。注册表及引用表各持有相同两个符号，离页均为空，返回重绑后再次得到完整异步值。无页面、控制台或 HTTP 错误，均正常退出，exitCode=0、signal=null。确认临时目录清理、驱动停止和静态服务退出，无强杀。

### 验收归属与交付边界

- AC-01 由二、三轮 R1～R3、7/7 受检用例、SD-02 及本轮 V1 确认。AC-02 沿用共享 Store、独立页、孤立 Store、诊断恢复及指定的 tools PLAN-124 三项证据。原博客非目标失败保留。AC-03 沿用原冻结 Reader 的四路由、PDF 和 EPUB 重开、TXT/MD、AV 与默认关闭 PDF 的有效证据，R5 见第二轮。本次仅执行 V1，未重跑这些未受测试脚本改动影响的项目。
- 独立复核已覆盖 AC-01～04，T-00～03 可计 4/5。AC-05 和 T-04 由交付者负责。当前 master `c6efaccf0ab23a37938b3a0d3d4c25e58fc47dda` 与冻结头双方独有 235 / 38 提交，仍共同涉及首轮列出的四个源码路径。交付时核验实际合入树、可复建工具及 Reader 消费版本，保留本次受审身份并同步计划回执与规范清单。这里不签收合入树、当前已更新的 Reader 或其 Notes、双端 PDF 业务。

## 2026-12-20 T-04 合成树独立核对

原 final pass 及各轮证据继续绑定 `ad71c991c1493037c4040545760c4a3cb197f003`。本节由同一独立复核人 Codex /root/independent216 核对合成树，不替代合入负责人的 AC-05 签收。专用树仍在 codex/reader-216，原链可由 `refs/plan-recovery/216-reviewed-r1` 查到签收文档提交 `7cf10af70944346c046b09791ffb3cbac0b7c607`。

- 共同祖先 `0a006fd3aafa5a9fd8e1b5f782a1e4a84691d2a8`，新基线 `c6efaccf0ab23a37938b3a0d3d4c25e58fc47dda`，变基结果 `94fe5f56634c79bb8cb0881ba301b846bbce9d90`，树 `01cd737ca8c9fbbaf844fe482d4aedb5e6411525`。新旧两个范围各有 39 项计划文件。35 项与原受审分支对象一致，主线独占的 285 项完整保留。另四项按两个方向比对增删行，全部相同。文件集、增删行、三份合同和五个版本的 §0～8 语义指纹核对耗时 0.773638 秒。另从 Git 对象读取四项的共同祖先、原分支及上游，逐一在临时目录用 `git merge-file --stdout` 独立计算，字节均与变基结果一致，含清理 0.904318 秒。无源码或分支写入。
- `git range-diff` 39 个非合并提交均有对应项，18、19、22 只有上下文差异。人工冲突位于前两项的 ace_node_desktop.rs。最终代码先执行 arm_page_confirmation，再开会话，保留主线主题作用域及退出消费检查。ui/mod.rs 保留 Linux A2R 与 ace_web_ports 的独立条件。bin/auto_ui_tool.rs 保留 rqhost、AV 预备命令与 stdin 归属判断，tool_ops.rs 同时保留 Linux AV 窗口选项和 service 拓扑的设置与恢复。未据此主张 Linux 实机通过。
- `8a1a6bec5aacabbb45df156446e0117f7de412c0` 仅改共享计划。r1 reviewed、4/5、T-04 未勾选及三份合同清单与原回执一致。原验收指纹不变。无额外 Design、Roadmap 或旧索引写入。

### 依赖与验证边界

合成工具使用独立 `C:/Users/zhaop/.codex/ui216-land` 的四仓归档。静态检查 archive 注释、Cargo 元数据和锁，另将四个交叉文件、三份复验脚本、锁与 AutoLang 三个关键文件逐项对比归档、检出和 Git 对象，0.826620 秒。所有本地路径依赖落在这四个目录中。合成树与归档 Cargo.lock 均为 SHA-256 `af65e4d8f71a549c0afe112db88eb345ac0b3ea06702ff13a69a6b58ccec5f14`。AutoWeb、AutoDown 仍为前述 10db13179、84f67df7。AutoLang 改为 `1dfc38494c9fbc8087a56a4410f9ed5400b8b4e9`。原 d9230278a 无主线要求的进程内 provider API，6de0a9ac6a 不能以原锁构建。新组合与旧依赖的 web_imports.rs、age_package.rs、age_component.rs 分别同对象，不能由此推断运行时和 AV 缓存可互换。

复演源目录在 $storage/landing/projects。12 份 V1 源与各自原输入相同。Reader `7368fb17b7c446729b068daeeea1358b75add642` 与 `a584719ccc0d5d85261e26139c330efd5dd2bf44` 的 src、pac.at、tests 与各自归档逐字节相同，连同 V1 核对 0.910630 秒。计入 vendor 后再核对 0.218547 秒。各有 302 项输入。a584 与 joint8 全同。7368 与 joint3 仅 PDF 宿主的 manifest.json、pdf-host.css、pdf-host.html、pdf-host.js 不同，必须分清实际由服务读取的版本。

### 合成工具的独立行为核对

使用交付者在 $storage/landing 中预制的 `tool-94fe5f566.exe`，SHA-256 `1559f541fe05c16d6d8813e55b73cdcb28a0e1b7651adc4f061fc236ebec201a`。交付者 dev 构建 824.334020 秒，先前两个语言依赖组合分别在 62.0967951 和 1.4509703 秒失败。下列为独立验证，未调用宿主编译器、未打包或启动浏览器。输出保留在 $storage/independent-94fe5f566，计时在 landing/independent-94fe5f566.txt。每例独占目录，计入建立、运行、退出与回读，没有单独的发现或删除阶段。

1. 仅保留 System32 的 PATH，将 RUSTC 指向不存在的文件。独立调用 `--prepare-rq-provider`，为每项指定尚不存在的 ACE_NODE_DESKTOP_ROOT。旧工具在设置原准备标识时拒绝缺失的准备件，0.0969732 秒。新工具分别不设置和设置 `ACE_NODE_DESKTOP_PREPARED_RUSTC` 都成功，0.0758914、0.0785349 秒，均未创建 provider 目录。新命令行对重复的预备路径和无效 rqhost 选项具名拒绝，0.0911022、0.0826702 秒。五项均符合预期，含两份工具哈希核验共 0.9667828 秒。
2. 主线 `ensure_ui980_provider()` 经内置符号解析器和 AutoLang 的 `register_inproc_source_provider` 做 F0 描述与装载，返回 `inproc://ui980_native`。实际入口与[进程内 provider 约定](../specs/runtime/linux-av-session.md)相符。独立进程的准备命令不能持久化一次登记。AV 路由恢复仍要求上述环境变量非空，此处没有校验文件预制库的 rustc 身份。工具摘要、源码和下一次启动中的内置注册才是该路径的依据。未据此替代 `ensure_ui980_provider_at` 处理的外部库验证。
3. 复制每个样本的 pac.at 和 src，指向本轮归档的 AUTO_LANG_ROOT、AUTO_WEB_ROOT，设置 AUTO_UI_ACE_VUE=1，逐项执行 `gen-vue <独占目录>`。12/12 通过，含读取源码、生成、功能断言和比对共 6.1608061 秒。control、vm、default、asi、missing、mixed、forwarded、onlyvm、explicit、r95base、r95edited、r95restore 依次 0.6685663、0.5063760、0.4980910、0.5281418、0.5237916、0.5122206、0.4575169、0.4524594、0.5182317、0.4830275、0.4679845、0.5428643 秒。六组正常输出各 16 份文件，检查两个具名导入、Web 本地值、注册与释放及 ext 一致。六组反例各 13 份，分别检查 VM 拒绝、仅有 VM、缺导出与默认导出，均保留 other。每个 gen/front/vue/src 目录均与其原版逐文件相同。
4. 对照交付者的独立生成结果及其六组静态件，各组 16 份生成源及 9 份站点文件均与原先通过版本同名同摘要，核对 0.1517919 秒。前一节的 V1 六项实际浏览器证据可复用。复核交付方 `landing/test-tools/summary.log` 还确认 216 为 7/7、124 为 3/3、1072 为 1/1、选中拓扑为 4/4。旧图库用例 12.1565442 秒，保留其原有规模。216 最长 2.8993294 秒。

### 应用与文档复核

交付方运行库定向 8/8 通过，见 landing/test-runtime/summary.log。独立复核还将交付者的六个错误目录各 13 个文件、document 和 book 对应 9、63 个静态文件分别与独立生成件和原审静态件核对，0.065690 秒，均一致。book 准备时曾缺 lowlight、Vite 入口位置错误，恢复原离线依赖后准备通过。这些准备步骤与浏览器单例分开。

- 交付方补验旧脚本时，document 首次导航超时 56.8898294 秒，book 退出耗时过长 43.3246853 秒。后者虽退出 0，仍按超时判失败。修复提交 `cbc9c9e29465e97573b8901651d8a4e6baa5473d` 相对 8a1a6bec5 仅更新 `plan216_document_browser.py`。核对 verify、verify_book 语法树与上一版相同。脚本沿用已核的资源预检、完整 Chromium 1248、计时和服务清理，保留原两秒页面等待，并在脚本总耗时超过十秒时拒绝。交付方修复后 document 3.9993655 秒，book 预检拒绝 1.2470358 秒，首次实际运行 1.6764569 秒。
- 我在该干净提交上用 `python -B -u crates/auto-ui-tools/tests/plan216_document_browser.py <静态目录>` 分别执行 landing/plan216-document-static 和 landing/plan216-book-rebuilt-static，后者加 `--book`。2/2 通过，未跳过，无编译。两次独立进程共 3.1115399 秒。document 含清理 1.5955835 秒，其中断言 0.498411 秒、关闭浏览器 0.096985 秒，验证嵌套滚动归属、锚点与文档挂载、替换、卸载次序。book 含清理 1.4556113 秒，其中断言 0.567394 秒、关闭浏览器 0.106440 秒，验证切卡、真实选词七项定位和返回全文。两次均正常关闭，完整日志见 $storage/independent-94fe5f566/cbc9c9e29-*.log。
- 交付方联合版 joint3 新生成 232.9550265 秒。独立核查新旧 gen/front/vue/src 的 24 个文件逐一相同，四路由、书架和详情选文件、正文 mountProductEngine 与生命周期事件均在，对照检查 0.689384 秒。首轮缺 lowlight 后补齐离线依赖。使用 Vite development mode 但没有显式 NODE_ENV 的第一份站点有 67 项，清单与自身一致，和原版有九处差异。显式 NODE_ENV=development 后再准备 24.4013459 秒，ui-joint3-dev.json 的 SHA-256 为 `a44256256f72eb0d56bb25d54efd9cf7b509d05e4661c0443880fd5d3aaa1c69`。独立读取新旧各 69 个文件，0.917071 秒。64 项内容完全相同，其余五份脚本只有 13 处 Vue __file 的项目绝对路径差别。在内存中只对这些前缀换根，差异归零，0.153701 秒。没有编辑生成件。
- 交付方另以本轮工具准备 AV 清单 109.8591715 秒，SHA-256 为 `b0067ffc59c3a8d7b82bb215c34c8b81c34f746d591c1d1619f8dcbfbb40734b`。我对照准备日志独立核验 50 个源文件和三条路径，0.022052 秒。查阅新实测 av-verify.log、native.log 和 evidence.json，原生验证含退出 6.3276482 秒，WebView2 3.669777 秒、原文 3.888668 秒。四包 94、292、530、241 单元均命中，无惰性、无编译回退，书架到章节再到详情，无页面或路由错误。退出后服务记录仍可查。此处为交付方运行，独立核对日志和回执，未二次启动 AV。

### 独立 PDF 抽验与结论

交付方在新站点先使用旧 shell，四路由与设置已完成，退出超时 63.9277115 秒。直接换完整浏览器后首次导航超时，62.3142393 秒。两项均判失败并保留。随后冻结 `51c2ece97d368f71e3bc6bee1d2f11ed509966a9`，树 `6829d4bde602157cbb3e541461637451d013d859`。相对 cbc9c9e29 仅更改 `plan216_reader_browser.py`，在启动服务前绑定同一完整 Chromium 和资源预检。未改产品入口、页面等待、授权或断言。交付方旧 shell 负控 0.5520381 秒正确拒绝，完整入口 6.6623009 秒通过。

我以同一冻结树和如下命令复演。令 $d 为 $storage/landing，$out 为全新独立目录。

```powershell
$env:DEBUG = 'pw:browser'
python -B -u crates/auto-ui-tools/tests/plan216_reader_browser.py pdf `
  --reader "$d/projects/reader-7368" `
  --chrome "$env:LOCALAPPDATA/ms-playwright/chromium-1248/chrome-win64/chrome.exe" `
  --binary 'D:/autostack/plan-artifacts/plan-012/reader-check/target/debug/joint3-9a71a673-back.exe' `
  --sha256 f93a1adfbffbea9f76a85366cce430dfe4ed69f93b9cadcdb2993335f63573bb `
  --ui "$d/ui-joint3-dev" `
  --manifest-sha256 a44256256f72eb0d56bb25d54efd9cf7b509d05e4661c0443880fd5d3aaa1c69 `
  --out-dir $out
```

08:09:51 预检 CPU 98.5%，退出 75，进程 0.6406824 秒，未执行页面。保留 independent-full-pdf.log。随后只观察资源，连续两次可用采样后在 08:10:31 继续未执行项。入口预检 79.3%，可用物理内存 9,363,824,640 字节。首次实际执行脚本 5.466997 秒，含启动、服务、浏览器、临时目录清理和进程退出 5.8115677 秒，1/1 通过。真实选择 PDF、原件摘要、书架、详情、正文文本层、服务会话关闭与偏好重载均通过。代理有 10053、10054 断连，页面无 JS 异常，服务确认释放，浏览器正常退出并完成临时目录清理。证据为 independent-full-pdf-admitted.log、同名 .time 和截图目录。

**合成范围独立核对通过，可交由 T-04 继续。** 以 51c2ece97 为本次补充复核对象。相对 94fe5f566 只补了计划记账与上述两份测试入口，运行时代码未再变化。实际独立验证涵盖 UI980、V1、document、book 和 PDF，交付者提供并经独立核对的测试及 AV 证据另列。沿用原版 V2、旧格式、PDF 重开和 EPUB 复审证据，本次未新增这些浏览器场景。旧博客失败仍保留。不签收其他 Reader 版本、Notes 或全仓回归。尚需合入负责人核对最终交付身份并完成 AC-05 和 Reader 移交。
