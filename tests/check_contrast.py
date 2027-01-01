"""Exercise the historical Rust study and independent reference."""
from hashlib import sha256
import importlib.util
import json
from pathlib import Path
import sys
import unittest

spec = importlib.util.spec_from_file_location("contrast",Path(__file__).resolve().parents[1]/"tools/contrast_trial.py")
contrast = importlib.util.module_from_spec(spec)
spec.loader.exec_module(contrast)
# Exact v2 source and event pins. The two additional pins below were
# computed on the unoptimized v1 report before changing any implementation.
report_id = "7a200ac68c2b9cd9fa7996e2528586e52a47027cd033610d3e2ad8726b7c944c"
events_id = "d05804e13d7e6b07a6d719c75cfea75136089c9e1c5e9f177a76a6fb4114ead5"
original_data = "34be908c24ca7cfbe6a5818654eeb0d150a690bab0065c900b16946fa174dc47"
original_fits = "9a0cffef7be1df8133fb25b9e5360376942f9ac917f7df15d0738cb0de4d5b9a"


def check(report,journal):
    lines = journal.splitlines(keepends=True)
    binary = sha256(contrast.binary.read_bytes()).hexdigest()
    if (len(lines)!=40 or lines[1]!=contrast.encode(["binary",binary])+b"\n"
        or sha256(b"".join(lines[:1]+lines[2:])).hexdigest()!=events_id
        or not report.endswith(b"\n") or sha256(report[:-1]).hexdigest()!=report_id):
        raise ValueError("replay drift")
    parsed = json.loads(report)
    del parsed["plan"]["versions"]
    if (contrast.pin(parsed)!=original_data
        or sha256(b"".join(lines[2:-1])).hexdigest()!=original_fits):
        raise ValueError("v1 decision drift")


class Tests(unittest.TestCase):
    def test_replay(self):
        data = (folder/"report.json").read_bytes()
        events = (folder/"events.jsonl").read_bytes()
        check(data,events)
        for raw,rows in [(data[:-1],events),(data,events.replace(b'"reproduced"',b'"skip"',1)),
                         (data,events.replace(b'"binary"',b'"other"',1)),(data+b"\n",events)]:
            with self.assertRaises(ValueError):
                check(raw,rows)

    def test_values(self):
        empty = [""]*10
        self.assertEqual(contrast.features.extra(empty,empty),0)
        a = ["40","1"]+empty[2:]
        b = ["30","1"]+empty[2:]
        self.assertEqual(contrast.features.extra(a,b)>>15,2+1024+2048)
        self.assertEqual(contrast.features.extra(b,a)>>15,2+2048)
        self.assertEqual(contrast.features.extra(["0"]*6+empty[6:],["0"]*6+empty[6:]),0)

    def test_ambiguous_candidates(self):
        review = contrast.review
        self.assertEqual(review.choose(review.changes([4,2,2]),0,{(2,4)}),0)
        self.assertEqual(review.choose(review.changes([4,2]),0,{(2,4)}),1)
        self.assertEqual(review.choose(review.changes([2,4]),0,{(2,4)}),0)

    def test_weighted_folds(self):
        from random import Random
        random = Random(42)
        train = []
        for year in range(2011,2015):
            for _ in range(75):
                xs = [random.randrange(128) for _ in range(random.randrange(2,7))]
                train.append(dict(year=year,options=xs,label=random.randrange(-1,len(xs))))
            train.extend([dict(year=year,options=[0,4,4],label=1)]*11)
            train.extend([dict(year=year,options=[0,4],label=int(year<2014))]*17)
        masks = [1,3,5,7,63,127]
        def project(mask):
            return [dict(r,options=[x&mask for x in r["options"]]) for r in train]
        review = contrast.review
        self.assertEqual(review.grouped(train,masks),review.exhaustive(project,masks))
        with self.assertRaises(ValueError):
            review.grouped(train,[2])

    def test_fake_fit(self):
        train = [dict(year=y,label=1,options=[4,2]) for y in range(2011,2015)]
        with self.assertRaisesRegex(ValueError,"differ"):
            contrast.review.verify(train,[[4,2]],{"predictions":[1]},contrast.encode)


if __name__=="__main__":
    folder = Path(sys.argv.pop(1))
    unittest.main()
