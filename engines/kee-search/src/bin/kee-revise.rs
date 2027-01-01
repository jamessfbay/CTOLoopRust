//! Transfer only the residual feature portfolio. Replace each position in
//! turn by the recipe covering the largest remaining calibration error.
use anyhow::{Result, ensure};
use serde::Deserialize;
use std::io;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Calibration {
    n: u64,
    losses: [[u64; 19]; 7],
    validation: Option<Validation>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Validation {
    rows: i64,
    scores: [[(i64, i64); 19]; 7],
}
type Slate = [usize; 3];
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Job {
    parent: Slate,
    sources: Vec<Calibration>,
}

fn revise(job: Job) -> Result<[Slate; 3]> {
    let Job { parent, sources } = job;
    ensure!(
        parent[0] < parent[1] && parent[1] < parent[2] && parent[2] < 18,
        "portfolio"
    );
    ensure!(
        (1..=3).contains(&sources.len())
            && sources.iter().all(|s| (1..=200000).contains(&s.n)
                && s.losses.iter().flatten().all(|&v| v <= s.n * 100000000)),
        "loss bounds"
    );
    let joint = sources[0].validation.is_some();
    for src in &sources {
        ensure!(src.validation.is_some() == joint, "mixed feedback");
        if let Some(v) = &src.validation {
            ensure!(
                (10..=200000).contains(&v.rows)
                    && v.scores
                        .iter()
                        .flatten()
                        .all(|&(h, e)| (0..=v.rows / 10 * 1000000).contains(&h)
                            && (0..=v.rows * 100000000).contains(&e)),
                "score bounds"
            );
        }
    }
    // This second objective spends source validation labels. Only the
    // development run receives them. Never pass a transfer target here.
    let priority = |ids: &Slate| {
        let (mut gain, mut savings) = (0i64, 0i64);
        let (mut harmed, mut better) = (false, false);
        for s in &sources {
            if let Some(v) = &s.validation {
                let evaluate = |slate: &Slate| {
                    let mut total = (0i64, 0i64);
                    for (row, values) in s.losses.iter().zip(&v.scores) {
                        let k = slate
                            .iter()
                            .fold(18, |b, &i| if row[i] < row[b] { i } else { b });
                        total.0 += values[k].0;
                        total.1 += values[k].1;
                    }
                    total
                };
                let old = evaluate(&parent);
                let new = evaluate(ids);
                let dh = new.0 - old.0;
                let de = old.1 - new.1;
                harmed |= dh < 0 || de < 0;
                better |= dh > 0 && de > 0;
                gain += dh.div_euclid(v.rows);
                savings += de.div_euclid(v.rows);
            }
        }
        (harmed, !better, -gain, -savings)
    };
    let objective = |ids: &Slate| -> u64 {
        sources
            .iter()
            .map(|s| {
                s.losses
                    .iter()
                    .map(|r| {
                        let least = ids.iter().fold(r[18], |v, &k| v.min(r[k]));
                        least * 10000 / s.n
                    })
                    .sum::<u64>()
            })
            .sum()
    };
    Ok(std::array::from_fn(|drop| {
        (0..18)
            .filter(|i| !parent.contains(i))
            .map(|j| {
                let mut next = parent;
                next[drop] = j;
                next.sort_unstable();
                next
            })
            .min_by_key(|ids| (priority(ids), objective(ids), *ids))
            .unwrap()
    }))
}
// Register the full single-replacement neighborhood before any scoring.
fn neighborhood(parent: Slate) -> Result<Vec<Slate>> {
    ensure!(
        parent[0] < parent[1] && parent[1] < parent[2] && parent[2] < 18,
        "parent"
    );
    let mut slates = vec![];
    for slot in 0..3 {
        for id in 0..18 {
            if !parent.contains(&id) {
                let mut child = parent;
                child[slot] = id;
                child.sort_unstable();
                slates.push(child)
            }
        }
    }
    slates.sort_unstable();
    Ok(slates)
}
#[test]
fn bounded_neighbors() {
    let mut rows = neighborhood([0, 4, 8]).unwrap();
    rows.dedup();
    assert_eq!(rows.len(), 45);
    assert!(
        rows.iter()
            .all(|r| r.iter().filter(|i| [0, 4, 8].contains(i)).count() == 2)
    );
}
fn main() -> Result<()> {
    if std::env::args().nth(1).as_deref() == Some("--expand") {
        let p = serde_json::from_reader(io::stdin().lock())?;
        serde_json::to_writer(io::stdout().lock(), &neighborhood(p)?)?;
        return Ok(());
    }
    let j = serde_json::from_reader(io::stdin().lock())?;
    serde_json::to_writer(io::stdout().lock(), &revise(j)?)?;
    Ok(())
}
#[test]
fn inherit_two() {
    let mut losses = [[200u64; 19]; 7];
    losses[3][11] = 100;
    let out = revise(Job {
        parent: [0, 4, 8],
        sources: vec![Calibration {
            n: 10,
            losses,
            validation: None,
        }],
    })
    .unwrap();
    assert_eq!(out, [[4, 8, 11], [0, 8, 11], [0, 4, 11]]);
}
#[test]
fn bad_measurement() {
    assert!(
        revise(Job {
            parent: [0, 4, 8],
            sources: vec![Calibration {
                n: 1,
                validation: None,
                losses: [[u64::MAX; 19]; 7]
            }]
        })
        .is_err()
    );
}
