//! Fit a 24-step pairwise residual model from weighted profiles.
//! Input records are (36-bit profile, multiplicity, positives), little endian.
//! Scoring labels and test features never enter training.
use anyhow::{Result, ensure};
use serde_json::{Value, json};
use std::io::{self, Read};

const LIMIT: usize = 2_000_000;
const STEPS: usize = 24;
const SCALE: i64 = 1_000_000;

fn train(raw: &[u8]) -> Result<Value> {
    ensure!(
        !raw.is_empty() && raw.len().is_multiple_of(16) && raw.len() <= 16 * LIMIT,
        "input size"
    );
    let mut rows = Vec::new();
    let mut prev = None;
    let (mut n, mut pos) = (0i64, 0i64);
    for r in raw.chunks_exact(16) {
        let x = u64::from_le_bytes(r[..8].try_into()?);
        let weight = i64::from(u32::from_le_bytes(r[8..12].try_into()?));
        let y = i64::from(u32::from_le_bytes(r[12..].try_into()?));
        ensure!(
            x < (1 << 36) && prev.is_none_or(|v| v < x) && weight > 0 && y <= weight,
            "invalid profile"
        );
        prev = Some(x);
        n += weight;
        pos += y;
        ensure!(n <= LIMIT as i64, "weight limit");
        rows.push((x, weight, y));
    }
    let mut pairs = vec![];
    for i in 0..12 {
        for j in i + 1..12 {
            let mut counts = [0i64; 64];
            let keys: Vec<u8> = rows
                .iter()
                .map(|&(x, w, _)| {
                    let k = (((x >> (3 * i)) & 7) * 8 + ((x >> (3 * j)) & 7)) as usize;
                    counts[k] += w;
                    k as u8
                })
                .collect();
            pairs.push((i, j, keys, counts));
        }
    }
    let mean = pos * SCALE / n;
    let mut pred = vec![mean; rows.len()];
    let mut trace = Vec::new();
    for _ in 0..STEPS {
        let residual: Vec<_> = rows
            .iter()
            .zip(&pred)
            .map(|(&(_, w, y), p)| y * SCALE - w * p)
            .collect();
        let mut best = -1i128;
        let mut winner = 0;
        let mut update = [0i64; 64];
        for (id, (_, _, keys, counts)) in pairs.iter().enumerate() {
            let mut sums = [0i64; 64];
            for (&k, &r) in keys.iter().zip(&residual) {
                sums[k as usize] += r
            }
            let gain: i128 = sums
                .iter()
                .zip(counts)
                .map(|(&s, &c)| i128::from(s).pow(2) / i128::from(c + 32))
                .sum();
            if gain > best {
                best = gain;
                winner = id;
                update = std::array::from_fn(|k| sums[k] / (4 * (counts[k] + 32)));
            }
        }
        let (i, j, keys, _) = &pairs[winner];
        for (p, &key) in pred.iter_mut().zip(keys) {
            *p = (*p + update[key as usize]).clamp(0, SCALE)
        }
        trace.push(json!([i, j, update.as_slice()]));
    }
    Ok(
        json!({"mean":mean,"steps":trace,"rows":n,"profiles":rows.len(),"scans":STEPS*pairs.len()*rows.len()}),
    )
}
fn main() -> Result<()> {
    let mut raw = vec![];
    io::stdin()
        .lock()
        .take((16 * LIMIT + 1) as u64)
        .read_to_end(&mut raw)?;
    serde_json::to_writer(io::stdout().lock(), &train(&raw)?)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn row(x: u64, w: u32, y: u32) -> Vec<u8> {
        [
            x.to_le_bytes().as_slice(),
            &w.to_le_bytes(),
            &y.to_le_bytes(),
        ]
        .concat()
    }
    #[test]
    fn invalid() {
        for b in [
            vec![],
            vec![0; 17],
            row(0, 0, 0),
            row(0, 1, 2),
            row(1 << 36, 1, 0),
            [row(3, 1, 0), row(3, 2, 1)].concat(),
            row(0, 2_000_001, 0),
        ] {
            assert!(train(&b).is_err());
        }
    }
    #[test]
    fn interaction() {
        let raw = [
            row(0, 99999, 0),
            row(1, 99999, 99999),
            row(8, 99999, 99999),
            row(9, 99999, 0),
        ]
        .concat();
        let model = train(&raw).unwrap();
        assert_eq!(model["mean"], 500000);
        let step = &model["steps"][0];
        assert_eq!(step[0], 0);
        assert_eq!(step[1], 1);
        assert!(step[2][8].as_i64().unwrap() > 100000);
        assert_eq!(step[2][2], 0);
    }
}
