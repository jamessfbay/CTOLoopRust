//! Offline induction of a delayed blending rule from domain-level residuals.
//! No domain identifiers, query labels or individual source predictions transfer.
use anyhow::{Result, ensure};
use serde::Deserialize;
use serde_json::{Value, json};
use std::io;

#[derive(Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
struct Moment {
    count: i64,
    cross: i64,
    spread: i64,
}
impl Moment {
    fn check(self) -> Result<()> {
        let Self {
            count,
            cross,
            spread,
        } = self;
        ensure!(
            (1..=200000).contains(&count) && (0..=count * 100000000).contains(&spread),
            "range"
        );
        ensure!(
            i128::from(cross).pow(2) <= i128::from(spread) * i128::from(count) * 100000000,
            "inconsistent moments"
        );
        Ok(())
    }
}
#[derive(Deserialize)]
#[serde(tag = "task", deny_unknown_fields)]
enum Request {
    Search {
        sources: Vec<(Moment, Moment)>,
        parent: Option<Vec<i32>>,
    },
    Apply {
        now: i32,
        history: Vec<(i32, Moment)>,
        program: Vec<i32>,
        pairs: Vec<(i32, i32)>,
    },
}

type Ratio = (i128, i128);
const SCALE: i128 = 1000000;
// A step closes 1/|k| of the gap to the selected endpoint. Never
// change a zero-information forecast, even if other domains profit.
fn weight(x: i128, d: i128, steps: &[i32]) -> Ratio {
    if d == 0 {
        return (0, 1);
    }
    let (mut a, mut b) = (x.clamp(0, d), d);
    for &step in steps {
        let k = i128::from(step).abs();
        a = (k - 1) * a + if step > 0 { b } else { 0 };
        b *= k;
    }
    (a, b)
}
fn fixed(m: Moment, steps: &[i32]) -> i128 {
    let (a, b) = weight(m.cross.into(), m.spread.into(), steps);
    a * SCALE / b
}
// Brier change in units of 1e-12 averaged within each source.
// Retain signed changes, including those of rejected proposals.
fn loss(src: &[(Moment, Moment)], steps: &[i32]) -> i128 {
    src.iter()
        .map(|&(m, t)| {
            let w = fixed(m, steps);
            (w * w * i128::from(t.spread) - 2 * w * SCALE * i128::from(t.cross))
                .div_euclid(i128::from(t.count) * 100000000)
        })
        .sum()
}
// Check a transferred update against the newest mature block, fitting
// on its predecessors only. Refit on all mature blocks for inference.
fn supported(x: i128, d: i128, last: Moment, rule: &[i32]) -> bool {
    let risk = |r: &[i32]| {
        let (a, b) = weight(x, d, r);
        let u = a * SCALE / b;
        u * u * i128::from(last.spread) - 2 * u * SCALE * i128::from(last.cross)
    };
    risk(rule) < risk(&[])
}
fn valid(p: &[i32]) -> bool {
    p.len() <= 3 && p.iter().all(|k| matches!(k, -16 | -4 | -2 | 2 | 4 | 16))
}
fn run(request: Request) -> Result<Value> {
    match request {
        Request::Search { sources, parent } => {
            ensure!((1..=3).contains(&sources.len()), "source count");
            // Prefix provenance is checked by the separate replay on every call.
            let start = if parent.is_some() {
                sources.len() - 1
            } else {
                0
            };
            let mut program = parent.unwrap_or_default();
            ensure!(program.len() <= start && valid(&program), "bad prefix");
            let mut trace = vec![];
            for (j, &(m, t)) in sources.iter().enumerate() {
                m.check()?;
                t.check()?;
                if j < start {
                    continue;
                }
                let prefix = &sources[..=j];
                let prior = loss(prefix, &program);
                let direction =
                    if fixed(m, &program) * i128::from(t.spread) < SCALE * i128::from(t.cross) {
                        1
                    } else {
                        -1
                    };
                let mut trials = vec![];
                let mut best = prior;
                let mut edit = None;
                for size in [16, 4, 2] {
                    let step = direction * size;
                    program.push(step);
                    let score = loss(prefix, &program);
                    program.pop();
                    trials.push((step, score));
                    if score < best {
                        best = score;
                        edit = Some(step)
                    }
                }
                if let Some(step) = edit {
                    program.push(step)
                }
                trace.push(
                    json!({"program":program,"prior":prior,"trials":trials,"comparisons":4*(j+1)}),
                );
            }
            Ok(json!(trace))
        }
        Request::Apply {
            now,
            history,
            program,
            pairs,
        } => {
            ensure!(valid(&program), "invalid instruction");
            ensure!(
                (1..=200000).contains(&pairs.len()) && history.len() <= 120,
                "size"
            );
            let (mut x, mut d) = (0i128, 0i128);
            let mut last = None;
            let mut support = false;
            for (month, m) in history {
                ensure!(
                    last.is_none_or(|prev| prev < month)
                        && month.checked_add(4).is_some_and(|v| v <= now),
                    "duplicate, unordered or immature"
                );
                m.check()?;
                support = supported(x, d, m, &program);
                x += i128::from(m.cross);
                d += i128::from(m.spread);
                last = Some(month);
            }
            let (a, b) = weight(x, d, &program);
            let (g, h) = if support { (a, b) } else { weight(x, d, &[]) };
            let mut guarded = Vec::with_capacity(pairs.len());
            let mut scores = Vec::with_capacity(pairs.len());
            for (u, v) in pairs {
                ensure!(
                    (0..=10000).contains(&u) && (0..=10000).contains(&v),
                    "invalid score"
                );
                guarded.push(((h - g) * i128::from(u) + g * i128::from(v)) / h);
                scores.push(((b - a) * i128::from(u) + a * i128::from(v)) / b);
            }
            Ok(
                json!({"scores":scores,"ppm":a*SCALE/b,"support":support,"guarded":guarded,"guard_ppm":g*SCALE/h}),
            )
        }
    }
}
fn main() -> Result<()> {
    let request = serde_json::from_reader(io::stdin().lock())?;
    serde_json::to_writer(io::stdout().lock(), &run(request)?)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn moment(x: i64) -> Moment {
        Moment {
            count: 2,
            cross: x,
            spread: 100,
        }
    }
    fn apply(hist: Vec<i32>, program: Vec<i32>) -> Result<Value> {
        run(Request::Apply {
            now: 10,
            history: hist.into_iter().map(|k| (k, moment(25))).collect(),
            program,
            pairs: vec![(8000, 1000)],
        })
    }
    #[test]
    fn maturity() {
        assert_eq!(apply(vec![6], vec![]).unwrap()["scores"], json!([6250]));
        for days in [vec![7], vec![5, 5], vec![5, 4], vec![i32::MAX]] {
            assert!(apply(days, vec![]).is_err())
        }
    }
    #[test]
    fn cold() {
        assert_eq!(apply(vec![], vec![2]).unwrap()["scores"], json!([8000]));
        assert!(apply(vec![6], vec![0]).is_err());
        assert!(apply(vec![6], vec![2; 4]).is_err());
    }
    #[test]
    fn malformed() {
        assert!(
            Moment {
                spread: 0,
                ..moment(1)
            }
            .check()
            .is_err()
        );
        assert!(moment(i64::MIN).check().is_err());
        assert!(
            serde_json::from_value::<Request>(json!({"task":"Search","sources":[],"labels":[1]}))
                .is_err()
        );
    }
    #[test]
    fn inherited_and_causal() {
        let source = (moment(25), moment(80));
        let one = run(Request::Search {
            parent: None,
            sources: vec![source],
        })
        .unwrap();
        let two = run(Request::Search {
            parent: None,
            sources: vec![source, (moment(75), moment(0))],
        })
        .unwrap();
        let step = run(Request::Search {
            sources: vec![source, (moment(75), moment(0))],
            parent: Some(vec![2]),
        })
        .unwrap();
        assert_eq!(step[0], two[1]);
        assert_eq!(one[0], two[0]);
        assert_eq!(two[0]["program"], json!([2]));
        assert_eq!(two[1]["program"][0], 2);
        assert_eq!(two[1]["trials"][0][0], -16);
    }
    #[test]
    fn recent_block_must_support_transfer() {
        assert!(!supported(0, 0, moment(100), &[2]));
        assert!(supported(25, 100, moment(100), &[2]));
        assert!(!supported(25, 100, moment(0), &[2]));
        assert!(!supported(25, 100, moment(25), &[]));
    }
    #[test]
    fn tie_holds() {
        let m = moment(50);
        assert_eq!(
            run(Request::Search {
                parent: None,
                sources: vec![(m, m)]
            })
            .unwrap()[0]["program"],
            json!([])
        );
    }
}
