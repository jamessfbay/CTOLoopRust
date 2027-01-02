"""Exact shared-prefix packing with one parent prediction per practice window."""
from itertools import combinations
from pathlib import Path
import runpy

audit = runpy.run_path(str(Path(__file__).resolve().parents[1]/"tests/check_hotel_transfer.py"))
t, check, ref, read, digest, arms, p = (audit[k] for k in ("t","check","ref","read","digest","arms","p"))


def split(programs):
    # Programs 0..n-1 include the parent exactly once. Break complement symmetry.
    n = len(programs)
    check(1<=n<=12 and all(len(z)==6 for z in programs))
    ids = tuple(range(n))
    if n<=8:
        return (ids,)
    masks, bits = [], {}
    for prog in programs:
        mask = 0
        for j in range(1,7):
            prefix = tuple(map(tuple,prog[:j]))
            mask |= 1 << bits.setdefault(prefix,len(bits))
        masks.append(mask)
    def cost(block):
        value = 0
        for k in block:
            value |= masks[k]
        return value.bit_count()
    def partitions():
        for size in range(n-8,9):
            for tail in combinations(ids[1:],size-1):
                left = (0,*tail)
                right = tuple(i for i in ids if i not in left)
                yield cost(left)+cost(right),left,right
    return min(partitions())[1:]


def fit(lane,period,programs):
    ordered = [None]*len(programs)
    for block in split(programs):
        stages = lane.fetch(period,[programs[i] for i in block])
        for j,row in zip(block,stages,strict=True):
            ordered[j] = p["t"]["grade"](lane.data[period],row[-1])
    return ordered


def gains(parent,grades):
    return [[g["hits_micro"]-parent["hits_micro"],parent["error"]-g["error"]] for g in grades]


def evaluate(lane,offer):
    lane.costs = lane.fixed_costs.copy()
    # Reuse only this lane's already scored seed parent on the same window.
    anchor = lane.cache[2,digest([lane.parent,*lane.seeds])][0][-1]
    parent_grade = p["t"]["grade"](lane.data[2],anchor)
    check(offer["context"]["parent"]==lane.parent and offer["context"]["seeds"]==lane.seeds)
    check(offer["first"]==lane.first and offer["keep"]==lane.keep)
    early = gains(parent_grade,fit(lane,2,offer["programs"]))
    late = fit(lane,3,[lane.parent,*[lane.seeds[i] for i in lane.keep],*offer["programs"]])
    replay = ref["resolve"](offer,early,gains(late[0],late[1:]),lane.costs)
    return replay,sum(z[-1] for z in lane.costs)


if __name__ == "__main__":
    raise SystemExit("Retired transfer replay. Use tools/hotel_compare.py for offline hotel evaluation.")
