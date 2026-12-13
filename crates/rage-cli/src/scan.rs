//! `rage scan <archive> <ranges.tsv>`: how much of an archive the readers explain.
//!
//! The range table is the Python layer's product: every stored stream in file order, with
//! what it inflates to. This walks those streams as runs, hands each run to
//! `rage_formats::open::open_run`, and counts what came back: resources by container kind,
//! the streams they consumed, and the streams left over that no reader explains yet. The
//! point is to have one number that moves when a reader is added, not a claim.

use std::collections::BTreeMap;
use std::io::Write;

/// One stored stream from the range table.
#[derive(Clone, Copy, Debug)]
struct Stored {
    start: usize,
    end: usize,
    decoded: usize,
}

/// The longest run of streams one resource is expected to take.
const LONGEST: usize = 12;

pub fn scan(archive: &std::path::Path, ranges: &str) -> std::io::Result<()> {
    // The archive is read one stream at a time: a 20 GB archive does not fit in memory,
    // and the whole-file read is what took the machine down on the first `story000` scan.
    let mut file = std::fs::File::open(archive)?;
    let mut stored: Vec<Stored> = Vec::new();
    for (index, line) in ranges.lines().enumerate() {
        if index == 0 || !line.starts_with("zlib\t") {
            continue;
        }
        let fields: Vec<&str> = line.split('\t').collect();
        let parse = |value: &&str| usize::from_str_radix(value.trim_start_matches("0x"), 16);
        let range = match (fields.get(1), fields.get(2)) {
            (Some(start), Some(end)) => (parse(start), parse(end)),
            _ => continue,
        };
        if let (Ok(start), Ok(end)) = range {
            let decoded = fields.get(4).and_then(|v| v.parse().ok()).unwrap_or(0);
            stored.push(Stored { start, end, decoded });
        }
    }

    let stdout = std::io::stdout();
    let mut out = std::io::BufWriter::new(stdout.lock());
    let mut kinds: BTreeMap<String, usize> = BTreeMap::new();
    let mut resources = 0usize;
    let mut consumed = 0usize;
    let mut system_only = 0usize;
    let mut unexplained = 0usize;
    let mut unread = 0usize;
    let mut unexplained_bytes = 0usize;
    let mut pos = 0usize;

    let mut decode = |file: &mut std::fs::File, at: usize| -> Option<Vec<u8>> {
        let s = stored[at];
        rage_rpf::decode_stream_in(file, s.start as u64, s.end as u64).ok()
    };
    let looks_like_system = rage_formats::open::starts_resource;

    while pos < stored.len() {
        let mut decoded: Vec<Vec<u8>> = Vec::new();
        let mut opened = None;
        match decode(&mut file, pos) {
            Some(first) if looks_like_system(&first) => {
                decoded.push(first);
                for len in 2..=LONGEST.min(stored.len() - pos) {
                    let Some(bytes) = decode(&mut file, pos + len - 1) else {
                        break;
                    };
                    decoded.push(bytes);
                    if decoded.len() >= 2
                        && rage_formats::identify(&rage_formats::Resource {
                            system: &decoded[0],
                            graphics: &[],
                        }) != rage_formats::Container::Unknown
                        && decoded.len() >= LONGEST.min(4)
                    {
                        break;
                    }
                }
            }
            _ => {}
        }
        if !decoded.is_empty() {
            let probe = |r: &rage_formats::Resource| {
                rage_formats::identify(r) != rage_formats::Container::Unknown
            };
            let needs_more = |r: &rage_formats::Resource| {
                rage_formats::graphics_reach(r).is_some_and(|reach| reach > r.graphics.len())
            };
            opened = rage_formats::open::open_run_checked(&decoded, probe, looks_like_system, needs_more);
        }
        match opened {
            Some(found) => {
                let report = rage_formats::identify_report(&found.resource());
                let kind = format!("{:?}", report.kind);
                writeln!(
                    out,
                    "resource\t0x{:x}\t{kind}\tobjects={}\tparsed={}\tconvincing={}\tstreams={}",
                    stored[pos].start, report.objects, report.parsed, report.convincing, found.consumed
                )?;
                *kinds.entry(kind).or_default() += 1;
                resources += 1;
                if found.graphics.is_empty() {
                    system_only += 1;
                }
                consumed += found.consumed;
                pos += found.consumed;
            }
            None => {
                // A stream that starts like a resource's system segment but parses under
                // no reader is the interesting leftover: a kind this project has not
                // learned yet, named by where it starts.
                if decoded.first().is_some_and(|first| looks_like_system(first)) {
                    unread += 1;
                    writeln!(out, "unread\t0x{:x}", stored[pos].start)?;
                }
                unexplained += 1;
                unexplained_bytes += stored[pos].decoded;
                pos += 1;
            }
        }
    }

    writeln!(out, "streams\t{}", stored.len())?;
    writeln!(out, "resources\t{resources}")?;
    for (kind, count) in &kinds {
        writeln!(out, "kind\t{kind}\t{count}")?;
    }
    writeln!(out, "system_only\t{system_only}")?;
    writeln!(out, "streams_consumed\t{consumed}")?;
    writeln!(out, "resources_unread\t{unread}")?;
    writeln!(out, "streams_unexplained\t{unexplained}")?;
    writeln!(out, "bytes_unexplained\t{unexplained_bytes}")?;
    let explained = if stored.is_empty() { 0.0 } else {
        consumed as f64 * 100.0 / stored.len() as f64
    };
    writeln!(out, "explained_pct\t{explained:.1}")?;
    out.flush()
}
