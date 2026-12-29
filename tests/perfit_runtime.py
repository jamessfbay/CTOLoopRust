"""Exercise the native PERFITRSI worker against CTOLoop's host on isolated databases."""

import json
import os
from pathlib import Path
import secrets
import shutil
import signal
import sqlite3
import subprocess
import sys
import tempfile
import time


def command(argv, payload=None, env=None, ok=True):
    result = subprocess.run(
        argv, input=None if payload is None else json.dumps(payload),
        capture_output=True, text=True, env=env, timeout=70,
    )
    if not ok:
        assert result.returncode, result.stdout
        return
    assert not result.returncode, result.stderr
    return json.loads(result.stdout)


def observations(state, phase, candidate_runs=None):
    data = []
    for i in range(40):
        key = f"{state['round']}-{phase}-{i}"
        def arm(version, evidence, accepted):
            return dict(strategy_version=version, evidence_id=evidence, accepted=accepted,
                        source_record_id=evidence + "-source",
                        cost=1, contract_passed=True, policy_violations=0,
                        elapsed_ms=100, repair_attempts=1)
        candidate_id = (f"ctoloop-run-{candidate_runs[i]}" if candidate_runs else key + "-new")
        data.append(dict(case_id=f"issue-{i + 1}", snapshot_id=state["snapshot"],
                         execution_id=key, baseline=arm(state["baseline"], key + "-old", i < 32),
                         candidate=arm(state["candidate"]["version"], candidate_id, True)))
    return data


def signer(root, name):
    openssl = shutil.which("openssl")
    assert openssl, "Ed25519-capable OpenSSL is required"
    key = root / f"{name}.pem"
    subprocess.run([openssl, "genpkey", "-algorithm", "Ed25519", "-out", key],
                   check=True, capture_output=True)
    der = subprocess.check_output([openssl, "pkey", "-in", key, "-pubout", "-outform", "DER"])
    assert der[:-32].hex() == "302a300506032b6570032100", "unexpected Ed25519 public key"
    script = root / name
    script.write_text(f"""#!{sys.executable}
import json, subprocess, sys, tempfile
message = json.load(sys.stdin)["message"].encode()
with tempfile.NamedTemporaryFile() as data:
    data.write(message)
    data.flush()
    print(subprocess.check_output([{openssl!r}, "pkeyutl", "-sign", "-rawin",
        "-inkey", {str(key)!r}, "-in", data.name]).hex())
""")
    script.chmod(0o755)
    return str(script), der[-32:].hex()


