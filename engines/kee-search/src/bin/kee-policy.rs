//! Fixed-step search over residual interactions. Historical outcomes only.
use anyhow::{Result, ensure};
use serde::Deserialize;
use serde_json::{Value, json};
use std::io;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Task {
    policy: [[usize; 3]; 3],
    fit: Vec<(Vec<usize>, i64)>,
    queries: Vec<Vec<usize>>,
}
const ROUNDS: usize = 24;
fn run(task: Task) -> Result<Value> {
    let Task {
        fit,
        queries,
        policy,
    } = task;
    ensure!(policy.iter().flatten().all(|&i| i < 3), "policy");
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
    let train = |(lambda, [reuse, rate, shrink]): (i64, [usize; 3])| {
        let mut pred = vec![mean; rows.len()];
        let mut order = vec![];
        let mut reps = vec![0i128; pairs.len()];
        for step in 0..ROUNDS {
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
                let reg = match shrink {
                    0 => lambda,
                    1 => lambda * (1 + step as i64 / 6),
                    _ => lambda.max(4) / (1 + step as i64 / 8),
                };
                let raw: i128 = sums
                    .iter()
                    .zip(counts)
                    .map(|(&e, &c)| i128::from(e).pow(2) / i128::from(c + reg))
                    .sum();
                let gain = raw * 16 / (16 + [0, 2, 8][reuse] * reps[id]);
                if gain > best {
                    best = gain;
                    index = id;
                    let divisor = match rate {
                        0 => 4,
                        1 => 2 + step as i64 / 6,
                        _ => 6,
                    };
                    update = std::array::from_fn(|k| sums[k] / (divisor * (counts[k] + reg)));
                }
            }
            order.push(index);
            reps[index] += 1;
            for (p, &k) in pred.iter_mut().zip(&pairs[index].0) {
                *p = (*p + update[k as usize]).clamp(0, 10000)
            }
        }
        json!({"order":order,"scores":pred[distinct..]})
    };
    let candidates: Vec<_> = [4, 32, 256].into_iter().zip(policy).map(train).collect();
    Ok(
        json!({"candidates":candidates,"scans":3*ROUNDS*pairs.len()*distinct,"unfolded":3*ROUNDS*pairs.len()*n}),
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
    fn job(policy: [[usize; 3]; 3]) -> Task {
        Task {
            policy,
            fit: (0..200)
                .map(|i| (vec![i % 3, i % 5, i % 7], i64::from(i % 3 == 0)))
                .collect(),
            queries: vec![vec![0, 1, 2], vec![2, 1, 0]],
        }
    }
    #[test]
    fn independent_slots() {
        let programs = [[1, 2, 1], [0, 0, 0], [2, 1, 2]];
        let mixed = run(job(programs)).unwrap();
        for (i, p) in programs.into_iter().enumerate() {
            let uniform = run(job([p; 3])).unwrap();
            assert_eq!(mixed["candidates"][i], uniform["candidates"][i]);
            assert_eq!(mixed["scans"], uniform["scans"]);
        }
    }
    #[test]
    fn rejects_bad_program() {
        assert!(run(job([[0, 3, 1]; 3])).is_err());
    }
}
