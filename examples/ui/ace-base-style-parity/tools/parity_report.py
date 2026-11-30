"""PLAN-132 parity report: stitch Vue (left) / Iced (right) captures and tabulate their differences.

usage: python parity_report.py --out DIR --set NAME=VUE_PNG,ICED_PNG [--set ...] [--tiles 8x5] [--tolerance 2]

Each set must name two same-size PNGs of the same page and theme. The tool writes
`NAME.png` (Vue left, Iced right, 1px divider), `report.md` and `report.json` with
SHA-256 of every input and output, the differing-pixel ratio (a pixel differs when
any channel differs by more than `--tolerance`), the mean channel delta, and a
coarse tile table (differing ratio per tile) that locates where the two ends
disagree. The tile table is a locator, not a verdict: glyph rasterisation differs
between a browser and Iced by design.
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


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--out", required=True)
    parser.add_argument("--set", action="append", default=[])
    parser.add_argument("--tiles", default="8x5")
    parser.add_argument("--tolerance", type=int, default=2)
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
        entry = {
            "name": name,
            "vue": {"path": vue_path, "sha256": sha256(vue_path)},
            "iced": {"path": iced_path, "sha256": sha256(iced_path)},
            "stitch": {"path": out_png, "sha256": sha256(out_png)},
            "size": list(vue.size),
            **metrics,
            "tiles": table,
        }
        report["sets"].append(entry)
        lines += [
            f"## {name}", "",
            f"- size {vue.size[0]}x{vue.size[1]} (logical {vue.size[0] // 2}x{vue.size[1] // 2} at 200%)",
            f"- vue `{vue_path}` `{entry['vue']['sha256'][:16]}`",
            f"- iced `{iced_path}` `{entry['iced']['sha256'][:16]}`",
            f"- stitch `{out_png}` `{entry['stitch']['sha256'][:16]}`",
            f"- differing pixels {metrics['differing_ratio']:.3%}, mean channel delta {metrics['mean_channel_delta']}",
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
        print(entry["name"], entry["differing_ratio"], entry["mean_channel_delta"])


if __name__ == "__main__":
    main()
