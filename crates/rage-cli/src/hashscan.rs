//! `rage hashscan <archive> <ranges.tsv> <hashes.txt> [min-hits]`: where a set of `joaat32`s
//! appears in an archive.
//!
//! A model's palette names bones; when a skeleton does not hold them, the question becomes *what
//! does* — an equipment table, a fragment's own bone list, a meta file. This counts, per stream, how
//! many of the wanted hashes it holds, so the structure that names them can be found by frequency
//! rather than by guessing which archive to open.

use std::collections::HashMap;

/// One stored stream, from the range table.
#[derive(Clone, Copy, Debug)]
struct Stored {
    start: u64,
    end: u64,
}

fn streams(ranges: &str) -> Vec<Stored> {
    let mut stored = Vec::new();
    for (index, line) in ranges.lines().enumerate() {
        if index == 0 || !line.starts_with("zlib\t") {
            continue;
        }
        let fields: Vec<&str> = line.split('\t').collect();
        let parse = |value: &&str| u64::from_str_radix(value.trim_start_matches("0x"), 16);
        if let (Some(start), Some(end)) = (fields.get(1), fields.get(2)) {
            if let (Ok(start), Ok(end)) = (parse(start), parse(end)) {
                stored.push(Stored { start, end });
            }
        }
    }
    stored
}

/// Every stream holding at least `minimum` of the hashes, with where and what surrounds them.
pub fn scan(
    archive: &std::path::Path,
    ranges: &str,
    hashes: &[u32],
    minimum: usize,
    context: usize,
    window: usize,
    clustered: usize,
) -> std::io::Result<()> {
    let wanted: HashMap<[u8; 4], u32> = hashes.iter().map(|hash| (hash.to_le_bytes(), *hash)).collect();
    let stored = streams(ranges);
    let mut file = std::fs::File::open(archive)?;
    let mut reported = 0usize;
    let mut histogram: HashMap<usize, usize> = HashMap::new();
    for stream in &stored {
        let Ok(bytes) = rage_rpf::decode_stream_in(&mut file, stream.start, stream.end) else {
            continue;
        };
        let mut found: Vec<(usize, u32)> = Vec::new();
        for at in (0..bytes.len().saturating_sub(4)).step_by(4) {
            let word = [bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]];
            if let Some(hash) = wanted.get(&word) {
                found.push((at, *hash));
            }
        }
        if found.is_empty() {
            continue;
        }
        // A word match on its own is weak — dense float data matches often. A *cluster* is what a
        // name table looks like: several wanted hashes within a small window.
        let mut dense: Vec<usize> = Vec::new();
        for (index, (at, _)) in found.iter().enumerate() {
            let near = found[index..].iter().take_while(|(other, _)| other - at <= window).count();
            if near >= clustered {
                dense.push(*at);
            }
        }
        if dense.is_empty() {
            continue;
        }
        *histogram.entry(found.len()).or_default() += 1;
        if dense.len() < minimum {
            continue;
        }
        reported += 1;
        println!(
            "stream {:#x}: {} hash(es), {} clustered (>= {clustered} within {window} bytes), first cluster at {:#x}",
            stream.start,
            found.len(),
            dense.len(),
            dense[0]
        );
        if context > 0 {
            for (at, hash) in found.iter().take(context) {
                let from = at.saturating_sub(16);
                let to = (at + 20).min(bytes.len());
                let window: Vec<String> = bytes[from..to].iter().map(|byte| format!("{byte:02x}")).collect();
                println!("   {hash:#010x} at {at:#06x}: {}", window.join(" "));
            }
        }
    }
    let mut spread: Vec<(usize, usize)> = histogram.into_iter().collect();
    spread.sort_unstable();
    println!("hashscan: {} streams, {reported} with {minimum} or more", stored.len());
    let spread: Vec<String> = spread.iter().map(|(count, streams)| format!("{count}→{streams}")).collect();
    println!("  streams by hits: {}", spread.join(", "));
    Ok(())
}
