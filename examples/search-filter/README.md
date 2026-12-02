# examples/search-filter — SearchField / FilterBar 独立消费者（PLAN-129）

应用持有查询文本、受控筛选映射、修订号、状态与结果计数；组件只持有草稿与请求代次。
`queryRequested` / `criteriaRequested` 按 `baseRevision` 与 `scopeId` 核对后写回并递增修订，
「应用读回」面板显示应用实际持有的值。

- 上栏：SearchField（live 模式）。
- 下栏：FilterBar（显式提交 + 类型 / 来源单选筛选组 + 重置）。文本为 `slow` 时延迟回传，
  用于慢 A 后快 B 的旧结果隔离。
- 按钮：设为加载 / 设为错误 / 设为空结果 / 恢复就绪 / 外部更新文本 / 外部设置筛选 /
  切换 scope / 错误配置 / 恢复配置 / 禁用切换 / 卸载重开。

```bash
auto gen && auto run -r vm   # 原生 VM
auto gen && auto run         # Vue
```

产品门：`python tests/product/verify_search_field_and_filter_bar.py --auto-bin <cli>
--ui-tool-bin <tool> --out-dir <proof> --backend native|vue --case <case> [--prepare]`。
