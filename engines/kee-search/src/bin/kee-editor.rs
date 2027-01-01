//! A bounded search over editing instructions. Each operator is a short
//! sequence of steps relative to the newest source's residual direction.
//! The first request registers the slate. Scoring requires the exact slate.
use anyhow::{Result, ensure};
use serde::Deserialize;
use serde_json::{Value, json};
use std::io;
type Rule = Vec<i32>;
type Editor = [Rule; 3];
const UNIT: i128 = 1_000_000;

#[derive(Deserialize, Clone, Copy)]
#[serde(deny_unknown_fields)]
struct Moment {
    count: i64,
    cross: i64,
    spread: i64,
}

impl Moment {
    fn check(self) -> Result<()> {
        let bound = i128::from(self.count) * 100_000_000;
        ensure!(
            (1..=200000).contains(&self.count)
                && (0..=bound).contains(&i128::from(self.spread))
                && i128::from(self.cross).pow(2) <= bound * i128::from(self.spread),
            "invalid source"
        );
        Ok(())
    }
}
type Source = (Moment, Moment);

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    sources: Vec<Source>,
    parent: Rule,
    editor: Editor,
    evolve: bool,
    registered: Option<Editor>,
}
fn valid(rule: &[i32]) -> bool {
    rule.iter().all(|x| matches!(x, 2 | -2 | 4 | -4 | 16 | -16))
}
fn check_editor(editor: &Editor) -> bool {
    editor
        .iter()
        .all(|r| (1..=2).contains(&r.len()) && valid(r))
        && (0..3).all(|i| !editor[..i].contains(&editor[i]))
}
fn weight(m: Moment, r: &[i32]) -> i128 {
    if m.spread == 0 {
        return 0;
    }
    let mut d = i128::from(m.spread);
    let mut n = i128::from(m.cross).clamp(0, d);
    for &op in r {
        let k = i128::from(op).abs();
        n = n * (k - 1) + if op > 0 { d } else { 0 };
        d *= k;
    }
    n * UNIT / d
}
fn direction((m, t): Source, r: &[i32]) -> i32 {
    if weight(m, r) * i128::from(t.spread) < UNIT * i128::from(t.cross) {
        1
    } else {
        -1
    }
}
fn loss((m, t): Source, r: &[i32]) -> i128 {
    let w = weight(m, r);
    (w * w * i128::from(t.spread) - 2 * w * UNIT * i128::from(t.cross))
        .div_euclid(i128::from(t.count) * 100000000)
}
// Modify at most two tail instructions, keeping length at most three.
// Syntactic collisions are resolved without evaluating any extra candidate.
fn slate(parent: &[i32], editor: &Editor, sign: i32) -> Editor {
    let mut result: Editor = Default::default();
    for (i, op) in editor.iter().enumerate() {
        let mut r = parent[..parent.len().min(3 - op.len())].to_vec();
        r.extend(op.iter().map(|x| sign * x));
        let last = r.len() - 1;
        for step in [r[last], 16, -16, 4, -4, 2, -2] {
            r[last] = step;
            if r != parent && !result[..i].contains(&r) {
                break;
            }
        }
        result[i] = r;
    }
    result
}
// Preserve the winning operation. Rewrite the weakest generator with a
// composition of the winner's first step and a corrective move learned
// from the source where the winner did the most damage.
fn revise(editor: &Editor, best: usize, worst: usize, correction: i32) -> Editor {
    let mut next = editor.clone();
    for scale in [16, 4, 2] {
        let child = vec![editor[best][0], correction * scale];
        if !editor.contains(&child) {
            next[worst] = child;
            break;
        }
    }
    next
}
fn run(q: Request) -> Result<Value> {
    let Request {
        sources,
        parent,
        editor,
        evolve,
        registered,
    } = q;
    ensure!(
        (1..=3).contains(&sources.len())
            && parent.len() <= 3
            && valid(&parent)
            && check_editor(&editor),
        "shape"
    );
    for &(m, t) in &sources {
        m.check()?;
        t.check()?;
    }
    let sign = direction(sources[sources.len() - 1], &parent);
    let proposed = slate(&parent, &editor, sign);
    let Some(locked) = registered else {
        return Ok(json!(proposed));
    };
    ensure!(locked == proposed, "slate changed");
    let prior: Vec<_> = sources.iter().map(|&s| loss(s, &parent)).collect();
    let deltas = proposed.each_ref().map(|rule| {
        sources
            .iter()
            .enumerate()
            .map(|(i, &s)| loss(s, rule) - prior[i])
            .collect::<Vec<_>>()
    });
    let total = deltas.each_ref().map(|row| row.iter().sum::<i128>());
    let best = (0..3).min_by_key(|&i| total[i]).unwrap();
    let worst = (0..3).max_by_key(|&i| total[i]).unwrap();
    let damage = (0..sources.len()).max_by_key(|&i| deltas[best][i]).unwrap();
    let correction = sign * direction(sources[damage], &proposed[best]);
    let next = if evolve {
        revise(&editor, best, worst, correction)
    } else {
        editor
    };
    let program = if total[best] < 0 {
        &proposed[best]
    } else {
        &parent
    };
    Ok(
        json!({"program":program,"editor":next,"trials":proposed,"deltas":deltas,
      "prior":prior,"source_evaluations":4*sources.len(),"repair_source":damage}),
    )
}
fn main() -> Result<()> {
    let q = serde_json::from_reader(io::stdin().lock())?;
    serde_json::to_writer(io::stdout().lock(), &run(q)?)?;
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    fn seed() -> Editor {
        [vec![16], vec![4, -4], vec![-4, 4]]
    }
    fn job() -> Request {
        let m = Moment {
            count: 2,
            cross: 10,
            spread: 100,
        };
        Request {
            sources: vec![(m, Moment { cross: 90, ..m })],
            parent: vec![],
            editor: seed(),
            evolve: true,
            registered: None,
        }
    }
    #[test]
    fn lock() {
        let mut q = job();
        q.registered = Some([vec![16], vec![-4], vec![4]]);
        assert!(run(q).is_err());
    }
    #[test]
    fn distinct() {
        for p in [vec![], vec![16], vec![16, 4], vec![4, -4, 16]] {
            for sign in [-1, 1] {
                let a = slate(&p, &seed(), sign);
                for (i, r) in a.iter().enumerate() {
                    assert!(valid(r) && r.len() <= 3 && *r != p && !a[..i].contains(r))
                }
            }
        }
    }
    #[test]
    fn mutation_changes_future_only() {
        let mut q = job();
        q.registered = Some(seed());
        let a = run(q).unwrap();
        let mut q = job();
        q.registered = Some(seed());
        q.evolve = false;
        let b = run(q).unwrap();
        assert_eq!(a["program"], b["program"]);
        assert_ne!(a["editor"], b["editor"]);
    }
    #[test]
    fn reject() {
        let mut q = job();
        q.sources[0].1.cross = i64::MIN;
        assert!(run(q).is_err());
        let mut q = job();
        q.editor[2] = vec![16];
        assert!(run(q).is_err());
        assert!(
            serde_json::from_value::<Request>(
                json!({"parent":[],"editor":seed(),"evolve":true,"sources":[],"answers":[]})
            )
            .is_err()
        );
    }
    #[test]
    fn zero_information_holds() {
        let mut q = job();
        q.sources[0].0 = Moment {
            count: 1,
            cross: 0,
            spread: 0,
        };
        q.registered = Some(seed());
        let a = run(q).unwrap();
        assert_eq!(a["program"], json!([]));
        assert_eq!(a["source_evaluations"], 4);
    }
}
