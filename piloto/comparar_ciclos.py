"""Run D-020.4 locally on macOS and summarize complete paired trials."""
import argparse
import os
from pathlib import Path
from statistics import median
import subprocess
import sys


def summarize(log, rounds):
    cases = ["clean/3", "repair/3", "stall/3", "stall/4", "split/3"]
    samples = {(case, mode): [] for case in cases for mode in ("fixed", "goal")}
    for line in log.splitlines():
        if not line.startswith("CLOCK,") or line.startswith("CLOCK,case,"):
            continue
        _, case, limit, mode, state, *values = line.split(",")
        brain, worker, b_in, w_in, out, calls, checks, verify, wall = map(int, values)
        if brain + worker != calls or state not in {"review", "failed", "paused"}:
            raise ValueError("Invalid trial")
        samples[case + "/" + limit, mode].append(
            (calls, brain, worker, b_in, w_in, b_in + w_in, out, checks, verify, wall)
        )
    if any(len(series) != rounds for series in samples.values()):
        raise ValueError("Incomplete comparison. Check the Rust test output.")
    print("Medians per mode. Positive savings mean /goal used less.")
    print("case mode calls brain worker brain_B worker_B input_B output_B checks verify_ms wall_ms")
    for case in cases:
        fixed, goal = (
            [median(column) for column in zip(*samples[case, mode])]
            for mode in ("fixed", "goal")
        )
        print(case, "fixed", *fixed)
        print(case, "goal", *goal)
        for label, i in [("calls", 0), ("input", 5), ("wall", 9)]:
            print(f"  {label} {1 - goal[i] / fixed[i]:+.1%}", end="")
        print()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--rounds", type=int, default=4, choices=range(1, 11))
    args = parser.parse_args()
    if sys.platform != "darwin":
        parser.error("The clock acceptance fixture requires the macOS sandbox.")
    root = Path(__file__).resolve().parents[1]
    env = dict(os.environ, CARGO_NET_OFFLINE="true", LEGION_BENCH_ROUNDS=str(args.rounds))
    subprocess.run(["cargo", "build", "--workspace", "--locked"], cwd=root, env=env, check=True)
    result = subprocess.run(
        ["cargo", "test", "--locked", "-p", "legion-cli", "--test", "cycle",
         "compare_goal", "--", "--ignored", "--nocapture", "--test-threads=1"],
        cwd=root, env=env, text=True, stdout=subprocess.PIPE,
    )
    if result.returncode:
        print(result.stdout, file=sys.stderr)
        result.check_returncode()
    summarize(result.stdout, args.rounds)


if __name__ == "__main__":
    main()
