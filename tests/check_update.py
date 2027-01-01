"""Verify a local update replay. These commitments are not external attestation."""
from hashlib import sha256
import json
from pathlib import Path
import sys


def check(ok):
    if not ok:
        raise ValueError("update replay drift")


def verify(path):
    root = Path(__file__).resolve().parents[2]
    lines = (path/"events.jsonl").read_bytes().splitlines(keepends=True)
    check(sha256(b"".join(lines[:1]+lines[2:])).hexdigest() ==
          "efe72b7ac4fbcafb0c86a66f22da5983fd9450a8bedd82fadc7ae1fd5444c200")
    binaries = [root/"CTOLoopRust/engines/kee-search/target/release/kee-update",
                root/"LLM-KEE/target/release/kee-synthesize", root/"LLM-KEE/target/release/kee-portfolio"]
    check(json.loads(lines[1]) == ["workers", [sha256(f.read_bytes()).hexdigest() for f in binaries]])
    raw = (path/"report.json").read_bytes()
    check(raw.endswith(b"\n") and json.loads(lines[-1]) == ["report", sha256(raw[:-1]).hexdigest()])
    data = json.loads(raw)
    for name, digest in data["plan"]["versions"].items():
        check(sha256((root/name).read_bytes()).hexdigest() == digest)
    check(data["decision"] == "hold" and data["accepted_generations"] == 0
          and not data["production_authorized"] and not data["l5_verified"])
    check(len(data["cross"]) == len(data["paths"]) == 6)
    check(data["baseline"]["n"] == 23096 and data["baseline"]["slots"] == 2176)
    for name, path in data["paths"].items():
        check(path["trace"][:2] == data["cross"][name]["trace"])
        check(len(path["trace"]) == 3 and all(len(step["trials"]) == 3 for step in path["trace"]))
    check(data["costs"] == dict(uncached=216, cached=132, proposals=45, searches=15))
    print("Rust source-loss evaluations", data["costs"])
    print("Development chains with three gains (raw, guarded)", data["three_gains"], data["guarded_gains"])
    print("Independent generations", data["accepted_generations"], data["decision"])


if __name__ == "__main__":
    verify(Path(sys.argv[1]))
