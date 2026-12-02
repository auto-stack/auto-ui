# examples/font-picker

`packages/font-picker` 的独立可运行消费者（PLAN-130 T-03）。应用持有字体目录、
授权预览资源映射、最终 `selectedId` 与持久化；组件只持有搜索草稿、活跃预览候选与
请求代次。

## 运行

```bash
# 原生 VM
auto run -r vm            # 在本目录

# Vue
auto gen -p && pnpm install && pnpm exec vite build --mode development && pnpm exec vite preview
```

## 目录里的正反例

| 记录 | 用途 |
|---|---|
| `inter` | 内置无衬线（OFL），`family` 直绑 |
| `georgia` | 系统衬线，`family` 直绑；可用「撤权/恢复」切换状态 |
| `consolas` | 系统等宽，经 `previewKey: mono-system` + `resolvedKeys` 解析 |
| `archive` | `state: unavailable`：明确「无法预览」并禁用确认 |
| `pending` | `state: loading`：加载中不可预览 |
| 未知 previewKey 按钮 | 把 Consolas 的键换成 `unknown-mono-key`，验证失败原因具名 |

应用动作按钮：撤权/恢复 Georgia、注入未知 previewKey、修复 previewKey、禁用切换、
重复 ID 配置错误、恢复目录、外部设为 Consolas、卸载重开、切换明暗、退出。

## 读回

- `已选字体 id：<id>` 与 `持久化：<id>`：应用接受后写回的值（等价于业务持久层）。
- `修订：… 事件 … 取消 … 配置错误 …`：应用事件计数。
- `最近事件：<payload>`：组件的完整 JSON 消息。
- 内容预览段落使用 `style_obj: { fontFamily: .content_style }`，验证选中的字体
  真的进入业务内容，而不只是列表标记。

产品门脚本：`tests/product/verify_font_picker.py`（`--case preview|select|…`）。