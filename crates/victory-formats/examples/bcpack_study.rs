//! Reads BCPack streams saved with `VICTORY_BCPACK_SAMPLES` (files named
//! `bc<N>-<bytes out>-<n>.bin`) and reports, per BC format, how many block
//! references come from the recent blocks and how many from the format's
//! dictionary, and how many streams use the dictionary at all.
//!
//! `cargo run --release -p victory-formats --example bcpack_study -- <folder>`

use std::collections::BTreeMap;

use victory_formats::bcpack::{Tables, decode, take_references};

#[derive(Default)]
struct Sum {
    streams: u64,
    failed: u64,
    with_dictionary: u64,
    refs: [u64; 3],
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let dir = std::env::args().nth(1).ok_or("usage: bcpack_study <folder>")?;
    let tables = Tables::builtin()?;
    let mut sums: BTreeMap<u8, Sum> = BTreeMap::new();
    for entry in std::fs::read_dir(&dir)? {
        let path = entry?.path();
        let Some(name) = path.file_stem().and_then(|n| n.to_str()) else { continue };
        let mut parts = name.split('-');
        let (Some(bc), Some(size)) = (parts.next(), parts.next()) else { continue };
        let (Some(bc), Ok(size)) = (bc.strip_prefix("bc").and_then(|b| b.parse::<u8>().ok()), size.parse::<usize>())
        else {
            continue;
        };
        let source = std::fs::read(&path)?;
        let mut out = vec![0u8; size];
        let _ = take_references();
        let ok = decode(bc, &source, &mut out, &tables).is_ok();
        let refs = take_references();
        let sum = sums.entry(bc).or_default();
        sum.streams += 1;
        if !ok {
            sum.failed += 1;
            continue;
        }
        if refs[2] > 0 {
            sum.with_dictionary += 1;
        }
        for (total, n) in sum.refs.iter_mut().zip(refs) {
            *total += n;
        }
    }
    println!("format  streams  failed  with-dict  none        history     dictionary  dict-share");
    for (bc, s) in &sums {
        let all = s.refs.iter().sum::<u64>().max(1);
        println!(
            "BC{bc:<5} {:>7}  {:>6}  {:>9}  {:>10}  {:>10}  {:>10}  {:>8.3} %",
            s.streams,
            s.failed,
            s.with_dictionary,
            s.refs[0],
            s.refs[1],
            s.refs[2],
            s.refs[2] as f64 * 100.0 / all as f64
        );
    }
    Ok(())
}
