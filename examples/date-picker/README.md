# examples/date-picker — DatePicker / DateRangePicker 独立消费者（PLAN-128）

应用持有业务日期、边界、today 与修订号；组件只持有草稿与请求锁。`changed` 回调按
`baseRevision` 核对后写回并递增修订，「应用读回」面板显示应用实际持有的值，供产品门在
正常控件与 MCP 树上读回。

- 单日期初值 `2024-02-29`；范围初值 `2024-02-28 … 2024-03-01`；today 固定 `2024-02-14`。
- 按钮：外部更新单日期 / 外部清空范围 / 设置边界 / 错误边界（min>max）/ 清除边界 /
  禁用切换 / 只读切换 / 切换明暗。

```bash
auto gen && auto run -r vm   # 原生 VM
auto gen && auto run         # Vue
```

产品门：`python tests/product/verify_date_picker_and_date_range_picker.py --auto-bin <cli>
--ui-tool-bin <tool> --out-dir <proof> --backend native|vue --case <case> [--prepare]`。
