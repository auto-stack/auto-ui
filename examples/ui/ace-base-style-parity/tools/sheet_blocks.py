"""Block attribution for the /sheet page (PLAN-136 SD-03 / AC-03).

Splits the Vue-vs-Iced difference mask into the page's visual blocks and prints,
per block, the share of differing pixels and which channel owns the block.

    python sheet_blocks.py <shoot dir> <theme>
"""
import json
import sys

from PIL import Image, ImageChops

# Logical y-ranges of the sheet page's blocks at 1600x1100 (same order on both
# ends; see report/sheet-*.png).
BLOCKS = [
    ("title+paragraph", 0, 150, "Vue 组件通道：段落排在 h1 之前；标题带 mb-4/mt-8 与 text-primary"),
    ("installation+codeblock", 150, 290, "Vue 组件通道：代码块底色 zinc-950/27272a；标题外边距"),
    ("simple-heading", 290, 330, "Vue 组件通道：标题外边距与色"),
    ("preview-card", 330, 660, "Vue 组件通道：preview-card 是 Plan 409/411 的源码查看器（Auto/Vue 页签）；Iced 是共用表的居中卡片"),
    ("properties+table", 660, 1100, "Vue 组件通道：table 默认值不同（border-collapse/px-4 py-2）；Iced 表格由包面画"),
]


def main():
    shoot, theme = sys.argv[1], sys.argv[2]
    vue = Image.open(f"{shoot}/vue-sheet-{theme}.png").convert("RGB")
    iced = Image.open(f"{shoot}/iced-sheet-{theme}.png").convert("RGB")
    mask = ImageChops.difference(vue, iced).convert("L").point(lambda v: 255 if v > 2 else 0)
    scale = vue.size[0] // 1600
    total = vue.size[0] * vue.size[1]
    overall = sum(1 for v in mask.getdata() if v)
    rows = []
    covered = 0
    for name, top, bottom, owner in BLOCKS:
        box = (0, top * scale, vue.size[0], bottom * scale)
        diff = sum(1 for v in mask.crop(box).getdata() if v)
        area = (box[2] - box[0]) * (box[3] - box[1])
        covered += diff
        rows.append({"block": name, "y_logical": [top, bottom], "diff_pct_of_block": round(100 * diff / area, 1),
                     "share_of_page_diff": round(100 * diff / overall, 1), "owner": owner})
    print(json.dumps({"theme": theme, "overall_diff_pct": round(100 * overall / total, 3),
                      "blocks": rows,
                      "uncovered_pct": round(100 * (overall - covered) / overall, 2)}, ensure_ascii=False, indent=2))


if __name__ == "__main__":
    main()