def lifecycle(ctoloop, engine, root):
    config = root / "config.toml"
    (root / "repo").mkdir()
    gh = root / "gh"
    gh.write_text("""#!/usr/bin/env bash
set -eu
[[ -z "${CTOLOOP_RSI_HOST_TOKEN+x}" && -z "${CTOLOOP_READY_FILE+x}" ]]
touch gh-polled
echo '[]'
""")
    gh.chmod(0o755)
    config.write_text("""
[workflow]
enabled = true
max_iterations = 3
[workflow.oracle]
enabled = true
[[repositories]]
repository = "example/repair"
path = "repo"
worktree_root = "work"
[repositories.rsi]
tenant = "example"
project = "repair"
[[repositories.validation]]
name = "tests"
argv = ["true"]
""")
    runtime_db = root / "perfit.sqlite3"
    source_signer, source_key = signer(root, "capture-signer")
    receipt_signer, receipt_key = signer(root, "receipt-signer")
    signing = dict(source_key=source_key, receipt_key=receipt_key,
                   source_signer=source_signer, receipt_signer=receipt_signer)
    with config.open("a") as stream:
        stream.write("\n[repositories.rsi.signing]\n")
        for key, value in signing.items():
            stream.write(f"{key} = {json.dumps(value)}\n")
    owner, host, reviewer = (secrets.token_hex(24) for _ in range(3))
    scope = dict(tenant="example", project="repair", profile="ctoloop-repair/v1")
    cto = [ctoloop, "--config", str(config), "rsi"]

    def runtime(op, credential=host, ok=True, **fields):
        env = dict(os.environ, RSI_TOKEN=credential)
        if op == "init":
            env.update(RSI_HOST_TOKEN=host, RSI_REVIEW_TOKEN=reviewer)
        return command([engine, "runtime", str(runtime_db)], dict(scope, op=op, **fields), env, ok)

    def advance():
        return command(cto + ["advance", "--engine", engine, "--database", str(runtime_db)],
                       env=dict(os.environ, RSI_TOKEN=host))

    def panel(state, kind, pairs):
        payload = dict(snapshot=state["snapshot"], kind=kind, pairs=pairs)
        if kind in ("replay", "shadow"):
            payload["usage"] = dict(cases=len(pairs), tokens=20, micros=100)
        result = command(cto + ["stage-panel"], payload)
        assert result["cases"] == len(pairs)

    rules = [dict(on=["failure", "regression"], patch=dict(max_iterations=count,
                  replan_after_stalls=count-1), goal="Improve repair acceptance",
                  falsifier="Repaired issues or protected metrics regress") for count in (2, 4)]
    runtime("init", owner, owner="test-owner", reviewer_id="tester",
            baseline="baseline", simulated=False, rules=rules, budget=8,
            max_stalled=3, canary_percent=25, window_seconds=5,
            trust=dict(source_key=source_key, receipt_key=receipt_key),
            limits=dict(patch_keys=["max_iterations", "replan_after_stalls"], quota={
                "per_job": dict(cases=50,tokens=100,micros=500),
                "total": dict(cases=300,tokens=1000,micros=10000),
            }))
    bind = command(cto + ["init", "--baseline", "baseline", "--epoch", "test-install"])
    runtime("bind", **{k: bind[k] for k in ("active", "epoch", "canary", "simulated")})
    runtime("signal", signal=dict(event_id="start", evidence_id="test-feedback",
                                  case_id="issue-1", kind="failure", version="baseline"))

    # Bind with the former settings, then switch that same registration to
    # managed startup. A stub ensures watch never contacts GitHub.
    old_config = config.read_text()
    config.write_text(
        f"[github]\ngh_executable = {json.dumps(str(gh))}\n" + old_config
        + f"\n[repositories.rsi.worker]\nengine = {json.dumps(engine)}\n"
        + 'database = "perfit.sqlite3"\ninterval_seconds = 1\n'
    )
    shutil.copy(Path(__file__).resolve().parent.parent / "start.sh", root / "start.sh")
    env = dict(os.environ, CTOLOOP_BIN=ctoloop)
    for key in ("CTOLOOP_CONFIG", "CTOLOOP_RSI_HOST_TOKEN", "CTOLOOP_LOG_FILE",
                "CTOLOOP_PID_FILE", "CTOLOOP_START_TIMEOUT", "CTOLOOP_STOP_TIMEOUT"):
        env.pop(key, None)
    start = ["bash", str(root / "start.sh")]

    def launch(settings):
        return subprocess.run(start, cwd=root, env=settings, capture_output=True,
                              text=True, timeout=30)

    missing = launch(env)
    assert missing.returncode and "set CTOLOOP_RSI_HOST_TOKEN" in missing.stderr, missing
    wrong_role = launch(dict(env, CTOLOOP_RSI_HOST_TOKEN=owner))
    assert wrong_role.returncode and "requires the host credential" in wrong_role.stderr, wrong_role
    managed_env = dict(env, CTOLOOP_RSI_HOST_TOKEN=host)
    try:
        started = launch(managed_env)
        assert started.returncode == 0 and "Started CTOLoopRust" in started.stdout, started
        deadline = time.monotonic() + 15
        while time.monotonic() < deadline:
            phase = runtime("status")["state"]["phase"]
            if phase == "replay" and (root / "repo/gh-polled").exists():
                break
            time.sleep(0.1)
        else:
            raise AssertionError("managed startup did not advance PERFITRSI and poll Issues")
    finally:
        pidfile = root / "state/ctoloop.pid"
        if pidfile.exists():
            try:
                os.kill(int(pidfile.read_text()), signal.SIGTERM)
            except ProcessLookupError:
                pass

    for index in range(2):
        if index:
            assert advance()["phase"] == "replay"
        state = runtime("status")["state"]
        snapshot = state["snapshot"]
        if index == 0:
            result = advance()
            assert result["phase"] == "awaiting_panel", result
            assert runtime("status")["state"]["spent"] == 0
        panel(state, "replay", observations(state, "replay"))
        assert advance()["phase"] == "shadow"
        panel(state, "shadow", observations(state, "shadow"))
        assert advance()["phase"] == "approval"
        approval = runtime("status")["state"]["approval"]["binding"]
        runtime("approve", reviewer, ok=False, reviewer="tester", binding="stale")
        runtime("approve", reviewer, reviewer="tester", binding=approval)
        assert advance()["phase"] == "observe"
        state = runtime("status")["state"]
        assert state["snapshot"] == snapshot
        version = state["candidate"]["version"]
        assert command(cto + ["status"])["canary"] == version

        if index == 0:
            # A missing or incomplete online panel cannot support promotion.
            panel(state, "observed", [])
        else:
            # Test-only run receipts. The fixture database never contacts GitHub or Codex.
            with sqlite3.connect(root / "state/runs.sqlite3") as db:
                run_ids = []
                started = state["due"] - state["window_seconds"]
                for issue in range(1, 41):
                    run = db.execute(
                        "INSERT INTO runs(repository,issue_number,status,created_at,updated_at)"
                        " VALUES('example/repair',?,'pr-open',datetime(?,'unixepoch'),datetime(?,'unixepoch'))",
                        (issue, started, started)).lastrowid
                    run_ids.append(run)
                    db.execute("INSERT INTO rsi_routes VALUES(?,?,?,?,?,?,?)",
                               (run, "example/repair", issue, version, state["round"],
                                started, json.dumps(state["candidate"]["patch"])))
                    db.execute(
                        "INSERT INTO run_decisions(run_id,phase,decision,reason,evidence,result,created_at)"
                        " VALUES(?,'delivery','test PR','','','pr-open',datetime(?,'unixepoch'))",
                        (run, started))
            pairs = observations(state, "observed", run_ids)
            look = command(cto + ["monitor"],
                           dict(look_id="canary-look", snapshot=state["snapshot"], pairs=pairs[:20]),
                           env=managed_env)
            assert look["state"]["monitor"]["count"] == 20, look["state"]["monitor"]
            panel(state, "observed", pairs)
        time.sleep(max(0, state["due"] - time.time() + 0.1))
        assert advance()["phase"] == ("rollback" if index == 0 else "promote")
        assert advance()["phase"] == "idle"
        expected = "baseline" if index == 0 else version
        assert runtime("status")["state"]["baseline"] == expected
        host_state = command(cto + ["status"])
        assert host_state["active"] == expected and host_state["canary_percent"] == 0

    events = runtime("audit")["events"]
    assert any(entry["op"] == "monitor" and entry["provenance"] for entry in events), events


