//! Decide whether to inherit an editing strategy using paired source replays.
//! Hits are measured in millionths, errors in squared fixed-point units.
use anyhow::{Result, ensure};
use serde::Deserialize;
use std::io;

#[derive(Deserialize, Clone, Copy)]
#[serde(deny_unknown_fields)]
struct Score {
    hits: i64,
    error: i64,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Evidence {
    n: i64,
    starts: [[Score; 2]; 7],
}

fn inherit(data: &[Evidence]) -> Result<bool> {
    ensure!((1..=3).contains(&data.len()), "source count");
    let mut rescued = false;
    let mut harmed = false;
    for e in data {
        ensure!((10..=200000).contains(&e.n), "row count");
        let mut gain = 0;
        let mut savings = 0;
        for [p, c] in e.starts {
            for score in [p, c] {
                ensure!(
                    (0..=e.n / 10 * 1000000).contains(&score.hits)
                        && (0..=e.n * 100000000).contains(&score.error),
                    "invalid score"
                );
            }
            gain += c.hits - p.hits;
            savings += p.error - c.error;
        }
        harmed |= gain < 0 || savings < 0;
        rescued |= gain > 0 && savings > 0;
    }
    Ok(rescued && !harmed)
}
fn main() -> Result<()> {
    let data: Vec<Evidence> = serde_json::from_reader(io::stdin().lock())?;
    serde_json::to_writer(io::stdout().lock(), &inherit(&data)?)?;
    Ok(())
}
#[test]
fn preserve_gains() {
    let make = |h, e| Evidence {
        n: 10,
        starts: [[
            Score {
                hits: 100,
                error: 100,
            },
            Score { hits: h, error: e },
        ]; 7],
    };
    assert!(inherit(&[make(100, 100), make(101, 99)]).unwrap());
    assert!(!inherit(&[make(102, 90), make(101, 101)]).unwrap());
    assert!(!inherit(&[make(100, 99)]).unwrap());
    assert!(inherit(&[make(1000001, 0)]).is_err());
    assert!(inherit(&[]).is_err());
}
