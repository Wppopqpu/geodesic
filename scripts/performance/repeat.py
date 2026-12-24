#!/usr/bin/env python3
"""Run a command once for warmup and then repeat it sequentially."""

import argparse
import json
import subprocess
import time

parser = argparse.ArgumentParser()
parser.add_argument("--count", type=int, default=5)
parser.add_argument("--json-output", action="store_true", help="keep each command's JSON output")
parser.add_argument("command", nargs=argparse.REMAINDER)
args = parser.parse_args()
command = args.command[1:] if args.command[:1] == ["--"] else args.command
if not command or args.count < 1:
    parser.error("provide a command and at least one measured repetition")

for index in range(args.count + 1):
    started = time.monotonic_ns()
    result = subprocess.run(
        command,
        stdout=subprocess.PIPE if args.json_output else subprocess.DEVNULL,
        text=True,
        check=False,
    )
    elapsed = time.monotonic_ns() - started
    if result.returncode:
        raise SystemExit(result.returncode)
    record = json.loads(result.stdout) if args.json_output else {"elapsed_ns": elapsed}
    record["iteration"] = index
    record["warmup"] = index == 0
    print(json.dumps(record), flush=True)
