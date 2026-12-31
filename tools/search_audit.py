"""Recompute a bounded contextual search without importing the proposing learner."""
from collections import defaultdict


def _predict(rows, contexts, rule):
    fields, horizon, smoothing = rule
    if (type(horizon) is not int or horizon not in (0, 28, 84)
            or type(smoothing) is not int or smoothing not in (0, 3, 6)
            or len(fields) > 2 or len(set(fields)) != len(fields)
            or not set(fields).issubset(rows[0]["context"])):
        raise ValueError("unknown rule")
    subset = rows[-horizon:] if horizon else rows
    overall = [sum(col) for col in zip(*(r["rewards"] for r in subset), strict=True)]
    grouped = defaultdict(list)
    for r in subset:
        grouped[tuple(r["context"][f] for f in fields)].append(r["rewards"])
    result = []
    for context in contexts:
        group = grouped.get(tuple(context[f] for f in fields))
        if group:
            values = [sum(col) * len(subset) + smoothing * overall[j]
                      for j, col in enumerate(zip(*group, strict=True))]
        else:
            values = overall
        result.append(values.index(max(values)))
    return result


def verify(history, contexts, program, submission):
    if len(history) < 168 or not contexts or len(program) != 6:
        return False
    if len({(tuple(sorted(f)), h, s) for f, h, s in program}) != 6:
        return False
    validation = history[-28:]
    scores = []
    for rule in program:
        chosen = _predict(history[:-28], [x["context"] for x in validation], rule)
        scores.append(sum(row["rewards"][i] for row, i in zip(validation, chosen, strict=True)))
    winner = program[scores.index(max(scores))]
    return (set(submission) == {"rule", "scores", "choices"}
            and all(type(n) is int for n in submission["scores"] + submission["choices"])
            and submission["scores"] == scores and submission["rule"] == winner
            and submission["choices"] == _predict(history, contexts, winner))
