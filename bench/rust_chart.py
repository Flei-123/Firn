#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Draw the README chart from the committed Rust baseline.

    python3 bench/rust_chart.py            # writes docs/readme/rust.svg
    python3 bench/rust_chart.py --check    # fails when the committed chart is stale
"""
import json
import math
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
BASELINE = os.path.join(HERE, "rust_suite_baseline.json")
CHART = os.path.join(HERE, "..", "docs", "readme", "rust.svg")

LEFT, TOP, PLOT_HEIGHT = 44, 64, 190
COLUMN, BAR, LABEL_HEIGHT = 23, 15, 104

STYLE = """
text { font: 12px system-ui, sans-serif; fill: #57606a }
.title { font-size: 15px; font-weight: 600; fill: #1f2328 }
.faster { fill: #1a7f5a } .slower { fill: #b3772e }
.grid { stroke: #d0d7de } .rust { stroke: #1f2328; stroke-width: 1.5 }
@media (prefers-color-scheme: dark) {
  text { fill: #9198a1 } .title { fill: #f0f6fc }
  .faster { fill: #2fbf8a } .slower { fill: #d29a4f }
  .grid { stroke: #3d444d } .rust { stroke: #f0f6fc }
}
"""


def load_ratios():
    with open(BASELINE, encoding="utf-8") as handle:
        pairs = json.load(handle)["pairs"]
    return sorted((pair["ratio_safe"], name) for name, pair in pairs.items())


def geometric_mean(values):
    return math.exp(sum(math.log(value) for value in values) / len(values))


def draw(ratios):
    top_value = math.ceil(ratios[-1][0] * 2) / 2
    width = LEFT + COLUMN * len(ratios) + 12
    height = TOP + PLOT_HEIGHT + LABEL_HEIGHT
    bottom = TOP + PLOT_HEIGHT

    def y(value):
        return bottom - value / top_value * PLOT_HEIGHT

    mean = geometric_mean([ratio for ratio, _ in ratios])
    out = [
        f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {width} {height}" role="img">',
        f"<title>Firn with checks against rustc -O: {mean:.2f}x on average over {len(ratios)} programs</title>",
        f"<style>{STYLE}</style>",
        f'<text class="title" x="{LEFT}" y="20">Instructions executed, Firn (all checks on) against rustc -O</text>',
        f'<text x="{LEFT}" y="40">{len(ratios)} programs, geometric mean {mean:.2f}x. Below the line: Firn needs fewer.</text>',
    ]
    for step in range(0, int(top_value * 2) + 1):
        value = step / 2
        kind = "rust" if value == 1 else "grid"
        label = "Rust" if value == 1 else f"{value:g}x"
        out.append(f'<line class="{kind}" x1="{LEFT}" x2="{width - 12}" y1="{y(value):.1f}" y2="{y(value):.1f}"/>')
        out.append(f'<text x="{LEFT - 6}" y="{y(value) + 4:.1f}" text-anchor="end">{label}</text>')
    for column, (ratio, name) in enumerate(ratios):
        x = LEFT + 4 + column * COLUMN
        kind = "faster" if ratio <= 1 else "slower"
        out.append(
            f'<rect class="{kind}" x="{x}" y="{y(ratio):.1f}" width="{BAR}" height="{bottom - y(ratio):.1f}" rx="2">'
            f"<title>{name} {ratio:.2f}x</title></rect>"
        )
        middle = x + BAR / 2 + 4
        out.append(
            f'<text transform="translate({middle},{bottom + 8}) rotate(-90)" text-anchor="end">{name}</text>'
        )
    out.append("</svg>")
    return "\n".join(out) + "\n"


def main():
    chart = draw(load_ratios())
    if "--check" in sys.argv[1:]:
        with open(CHART, encoding="utf-8") as handle:
            if handle.read() != chart:
                sys.exit("docs/readme/rust.svg is stale: run python3 bench/rust_chart.py")
        return
    with open(CHART, "w", encoding="utf-8") as handle:
        handle.write(chart)


if __name__ == "__main__":
    main()
