# examples/reading-settings-fonts

阅读设置字体面板的真实消费者（PLAN-130 T-04）。用 `packages/font-picker` 承载
auto-reader 现有字体面板的业务路径，并把 Reader 的适配点逐项写成可执行示例。

## Reader 适配映射

| Reader 现有（`src/front/pages/reading_page.at` / `src/back/library.at`） | 本示例 |
|---|---|
| `GET /api/library/fonts` → `{font_id, name, …}` | `reading_catalog()` 交付 `{id, label, family, sourceLabel, state}` |
| `FontPick(fid)` → `pf_font_family = "custom:<fid>"`，再点一次回 `serif` | `RequestSelect` 收到 `fontId` 后加 `custom:` 前缀；同一自定义字体再次选择回 `serif` |
| `FontRemove(fid)`，移除当前项时回落 `serif` 并重存偏好 | 「移除当前字体」/「卸载字体」按钮把 `font_family` 回落 `serif` 并写 `persisted` |
| `POST /api/library/prefs/reading/set`（`values_json {font_family: …}`） | `persisted` + `persist_note` 读回同一语义（真实持久层仍在 Reader） |
| 默认族按钮 serif/sans/mono（`PrefEnum("font_family", …)`） | 目录里的 `serif`/`sans`/`mono` 条目，选中即发同名 `fontId` |
| `PrefFontImport` + `FileDialog` + `ImportFontFiles` | 不在组件内；示例只消费「已授权可用」的目录项 |

真实产品迁移（把 Reader 的字体面板换成 FontPicker）归 Reader 自己的计划；本示例
固定组件合同并留证，不修改 auto-reader。

## 运行

```bash
auto run -r vm
auto gen -p && pnpm install && pnpm exec vite build --mode development && pnpm exec vite preview
```

组件使用 `layout: "narrow"`（420×560 桌面面板与窄窗同构）。

## 读回

- `font_family：serif|sans|mono|custom:<font_id>`：Reader 偏好键的等价读回。
- `持久化：<值>（<说明>）`：应用持有并"写入"的值。
- 正文段落使用 `style_obj: { fontFamily: .body_style }`，选择后实际重排。

产品门：`python tests/product/verify_font_picker.py --case reading-settings --backend native|vue`。