"""Change seed geometry using only two settled diagnoses. Exploratory transfer test."""
from pathlib import Path
import runpy

here = Path(__file__).resolve()
m = runpy.run_path(str(here.with_name("prefix_transfer.py")))
t, audit, read, check, p, digest = (m[k] for k in ("t","audit","read","check","p","digest"))
arms = ("fixed",)


def spread(parent,losses):
    # One independently editable stage per seed. Damp the rate when either
    # diagnostic reports a regression. Otherwise try a larger update.
    check(parent==[[0,1,2]]*6 and len(losses)==2 and all(len(z)==6 for z in losses))
    programs = []
    for i in range(6):
        row = [v.copy() for v in parent]
        row[i][2] = 1 if any(min(fold[i])<0 for fold in losses) else 3
        programs.append(row)
    return programs


if __name__ == "__main__":
    raise SystemExit("Retired experiment. Use tools/hotel_compare.py for offline hotel evaluation.")
