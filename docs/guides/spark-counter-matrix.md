# Spark Counter 四格核验

用于 [UI-277](../plans/archive/277-m35-spark-counter-four-modes.md) 的 X11 观察。工具只读输入与证据。准备检查、无头 trace 和 [嵌套 Weston](spark-weston.md) 各自记录，均不计入十二项主观察。使用 Python 3.11 以上，读 PNG 的步骤和单测需要 Pillow。

## 同版输入及发布前检查

在干净专树按 [Counter 迭代指南 §1](counter-iteration.md) 制备三轮。将本轮登记的绝对目录设为 `P`，UI 完整 SHA 设为 `REV`。本案将指南 §1 的 `$P/dev` 替换为 `$P/host`，工具目录统一为 `$P/host/debug`，含同组锁定构建的 auto、auto-ui-tool、emit-aunix-a2r-app。按迭代指南 §3 取 `r=A`、`B`、`restored`，各自 emit 到 `$P/$r/gen` 并核锁。

**多个同名生成工程共享 target 时，先制备全部源码可能命中陈旧 ELF。** 对每轮选用新的空 target，或在本案专用缓存只清理两个生成包。下面是后者。切换轮次前完成本轮 finalize 和 verify。

```bash
set -euo pipefail
gen="$P/$r/gen"
triple=aarch64-unknown-linux-gnu
common=(--manifest-path "$gen/Cargo.toml" --release --target "$triple" --target-dir "$P/native")
cargo clean "${common[@]}" -p a2r_biz -p autonix-counter
cargo build "${common[@]}" --offline --locked --bin autonix-counter --message-format=json > "$P/$r/build.jsonl"
elf="$P/native/$triple/release/autonix-counter"
check=(python3 -B scripts/check_spark_counter_matrix.py --root "$P" --revision "$REV")
"${check[@]}" --check-build "$r" --elf "$elf"
```

核 Cargo JSON 中两个包都重新编译，唯一目标 bin 的 executable 等于 `$elf`，核 `readelf -hW -lW -dW`。检查器从 Git 对照七个输入，重算清单并核 build-record、业务 Rust 源和当前生成器编入 ELF 的两项摘要。该检查用于发现误用缓存，包验签和装载边界仍以原工具为准。按迭代指南把包及外部 release 分别放在 `$P/$r/candidate/counter` 和旁边的 `counter.release.json`，以只读模式运行。

```bash
"${check[@]}" --prepare-only > "$P/prepared.json"
python3 -B -m unittest discover -s scripts/tests -p 'test_spark_counter_matrix.py'
```

三件齐备后才执行 prepare-only。确认输出含 `x11=NOT_RUN`。每件额外用 launch-dev 的 `--render-mode independent --trace-script 'button:+,key:ArrowUp,key:ArrowDown,key:Home,button:+,button:Reset'` 核实际 source_sha256、a2r_lib_rs_sha256 和七个 texts。负控用默认 x86 验证开发包、A 的 release 配 B 包、未声明模式及无宿主的独占端点。禁止用 trace-script 采真窗。

## 现场采集

只在获准独占、解锁且与其他窗口专项错峰的原生 Spark 运行。可从专树 `scripts` 导入 `spark_weston.check_login(os.environ, None)` 核当前会话，后续每次操作传回其 identity 作第三参数。它检查登录及 Xorg 归属，不会启动 Weston。锁屏、失焦、归属不明或超时立即停输入，原记录保留为待验。只采本案窗口。每次完整场景使用新的 `m35-277-*` 端点，先核 Unix socket 地址不超过 107 字节。短运行目录也必须在本案登记根内。