def upgrade_unsigned(ctoloop, engine, old, root):
    config = root / "config.toml"
    config.write_text("""
[workflow]
enabled = true
max_iterations = 3
[workflow.oracle]
enabled = true
[[repositories]]
repository = "example/repair"
path = "repo"
[repositories.rsi]
tenant = "example"
project = "repair"
[[repositories.validation]]
name = "tests"
argv = ["true"]
""")
    runtime_db = root / "legacy.sqlite3"
    owner, host, reviewer = (secrets.token_hex(24) for _ in range(3))
    scope = dict(tenant="example", project="repair", profile="ctoloop-repair/v1")
    cto = [ctoloop, "--config", str(config), "rsi"]
    host_env = dict(os.environ, RSI_TOKEN=host)
    rules = [dict(on=["failure"], patch=dict(max_iterations=2, replan_after_stalls=1),
                  goal="Improve repair acceptance", falsifier="Repairs regress")]
    command([old, "runtime", str(runtime_db)],
            dict(scope, op="init", owner="test-owner", baseline="baseline", simulated=False,
                 budget=8, max_stalled=3, canary_percent=25, window_seconds=5, rules=rules),
            dict(os.environ, RSI_TOKEN=owner, RSI_HOST_TOKEN=host, RSI_REVIEW_TOKEN=reviewer))
    bind = command(cto + ["init", "--baseline", "baseline", "--epoch", "old-install"])
    command([old, "runtime", str(runtime_db)], bind, host_env)
    command([old, "runtime", str(runtime_db)],
            dict(scope, op="signal", signal=dict(event_id="old-event", evidence_id="old-evidence",
                 case_id="issue-1", version="baseline", kind="failure")), host_env)
    job = command([old, "runtime", str(runtime_db)], dict(scope, op="tick"), host_env)["dispatch"]
    assert job["candidate"]["patch"] == {"max_iterations": 2, "replan_after_stalls": 1}
    receipt = command(cto + ["dispatch"], job)
    # The host committed the freeze, but the old worker exited before acknowledging it.
    runtime_db.chmod(0o600)
    result = command(cto + ["advance", "--engine", engine, "--database", str(runtime_db)], env=host_env)
    assert result["phase"] == "replay", result
    state = command([engine, "runtime", str(runtime_db)], dict(scope, op="status"), host_env)["state"]
    assert state["snapshot"] == receipt["snapshot"] and state.get("trust") is None
    with sqlite3.connect(runtime_db) as db:
        assert db.execute("PRAGMA user_version").fetchone() == (1,)


if __name__ == "__main__":
    binary, native, *older = (str(Path(arg).resolve()) for arg in sys.argv[1:])
    with tempfile.TemporaryDirectory() as directory:
        lifecycle(binary, native, Path(directory))
    if older:
        with tempfile.TemporaryDirectory() as directory:
            upgrade_unsigned(binary, native, older[0], Path(directory))
        print("PERFITRSI 0.11 unsigned scope and pending receipt migrated to 0.13.")
    print("Signed native PERFITRSI lifecycle verified through monitoring, rollback and promotion.")
