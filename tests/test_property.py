from copy import deepcopy
import hashlib
import importlib.util
import json
from pathlib import Path
import sys
import unittest

spec = importlib.util.spec_from_file_location("verify",Path(__file__).resolve().parents[1]/"tools/verify_property.py")
verify = importlib.util.module_from_spec(spec)
spec.loader.exec_module(verify)
x = verify.experiment
e = x.e


class PublicArchiveTests(unittest.TestCase):
    def test_wrong_bucket_duplicate_line_conflicting_row(self):
        m = e.data.FIRST
        d = e.data.start(m).toordinal()
        r = e.data.Booking(1,"a"*64,d,d+1,(0,)*9,1)
        self.assertEqual(len(x.cohorts.distinct({m:[r,r._replace(line=2)]})[m]),1)
        for groups in ({m-3:[r]}, {m:[r,r]}, {m:[r,r._replace(line=2,label=0)]}):
            with self.assertRaises(ValueError):
                x.cohorts.distinct(groups)

    def test_fractional_quota_and_invalid_days(self):
        def score(day):
            return x.capacity.evaluate([day]*10,[0]*5+[1]*5,[1]+[0]*9,[0.5]*10,[1.]+[0.]*9,x.alloc.weights)
        self.assertEqual(score(1)["City"]["hits"],0.5)
        self.assertEqual(score(1)["Resort"]["slots"],0.5)
        for day in (0,False,1.5):
            with self.assertRaises(ValueError):
                score(day)
        with self.assertRaises(ValueError):
            x.capacity.evaluate([1,1],[0,1],[1,0],[0.,0.],[0.,0.],x.alloc.weights)

    def test_reject_missing_controls(self):
        checker = x.module("CTOLoopRust/tools/booking_verify.py")
        for raw in (b"",b'["predicted",{}]\n["frozen",{}]\n',b'{}\n'*36):
            with self.assertRaises(ValueError):
                checker.verify_controls(raw)

    def test_reward_reconstruction(self):
        rows = [e.data.Booking(i,"a"*64,1,1,(i%2,)*9,i%2) for i in range(10)]
        scores = [0.5]*10
        out = dict(scores=[([0.5]*6,[0.5]*3,0.5)]*10,property=[[0.5,0.5]]*10)
        arms, reward = x.evaluate(rows,out,24192)
        for key in ("property","precision"):
            item, feedback = deepcopy(arms["baseline"]),deepcopy(reward)
            if key=="property":
                feedback["property"][0]["experts"][0] += 0.01
            else:
                item["shared"]["precision"] += 0.01
            with self.assertRaises(ValueError):
                x.review.audit(rows,[scores]*12,[item]*12,feedback)

    def test_no_skipped_feedback(self):
        with self.assertRaisesRegex(ValueError,"feedback gap"):
            x.review.verify_scores([],[],e.data.FIRST,{},e.review)


def verify_run(work):
    verify.verify(work)
    report = e.receipt.verify((work/"report.json").read_bytes(),verify.PIN)
    raw = (work/"journal.jsonl").read_bytes()
    lines = raw.splitlines(keepends=True)
    tampered = json.loads(lines[2])
    tampered["cpu_us"] = 1
    for data,expected in ((lines[1:],None),(lines[::-1],None),(lines+lines[:1],None),
                          (lines[:2]+[e.encode(tampered)+b"\n"]+lines[3:],hashlib.sha256(raw).hexdigest())):
        try:
            verify.journal.verify(report,b"".join(data),e.receipt._unique,expected)
        except ValueError:
            continue
        raise AssertionError("tampered evidence accepted")
    panel = report["raw"]
    plan = dict(panel["plan"],months={int(k):v for k,v in panel["plan"]["months"].items()})
    m = e.data.FIRST

    def select(rows, manifest):
        return x.history.select(rows,m,e.data.start(m).toordinal(),manifest,e.pin,e.lineage.authorize)

    records = panel["records"][:8]
    assert len(select(records,plan)[0])==5
    for rows,manifest in ((records[1:],plan),(records,dict(plan,purpose="review")),
                          (records,dict(plan,recipient="elsewhere"))):
        try:
            select(rows,manifest)
        except ValueError:
            continue
        raise AssertionError("invalid feedback accepted")
    records[0]["settled"] = e.data.start(m).toordinal()
    try:
        select(records,plan)
    except ValueError:
        return
    raise AssertionError("immature feedback accepted")


if __name__=="__main__":
    verify_run(Path(sys.argv[1]))
    print("Journal, scope and feedback rejection checks passed.")
