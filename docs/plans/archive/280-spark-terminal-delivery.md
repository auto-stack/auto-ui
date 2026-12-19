---
plan_id: PLAN-280
status: archived
feature_name: C05 原生终端的受检窗口和 A2R 侧车
author: [Codex]
created_at: 2026-12-20
updated_at: 2026-12-20
plan_revision: 1
current_step: 5
total_steps: 5
supersedes_spec_components: [docs/specs/runtime/linux-a2r-app-package.md, docs/specs/runtime/ace-package-widgets.md]
new_spec_components: []
touched_goals: []
---

# PLAN-280 · C05 原生终端的受检窗口和 A2R 侧车

## 0. 变更摘要

由 AutoTerm 产品计划 TERM-029 §5、C05 的实测失败触发。用户于 2026-12-20 明确授权本仓实施与定向验证，限本地，无推送、发布、系统设置或 OS 组合改动。

## 1. 目标

承接 Spark 本机真实应用的侧车发射和受检 AV 窗口链，核独立窗与 RQ。只签 AutoUI 责任边界。

## 2. 架构方案

以真实 pac 和生成物定位问题，复用现有 sidecar 装配、Terminal 组件和包事件入口，保持无侧车应用、目标检查和缺宿主拒绝。

## 3. 技术栈

Rust、AutoUI、Iced、AV、rust-ui、Linux ARM64、X11。UI-277 身份模板，AutoTerm 负责真实库与 shell。

## 4. 需求分析与背景调查

基线 c2234fef，查重 167、216、278 无重叠。见 docs/specs/runtime/linux-a2r-app-package.md §§3、6 和 ace-package-widgets.md。TERM-029 真实复现默认 checked 结构拒绝，显式 rust-ui 在构造 Cargo.toml 前调用 apply_sidecar_to_crate 失败。AV 的主窗与独立 RQ 能开两个 shell，但 package_view.rs 无 terminal 投影，键入无 write_input。本案不写语言和 OS。语言生成问题获批后由独立 PLAN-1410 专树修复。

## 5. 详细设计

修复 crates/auto-ui-tools/src/a2r_linux_pkg.rs 发射顺序，并检验最终源码摘要、相对依赖和模块注入。对 crates/auto-ui-runtime/src/ui/ace_node_desktop/package_view.rs 与 terminal/iced/widget.rs 追踪事件、显示、焦点、复制及释放，沿真实消费链补最小必要桥接。若受语言生成器、协议或设备所限记录最小复现，禁止用改写生成物或 trace 冒充通过。

### 规范增量

- SD-01 docs/specs/runtime/linux-a2r-app-package.md 从仅普通应用补多单元带侧车的生成与摘要规则，AC-01。
- SD-02 docs/specs/runtime/ace-package-widgets.md 从通用容器到终端展示与事件边界，AC-02。

## 6. 测试设计

V-01 专树 cargo build --locked -p auto-ui-tools --features linux-x11 --bin auto-ui-tool --bin emit-aunix-a2r-app。显式 rust-ui 发射真实 app，核 term.rs、声明、依赖、实际编译与错误输入。V-02 cargo test --locked -p auto-ui-runtime --features ace-bridge,linux-x11 --lib terminal 及新增命名专测。V-03 TERM-029 以真窗口输入、选区、resize、关窗和重开验 AV 与 A2R 两模式，核客户端/宿主、错误和实际剩余项。实测见 §9。只用隔离数据和自有进程。

## 7. 验收标准

AC-01 work · 侧车装配和错误判据以 V-01 复核。AC-02 work · V-02、03 真实终端可操作，保留未达消费者阻断。AC-03 review · 独立复核两链与负控，无遗漏。AC-04 merge · 本地冻结复验、规范、归档和守卫清理。

## 8. 执行步骤

- [✅] T-01 work · 核 master 和专树 codex/ui-280，定位两条生产链和复现。V-01、02。
- [✅] T-02 work · 接 T-01 修 Linux 侧车发射与回归。V-01，AC-01。
- [✅] T-03 work · 接 T-01 修终端投影与输入，接 T-02 复验真实入口。V-02、03，AC-02。
- [✅] T-04 review · 接 T-02、03 独立审查冻结改动与消费证据，AC-03。
- [✅] T-05 merge · 接复审，本地合入，登记与清理，AC-04。

## 9. 复审记录

stage: merge · archived、cleaned · pass · 1858b86e 归档 5/5。组内 UI、Lang、Down、Web 树身份、状态、进程和守卫逐个清洁，移除四树、已合分支和空组。UI 树内 crates/auto-ui-runtime/test/ui/terminal_pixel 由既有 golden_audit 生成 4 个未跟踪基准图、115349 字节，核来源后随专树移除，不宣称外部金样比对。plan-artifacts/plan-280/auto-ui 删除 33504 文件、28694032997 字节，无链接与活跃映射。TERM-029 自有 replay 存本轮工具及 C8 消费件，8 文件逐项 SHA256 相符，清单 SHA256 85451cd0d2b5d5b7ea1aea5fdcf11cc0235fec1bafa96617a260888a5321ab6b，由产品收尾清理。无其他输出或保留，未推送。

