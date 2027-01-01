import importlib.util
import itertools
from pathlib import Path
import unittest


def load(name, path):
    spec = importlib.util.spec_from_file_location(name,path)
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


trial = load("trial",Path(__file__).resolve().parents[1]/"tools/linkage_trial.py")
source = trial.source
review = trial.review


def record(day, key, form="D", target=""):
    return dict(dict.fromkeys(source.FIELDS,"value"), filing_date=day, accession_number=key,
                form_type=form, previous_accession_number=target, cik="001")


class ArchiveTests(unittest.TestCase):
    def test_same_day_excluded_and_first_case_only(self):
        rows = [record("2014-01-01","a"),record("2014-01-02","b"),
                record("2015-01-01","c"),record("2015-01-01","d","D/A","c"),
                record("2015-01-02","e","D/A","b")]
        case, = source.build(rows)
        self.assertEqual(case.choices, tuple(map(source.fingerprint,["b","a"])))
        self.assertEqual(trial.label(case), -1)
        rows[3]["previous_accession_number"]="a"
        other, = source.build(rows)
        self.assertEqual(other,case._replace(target=source.fingerprint("a")))
        self.assertEqual(trial.label(other),1)

    def test_masked_query_does_not_need_reference(self):
        rows=[record("2012-01-01","a"),record("2013-01-02","b"),record("2016-01-01","c","D/A")]
        del rows[-1]["previous_accession_number"]
        case, = source.build(rows)
        self.assertIsNone(case.target)
        with self.assertRaises(ValueError):
            trial.label(case)
        with self.assertRaises(ValueError):
            source.inventory([case,case._replace(issuer="different")])

    def test_source_boundary(self):
        # No field beyond the date is needed from later years.
        self.assertEqual(list(source.build([{"filing_date":"2019-01-01"}])),[])
        for rows in ([record("2011-01-02","a"),record("2011-01-01","b")],
                     [record("2011-01-02","a"),record("2011-01-03","a")]):
            with self.assertRaises(ValueError):
                list(source.build(rows))

    def test_time_features(self):
        for days,expected in [(274,0),(275,16384),(335,24576),(395,24576),(396,16384),(455,16384),(456,0)]:
            self.assertEqual(source.features([""],[""],days,False),expected)
        with self.assertRaises(ValueError):
            source.features([""],[""],0,True)


class GateTests(unittest.TestCase):
    def setUp(self):
        self.groups = [str(i%10) for i in range(100)]
        self.controls = {name:[0]*100 for name in ("parent","sale_date","latest")}

    def compare(self, proposed, answers=None):
        return trial.bounds.compare(trial.gate,self.groups,[2]*100,self.controls,proposed,answers)

    def test_possible_is_not_evidence(self):
        candidate = [1]*10+[0]*90
        ceiling = self.compare(candidate)
        self.assertEqual(ceiling["decision"],"eligible_to_score")
        self.assertFalse(ceiling["scored"])
        self.assertFalse(ceiling["production_authorized"])
        self.assertEqual(ceiling["comparisons"]["parent"],
                         dict(max_wins=10,max_winning_groups=10,blockers=[]))
        actual = self.compare(candidate,[0]+candidate[1:])
        self.assertEqual(actual["decision"],"hold")
        self.assertIn("losses",actual["comparisons"]["parent"]["blockers"])

    def test_all_controls_and_group_support(self):
        candidate = [1]*12+[0]*88
        self.controls["parent"] = candidate
        self.assertEqual(self.compare(candidate)["decision"],"hold")
        self.controls["parent"] = [0]*100
        report = self.compare([int(i%10<6) for i in range(100)])
        self.assertIn("campaign_significance",report["comparisons"]["parent"]["blockers"])

    def test_bad_predictions(self):
        for choice in (False,2,-1,None):
            with self.assertRaises(ValueError):
                self.compare([choice]*100)
        with self.assertRaises(ValueError):
            self.compare([0]*99)

    def test_oracle_bound_exhaustive(self):
        for xs in itertools.product(range(8),repeat=3):
            possible = {0}
            for subset in range(1,8):
                possible.add(next((i for i,x in enumerate(xs) if x&subset==subset),0))
            for y in range(1,3):
                bound=trial.bounds.capacity([xs],["a"],[0],[y])
                self.assertEqual(bound["possible_corrections"],int(y in possible))
        bound = trial.bounds.capacity([[14,13,11,7,15]],["a"],[0],[4])
        self.assertEqual(bound["blocked"]["too_wide"],1)

    def test_search_tampering(self):
        train=[dict(year=y,options=[0,2],label=1,case=str(y)) for y in range(2011,2015)]
        ref=review.Reference(train)
        result=ref.search([review.ROOT])
        result["trials"][0][1]+=1
        with self.assertRaisesRegex(ValueError,"search drift"):
            review.verify(dict(train=train,parent=[review.ROOT]),dict(search=result),ref,trial.encode)

    def test_training_boundary(self):
        runner = load("runner",trial.RUNNER)
        for year in (2010,2015,2014.0):
            with self.assertRaisesRegex(ValueError,"fit scope"):
                runner.run(dict(train=[dict(year=year,case="a",options=[0,1],label=1)],
                                queries=[[0,1]],parent=[review.ROOT],seeds=[7]))
        with self.assertRaisesRegex(ValueError,"invalid veto"):
            runner.run(dict(train=[],queries=[],parent=[],seeds=[],lossless=1))

    def test_runner_rejects_extra_labels(self):
        runner=load("runner",trial.RUNNER)
        with self.assertRaises(ValueError):
            runner.run(dict(train=[],queries=[{"options":[1,3],"label":1}],parent=[],seeds=[]))


if __name__=="__main__":
    unittest.main()
