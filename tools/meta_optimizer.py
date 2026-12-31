"""Bounded search over *how* to generate a six-rule KEE search program.

The worker receives settled examples only. No outer evaluation rows, case
IDs, grants, scores, or journal path are part of its input.
"""
from functools import cache
from importlib.util import module_from_spec, spec_from_file_location
import json
from pathlib import Path
import sys


BASE = tuple(range(6))
FOLDS = (84, 56, 28)
MIN_ROWS = 168 + max(FOLDS)


def neighbors(parent, rejected):
    """One edit to an inherited schedule. Slots 6..11 generate adaptive rules."""
    if (len(parent) != 6 or len(set(parent)) != 6
            or any(type(i) is not int or not 0 <= i < 12 for i in parent)):
        raise ValueError("invalid optimizer")
    return [child for slot in BASE for gene in range(12) if gene not in parent
            if (child := parent[:slot] + (gene,) + parent[slot+1:]) not in rejected]


def compile_rules(kee, lesson, schedule):
    pool = lesson["parent"] + lesson["candidate"]
    # Different operators may generate identical rules. Use KEE's deterministic
    # repair grammar, just as in the original bounded proposal path.
    return kee.revise([pool[i] for i in schedule], ())


def batch_search(kee, train, queries, programs):
    """Share identical rule evaluations ONLY inside one immutable split."""
    @cache
    def score(rule):
        return kee._score(train, rule)

    @cache
    def predict(rule):
        return kee.predict(train, queries, rule)

    results = []
    for program in programs:
        scores = [score(rule) for rule in program]
        rule = program[scores.index(max(scores))]
        results.append(dict(rule=rule, scores=scores, choices=predict(rule)))
    return results


def propose(kee, history, parent, rejected, *, cached=True):
    if len(history) < MIN_ROWS:
        raise ValueError("insufficient history for three nested folds")
    schedules = [parent, *neighbors(parent, rejected)]
    if len(schedules) == 1:
        raise ValueError("no remaining optimizer")
    totals = [0] * len(schedules)
    for offset in FOLDS:
        train = history[:-offset]
        valid = history[-offset:][:28]
        queries = [dict(context=row["context"]) for row in valid]
        lesson = kee.propose(train)
        programs = [compile_rules(kee, lesson, s) for s in schedules]
        if cached:
            predictions = batch_search(kee, train, queries, programs)
        else:
            predictions = [kee.search(train, queries, p) for p in programs]
        for i, result in enumerate(predictions):
            totals[i] += sum(row["rewards"][choice] for row, choice in
                             zip(valid, result["choices"], strict=True))
    # On ties take the first edit in the fixed enumeration, never look at
    # outer outcomes. Lack of an inner improvement blocks inheritance.
    best = max(range(1, len(schedules)), key=totals.__getitem__)
    return dict(schedule=schedules[best], parent_score=totals[0],
                score=totals[best], proposals=len(schedules)-1,
                validation_cases=84, production_authorized=False)


if __name__ == "__main__":
    source = Path(__file__).resolve().parents[2] / "LLM-KEE/tools/search_lesson.py"
    spec = spec_from_file_location("search_lesson", source)
    learner = module_from_spec(spec)
    spec.loader.exec_module(learner)
    request = json.load(sys.stdin)
    print(json.dumps(propose(learner, request["history"], tuple(request["parent"]),
                             {tuple(s) for s in request["rejected"]})))
