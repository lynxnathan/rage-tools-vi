//! `rage skelscan <archive> <ranges.tsv> <palette.txt>`: find the skeleton a model's palette
//! belongs to.
//!
//! A model names its bones as `joaat32` hashes, one per local bone, and a skeleton names its bones the
//! same way — so the palette is a *probe* against the archive: every fragment's skeleton that shares
//! most of it is the answer, and the share is the evidence. The walk is by stream, because a fragment
//! keeps its system segment in as many streams as it needs and its record table can reach into the
//! one after.

use rage_formats::{Pointer, Resource, Segment};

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

/// Reads the skeleton a stream starts, growing the run until the header's tables fit.
pub fn read(archive: &std::path::Path, ranges: &str, start: u64) -> Option<rage_formats::skeleton::Skeleton> {
    let stored = streams(ranges);
    let index = stored.iter().position(|stream| stream.start == start)?;
    let mut file = std::fs::File::open(archive).ok()?;
    let mut blob = Vec::new();
    // Grow the run until the header's tables fit: a fragment's skeleton can reach several streams
    // past the one it starts in, so stopping at the first header that merely *looks* like one finds
    // nothing when its record table is still ahead.
    for stream in stored.iter().skip(index).take(8) {
        blob.extend_from_slice(&rage_rpf::decode_stream_in(&mut file, stream.start, stream.end).ok()?);
        if rage_formats::skeleton::find(&blob).is_some() && rage_formats::skeleton::looks_like(&blob[rage_formats::skeleton::find(&blob).unwrap()..]) {
            break;
        }
    }
    let at = rage_formats::skeleton::find(&blob)?;
    let resource = Resource { system: &blob, graphics: &[] };
    rage_formats::skeleton::skeleton_at(&resource, Pointer { segment: Segment::System, offset: at })
}

/// Scans the archive's streams for skeletons, and prints those that share at least `share` of the
/// palette.
pub fn scan(
    archive: &std::path::Path,
    ranges: &str,
    palette: &[u32],
    share: usize,
    quiet: bool,
) -> std::io::Result<()> {
    let wanted: std::collections::HashSet<u32> = palette.iter().copied().collect();
    let stored = streams(ranges);
    let mut file = std::fs::File::open(archive)?;
    let mut found = 0usize;
    let mut best: Vec<(usize, usize, u64, usize)> = Vec::new();
    for (index, stream) in stored.iter().enumerate() {
        let Ok(bytes) = rage_rpf::decode_stream_in(&mut file, stream.start, stream.end) else {
            continue;
        };
        // Only a system segment can hold a skeleton, and those start with engine pointers.
        if !rage_formats::open::starts_resource(&bytes) {
            continue;
        }
        // Every offset with a bone-count-shaped `u16`, not just the first: a segment holds many
        // small numbers, and taking the first one hid the real header behind a false candidate.
        let candidates: Vec<usize> = (0..bytes.len().saturating_sub(0x80))
            .step_by(8)
            .filter(|&at| {
                let count = usize::from(u16::from_le_bytes([bytes[at + 0x6C], bytes[at + 0x6D]]));
                count > 0 && count <= 4096
            })
            .collect();
        if candidates.is_empty() {
            continue;
        }
        // A fragment's system segment can span several streams and its record table reaches into
        // the later ones, so the run is grown until the header fits (or the cap is reached).
        let mut blob = bytes.clone();
        let mut spill = false;
        let mut grown = 0;
        while grown < 8 {
            let fits = candidates.iter().any(|&at| rage_formats::skeleton::looks_like(&blob[at..]));
            if fits {
                break;
            }
            let Some(next) = stored.get(index + 1 + grown) else {
                break;
            };
            let Ok(next) = rage_rpf::decode_stream_in(&mut file, next.start, next.end) else {
                break;
            };
            blob.extend_from_slice(&next);
            grown += 1;
            spill = true;
        }
        let resource = Resource { system: &blob, graphics: &[] };
        let mut header = None;
        for &at in &candidates {
            if !rage_formats::skeleton::looks_like(&blob[at..]) {
                continue;
            }
            if let Some(skeleton) = rage_formats::skeleton::skeleton_at(&resource, Pointer { segment: Segment::System, offset: at }) {
                header = Some((at, skeleton));
                break;
            }
        }
        let Some((at, skeleton)) = header else {
            continue;
        };
        let hit = skeleton.bones.iter().filter(|bone| wanted.contains(&bone.name_hash)).count();
        if hit * 100 >= wanted.len() * share {
            found += 1;
            best.push((hit, skeleton.bones.len(), stream.start, at));
            if !quiet {
                println!(
                    "  {hit}/{} palette bones in a {}-bone skeleton: stream {:#x}, header {:#x}{}",
                    wanted.len(),
                    skeleton.bones.len(),
                    stream.start,
                    at,
                    if spill { " (table spills into the next stream)" } else { "" }
                );
            }
        }
        if index % 20000 == 0 && !quiet {
            eprintln!("  … {index} of {} streams", stored.len());
        }
    }
    best.sort_unstable_by(|a, b| b.0.cmp(&a.0));
    println!(
        "skelscan: {} streams, {found} skeleton(s) sharing {share} % or more of {} palette bones",
        stored.len(),
        wanted.len()
    );
    for (hit, bones, start, at) in best.iter().take(5) {
        println!("  best: {hit} of {} in {bones} bones at {start:#x} ({at:#x})", wanted.len());
    }
    Ok(())
}
