"""Validate the full performance run and render a compact Markdown table."""
from pathlib import Path
import csv
import json
import statistics
import sys

folder = Path(sys.argv[1])
machine = json.loads((folder / "machine.json").read_text(encoding="utf-8-sig"))
with (folder / "samples.csv").open(encoding="utf-8-sig") as f:
    rows = list(csv.DictReader(f))


def select(case, phase, expected):
    group = [r for r in rows if r["case"] == case and r["phase"] == phase]
    if len(group) != expected:
        raise ValueError((case, phase, expected, len(group)))
    return group


def median(group, key):
    return statistics.median(int(r[key]) for r in group)


def metrics(group):
    return (f'{median(group, "private")/2**20:.2f} | {median(group, "ws")/2**20:.2f} | '
            f'{median(group, "gdi"):g} | {median(group, "user"):g}')


print("| 场景 | 启动 ms | 采样 s | 私有 MiB | 工作集 MiB | GDI | USER | CPU 增量 ms | 单核 % |")
print("|---|---:|---:|---:|---:|---:|---:|---:|---:|")
for case in ("plain1", "plain5", "plain20", "glass5", "photo5", "md5"):
    seconds = machine["seconds"]
    if not case.startswith("plain"):
        seconds = min(seconds, 10)
    ready, = select(case, "ready", 1)
    idle = select(case, "idle", seconds + 1)
    dt = int(idle[-1]["ms"]) - int(idle[0]["ms"])
    cpu = float(idle[-1]["cpuMs"]) - float(idle[0]["cpuMs"])
    if dt < seconds * 1000 or cpu < 0 or median(idle, "gdi") <= 0:
        raise ValueError(case)
    print(f'| {case} | {ready["ms"]} | {dt/1000:.1f} | {metrics(idle)} | {cpu:g} | {100*cpu/dt:.4f} |')

print("\n| 5 张便签 | 私有 MiB | 工作集 MiB | GDI | USER |")
print("|---|---:|---:|---:|---:|")
for phase, n in [("studio", 3), ("during", 3), ("after", 3), ("palette", 10), ("settled", 1)]:
    print(f"| {phase} | {metrics(select('plain5', phase, n))} |")
