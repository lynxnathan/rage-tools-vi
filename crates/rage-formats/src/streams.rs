//! A resource as it streams in: a run of streams, one zlib stream each.
//!
//! The archive index lists streams in file order, and a resource is a run of them:
//! its system streams then its graphics streams, each segment rounded up to a page
//! size (`0x40000` and `0x70000` were seen on `data.rpf 0x9db010`). Reading one stream
//! as "the resource" truncates every large one — that is what made a 108-object
//! dictionary look broken — so this module is the single place that decides where a
//! segment ends.
//!
//! It also carries the case that matters for loaders: **a stream may be absent**.
//! The assets arrive streamed, so a reader is handed the streams it has and has to say
//! which bytes it could not see rather than read zeros as data. [`Coverage`] does
//! that: the bytes that are present, and the ranges of the segment they do not cover.

/// One stream as the archive stored it: an offset range in the archive, and how many
/// bytes it inflates to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stream {
    /// First byte of the stream in the archive.
    pub start: u64,
    /// One past its last byte.
    pub end: u64,
    /// What the stream inflates to.
    pub decoded: usize,
}

impl Stream {
    pub fn stored(&self) -> u64 {
        self.end.saturating_sub(self.start)
    }
}

/// Why a segment could not be assembled.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Shortfall {
    /// The streams hold fewer bytes than the segment declares.
    Short { declared: usize, held: usize, streams: usize },
    /// The streams hold more: the declared size ends inside a stream, which no page
    /// boundary explains, so the declared size or the stream list is wrong.
    Past { declared: usize, held: usize, streams: usize },
}

impl std::fmt::Display for Shortfall {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Shortfall::Short { declared, held, streams } => write!(
                f,
                "{streams} stream(s) hold {held} bytes, the segment declares {declared}"
            ),
            Shortfall::Past { declared, held, streams } => write!(
                f,
                "{streams} stream(s) hold {held} bytes, past the declared {declared}"
            ),
        }
    }
}

impl std::error::Error for Shortfall {}

/// Joins decoded streams into one segment of exactly `declared` bytes.
///
/// A segment's last stream is only as full as the segment is: streams are read until
/// the declared size is reached, and the first one that would cross it is cut. That is
/// the shape the archive shows — the *stored* stream is a whole page even when the
/// decoded segment ends early — so a stream past the declared size is cut rather than
/// refused, but a run that never reaches it is an error.
pub fn assemble(streams: &[Vec<u8>], declared: usize) -> Result<Vec<u8>, Shortfall> {
    let held: usize = streams.iter().map(Vec::len).sum();
    if held < declared {
        return Err(Shortfall::Short {
            declared,
            held,
            streams: streams.len(),
        });
    }
    let mut out = Vec::with_capacity(declared);
    for stream in streams {
        let take = (declared - out.len()).min(stream.len());
        out.extend_from_slice(&stream[..take]);
        if out.len() == declared {
            break;
        }
    }
    Ok(out)
}

/// The bytes a reader has, and the ranges of the segment it does not.
///
/// A missing stream is not an error for a loader: it means the asset has not arrived
/// yet, or that the archive listed a stream this build cannot inflate. Either way the
/// honest answer is the coverage, so a decoder can refuse only the structures that
/// reach into a hole instead of reading zeros as data.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Coverage {
    pub bytes: Vec<u8>,
    /// Sorted, non-overlapping ranges of `bytes` that no stream filled.
    pub missing: Vec<std::ops::Range<usize>>,
}

impl Coverage {
    /// Whether every byte of `range` was delivered.
    pub fn has(&self, range: std::ops::Range<usize>) -> bool {
        !self
            .missing
            .iter()
            .any(|hole| hole.start < range.end && range.start < hole.end)
    }
}

