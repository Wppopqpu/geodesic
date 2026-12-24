#!/usr/bin/env python3
"""Generate the fixed project inputs used by the December 2026 measurements."""

import argparse
from pathlib import Path

parser = argparse.ArgumentParser()
parser.add_argument("output_dir", type=Path)
args = parser.parse_args()
args.output_dir.mkdir(parents=True, exist_ok=True)

vertices = "\n".join(
    f"  (regular_polygon_vertex V{index} P {index})" for index in range(3, 751)
)
polygon = (
    "(geodesic 9\n  (point A 0 0)\n  (point B 2 0)\n"
    f"  (regular_polygon P A B 750)\n{vertices}\n)\n"
)
points = "\n".join(
    f"  (point P{index} {index % 100} {index // 100})" for index in range(5000)
)
for name, contents in (
    ("polygon750.geodesic.lisp", polygon),
    ("points5000.geodesic.lisp", f"(geodesic 9\n{points}\n)\n"),
):
    with (args.output_dir / name).open("x", encoding="utf-8") as output:
        output.write(contents)
