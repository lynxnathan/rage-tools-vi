//! `rage clips <archive> <ranges.tsv> [dictionaries]`: read `anim.rpf`'s clip dictionaries.
//!
//! A dictionary is one or two back-to-back system pages; the first stream is the root, whose pointer
//! at `+0x08` names the page map, and whose page-map byte at `+0x08` says how many pages to join.
//! Everything checkable about a dictionary is checked before a keyframe is decoded: each clip states
//! a duration, and each slice states a start, an end and a rate that must reproduce it.

use std::io::Write;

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

/// Whether a page's first 0x88 bytes look like a clip dictionary's header, without joining pages.
pub fn looks_like_dictionary(root: &[u8]) -> bool {
    if root.len() < 0x88 || root[0x10..0x38].iter().any(|byte| *byte != 0) {
        return false;
    }
    let pointer = |at: usize| -> bool {
        let bytes = &root[at..at + 8];
        let value = u64::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7]]);
        value >> 32 == 0 && (value >> 28) & 0xF == 0x5
    };
    pointer(0x08) && pointer(0x38) && pointer(0x48) && pointer(0x70)
}

/// How many system pages the page map states.
fn pages_of(root: &[u8]) -> Option<usize> {
    let bytes = root.get(0x08..0x10)?;
    let value = u64::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7]]);
    let map = (value & 0x0FFF_FFFF) as usize;
    Some(usize::from(*root.get(map + 8)?).clamp(1, 2))
}

/// Reads up to `limit` dictionaries from the archive and checks every clip against its slices.
pub fn read(archive: &std::path::Path, ranges: &str, limit: usize) -> std::io::Result<()> {
    let stored = streams(ranges);
    let mut file = std::fs::File::open(archive)?;
    let stdout = std::io::stdout();
    let mut out = std::io::BufWriter::new(stdout.lock());
    let (mut dictionaries, mut clips, mut slices, mut agree, mut disagree, mut no_slices) = (0, 0, 0, 0, 0, 0);
    for (index, stream) in stored.iter().enumerate() {
        if dictionaries >= limit {
            break;
        }
        let Ok(root) = rage_rpf::decode_stream_in(&mut file, stream.start, stream.end) else {
            continue;
        };
        if !looks_like_dictionary(&root) {
            continue;
        }
        let pages = pages_of(&root).unwrap_or(1);
        if std::env::var("CLIPS_DEBUG").is_ok() {
            eprintln!(
                "  {:#x}: root {} bytes, {} page(s), name ptr {:#x}, buckets {:#x}",
                stream.start,
                root.len(),
                pages,
                u64::from_le_bytes(root[0x38..0x40].try_into().unwrap()) & 0x0FFF_FFFF,
                u64::from_le_bytes(root[0x48..0x50].try_into().unwrap()) & 0x0FFF_FFFF
            );
        }
        // The page-map byte states the page count, but a dictionary's name and bucket array can
        // sit past it, so the run is grown until every header pointer fits inside the pages.
        let mut pages_bytes = root;
        let mut joined = 1;
        loop {
            let furthest = (0x08..=0x70)
                .step_by(8)
                .filter_map(|at| pages_bytes.get(at..at + 8))
                .map(|bytes| {
                    let value = u64::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7]]);
                    if value >> 32 == 0 && (value >> 28) & 0xF == 0x5 {
                        (value & 0x0FFF_FFFF) as usize
                    } else {
                        0
                    }
                })
                .max()
                .unwrap_or(0);
            if furthest < pages_bytes.len() || joined >= pages.max(1) + 2 || joined >= 4 {
                break;
            }
            let Some(next) = stored.get(index + joined) else {
                break;
            };
            let Ok(more) = rage_rpf::decode_stream_in(&mut file, next.start, next.end) else {
                break;
            };
            pages_bytes.extend_from_slice(&more);
            joined += 1;
        }
        let Some(dictionary) = rage_formats::anim::dictionary(&pages_bytes) else {
            continue;
        };
        dictionaries += 1;
        writeln!(
            out,
            "{:#x} {} clip(s) in {} bucket(s): {}",
            stream.start,
            dictionary.clips.len(),
            dictionary.buckets,
            dictionary.name
        )?;
        for clip in &dictionary.clips {
            clips += 1;
            if clip.slices.is_empty() {
                no_slices += 1;
                continue;
            }
            let mut clip_agrees = 0;
            for slice in &clip.slices {
                slices += 1;
                if (slice.duration() - clip.duration).abs() <= 1e-3 {
                    agree += 1;
                    clip_agrees += 1;
                } else {
                    disagree += 1;
                }
            }
            if dictionaries <= 2 {
                writeln!(
                    out,
                    "    {:08x} {:>6.3}s, {} slice(s), {} agree: {}",
                    clip.hash,
                    clip.duration,
                    clip.slices.len(),
                    clip_agrees,
                    clip.path
                )?;
            }
        }
    }
    writeln!(
        out,
        "clips: {dictionaries} dictionaries, {clips} clips, {slices} slices — {agree} reproduce their duration, {disagree} do not, {no_slices} clips carry no slice"
    )?;
    Ok(())
}
