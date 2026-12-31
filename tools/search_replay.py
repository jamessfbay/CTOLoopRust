"""Offline follow-up to the pinned NOX bike study. No release or write path."""
import argparse
from bisect import bisect_left
from datetime import datetime, timezone
import json
from pathlib import Path
import sys

if __package__:
    from .kee_engines import NativeEngines
else:
    from kee_engines import NativeEngines


PROJECT = Path(__file__).resolve().parents[1]
ROOT = PROJECT.parent
LOCK = "7d2806dfe309762743c67c3af72b497b8f57b9cb9b03ac275d6dc2790dd450e9"
DAY = 86400
LOOKBACK = 28
MIN_SUPPORT = 5


def choose(history, cutoff, workingday, parent, candidate):
    """Resolve ties and sparse evidence in favor of the original hour."""
    past = [row["rewards"] for row in history
            if cutoff - LOOKBACK * DAY <= row["observed_at"] < cutoff
            and row["settled_at"] < cutoff
            and row["context"]["workingday"] == workingday]
    delta = sum(rewards[candidate] - rewards[parent] for rewards in past)
    return candidate if len(past) >= MIN_SUPPORT and delta > 0 else parent


def replay(history, days, parent, candidate):
    """Freeze both searches. Only the rolling selector sees new settlements."""
    times = [row["observed_at"] for row in history]
    if not times or any(a >= b for a, b in zip(times, times[1:])):
        raise ValueError("unordered or empty history")
    fixed, rolling = [], []
    start = days[0]["observed_at"]
    initial = history[bisect_left(times, start - LOOKBACK * DAY):]
    # Drop expired observations, never pending outcomes within the active window.
    seen = list(initial)
    previous = times[-1]
    for row, a, b in zip(days, parent, candidate, strict=True):
        day = row["observed_at"]
        if day <= previous:
            raise ValueError("unordered or duplicate replay day")
        previous = day
        while seen and seen[0]["observed_at"] < day - LOOKBACK * DAY:
            seen.pop(0)
        kind = row["context"]["workingday"]
        fixed.append(a if a == b else choose(initial, start, kind, a, b))
        rolling.append(a if a == b else choose(seen, day, kind, a, b))
        seen.append(row)
    return {"B": parent, "D": candidate, "fixed": fixed, "rolling": rolling}


def evaluate(engines, days, choices):
    hits = {arm: [row["rewards"][hour] for row, hour in zip(days, hours, strict=True)]
            for arm, hours in choices.items()}
    groups = [str((row["observed_at"] - days[0]["observed_at"]) // (7 * DAY))
              for row in days]
    gates = {arm: engines.gate.evaluate(hits["B"], hits[arm], groups)
             for arm in ("D", "fixed", "rolling")}
    if any(gate.get("production_authorized") is not False or gate.get("cases") != len(days)
           for gate in gates.values()):
        raise ValueError("invalid offline review")
    # Retain the direction and day type of *all* proposed changes for attribution.
    changes = {}
    for i, (a, b) in enumerate(zip(choices["B"], choices["D"], strict=True)):
        if a == b:
            continue
        kind = days[i]["context"]["workingday"]
        change = changes.setdefault((kind, a, b), dict(
            workingday=kind, original_hour=a, proposed_hour=b, days=0, wins=0, losses=0))
        change["days"] += 1
        change["wins"] += hits["D"][i] > hits["B"][i]
        change["losses"] += hits["D"][i] < hits["B"][i]
    return {
        "days": len(days),
        "proposed_changes": list(changes.values()),
        "hits": {arm: "".join(map(str, scores)) for arm, scores in hits.items()},
        "switches": {arm: "".join("1" if a != b else "0"
                                  for a, b in zip(choices["B"], choices[arm], strict=True))
                     for arm in gates},
        "comparisons_to_B": gates,
    }


def study():
    # Reuse the original controller and its independent rule recomputation.
    sys.path.insert(0, str(ROOT / "NOX/tools/operations"))
    try:
        import meta_campaign as campaign
    finally:
        sys.path.pop(0)

    engines = NativeEngines(campaign)
    plan = campaign.manifest(campaign.EXAMPLE, engines.versions)
    panel = json.loads((ROOT / "PERFIT-Bench/results/meta-bike-v1.json").read_text())
    if campaign._digest(plan) != LOCK or campaign._digest(panel) != plan["panel"]:
        raise ValueError("study sources differ from the frozen campaign")
    check = campaign.permission(engines, plan, None, True)
    check()
    campaign.validate(panel, engines)
    windows = []
    limits = panel["windows"]
    for start, end in zip(limits, limits[1:]):
        history = [r for r in panel["records"] if r["settled_at"] < start]
        days = [r for r in panel["records"] if start <= r["observed_at"] < end]
        if days[0]["observed_at"] != start:
            raise ValueError("expected complete first day")
        predictions = campaign.blind(engines, history, [r["context"] for r in days], None)
        arms = predictions["submissions"]
        choices = replay(history, days, arms["parent"]["choices"], arms["candidate"]["choices"])
        result = evaluate(engines, days, choices)
        result["start"] = datetime.fromtimestamp(start, timezone.utc).date().isoformat()
        windows.append(result)
        check()
    return {
        "mode": "offline", "production_authorized": False, "previously_seen": True,
        "panel": plan["panel"], "reference_campaign": LOCK,
        "study": "UCI Bike Sharing, 2012. Exploratory follow-up on the original replay days.",
        "policy": "Keep B unless there are at least five days of the same type (work or "
                  "non-work) in the previous 28 calendar days and D's hour has more hits "
                  "on those days. Use only settled, full-hour outcomes.",
        "arms": {"B": "Original search", "D": "Proposed search",
                 "fixed": "Compare B and D hours using evidence frozen at period start",
                 "rolling": "Compare B and D hours using evidence refreshed daily"},
        "encoding": "One bit per complete day in chronological order. Hits require at least "
                    "400 rentals. A switch means the selected hour differs from B.",
        "windows": windows,
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", type=Path, help="compare a saved report with a fresh replay")
    args = parser.parse_args()
    report = json.dumps(study(), indent=2) + "\n"
    if args.check:
        if report.encode() != args.check.read_bytes():
            parser.error("saved report differs from replay")
        print("Replay matches saved report. Offline only.")
    else:
        sys.stdout.write(report)
