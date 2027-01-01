"""Pair an independent stdio adjudicator with the pinned Rust worker."""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess
import sys
import time

ROOT = Path(__file__).resolve().parents[2]
REVIEW = ROOT / "NOX/tools/operations/adaptive_accept.py"
WORKER = ROOT / "LLM-KEE/target/release/kee-adaptive"


def encode(item):
    return json.dumps(item, sort_keys=True, separators=(",", ":"), allow_nan=False).encode()


def check(ok):
    if not ok:
        raise ValueError("review protocol mismatch")


def run(lock, journal, development=False):
    start = time.monotonic()
    binary = hashlib.sha256(WORKER.read_bytes()).hexdigest()
    worker_id = subprocess.check_output([WORKER, "--source-id"], env={}, timeout=10).decode().strip()
    with subprocess.Popen([sys.executable, "-I", "-B", REVIEW, *(["--development"] if development else []), "--lock", lock, "--journal", journal],
                          stdin=subprocess.PIPE, stdout=subprocess.PIPE, env={}) as proc:
        try:
            def read():
                raw = proc.stdout.readline(12000001)
                check(0 < len(raw) <= 12000000 and raw.endswith(b"\n"))
                return json.loads(raw)

            bindings = []
            for year in ((2023, 2024, 2025) if development else (2016, 2017, 2018)):
                task = read()
                check(task["worker"] == worker_id and task["year"] == year)
                req = task["request"]
                check(set(req) == {"train", "queries", "parent", "rejected"}
                      and all(type(x) is list and len(x) == 12 and all(type(i) is str for i in x)
                              for x in req["queries"]))
                reply = json.loads(subprocess.check_output([WORKER], input=encode(req), env={}, timeout=60))
                frame = encode(dict(challenge=task["challenge"], reply=reply))
                proc.stdin.write(frame+b"\n")
                proc.stdin.flush()
                bindings.append(hashlib.sha256(frame).hexdigest())
            result = read()
            check(proc.wait(timeout=20) == 0 and result["lock"] == lock and result["plan"]["development"] is development
                  and result["production_authorized"] is False and result["l5_verified"] is False
                  and hashlib.sha256(encode(result["plan"])).hexdigest() == lock
                  and binary == hashlib.sha256(WORKER.read_bytes()).hexdigest())
            prev = lock
            for blind, record in zip(bindings, result["rounds"], strict=True):
                check(record["previous"] == prev and record["blind"] == blind)
                prev = hashlib.sha256(encode({k:v for k,v in record.items() if k!="receipt"})).hexdigest()
                check(record["receipt"] == prev)
            print(f"Three adjudicated windows in {time.monotonic()-start:.2f}s", file=sys.stderr)
            return result
        finally:
            if proc.poll() is None:
                proc.kill()


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--development", action="store_true")
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--check", type=Path)
    mode.add_argument("--lock")
    parser.add_argument("--journal", required=True, type=Path)
    parser.add_argument("--output", type=Path)
    args = parser.parse_args()
    if bool(args.output) != bool(args.lock):
        parser.error("--lock requires a new --output, --check cannot write a report")
    if args.check:
        saved = args.check.read_bytes()
        result = run(json.loads(saved)["lock"], args.journal, args.development)
        check(saved == encode(result) + b"\n")
        print("Exact historical replay verified")
    else:
        if args.output.exists():
            parser.error("output already exists")
        result = run(args.lock, args.journal, args.development)
        with args.output.open("xb") as out:
            out.write(encode(result)+b"\n")
        print("Three-round gate:", result["three_round_gate"])
