//! Learn residual lookup tables. Feature choice uses only the fitting rows.
//! Target queries contain features and scores, never target labels.
use anyhow::{Result, ensure};
use serde::Deserialize;
use serde_json::{Value, json};
use std::io;

#[derive(Deserialize, Clone)]
#[serde(deny_unknown_fields)]
struct Row {
    x: Vec<usize>,
    score: i64,
    gap: i64,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Task {
    fit: Vec<(Row, i64)>,
    tune: Vec<(Row, i64)>,
    queries: Vec<Row>,
    recipes: Vec<usize>,
}

fn options(kind: usize, width: usize) -> Vec<(usize, usize)> {
    if kind == 1 || kind == 4 {
        (0..width)
            .flat_map(|i| (i + 1..width).map(move |j| (i, j)))
            .collect()
    } else {
        (0..width).map(|i| (i, i)).collect()
    }
}
fn cell(r: &Row, kind: usize, (i, j): (usize, usize)) -> usize {
    let x = r.x[i];
    match kind {
        0 => x,
        1 => 8 * x + r.x[j],
        2 => 8 * x + (r.score as usize / 1251),
        3 => 8 * x + ((r.gap + 10000) as usize / 2501),
        4 => x.abs_diff(r.x[j]),
        _ => 2 * x + usize::from(r.gap > 0),
    }
}
fn run(job: Task) -> Result<Value> {
    let Task {
        fit,
        tune,
        queries,
        recipes,
    } = job;
    ensure!(
        !fit.is_empty()
            && !tune.is_empty()
            && !queries.is_empty()
            && fit.len() + tune.len() + queries.len() <= 200000,
        "rows"
    );
    ensure!(
        matches!(recipes.len(), 3 | 18)
            && recipes.iter().all(|&id| id < 18)
            && recipes.windows(2).all(|w| w[0] < w[1]),
        "portfolio"
    );
    let width = fit[0].0.x.len();
    ensure!(
        (2..=10).contains(&width) && fit.iter().chain(&tune).all(|(_, y)| matches!(y, 0 | 1)),
        "shape"
    );
    for r in fit.iter().chain(&tune).map(|(r, _)| r).chain(&queries) {
        ensure!(
            r.x.len() == width
                && r.x.iter().all(|&v| v < 8)
                && (0..=10000).contains(&r.score)
                && (-10000..=10000).contains(&r.gap),
            "invalid feature"
        )
    }
    let prior: i64 = tune.iter().map(|(r, y)| (y * 10000 - r.score).pow(2)).sum();
    let mut best = prior;
    let mut selected = None;
    let mut trials = vec![];
    for id in recipes {
        let kind = id / 3;
        let penalty = [4i128, 32, 256][id % 3];
        let candidates = options(kind, width);
        let mut winner = None;
        for &pair in &candidates {
            let mut bins = [(0i128, 0i128); 64];
            for (r, y) in &fit {
                let bucket = &mut bins[cell(r, kind, pair)];
                bucket.0 += i128::from(y * 10000 - r.score);
                bucket.1 += 1;
            }
            let value: i128 = bins.iter().map(|&(s, n)| s * s / (n + penalty)).sum();
            if winner.as_ref().is_none_or(|&(v, _, _)| value > v) {
                winner = Some((value, pair, bins));
            }
        }
        let (_, pair, bins) = winner.unwrap();
        let predict = |r: &Row| {
            let (s, n) = bins[cell(r, kind, pair)];
            (r.score + (s / (n + penalty)) as i64).clamp(0, 10000)
        };
        let loss: i64 = tune
            .iter()
            .map(|(r, y)| (10000 * y - predict(r)).pow(2))
            .sum();
        if loss < best {
            best = loss;
            selected = Some(id)
        }
        let scores: Vec<_> = queries.iter().map(predict).collect();
        trials.push(json!({"id":id,"pair":pair,"loss":loss,"scores":scores,
                 "lookups":candidates.len()*fit.len()+tune.len()+queries.len()}));
    }
    Ok(json!({"prior":prior,"selected":selected,"trials":trials}))
}
fn main() -> Result<()> {
    let req = serde_json::from_reader(io::stdin().lock())?;
    serde_json::to_writer(io::stdout().lock(), &run(req)?)?;
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    fn task() -> Task {
        let row = Row {
            x: vec![0, 0],
            score: 5000,
            gap: 0,
        };
        Task {
            fit: vec![(row.clone(), 1)],
            tune: vec![(row.clone(), 0)],
            queries: vec![row],
            recipes: vec![0, 3, 9],
        }
    }
    #[test]
    fn decline() {
        assert!(run(task()).unwrap()["selected"].is_null());
    }
    #[test]
    fn unobserved() {
        let mut t = task();
        t.queries[0].x = vec![7, 7];
        let r = run(t).unwrap();
        assert_eq!(r["trials"][0]["scores"][0], 5000);
    }
    #[test]
    fn query_blind() {
        let mut t = task();
        t.tune[0].1 = 1;
        let mut other = task();
        other.tune[0].1 = 1;
        other.queries[0].score = 10;
        assert_eq!(run(t).unwrap()["selected"], run(other).unwrap()["selected"]);
        assert!(
            serde_json::from_value::<Row>(json!({"x":[1,2],"score":50,"gap":1,"label":0})).is_err()
        );
    }
    #[test]
    fn reject() {
        for recipes in [vec![1, 2], vec![1, 2, 2], vec![0, 2, 18], vec![1, 0, 3]] {
            let mut t = task();
            t.recipes = recipes;
            assert!(run(t).is_err());
        }
        let mut t = task();
        t.fit[0].0.x[1] = 8;
        assert!(run(t).is_err());
    }
    #[test]
    fn boundaries() {
        let r = Row {
            x: vec![7, 7],
            score: 10000,
            gap: 10000,
        };
        for k in 0..6 {
            assert!(cell(&r, k, (0, 1)) < 64)
        }
    }
}
