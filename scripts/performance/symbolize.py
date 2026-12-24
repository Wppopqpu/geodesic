#!/usr/bin/env python3
"""Summarize flat gperftools samples using ELF segment-aware symbolization."""

import argparse
from collections import Counter, defaultdict
from pathlib import Path
import re
import subprocess

parser = argparse.ArgumentParser()
parser.add_argument("binary")
parser.add_argument("profile")
args = parser.parse_args()
raw = subprocess.check_output(
    ["go", "tool", "pprof", "-raw", args.binary, args.profile], text=True
)
samples, rest = raw.split("Locations\n", 1)
locations, mappings = rest.split("Mappings\n", 1)
modules = {}
for line in mappings.splitlines():
    match = re.match(r"\s*(\d+): (0x[0-9a-f]+)/(0x[0-9a-f]+)/(0x[0-9a-f]+) (\S+)", line)
    if match:
        number, start, _, offset, path = match.groups()
        modules[number] = (int(start, 16) - int(offset, 16), path)


def text_adjustment(path):
    if not Path(path).is_file():
        return 0
    result = subprocess.run(["readelf", "-lW", path], capture_output=True, text=True, check=False)
    for line in result.stdout.splitlines():
        fields = line.split()
        if len(fields) >= 8 and fields[0] == "LOAD" and "E" in fields[6:-1]:
            return int(fields[2], 16) - int(fields[1], 16)
    return 0


offsets = {path: text_adjustment(path) for _, path in modules.values()}
addresses = {}
for line in locations.splitlines():
    match = re.match(r"\s*(\d+): (0x[0-9a-f]+) M=(\d+)", line)
    if match:
        number, address, module = match.groups()
        base, path = modules.get(module, (0, "[unmapped]"))
        addresses[number] = (path, int(address, 16) - base + offsets.get(path, 0))

flat = Counter()
for line in samples.splitlines():
    match = re.match(r"\s*(\d+)\s+\d+: (.+)", line)
    if match:
        count, stack = match.groups()
        flat[addresses[stack.split()[0]]] += int(count)

grouped = defaultdict(list)
for path, address in flat:
    grouped[path].append(address)
symbols = {}
for path, values in grouped.items():
    if not Path(path).is_file():
        symbols.update({(path, address): "??" for address in values})
        continue
    result = subprocess.run(
        ["llvm-symbolizer", f"--obj={path}", "--demangle", "--functions=linkage", *map(hex, values)],
        capture_output=True, text=True, check=False,
    )
    for address, symbol in zip(values, result.stdout.strip().split("\n\n")):
        symbols[(path, address)] = symbol.splitlines()[0]

totals = Counter()
for key, count in flat.items():
    totals[(key[0], symbols.get(key, "??"))] += count
print("flat samples, module, symbol")
for (module, symbol), count in totals.most_common(50):
    print(f"{count:6} {module} {symbol}")