stage: merge · prepared、landed、canonical_verified · master 3b9a6800 → 53e8fa17ae895255664df2c92adc49a76e776888，range-diff 1a7dbaed = 4c78e917，crates 与锁完全一致。复用 §9 冻结结果。SD-01 摘要 fcf063cd9a394aaf1ebd09d33ff43c5a89031a21882181d25e1d12244fd79f77，SD-02 摘要 ba796c91a18f3d72245a4725d6e199119873d88d945861a7b2310808c2db0a44。窗口补核同名 tt29v/tt29a 两代各两客户端，独立 PID、PTY 和焦点，分别强制 HostLost、重开、末窗回收。本案只签 UI。见[报告](../../reports/plan-280.md)。

stage: review · final pass · 1a7dbaed，AC-01～03 与 SD-01、02，见[独立复审](../../reviews/plan-280.md)。转 AC-04。

stage: work · r1 · pass · AC-01、02。基线 c2234fef，授权契约 7d480ad7 §1～8，专树 ~/.codex/worktrees/ui-280/auto-ui 分支 codex/ui-280，冻结 1a7dbaed331e82b117d0fe3cb51d20ce31105c14。auto-down 48cd962、auto-web 10db131、auto-lang feeaa232c、auto-term ec8812a、auto-man 664b9ad。rustc 1.100.1，ARM64，材料 plan-artifacts/plan-280/auto-ui 与消费者各自登记。仅本地。

- V-01 · 真实 pac 默认 checked 结构拒绝，指定 rust-ui 初次 1.441s 因 Cargo.toml 尚未写入失败。调整发射次序，约束侧车相对路径并纳入摘要，改取注入后的 main.rs，Cargo.lock 仅同步 rustix 边。初版 dev 132.567s，最终 cargo build --locked --offline -j5 -p auto-ui-tools --features linux-x11 --bin auto-ui-tool --bin emit-aunix-a2r-app 19.135s。C1 生成工程 114.327s 编译 447 错。语言 PLAN-1410 补列表和原生项，本案补终端字符串通知和数值消息 to_int 后仅余 9 个侧车借用错。TERM-029 接受混合字符串。C8 使用 emit-aunix-a2r-app emit --package-target spark-arm64-dev --emitter rust-ui 和未修改生成物 cargo build --offline --locked --bin autonix-auto-term 1.435/23.489s，strip --strip-debug 后 finalize 15.896s，verify 成功。main.rs SHA256 3a053c9e7f0d8d077b056521fe26d92440f0b1954d662afa4f518cd6ddf02f92，release SHA256 dd581a7344b7a737d1677f5148b119b52f779df21584e03bd9ed5e9757f4fe59。C4 release 替换和 ELF 加一字节各退出 1，各 5.361s。外置库摘要由产品另验。
- V-01 · cargo test --offline --locked -j5 -p auto-ui-tools --features linux-x11 --test plan280_terminal_sidecar --test plan251_a2r_linux_package -- --test-threads=1。新夹具属性同排语法首轮 1/2，21.744s，分行后 5/5 11.164s，冻结 t4 3/3 0.27s 与新增 2/2 0.08s，全命令 10.351s。验证声明、依赖、最终文件身份、路径逃逸和缺件。工具、runtime、compiler 既有 27/284/47 告警，生成 main 命名、多余括号、mut、导入等 330 项单列，未屏蔽。themes 的可选 bps 内联跳过，未作为主题验收。
- V-02 · cargo test --locked --offline -p auto-ui-runtime --features ace-bridge,linux-x11 --lib terminal -- --test-threads=1 初次 59 过、1 诊断忽略、1 失败共 66.656s，resize_request_pends_and_takes 读到前序像素测试的全局 (105,47)。同目标 --no-run 后按 --list 和 --exact 每项独立进程运行，追加两个 clipboard 往返，私有 X11 不依赖用户剪贴板。r2 24.586+12.900s，r3 制备 27.633s，发现/执行/清理 13.1332s，63 项中 62 过、1 原诊断忽略。新绑定和 Ctrl 分别 0.19225/0.00653s。两项 clipboard 0.10941/0.10962s，均实际进入。语言后一次调整只改后端生成，runtime 不变，t4 重验生成。
- V-03 · 真实独立 Xvfb、独立 D-Bus、Fcitx5 拼音、剪贴板、合成目录、pty、实际 shell 与 GPU/软件桌面入口，逐次核 _NET_WM_PID 与焦点。原 AV 投影空白，补 Terminal 和受检 oninput。av7 跨拍掉 c，改同实例、同 key、同动作复核后 av8 中文和 1234 复制通过。rq3～5 因行尾空格重复栅格化输入长期排队，保留网格只裁末尾空白绘制，补 Ctrl 字母键，rq6 能完成中断和复用。rq7 选区有值但复制丢失，保持 Linux 剪贴板所有者后 rq8 精确读回 1234。av11、vdeep、vrdeep、v12、vnew、vp 均清场。vno 无宿主退出 1，vlost 断连 HostLost 后清理。C8 的 f1、f2 两格均可执行 pwd、stty size、sleep 前台中断和 echo、exit 37 后清场，f3、f4 中文、复制、滚动和新标签关闭。窗口所有者、更多负控与物理桌面需求独立归 TERM-029。无 x64、安装或首发总签。
- SD-01 拟补 Linux rust-ui 侧车源码、摘要、库界限。SD-02 拟补 terminal 投影、事件重验、RQ 快捷键与剪贴板所有权。下一步独立复核。

stage: new · PLAN-280 r1 · outcome: pass · 用户已明确授权按 AutoUI 仓规独立立项、专树修复并本地合入 · next: work。

## 10. 待澄清事项

已有范围可执行。外部契约变化和越界依赖交相应责任人。材料按本仓身份登记，原始证据不入库。
