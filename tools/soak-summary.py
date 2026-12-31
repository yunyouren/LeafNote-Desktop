"""Validate and compare completed isolated soak runs."""
from argparse import ArgumentParser
import csv
import json
import math
from pathlib import Path
from statistics import median


def read_run(folder):
    def read(name):
        return (folder / name).read_text(encoding="utf-8-sig")

    machine = json.loads(read("soak-machine.json"))
    expected = machine["seconds"] // machine["intervalSeconds"]
    rows = list(csv.DictReader(read("soak.csv").splitlines()))
    phases = ["ready", "idle"] + ["idle", "redraw"] * expected + ["settled"]
    if (expected < 1 or int(read("soak-completed.txt")) != expected or
            [row["phase"] for row in rows] != phases):
        raise ValueError(f"{folder}: incomplete or invalid sampling sequence")

    elapsed = [int(row["elapsedMs"]) for row in rows]
    cpu = [float(row["cpuMs"]) for row in rows]
    checks = [int(row["checks"]) for row in rows]
    if (elapsed != sorted(elapsed) or elapsed[-1] - elapsed[1] < machine["seconds"] * 1000 or
            not all(math.isfinite(value) for value in cpu) or cpu != sorted(cpu) or
            checks != [0, 0] + [step for i in range(expected) for step in (i, i + 1)] + [expected]):
        raise ValueError(f"{folder}: invalid duration or counters")

    paints = sorted(float(row["repaintMs"]) for row in rows if row["phase"] == "redraw")
    idle = [row for row in rows if row["phase"] in ("idle", "settled")]
    metrics = {
        "startup_ms": elapsed[0],
        "duration_s": (elapsed[-1] - elapsed[1]) / 1000,
        "redraws": expected,
        "repaint_median_ms": median(paints),
        "repaint_p95_ms": paints[math.ceil(len(paints) * 0.95) - 1],
        "cpu_ms": cpu[-1] - cpu[1],
    }
    if not all(math.isfinite(value) and value > 0 for value in paints):
        raise ValueError(f"{folder}: invalid repaint duration")
    for column in ("private", "ws", "handles", "gdi", "user"):
        values = [int(row[column]) for row in idle]
        if min(values) <= 0:
            raise ValueError(f"{folder}: invalid {column} sample")
        metrics[f"{column}_median"] = median(values)
        metrics[f"{column}_delta"] = values[-1] - values[0]
    return machine, metrics


def read_matrix(root):
    matrix = root / "soak-matrix.json"
    if matrix.is_file():
        counts = json.loads(matrix.read_text(encoding="utf-8-sig"))
        folders = [root / str(count) / root.name for count in counts]
    else:
        counts = None
        folders = [root]
    folders = [folder for folder in folders if (folder / "soak-machine.json").is_file()]
    runs = {}
    for folder in folders:
        machine, metrics = read_run(folder)
        count = machine["windows"]
        if count in runs:
            raise ValueError(f"{root}: duplicate {count}-note scenario")
        runs[count] = (machine, metrics)
    if not runs or (counts is not None and set(counts) != runs.keys()):
        raise ValueError(f"{root}: missing or inconsistent soak scenarios")
    return runs


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("run", type=Path)
    parser.add_argument("--baseline", type=Path)
    parser.add_argument("--max-p95-increase-pct", type=float)
    parser.add_argument("--max-private-increase-mib", type=float)
    args = parser.parse_args()
    thresholds = (args.max_p95_increase_pct, args.max_private_increase_mib)
    if any(value is not None for value in thresholds) and not args.baseline:
        parser.error("regression thresholds require --baseline")
    if any(value is not None and (not math.isfinite(value) or value < 0) for value in thresholds):
        parser.error("regression thresholds must be finite and nonnegative")
    try:
        runs = read_matrix(args.run)
        baseline = read_matrix(args.baseline) if args.baseline else {}
        if baseline and runs.keys() != baseline.keys():
            raise ValueError("candidate and baseline have different note counts")
        failures = []
        for count, (machine, metrics) in sorted(runs.items()):
            print(json.dumps({"scenario": machine, "metrics": metrics}, ensure_ascii=False))
            if baseline:
                prior, reference = baseline[count]
                keys = ("engine", "os", "cpu", "threads", "dpi", "windowDpi", "build", "rust",
                        "style", "seconds", "intervalSeconds", "visibility")
                if any(machine.get(key) != prior.get(key) for key in keys):
                    raise ValueError(f"{count} notes: candidate and baseline settings differ")
                p95 = (metrics["repaint_p95_ms"] / reference["repaint_p95_ms"] - 1) * 100
                private = (metrics["private_median"] - reference["private_median"]) / 2**20
                print(f"{count} notes: repaint p95 {p95:+.2f}%, private median {private:+.2f} MiB")
                if thresholds[0] is not None and p95 > thresholds[0]:
                    failures.append(f"{count} notes: repaint p95 over budget")
                if thresholds[1] is not None and private > thresholds[1]:
                    failures.append(f"{count} notes: private memory over budget")
        if failures:
            parser.exit(1, "\n".join(failures) + "\n")
    except (OSError, KeyError, ValueError) as error:
        parser.exit(1, f"{error}\n")


if __name__ == "__main__":
    main()
