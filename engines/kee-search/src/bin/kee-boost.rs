//! Fixed-step search over residual interactions. Historical outcomes only.
use anyhow::{Result, ensure};
use serde::Deserialize;
use serde_json::{Value, json};
use std::io;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Task {
    fit: Vec<(Vec<usize>, i64)>,
    queries: Vec<Vec<usize>>,
}
const ROUNDS: usize = 24;
fn run(task: Task) -> Result<Value> {
    let Task { fit, queries } = task;
    let n = fit.len();
    ensure!(
        n > 0 && !queries.is_empty() && n + queries.len() <= 200000,
        "size"
    );
    let width = fit[0].0.len();
    let rows: Vec<_> = fit.iter().map(|(x, _)| x).chain(&queries).collect();
    ensure!(
        (2..=10).contains(&width)
            && rows
                .iter()
                .all(|x| x.len() == width && x.iter().all(|&v| v < 8))
            && fit.iter().all(|(_, y)| matches!(y, 0 | 1)),
        "data"
    );
    let mean = fit.iter().map(|(_, y)| 10000 * y).sum::<i64>() / n as i64;
    // All examples sharing an octile vector have identical predictions at
    // every step. Keep exact label sums and multiplicities, never mean labels.
    let mut folded = std::collections::BTreeMap::new();
    for (x, y) in &fit {
        let v = folded.entry(x).or_insert((0i64, 0i64));
        v.0 += 1;
        v.1 += 10000 * y;
    }
    let distinct = folded.len();
    let (mut rows, stats): (Vec<_>, Vec<_>) = folded.into_iter().unzip();
    rows.extend(&queries);
    let mut pairs = vec![];
    for i in 0..width {
        for j in i + 1..width {
            let keys: Vec<_> = rows.iter().map(|r| (8 * r[i] + r[j]) as u8).collect();
            let mut counts = [0i64; 64];
            for (&k, &(weight, _)) in keys.iter().zip(&stats) {
                counts[k as usize] += weight
            }
            pairs.push((keys, counts));
        }
    }
    let train = |lambda: i64| {
        let mut pred = vec![mean; rows.len()];
        let mut order = vec![];
        for _ in 0..ROUNDS {
            let residual: Vec<_> = stats
                .iter()
                .zip(&pred)
                .map(|((weight, sum), s)| sum - weight * s)
                .collect();
            let mut best = -1i128;
            let mut index = 0;
            let mut update = [0; 64];
            for (id, (keys, counts)) in pairs.iter().enumerate() {
                let mut sums = [0i64; 64];
                for (&k, &e) in keys.iter().zip(&residual) {
                    sums[k as usize] += e
                }
                let gain = sums
                    .iter()
                    .zip(counts)
                    .map(|(&e, &c)| i128::from(e).pow(2) / i128::from(c + lambda))
                    .sum();
                if gain > best {
                    best = gain;
                    index = id;
                    update = std::array::from_fn(|k| sums[k] / (4 * (counts[k] + lambda)));
                }
            }
            order.push(index);
            for (p, &k) in pred.iter_mut().zip(&pairs[index].0) {
                *p = (*p + update[k as usize]).clamp(0, 10000)
            }
        }
        json!({"order":order,"scores":pred[distinct..]})
    };
    Ok(
        json!({"candidates":([4,32,256].map(train)),"scans":3*ROUNDS*pairs.len()*distinct,"unfolded":3*ROUNDS*pairs.len()*n}),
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
    #[test]
    fn interaction() {
        let data = Task {
            fit: (0..400)
                .map(|i| (vec![i % 2, (i / 2) % 2, 0], i64::from(i % 2 != (i / 2) % 2)))
                .collect(),
            queries: vec![vec![1, 0, 0], vec![0, 0, 0], vec![7, 7, 7]],
        };
        let result = run(data).unwrap();
        let c = &result["candidates"][0];
        assert_eq!(c["order"][0], 0);
        assert!(c["scores"][0].as_i64().unwrap() > 9000);
        assert!(c["scores"][1].as_i64().unwrap() < 1000);
        assert_eq!(c["scores"][2], 5000);
        assert_eq!(result["scans"], 3 * 24 * 3 * 4);
        assert_eq!(result["unfolded"], 3 * 24 * 3 * 400);
    }
    #[test]
    fn rejects_invalid() {
        assert!(
            run(Task {
                fit: vec![(vec![0, 0], 1)],
                queries: vec![vec![8, 0]]
            })
            .is_err()
        );
        assert!(
            run(Task {
                fit: vec![(vec![0, 0], -1)],
                queries: vec![vec![0, 0]]
            })
            .is_err()
        );
    }
}
