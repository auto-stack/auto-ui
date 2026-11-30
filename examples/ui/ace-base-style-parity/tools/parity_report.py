"""PLAN-132 parity report: stitch Vue (left) / Iced (right) captures and tabulate their differences.

usage: python parity_report.py --out DIR --set NAME=VUE_PNG,ICED_PNG [--set ...] [--tiles 8x5] [--tolerance 2]

Each set must name two same-size PNGs of the same page and theme. The tool writes
`NAME.png` (Vue left, Iced right, 1px divider), `report.md` and `report.json` with
SHA-256 of every input and output, the differing-pixel ratio (a pixel differs when
any channel differs by more than `--tolerance`), the mean channel delta, and a
coarse tile table (differing ratio per tile) that locates where the two ends
disagree. The tile table is a locator, not a verdict: glyph rasterisation differs
between a browser and Iced by design. The palette check is the numeric
assertion: every dominant colour (fills, borders, muted surfaces) on one
end must have a partner on the other within the tolerance; unmatched
colours are listed per end.
"""
import argparse
import hashlib
import json
import os

from PIL import Image, ImageChops


def sha256(path):
    digest = hashlib.sha256()
    with open(path, "rb") as handle:
        for block in iter(lambda: handle.read(1 << 20), b""):
            digest.update(block)
    return digest.hexdigest()


