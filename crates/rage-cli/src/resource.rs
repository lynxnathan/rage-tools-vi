//! `rage resource <archive> <ranges.tsv> <start-hex> <system-out> <graphics-out>`.
//!
//! A resource's two segments are cut out of the archive's zlib streams, and which stream the
//! system segment ends at is not written anywhere this project can read — so the split is decided
//! by the parse (`open::open_run_checked`): the run is grown until the resource parses, and then
//! until the resource stops naming bytes it does not hold (`graphics_reach`). Both outputs are
//! what the format readers take, so a resource can be looked at without extracting by hand.

use std::io::Write;

/// Where one stored stream sits, and what it inflates to.
#[derive(Clone, Copy, Debug)]
struct Stored {
    start: u64,
    end: u64,
    decoded: usize,
}

/// The longest run of streams one resource is expected to take.
const LONGEST: usize = 24;

/// The stored streams of a range table, in file order.
fn streams(ranges: &str) -> Vec<Stored> {
    let mut stored = Vec::new();
    for (index, line) in ranges.lines().enumerate() {
        if index == 0 || !line.starts_with("zlib\t") {
            continue;
        }
        let fields: Vec<&str> = line.split('\t').collect();
        let parse = |value: &&str| u64::from_str_radix(value.trim_start_matches("0x"), 16);
        let (Some(start), Some(end)) = (fields.get(1), fields.get(2)) else {
            continue;
        };
        if let (Ok(start), Ok(end)) = (parse(start), parse(end)) {
            let decoded = fields.get(4).and_then(|v| v.parse().ok()).unwrap_or(0);
            stored.push(Stored { start, end, decoded });
        }
    }
    stored
}

/// Opens the resource that starts at `start`, with the split the parse chose.
/// The page counts a resource states at its page map: `(system, graphics)`.
fn page_map_counts(first_page: &[u8]) -> Option<(u8, u8)> {
    let pointer = u64::from_le_bytes(first_page.get(8..16)?.try_into().ok()?);
    if pointer >> 28 != 5 {
        return None;
    }
    let at = (pointer & 0x0FFF_FFFF) as usize;
    let system = *first_page.get(at + 8)?;
    let graphics = *first_page.get(at + 9)?;
    (1..=32).contains(&system).then_some((system, graphics))
}

pub fn open(archive: &std::path::Path, ranges: &str, start: u64) -> std::io::Result<rage_formats::open::Opened> {
    let stored = streams(ranges);
    let Some(first) = stored.iter().position(|s| s.start == start) else {
        return Err(std::io::Error::other(format!("{start:#x} is not a stored stream of that table")));
    };
    let mut file = std::fs::File::open(archive)?;
    let mut decoded: Vec<Vec<u8>> = Vec::new();
    for stored in stored.iter().skip(first).take(LONGEST) {
        match rage_rpf::decode_stream_in(&mut file, stored.start, stored.end) {
            Ok(bytes) => decoded.push(bytes),
            Err(_) => break,
        }
    }
    if decoded.is_empty() {
        return Err(std::io::Error::other("the first stream did not inflate"));
    }
    // The resource states its own extent: a page map pointer at `+8` names a table whose byte `+8` is
    // the number of system pages and byte `+9` the number of graphics pages, and those pages are the
    // streams that follow, back to back. Cutting by the counts instead of by "does it parse" is what
    // separates one resource from the next — the brute-force search over splits is the fallback.
    if let Some((system_pages, graphics_pages)) = page_map_counts(&decoded[0]) {
        let wanted = usize::from(system_pages) + usize::from(graphics_pages);
        if wanted > 0 && wanted <= LONGEST && wanted <= decoded.len() {
            let system: Vec<u8> = decoded[..usize::from(system_pages)].concat();
            let graphics: Vec<u8> = decoded[usize::from(system_pages)..wanted].concat();
            let opened = rage_formats::open::Opened {
                system,
                graphics,
                consumed: wanted,
                system_streams: usize::from(system_pages),
            };
            // The page map is the resource's own statement of where it ends, so the cut stands even
            // when this project cannot yet name what it cut: a fragment (bounds plus skeleton) is
            // exactly such a shape.
            return Ok(opened);
        }
    }
    // A dictionary parses as one; a fragment does not, so the skeleton header is the second way a
    // resource recognises itself — without it a fragment is never cut out of its neighbours.
    let probe = |r: &rage_formats::Resource| {
        rage_formats::identify(r) != rage_formats::Container::Unknown
            || rage_formats::skeleton::looks_like(r.system)
            // A clip dictionary is a third shape this project reads and `identify` does not name.
            || crate::clips::looks_like_dictionary(r.system)
    };
    let needs_more = |r: &rage_formats::Resource| {
        rage_formats::graphics_reach(r).is_some_and(|reach| reach > r.graphics.len())
    };
    let Some(opened) = rage_formats::open::open_run_checked(&decoded, probe, rage_formats::open::starts_resource, needs_more) else {
        return Err(std::io::Error::other("no split of those streams parses as a resource"));
    };
    if let Some(reach) = rage_formats::graphics_reach(&opened.resource()) {
        if reach > opened.graphics.len() {
            return Err(std::io::Error::other(format!(
                "graphics is {:#x} bytes but the resource names {reach:#x}: the run ends inside it",
                opened.graphics.len()
            )));
        }
    }
    Ok(opened)
}

/// Extracts the resource that starts at `start`, and says what it took.
pub fn extract(
    archive: &std::path::Path,
    ranges: &str,
    start: u64,
    system_out: &std::path::Path,
    graphics_out: &std::path::Path,
) -> std::io::Result<()> {
    let opened = open(archive, ranges, start)?;
    std::fs::write(system_out, &opened.system)?;
    std::fs::write(graphics_out, &opened.graphics)?;
    let report = rage_formats::identify(&opened.resource());
    let reach = rage_formats::graphics_reach(&opened.resource());
    let stdout = std::io::stdout();
    let mut out = std::io::BufWriter::new(stdout.lock());
    writeln!(
        out,
        "resource {start:#x}: {:?}; {} stream(s), {} of them system; system {:#x} bytes, graphics {:#x} bytes, reach {}",
        report,
        opened.consumed,
        opened.system_streams,
        opened.system.len(),
        opened.graphics.len(),
        reach.map_or("none".to_string(), |r| format!("{r:#x}"))
    )?;
    // A graphics segment shorter than what the structures name is the failure this command
    // exists to make visible, so it is said out loud rather than left to the caller.
    if reach.is_some_and(|r| r > opened.graphics.len()) {
        return Err(std::io::Error::other(format!(
            "graphics is {:#x} bytes but the resource names {:#x}: the run ends inside it",
            opened.graphics.len(),
            reach.unwrap_or(0)
        )));
    }
    Ok(())
}
