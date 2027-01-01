from copy import deepcopy
from importlib.util import module_from_spec,spec_from_file_location
from pathlib import Path
import unittest

spec = spec_from_file_location("checker",Path(__file__).resolve().parents[1]/"tools/booking_verify.py")
check = module_from_spec(spec)
spec.loader.exec_module(check)
exp = check.exp
spec = spec_from_file_location("allocation",exp.ROOT/"BI/services/api/app/booking_allocation.py")
allocation = module_from_spec(spec)
spec.loader.exec_module(allocation)


class BookingTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.report = exp.receipt.verify(check.controls.FIXTURE.read_bytes(),check.controls.PIN)

    def test_entire_month_required(self):
        rows = self.report["records"][:8]
        usable,heads = exp.feedback(rows,exp.data.FIRST)
        self.assertEqual(len(usable),5)
        self.assertEqual(heads,[r["head"] for r in rows[:5]])
        # Changing inaccessible feedback must not alter the next frame.
        altered = deepcopy(rows)
        altered[-1]["reward"]["experts"][0] = 0.
        self.assertEqual(exp.feedback(altered,exp.data.FIRST),(usable,heads))
        with self.assertRaises(ValueError):
            exp.feedback(rows[1:],exp.data.FIRST)

    def test_immature_or_forged(self):
        for field,value in (("settled",exp.data.start(exp.data.FIRST).toordinal()),("head","0"*64),("parents",["old"])):
            rows = deepcopy(self.report["records"][:8])
            rows[0][field] = value
            with self.assertRaises(ValueError):
                exp.feedback(rows,exp.data.FIRST)

    def test_blind_payload(self):
        b = exp.data.Booking(1,"a"*64,1,2,(1,)*9,1)
        c = b._replace(line=2,source="b"*64,day=100,settled=102,label=0)
        self.assertEqual(exp.frame([b],[c],[],10),exp.frame([b],[c._replace(label=1,settled=110)],[],10))

    def test_cutoff_is_strict(self):
        m = exp.data.FIRST
        day = exp.data.start(m).toordinal()
        b = exp.data.Booking(1,"a"*64,day-100,day,(0,)*9,0)
        with self.assertRaisesRegex(ValueError,"immature"):
            exp.data.split({m-4:[b],m:[b._replace(day=day)]},m)

    def test_shared_capacity_ties(self):
        r = exp.queue([0.5]*20,[0,1]*10,[0,1]*10,[1]*11+[2]*9)
        self.assertEqual(r["slots"],1)
        self.assertAlmostEqual(r["hits"],5/11)
        self.assertAlmostEqual(r["by_hotel"]["City"]["slots"],6/11)
        with self.assertRaises(ValueError):
            exp.queue([float("nan")]*10,[1]*10,[1]*10,[1]*10)

    def test_fixed_allocation(self):
        fixed = allocation.fixed_hotel_slots([1]*10,[0]*5+[1]*5,[1]+[0]*9,[0.5]*10,[1.]+[0.]*9)
        self.assertEqual(fixed["City"],dict(slots=0.5,hits=0.5))
        self.assertEqual(fixed["Resort"],dict(slots=0.5,hits=0.))

    def test_inconsistent_report(self):
        rows = deepcopy(self.report["records"][8:])
        rows[0]["daily"]["adaptive"]["slots"]+=1
        with self.assertRaises(ValueError):
            exp.summary.summarize(rows,exp.interval)

    def test_duplicate_journal(self):
        with self.assertRaisesRegex(ValueError,"journal drift"):
            check.verify_log(self.report,[dict(stage="started",body={})]*72)

    def test_reject_duplicate_key_and_nonfinite(self):
        for raw in ('{"p":0,"p":0}', '{"p":1e999}'):
            with self.assertRaises(ValueError):
                check.parse(raw)

    def test_reviewer(self):
        exp.review.audit_days([5]*10,[0.4]*10,[1,0]*5,dict(slots=1,hits=0.5))
        with self.assertRaises(ValueError):
            exp.review.audit_days([5]*10,[0.4]*10,[1,0]*5,dict(slots=1,hits=1))
        with self.assertRaises(ValueError):
            exp.review.close([0.2],[0.3])