def tile_table(vue, iced, cols, rows, tolerance):
    width, height = vue.size
    table = []
    for row in range(rows):
        cells = []
        for col in range(cols):
            box = (col * width // cols, row * height // rows, (col + 1) * width // cols, (row + 1) * height // rows)
            diff = ImageChops.difference(vue.crop(box), iced.crop(box)).convert("RGB")
            bands = diff.split()
            mask = Image.new("L", diff.size)
            # a pixel differs when any channel moved more than the tolerance
            for band in bands:
                mask = ImageChops.lighter(mask, band.point(lambda v, t=tolerance: 255 if v > t else 0))
            changed = sum(1 for value in mask.getdata() if value)
            cells.append(round(changed / (diff.size[0] * diff.size[1]), 4))
        table.append(cells)
    return table


def analyse(vue, iced, tolerance):
    diff = ImageChops.difference(vue, iced).convert("RGB")
    bands = diff.split()
    mask = Image.new("L", diff.size)
    for band in bands:
        mask = ImageChops.lighter(mask, band.point(lambda v, t=tolerance: 255 if v > t else 0))
    total = diff.size[0] * diff.size[1]
    changed = sum(1 for value in mask.getdata() if value)
    histogram = sum((band.histogram() for band in bands), [])
    mean = sum(index * count for index, count in enumerate(histogram)) / max(1, sum(histogram) * 1) / 3
    return {"differing_ratio": round(changed / total, 5), "mean_channel_delta": round(mean, 3)}


def dominant_palette(image, min_ratio, exclude):
    """Colours covering at least `min_ratio` of the image (solid fills, borders, text)."""
    colours = image.getcolors(maxcolors=1 << 24) or []
    total = image.size[0] * image.size[1]
    palette = []
    for count, colour in colours:
        if count / total >= min_ratio and all(max(abs(c - e) for c, e in zip(colour, bg)) > 8 for bg in exclude):
            palette.append((colour, count))
    palette.sort(key=lambda item: -item[1])
    return palette


def palette_parity(vue, iced, tolerance, min_ratio):
    """Every dominant colour on one end must have a partner within `tolerance` on the other."""
    backgrounds = [vue.getpixel((4, vue.size[1] - 4)), iced.getpixel((4, iced.size[1] - 4))]
    left = dominant_palette(vue, min_ratio, backgrounds)
    right = dominant_palette(iced, min_ratio, backgrounds)
    near = lambda colour, pool: any(max(abs(c - o) for c, o in zip(colour, other)) <= tolerance for other, _ in pool)
    return {
        "vue": [list(colour) for colour, _ in left],
        "iced": [list(colour) for colour, _ in right],
        "vue_unmatched": [list(colour) for colour, _ in left if not near(colour, right)],
        "iced_unmatched": [list(colour) for colour, _ in right if not near(colour, left)],
    }


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--out", required=True)
    parser.add_argument("--set", action="append", default=[])
    parser.add_argument("--tiles", default="8x5")
    parser.add_argument("--tolerance", type=int, default=2)
    parser.add_argument("--palette-ratio", type=float, default=0.0005, help="minimum share of pixels for a colour to count as dominant")
    args = parser.parse_args()
    os.makedirs(args.out, exist_ok=True)
    cols, rows = (int(v) for v in args.tiles.split("x"))
    report = {"tolerance": args.tolerance, "tiles": [cols, rows], "sets": []}
    lines = ["# Parity report", "", f"Tolerance: a pixel differs when a channel moves by more than {args.tolerance}.", ""]
    for spec in args.set:
        name, _, files = spec.partition("=")
        vue_path, iced_path = files.split(",")
        vue = Image.open(vue_path).convert("RGB")
        iced = Image.open(iced_path).convert("RGB")
        if vue.size != iced.size:
            raise SystemExit(f"{name}: size mismatch {vue.size} vs {iced.size}")
        stitch = Image.new("RGB", (vue.size[0] * 2 + 1, vue.size[1]), (255, 0, 255))
        stitch.paste(vue, (0, 0))
        stitch.paste(iced, (vue.size[0] + 1, 0))
        out_png = os.path.join(args.out, f"{name}.png")
        stitch.save(out_png)
        metrics = analyse(vue, iced, args.tolerance)
        table = tile_table(vue, iced, cols, rows, args.tolerance)
        palette = palette_parity(vue, iced, args.tolerance, args.palette_ratio)
        entry = {
            "name": name,
            "vue": {"path": vue_path, "sha256": sha256(vue_path)},
            "iced": {"path": iced_path, "sha256": sha256(iced_path)},
            "stitch": {"path": out_png, "sha256": sha256(out_png)},
            "size": list(vue.size),
            **metrics,
            "tiles": table,
            "palette": palette,
        }
        report["sets"].append(entry)
        lines += [
            f"## {name}", "",
            f"- size {vue.size[0]}x{vue.size[1]} (logical {vue.size[0] // 2}x{vue.size[1] // 2} at 200%)",
            f"- vue `{vue_path}` `{entry['vue']['sha256'][:16]}`",
            f"- iced `{iced_path}` `{entry['iced']['sha256'][:16]}`",
            f"- stitch `{out_png}` `{entry['stitch']['sha256'][:16]}`",
            f"- differing pixels {metrics['differing_ratio']:.3%}, mean channel delta {metrics['mean_channel_delta']}",
            f"- dominant colours: vue {len(palette['vue'])}, iced {len(palette['iced'])}; unmatched vue {len(palette['vue_unmatched'])}, iced {len(palette['iced_unmatched'])}",
            "  - vue unmatched: " + ", ".join(f"#{r:02x}{g:02x}{b:02x}" for r, g, b in palette["vue_unmatched"]),
            "  - iced unmatched: " + ", ".join(f"#{r:02x}{g:02x}{b:02x}" for r, g, b in palette["iced_unmatched"]),
            "", "| row | " + " | ".join(f"col{c}" for c in range(cols)) + " |",
            "|---|" + "---|" * cols,
        ]
        lines += [f"| {r} | " + " | ".join(f"{v:.1%}" for v in cells) + " |" for r, cells in enumerate(table)]
        lines.append("")
    with open(os.path.join(args.out, "report.json"), "w", encoding="utf-8", newline="\n") as handle:
        json.dump(report, handle, indent=2)
    with open(os.path.join(args.out, "report.md"), "w", encoding="utf-8", newline="\n") as handle:
        handle.write("\n".join(lines) + "\n")
    for entry in report["sets"]:
        palette = entry["palette"]
        print(entry["name"], entry["differing_ratio"], entry["mean_channel_delta"],
              "palette vue/iced", len(palette["vue"]), len(palette["iced"]),
              "unmatched", len(palette["vue_unmatched"]), len(palette["iced_unmatched"]))


if __name__ == "__main__":
    main()
