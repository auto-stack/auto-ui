# AutoUI PLAN-168 r1 终审

2026-12-10，同会话复审。范围为公开 Rust 组件编辑器、独立范围标记与 AutoPub 消费接线。

- `review_scope: final`，`outcome: pass`。
- 工作树 `D:/autostack/.wt/ui-168/auto-ui`，分支 `plan-ui-168-dev`，基线 `3b284a550c4cfcfbcbd1c44a0a201a2556d61a8c`。
- `reviewed_commit: b193c0afa9b3b446f527d66625b457b55808be7b`。从 `17f39bcf` 变基的两个实现提交经 range-diff 等价。
- AutoLang `db9d8718e49a55c3e86ef8e46f7a5afa638288cc`，AutoDown `8742af263cc61889338bf8cb739d874e0e86bdcb`，AutoWeb `589326f`。

AC-01 通过。选区从真实编辑状态取两个端点，正反方向返回同一半开区间。范围标记与搜索结果、选区和文本修订独立。非字符边界被拒绝，编辑或销毁实例会清除标记。AutoPub V-05 在 168 DPI 完成七项联验，包括非 BMP 字符、跨块清除、重复块与失效版本。

| 实际执行 | 结果 | 准备 | 测试 | 总用时 |
| --- | --- | --- | --- | --- |
| `cargo test --offline -j 2 -p auto-ui-runtime --lib component_source_range_uses_selection_bounds_and_paints_only_that_range --no-run` | dev 测试二进制构建通过 | 47.071 s | 无 | 47.071 s |
| 同一二进制运行 `component_source_range_uses_selection_bounds_and_paints_only_that_range --exact` | 1 通过，1070 过滤 | 已准备 | 0.88 s | 1.150 s |
| 同一二进制运行 `core_pipeline_types_selects_undoes_and_renders --exact` | 1 通过，1070 过滤 | 已准备 | 0.81 s | 0.984 s |
| AutoPub `--auto --stage v05` | 7 通过，原生编辑器及真实页面 | AutoPub dev build 17.367 s | 未单独计时 | 28.034 s 回放 |

新增核心用例经过两次夹具修复，分别补全字体系统初始化和真实编辑器存储 key。实际通过时间为重基线后的运行。AutoPub 的原生回放通过真实编辑器键输入处理器产生正反选区，第一次 Windows 投递按键的正向输入也返回了同样的端点。

SD-01 与提交一致，规范在 [ACE 控件规范](../specs/runtime/ace-package-widgets.md#native-rust-editor-selection-and-source-markers-plan-168)，Git blob `741065db8b350b294a049bdf6991a40119f4a263`。待合并阶段核对祖先、归档计划并释放工作树。
