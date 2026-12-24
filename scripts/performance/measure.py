#!/usr/bin/env python3
"""Run one performance process after a measured quiet window on Linux."""

import argparse
import json
import os
from pathlib import Path
import resource
import subprocess
import time

parser = argparse.ArgumentParser()
parser.add_argument("--output", type=Path, required=True, help="new output filename prefix")
parser.add_argument("--idle", type=float, default=0.97, help="minimum idle fraction")
parser.add_argument("--wait-seconds", type=int, default=180)
parser.add_argument("--profiler", type=Path, help="gperftools libprofiler.so path")
parser.add_argument("command", nargs=argparse.REMAINDER)
args = parser.parse_args()
command = args.command[1:] if args.command[:1] == ["--"] else args.command
if not command or not 0 <= args.idle <= 1:
    parser.error("provide a command and an idle fraction between 0 and 1")

paths = {suffix: Path(f"{args.output}.{suffix}") for suffix in ("stdout", "stderr", "json")}
if args.profiler:
    paths["profile"] = Path(f"{args.output}.profile")
if any(path.exists() for path in paths.values()):
    parser.error("output already exists; choose a new prefix")
args.output.parent.mkdir(parents=True, exist_ok=True)

blocked = {"cargo", "rustc", "clippy-driver", "dylint", "perf", "perf_stages", "geodesic_cli"}


def cpu():
    fields = [int(value) for value in Path("/proc/stat").read_text().splitlines()[0].split()[1:]]
    return sum(fields[:8]), fields[3] + fields[4]


def conflicts():
    found = []
    for process in Path("/proc").iterdir():
        if process.name.isdigit():
            try:
                name = (process / "comm").read_text().strip()
                if name in blocked or name.startswith(("perf_history", "geodesic_gui")):
                    found.append([process.name, name])
            except OSError:
                pass
    return found


deadline = time.monotonic() + args.wait_seconds
while True:
    first = cpu()
    time.sleep(5)
    second = cpu()
    idle = (second[1] - first[1]) / (second[0] - first[0])
    active = conflicts()
    print(f"precheck idle={idle:.3%} conflicts={active}", flush=True)
    if idle >= args.idle and not active:
        break
    if time.monotonic() >= deadline:
        raise SystemExit("No sufficiently quiet window; no measurement was started")

environment = os.environ.copy()
if args.profiler:
    environment["LD_PRELOAD"] = str(args.profiler)
    environment["CPUPROFILE"] = str(paths["profile"])
before_usage = resource.getrusage(resource.RUSAGE_CHILDREN)
before_cpu = cpu()
started = time.monotonic()
with paths["stdout"].open("x") as out, paths["stderr"].open("x") as err:
    result = subprocess.run(command, stdout=out, stderr=err, env=environment, check=False)
elapsed = time.monotonic() - started
after_cpu = cpu()
after_usage = resource.getrusage(resource.RUSAGE_CHILDREN)
child_cpu = (
    after_usage.ru_utime + after_usage.ru_stime
    - before_usage.ru_utime - before_usage.ru_stime
)
busy = (after_cpu[0] - before_cpu[0] - after_cpu[1] + before_cpu[1]) / os.sysconf("SC_CLK_TCK")
record = {
    "command": command,
    "precheck_idle_fraction": idle,
    "elapsed_seconds": elapsed,
    "child_cpu_seconds": child_cpu,
    "child_max_rss_kib": after_usage.ru_maxrss,
    "other_busy_seconds_estimate": max(0, busy - child_cpu),
    "post_conflicts": conflicts(),
    "returncode": result.returncode,
}
with paths["json"].open("x", encoding="utf-8") as output:
    json.dump(record, output, indent=2)
print(json.dumps(record), flush=True)
raise SystemExit(result.returncode)
