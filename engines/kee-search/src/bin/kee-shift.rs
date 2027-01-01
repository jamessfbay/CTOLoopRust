//! Paired validation of residual corrections. No target labels or task identifiers.
use anyhow::{Result, ensure};
use serde::Deserialize;
use serde_json::{Value, json};
use std::io;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Row {
    x: Vec<usize>,
    score: i64,
    gap: i64,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Job {
    fit: Vec<(Row, i64)>,
    tune: Vec<(Row, i64)>,
    queries: Vec<Row>,
    groups: Vec<usize>,
    // Prior finalists in tune-then-query order.
    proposals: [Vec<i64>; 3],
}

// Compare expected top-decile hits with uniform selection at ties.
// Each group is truncated separately to millionths.
fn hits(labels: &[(Row, i64)], groups: &[usize], scores: &[i64]) -> i64 {
    let mut bins = vec![vec![]; groups.iter().max().unwrap() + 1];
    for ((&g, &s), (_, y)) in groups.iter().zip(scores).zip(labels) {
        bins[g].push((s, *y));
    }
    let mut total = 0;
    for mut b in bins {
        let k = b.len() / 10;
        if k == 0 {
            continue;
        }
        let cutoff = b.select_nth_unstable_by(k - 1, |a, c| c.0.cmp(&a.0)).1.0;
        let (mut n, mut ties, mut y, mut t) = (0, 0, 0, 0);
        for (s, v) in b {
            if s > cutoff {
                n += 1;
                y += v
            }
            if s == cutoff {
                ties += 1;
                t += v
            }
        }
        total += y * 1000000 + (k - n) as i64 * t * 1000000 / ties;
    }
    total
}

// One backfitting sweep. Fit the highest initial residual reduction first,
// then recompute the residual after each field to avoid double counting.
fn additive(rows: &[&Row], fit: &[(Row, i64)], penalty: i64) -> Vec<i64> {
    let mut scores: Vec<_> = rows.iter().map(|r| r.score).collect();
    let stats = |col: usize, s: &[i64]| {
        let mut bins = [(0i64, penalty); 8];
        for ((r, y), v) in fit.iter().zip(s) {
            let b = &mut bins[r.x[col]];
            b.0 += 10000 * y - v;
            b.1 += 1;
        }
        bins
    };
    let mut order: Vec<_> = (0..rows[0].x.len()).collect();
    order.sort_by_cached_key(|&i| {
        -stats(i, &scores)
            .iter()
            .map(|&(e, n)| i128::from(e).pow(2) / i128::from(n))
            .sum::<i128>()
    });
    for col in order {
        let bins = stats(col, &scores);
        for (r, v) in rows.iter().zip(&mut scores) {
            let (e, n) = bins[r.x[col]];
            *v = (*v + e / n).clamp(0, 10000);
        }
    }
    scores[fit.len()..].to_vec()
}

fn run(j: Job) -> Result<Value> {
    let Job {
        fit,
        tune,
        queries,
        groups,
        proposals,
    } = j;
    let m = tune.len();
    let q = queries.len();
    ensure!(
        !fit.is_empty() && m >= 10 && q > 0 && fit.len() + m + q <= 200000,
        "row count"
    );
    ensure!(groups.len() == m && groups.iter().all(|&g| g < m), "group");
    let rows: Vec<_> = fit
        .iter()
        .chain(&tune)
        .map(|(r, _)| r)
        .chain(&queries)
        .collect();
    let d = rows[0].x.len();
    ensure!(
        (2..=10).contains(&d)
            && rows.iter().all(|r| r.x.len() == d
                && r.x.iter().all(|&x| x < 8)
                && (0..=10000).contains(&r.score)
                && (-10000..=10000).contains(&r.gap)),
        "schema"
    );
    ensure!(
        fit.iter().chain(&tune).all(|(_, y)| matches!(y, 0 | 1)),
        "label"
    );
    ensure!(
        proposals
            .iter()
            .all(|p| p.len() == m + q && p.iter().all(|v| (0..=10000).contains(v))),
        "candidate"
    );
    let base: Vec<_> = rows[fit.len()..].iter().map(|r| r.score).collect();
    let prior = hits(&tune, &groups, &base);
    let evaluate = |pool: [Vec<i64>; 3]| {
        let mut records = Vec::new();
        let mut ids = [None; 3];
        let mut best = [0i64; 3];
        for (i, p) in pool.iter().enumerate() {
            let gain = hits(&tune, &groups, p) - prior;
            let (mut sum, mut squares) = (0i64, 0i128);
            for ((r, y), &v) in tune.iter().zip(p) {
                let delta = (r.score - y * 10000).pow(2) - (v - y * 10000).pow(2);
                sum += delta;
                squares += i128::from(delta).pow(2);
            }
            // Stability heuristic, not a p-value or a guarantee under drift.
            let stable = i128::from(sum).pow(2) > 4 * squares;
            for (k, admit) in [true, gain > 0, gain > 0 && stable].into_iter().enumerate() {
                if admit && sum > best[k] {
                    best[k] = sum;
                    ids[k] = Some(i)
                }
            }
            records.push(json!([sum, gain, stable]));
        }
        let predictions = ids.map(|i| &i.map_or(&base, |v| &pool[v])[m..]);
        json!({"evidence":records,"choices":ids,"scores":predictions})
    };
    let new = [4, 32, 256].map(|k| additive(&rows, &fit, k));
    Ok(
        json!({"previous":evaluate(proposals),"additive":evaluate(new),
        "additive_cells":3*d*(fit.len()*2+rows.len())}),
    )
}
fn main() -> Result<()> {
    let job = serde_json::from_reader(io::stdin().lock())?;
    serde_json::to_writer(io::stdout().lock(), &run(job)?)?;
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    fn job() -> Job {
        let row = || Row {
            x: vec![0, 1],
            score: 5000,
            gap: 0,
        };
        let tune = (0..20).map(|i| (row(), i64::from(i % 10 == 0))).collect();
        let good: Vec<_> = (0..21)
            .map(|i| if i % 10 == 0 { 9000 } else { 1000 })
            .collect();
        Job {
            fit: vec![(row(), 0)],
            tune,
            queries: vec![row()],
            groups: (0..20).map(|i| i / 10).collect(),
            proposals: [vec![2000; 21], good, vec![5000; 21]],
        }
    }
    #[test]
    fn expected_hits() {
        let j = job();
        assert_eq!(hits(&j.tune, &j.groups, &[5000; 20]), 200000);
        assert_eq!(hits(&j.tune, &j.groups, &j.proposals[1]), 2000000);
    }
    #[test]
    fn can_accept() {
        assert_eq!(run(job()).unwrap()["previous"]["choices"], json!([1, 1, 1]));
    }
    #[test]
    fn refuse_flat_rank() {
        let mut j = job();
        j.proposals[1] = vec![5000; 21];
        assert_eq!(
            run(j).unwrap()["previous"]["choices"],
            json!([0, null, null])
        );
    }
    #[test]
    fn invalid() {
        let mut j = job();
        j.groups.pop();
        assert!(run(j).is_err());
        let mut j = job();
        j.queries[0].x[0] = 8;
        assert!(run(j).is_err());
        let mut j = job();
        j.proposals[0].pop();
        assert!(run(j).is_err());
    }
}