/// Assembles the streams that are present, zero-filling the ones that are not, and
/// lists the zero-filled ranges. `streams` is positionally the run: `None` is a
/// stream the caller could not inflate.
pub fn assemble_streaming(streams: &[Option<Vec<u8>>], declared: usize) -> Coverage {
    let mut bytes = Vec::with_capacity(declared);
    let mut missing = Vec::new();
    for stream in streams {
        if bytes.len() >= declared {
            break;
        }
        let want = declared - bytes.len();
        match stream {
            Some(bytes_in) => {
                let take = want.min(bytes_in.len());
                bytes.extend_from_slice(&bytes_in[..take]);
                if take < want {
                    // The stream ran short before the segment did: the rest is a hole.
                    let start = bytes.len();
                    bytes.resize(bytes.len() + (want - take), 0);
                    missing.push(start..bytes.len());
                }
            }
            None => {
                let start = bytes.len();
                bytes.resize(bytes.len() + want, 0);
                missing.push(start..bytes.len());
            }
        }
    }
    Coverage { bytes, missing }
}

/// Splits one resource's streams into its system and graphics segments.
///
/// `system` is the declared size of the first segment; everything the resource
/// declares after it is graphics.
pub fn split(streams: &[Vec<u8>], system: usize, total: usize) -> Result<(Vec<u8>, Vec<u8>), Shortfall> {
    let all = assemble(streams, total)?;
    if system > all.len() {
        return Err(Shortfall::Short {
            declared: total,
            held: all.len(),
            streams: streams.len(),
        });
    }
    let (system_bytes, graphics_bytes) = all.split_at(system);
    Ok((system_bytes.to_vec(), graphics_bytes.to_vec()))
}

/// The streams one resource is made of, given the archive's stream list in file order.
///
/// `streams` are the streams, already filtered to compressed ones (`zlib`), in the
/// order the index lists them. A resource's first stream is the one that starts at
/// `at`; the run continues while the sizes still fall short of `total`.
pub fn run_from(streams: &[Stream], at: u64, total: usize) -> Vec<Stream> {
    let Some(first) = streams.iter().position(|p| p.start == at) else {
        return Vec::new();
    };
    let mut run = Vec::new();
    let mut held = 0usize;
    for stream in &streams[first..] {
        if held >= total {
            break;
        }
        run.push(*stream);
        held += stream.decoded;
    }
    run
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stream(len: usize) -> Vec<u8> {
        (0..len).map(|i| i as u8).collect()
    }

    #[test]
    fn a_segment_is_read_until_its_declared_size_and_the_last_page_is_cut() {
        let streams = [stream(0x40000), stream(0x89f0), stream(0x70000)];
        // system 0x489f0 = the first two streams, in full
        let system = assemble(&streams[..2], 0x489f0).unwrap();
        assert_eq!(system.len(), 0x489f0);
        assert_eq!(system[0x40000], 0);
        // a segment that ends inside a page takes only what it declares
        let cut = assemble(&streams[..1], 0x1000).unwrap();
        assert_eq!(cut.len(), 0x1000);
    }

    #[test]
    fn a_run_that_never_reaches_the_declared_size_is_an_error_not_a_short_read() {
        let streams = [stream(64), stream(64)];
        let err = assemble(&streams, 200).unwrap_err();
        assert_eq!(err, Shortfall::Short { declared: 200, held: 128, streams: 2 });
        assert!(err.to_string().contains("128 bytes"));
    }

    #[test]
    fn two_segments_split_where_the_declared_system_size_ends() {
        let streams = [stream(0x40), stream(0x20)];
        let (system, graphics) = split(&streams, 0x30, 0x60).unwrap();
        assert_eq!(system.len(), 0x30);
        assert_eq!(graphics.len(), 0x30);
        assert_eq!(graphics[0], 0x30);
    }

    #[test]
    fn the_run_starts_at_the_named_stream_and_stops_when_it_has_enough() {
        let streams = [
            Stream { start: 0x100, end: 0x140, decoded: 0x40000 },
            Stream { start: 0x150, end: 0x190, decoded: 0x89f0 },
            Stream { start: 0x1a0, end: 0x200, decoded: 0x70000 },
            Stream { start: 0x210, end: 0x240, decoded: 0x1000 },
        ];
        let run = run_from(&streams, 0x100, 0x489f0);
        assert_eq!(run.len(), 2, "the first two pages are 0x489f0");
        assert_eq!(run[1].decoded, 0x89f0);
        assert!(run_from(&streams, 0x999, 0x10).is_empty(), "no stream there");
    }
}