1. 从工程目录运行 `auto run -r av --av-window independent` 或 `rq`。显式指定 `AUTO_UI_TOOL_BIN`、`ACE_NODE_DESKTOP_PREPARED_RUSTC` 和每实例独立的 `AUTO_UI_ACE_ENTRY_TRACE`。核当轮进程链和 entry。CLI 会创建 `.am/state.at`。每场结束后单独收存该场生成的状态目录，复核输入再开始下一场。勿把状态移入下一轮。
2. A2R 用同轮包，命令为 `emit-aunix-a2r-app launch-dev --package-target spark-arm64-dev --pkg "$pkg" --release "$rel" --render-mode "$mode"`，PATH 只含系统运行工具。取实际子进程信息。独立窗属于客户端。RQ 窗属于另起的 `auto-ui-tool rqhost --pipe "$AUTO_RQHOST_WELLKNOWN"`。用 `spark_weston.owns_listener` 核监听，按启动顺序逐个匹配 adopt 行、新窗口、客户端进程。末窗关闭后等正常退出。
3. 逐次读 X11 的窗口 ID、_NET_WM_PID、可见性和输入焦点。动作发往一个实例。状态稳定后逐窗截取客户区并目读标签。主观察每格按 A、B、restored 取初值、+、↑、↓、Home、+、Reset，应为 0121010、0232020、0121010。
4. 另取原件做四组双开。甲乙从 (0,0) 依次到 (1,0)、(1,-1)、(0,-1)。关闭甲后先读乙 -1，再点乙减到 -2，重开甲记作 c，核乙 -2、c 为 0。两种 RQ 各另做一组失联。先同名缺宿主拒绝，再开宿主，双开到 (1,-1)。只向本案第一代宿主发 SIGTERM，逐个核 HostLost、退出时间、无残留、监听消失。新 PID 同名再开，c 从 0 点到 1，末窗正常关闭。

**退出判读**　首个窗口关闭时同代宿主继续服务，先关闭的客户端应为 `exit=Closed`。关闭末窗时，宿主会记录 `[rqhost] 末窗关闭——daemon 退出` 并返回 0，此时客户端也可能因 EOF 报 `exit=HostLost`。强制失联要同时看到本案宿主被 SIGTERM 终止、无末窗关闭记录、两个客户端均报 HostLost、旧监听消失和新宿主成功接管。新一代可以重新分配 `-app-1`，连接身份须同时核宿主 PID、代次和本代采纳顺序。

## 回执格式

保留原始命令、进程链、日志、各次失败和复测。将本次采纳的记录放在同一份 JSON。顶层 `prepared` 取自启动前的 prepared.json，`runs` 是场景数组。见 [单测 fixture](../../scripts/tests/test_spark_counter_matrix.py) 的字段示例，合成输入仅供单测。所有 PID、XID、时间均用数值。命令用字符串数组，路径用绝对路径。

| 层次 | 采集内容 |
|---|---|
| 场景 | kind 取 main、pair、loss，backend 取 av、a2r，mode 取 independent、rq，round 取 A、B、restored。后两类场景只用 A。记录 requested、unlocked、endpoint、children_left、windows_left |
| hosts | 独立窗为空数组。RQ 按代次记 pid、generation、listener_pid、argv、exe_sha256、log、rc、timed_out、listener_gone、reaped。失联场景另记 absent 的 argv、rc、log、windows、children_left、timed_out |
| clients | 键 a、b、c。记录 launcher_pid、argv、launcher_sha256、pid、client_argv、exe、exe_sha256、source_sha256、endpoint、protocol、window、owner、generation、connection、rc、timed_out、reaped。独立代次 0 且连接为 null。AV 附 cwd、末条 entry，A2R 附 release_sha256。RQ 附 log，失联者另记 disconnect_ms |
| steps | 逐项记 action、target、单调时间 t_ns、操作前 focus 和动作后 frames。动作名见检查器 sequence。每个存活实例记录 pid、window、owner、viewable、text、独立 PNG 的相对路径 png 与 sha256 |

最后运行 `"${check[@]}" --evidence "$P/live/matrix.json"`。检查器核对窗口记录、标签序列、文件摘要和像素重复矛盾，不做 OCR。复审人需独立查看截图、比对真实进程与日志并复测。S2e、S5a 可沿用归属和回收方法，改用各自的业务预期。
