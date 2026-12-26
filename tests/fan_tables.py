"""Audit original UserFanTables files without converting them into EC commands."""
import argparse
import json
from collections import Counter
from pathlib import Path


def audit(path, channel, table):
    rows = table[channel]
    count = table[f"{channel.title()}Temp_DefaultMaxLevel"]
    if type(count) is not int or not 0 <= count <= 16 or len(rows) != 16:
        raise ValueError(f"{path}: invalid {channel} level count")
    for i, row in enumerate(rows):
        if row["ID"] != i or any(
            type(row[k]) is not int or not 0 <= row[k] <= 255
            for k in ("ID", "UpT", "DownT", "Duty")
        ):
            raise ValueError(f"{path}: invalid {channel} row {i}")

    visible, tail = rows[:count], rows[count:]
    duty = [r["Duty"] for r in visible]
    up = [r["UpT"] for r in visible if r["UpT"] != 255]
    extra = [r["ID"] for r in tail if r["UpT"] != 255 or r["DownT"] != 255]
    return {
        "file": path.name,
        "channel": channel,
        "levels": count,
        "extra_threshold_ids": extra,
        "missing_up": sum(r["UpT"] == 255 for r in visible),
        "missing_down": sum(r["DownT"] == 255 for r in visible),
        "duplicate_up": len(up) != len(set(up)),
        "decreasing_duty": any(a > b for a, b in zip(duty, duty[1:])),
        "non_percent_duty": any(v > 100 for v in duty),
        "duty": duty,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    parser.add_argument("--details", action="store_true")
    args = parser.parse_args()
    files = sorted(args.directory.rglob("*.json"))
    if not files:
        parser.error("No JSON tables found")
    totals = Counter()
    duties = set()
    for path in files:
        table = json.loads(path.read_bytes())
        for channel in ("CPU", "GPU"):
            result = audit(path, channel, table)
            duties.update(result["duty"])
            totals["empty_channels"] += result["levels"] == 0
            totals["channels_with_extra_thresholds"] += bool(result["extra_threshold_ids"])
            for key in ("missing_up", "missing_down", "duplicate_up",
                        "decreasing_duty", "non_percent_duty"):
                totals[key] += result[key]
            if args.details:
                result["file"] = str(path.relative_to(args.directory))
                print(json.dumps(result))
    print(json.dumps({"files": len(files), **totals, "observed_duty": sorted(duties)}))


if __name__ == "__main__":
    main()
