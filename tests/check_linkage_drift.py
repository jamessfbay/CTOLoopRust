"""Exercise rejection on the actual replay without modifying the journal."""
import importlib.util
from pathlib import Path
import sys

spec = importlib.util.spec_from_file_location("checker",Path(__file__).resolve().parents[1]/"tools/verify_linkage.py")
checker = importlib.util.module_from_spec(spec)
spec.loader.exec_module(checker)


def main(directory):
    raw = (directory/"report.json").read_bytes()
    events = (directory/"events.jsonl").read_bytes()
    checker.verify(raw,events)
    rows = events.splitlines(keepends=True)
    bad = [
        (raw.replace(b'"l5_verified":false',b'"l5_verified":true'),events),
        (raw,b"".join(rows[:-1])),
        (raw,b"".join(rows[:2]+[rows[3],rows[2]]+rows[4:])),
        (raw,events.replace(b'"binary":"',b'"binary":"0',1)),
        (raw,events.replace(b'"finished"',b'"failed"')),
        (raw,events.replace(b'"wall_us":',b'"wall_us":-')),
    ]
    for i, (report,journal) in enumerate(bad):
        try:
            checker.verify(report,journal)
        except ValueError:
            continue
        raise AssertionError(f"accepted corrupted replay {i}")
    print(f"Rejected all {len(bad)} corrupted replays")


if __name__ == "__main__":
    main(Path(sys.argv[1]))
