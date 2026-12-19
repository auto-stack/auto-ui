# 从一次 Counter 改动验证组件

使用 [002-counter](../../examples/ui/002-counter/src/front/app.at) 和它声明的 [主题包](../../packages/themes/themes.at)。每次从干净的 UI 候选提交开始，确认同级 auto-lang、auto-down、auto-web 的提交，记录 Cargo.lock、Rust 版本、AutoMan 和 auto-ui-tool 的 SHA-256。三端共享源码，二进制按目标分开。

**执行时机**　普通迭代只在 Spark 运行本机步骤。可按 [UI-279 操作说明](spark-weston.md) 在解锁的原生 X11 登录中运行嵌套 Weston，独立记录 AV、RQHost 的 Wayland 协议与故障恢复。后文跨机命令供里程碑迁移负责人重建样本，Windows 与 Aunix x64 只在各自候选上签收。

## 1. Spark 准备

在专树根执行。先按[执行指南](../../../auto-lang/docs/guides/m35-spark-execution.md#d-work)登记一个新的仓外材料目录，设置绝对路径 `P`、交接的完整 `REV` 和已核过的原生 AutoMan `AUTO_BIN`。下文从当前目录构建，启动时切至材料目录，避免 CLI 状态落进工作树。

```bash
set -eu
test "$(git rev-parse HEAD)" = "$REV"
test -z "$(git status --porcelain)"
ui=$PWD
export CARGO_TARGET_DIR="$P/dev"
python3 -B scripts/stage_counter_iteration.py --revision "$REV" --out "$P/samples"
cargo test --locked -p auto-ui-runtime --features ace-bridge,linux-x11 \
  --test plan275_component_iteration -- --test-threads=1 --nocapture
cargo build --locked -p auto-ui-tools --features linux-x11 \
  --bin auto-ui-tool --bin emit-aunix-a2r-app
export AUTO_UI_TOOL_BIN="$P/dev/debug/auto-ui-tool"
maker="$P/dev/debug/emit-aunix-a2r-app"
export AUTO_UI_ENGINE=ace AUTO_UI_BACK_TOPOLOGY=merged
```

检查 `samples/inputs.json`。A 和 restored 文件摘要逐项相同。B 只有 `button "+"` 中的 `.count += 1` 变为 `.count += 2`，键盘 `.Inc` 不变。测试应发现并执行 `inline_increment_and_shortcut_keep_theme_and_restore`。发现 0、跳过、错误提交或包摘要不符都停止本轮。

## 2. 操作与独立预期

每轮只打开一个窗口，核窗口归属和焦点，点击文字中心。每步等标签与配色稳定后记录。B 的第一次点击用 A 的预期 1 必须判错。

| 动作 | A、restored | B | 根背景 |
|---|---:|---:|---|
| 启动 | 0 | 0 | Auto light `#ffffff` |
| 点击 + | 1 | 2 | Auto light |
| 按 ↑ | 2 | 3 | Auto light |
| 点击 Solarized | 2 | 3 | Solarized light `#fdf6e3` |
| 点击切换明暗 | 2 | 3 | Solarized dark `#002b36` |
| 按 ↓ | 1 | 2 | Solarized dark |
| 点击 Reset | 0 | 0 | Solarized dark |
| 点击 Auto | 0 | 0 | Auto dark `#09090b` |
| 点击切换明暗 | 0 | 0 | Auto light |
| 关闭，重开，再关闭 | 0 | 0 | Auto light |

数值取自实际 `Counter: n` 标签，背景取空白处。附上模型值、有效事件、字体、比例、渲染器、退出状态与残留进程检查。同一机型比较样式和标签即可，跨机字形和窗口大小可能不同。

## 3. Spark 真窗和重新生成

仅在解锁的原生 X11 桌面运行。依次取 `r=A`、`r=B`、`r=restored`。每次开窗给 `run` 一个新名字。先验 AV，关闭后用同一试件生成 ARM64 开发包。

```bash
r=A
app="$P/samples/$r/examples/ui/002-counter"
d="$P/$r"
mkdir "$d"
run=av-1
(cd "$d" && AUTO_UI_ACE_ENTRY_TRACE="$d/$run.entry" \
  AUTO_UI_EVIDENCE_PATH="$d/$run.json" AUTO_UI_MIN_FRAMES=500000 AUTO_UI_HOLD_MS=120000 \
  "$AUTO_BIN" run -d "$app" -r av --av-window independent)
```

两分钟内手动关窗。核 `entry` 的 exe、entry、lane、completed 及 JSON 的 engine、dispatch_log、errors。重开换 `run`，保留首份记录。无显示反控只在子进程中用 `env -u DISPLAY -u WAYLAND_DISPLAY -u WAYLAND_SOCKET` 启动，核失败原因和进程退出后恢复正常环境。

```bash
dev=(--package-target spark-arm64-dev)
"$maker" emit "${dev[@]}" --project "$app" --app-id counter --workspace "$ui" --out-crate "$d/gen"
cargo metadata --offline --manifest-path "$d/gen/Cargo.toml" --format-version 1 \
  --filter-platform aarch64-unknown-linux-gnu >"$d/metadata.json"
cargo build --locked --release --manifest-path "$d/gen/Cargo.toml" \
  --target aarch64-unknown-linux-gnu --target-dir "$P/native" \
  --bin autonix-counter --message-format=json >"$d/build.jsonl"
elf="$P/native/aarch64-unknown-linux-gnu/release/autonix-counter"
readelf -hW -lW "$elf"
```

这是实包制备。核生成锁没有漂移已有依赖，新增包仅为 a2r_biz 和 autonix-counter，确认 Cargo JSON 唯一 bin 的 executable 等于上面的 ELF 且为 AArch64。核 `build-record.json` 的 source_sha256 和 a2r_lib_rs_sha256，A 与恢复 A 一致，B 两项必须均不同。每轮先完成验包再复用构建缓存。若已提前生成多轮工程，共用 target 可能误用另一轮同名包的 ELF。参见[四格核验的发布前检查](spark-counter-matrix.md)，先隔离 target 或仅清理本案两个生成包，再核 ELF 内嵌的源和业务摘要。

```bash
mkdir "$d/candidate"
pkg="$d/candidate/counter"
rel="$d/candidate/counter.release.json"
"$maker" finalize "${dev[@]}" --app-id counter --elf "$elf" --build-record "$d/gen/build-record.json" \
  --staging "$d/staging" --target-dir "$pkg" --release-out "$rel"
chmod -R a-w "$d/candidate"
"$maker" verify "${dev[@]}" --pkg "$pkg" --release "$rel"
(cd "$d" && PATH=/usr/bin:/bin AUTO_A2R_TRACE=1 "$maker" launch-dev "${dev[@]}" \
  --pkg "$pkg" --release "$rel" --render-mode independent)
```

核 stderr 的 a2r-trace 及真实标签和背景。复验 B 的 RQ 输入时，在两终端设同一独占 `AUTO_RQHOST_WELLKNOWN`。先运行 `"$AUTO_UI_TOOL_BIN" rqhost --pipe "$AUTO_RQHOST_WELLKNOWN"`，AV 用 `--av-window rq`，A2R 用 `--render-mode rq`。窗主 PID 应为宿主，末窗关闭后宿主退出。每次重开先重启宿主。

## 4. Windows 同版回签

从 Git 拉取交接分支，在 Windows 验证组以指定完整提交建干净验证树，使用 LF 原字节检出（`git -c core.autocrlf=false worktree add --detach <验证组>/auto-ui <提交>`）。核对同级依赖和锁。PowerShell 7 中将 `$Revision` 设为独立收到的 40 位提交号，`$P` 为本轮已登记绝对路径，`$AutoBin` 为原生 AutoMan 的完整路径。

```powershell
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
if ((git rev-parse HEAD) -ne $Revision -or (git status --porcelain)) { throw 'checkout mismatch' }
rustc -vV
Get-FileHash Cargo.lock, $AutoBin
$env:CARGO_TARGET_DIR = Join-Path $P 'dev'
python -B scripts/stage_counter_iteration.py --revision $Revision --out "$P/samples"
cargo test --locked -p auto-ui-runtime --features ace-bridge --test plan275_component_iteration -- --test-threads=1 --nocapture
cargo build --locked -p auto-ui-tools --bin auto-ui-tool
$env:AUTO_UI_TOOL_BIN = "$P/dev/debug/auto-ui-tool.exe"
Get-FileHash $env:AUTO_UI_TOOL_BIN
$env:AUTO_UI_ENGINE = 'ace'
$env:AUTO_UI_BACK_TOPOLOGY = 'merged'
$env:AUTO_UI_MIN_FRAMES = '500000'
$env:AUTO_UI_HOLD_MS = '120000'
Push-Location $P
try {
    foreach ($r in 'A','B','restored') {
        foreach ($pass in 'sequence','reopen') {
            $env:AUTO_UI_ACE_ENTRY_TRACE = "$P/$r-$pass.entry"
            $env:AUTO_UI_EVIDENCE_PATH = "$P/$r-$pass.json"
            & $AutoBin run -d "$P/samples/$r/examples/ui/002-counter" -r av
        }
    }
} finally { Pop-Location }
```

在原生 x86_64-pc-windows-msvc 的正常比例和一个可用的高 DPI 场景各用独立轮次。记录实际 DPI、字体及比例，特别看切换明暗文字、焦点、命中范围和重开。仅用 Windows 原生程序。按 [D0 手工交接](../../../auto-lang/docs/guides/m35-spark-execution.md#d-work)核对独立收到的候选身份，UI 不走语言固定组。

在交接分支基于候选追加一个 Git 文档提交，仅在本案计划 §9 写脱敏回签。注明请求号、完整候选提交、输入清单和工具摘要、依赖、执行者、OS/架构、比例、发现/执行/排除、事件序列、逐步显示值、退出码、分段用时、证据摘要及首败重放。回签提交的父提交必须是已核验的候选。只回传该提交，原始输出留本机材料根。无真实结果保留未验。

## 5. Aunix 与回退

按 [UI-265](../plans/archive/265-m35-spark-counter-cross-package.md) §6 为三个 `app` 分别调用 `scripts/build_aunix_a2r_package.py`，同一已验 X1/X2，独立 work 与 out。用默认 Aunix 验证器核包及独立 release，先检查 x86-64 ELF、解释器、无 X11 依赖，再经 [C 通道](../../../auto-lang/docs/guides/m35-spark-execution.md#dev-tunnel)送达只读测试区。来宾核系统代际、接收摘要、动态库、纯 Wayland 套接字及解锁状态。依照 [Wayland 套件](../../scripts/aunix_wayland_suite.py)的环境与应用窗口观测方法执行 §2，单列控件通道和物理输入。脚本 trace 仅作业务对照。禁止在来宾编译或投递 ARM64 开发包。

若任何一项失败，先停止该轮，关闭本轮应用和宿主，保留首败与上次已验的 A。重新核其源、入口、包和外部凭据，独立重开 A，复测计数及主题，再用空目录重建 restored。错架构、摘要不符或失去焦点时该轮无效。恢复前不可用 B 覆盖已验目录或替换系统安装。
