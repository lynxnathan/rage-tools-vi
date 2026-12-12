//! Opening a resource whose segment sizes are not readable.
//!
//! Two ways to know where a resource's system segment ends and its graphics segment
//! begins. The first is the archive entry's page flags (`RpfResourcePageFlags`, in the
//! reference tools: a size shift and nine multipliers, and the version in bits 28–31).
//! That is exact and this project cannot use it yet: `data.rpf`'s entry table is not
//! readable as plain entries, so the declared sizes are not available.
//!
//! The second is to let the parse decide. The streams of one resource are consecutive —
//! its system pages, then its graphics pages — so every split point is a hypothesis, and
//! a split is right when what is on the far side of it *parses*: a dictionary whose
//! object array resolves and whose first object is a drawable. One small prop's page run
//! has exactly two streams, but a large resource has several, and the split between
//! segments is not visible in the sizes (a system segment is not padded to a page size
//! the way the graphics segment is).
//!
//! So this module puts the hypothesis in one place: try each split, keep the one whose
//! resource parses, and report the streams it used. A resource that parses under no
//! split is reported as such, which is the honest answer for a format this project is
//! still learning.

/// A resource's two segments, assembled from however many streams each takes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Opened {
    pub system: Vec<u8>,
    pub graphics: Vec<u8>,
    /// How many streams the resource used, system first.
    pub consumed: usize,
    /// The streams the system segment took, and how many of them.
    pub system_streams: usize,
}

impl Opened {
    /// The resource these bytes make.
    pub fn resource(&self) -> crate::Resource<'_> {
        crate::Resource {
            system: &self.system,
            graphics: &self.graphics,
        }
    }
}

/// Opens the resource that starts at `streams[0]`, using `probe` to judge each split.
///
/// Every split of the stream run is tried — system = the first `k`, graphics = the rest —
/// and the first `k` whose resource satisfies `probe` wins. `k` from 1 to the whole run,
/// so a resource with no graphics segment is also expressible.
pub fn open(streams: &[Vec<u8>], probe: impl Fn(&crate::Resource) -> bool) -> Option<Opened> {
    for split in 1..=streams.len() {
        let system: Vec<u8> = streams[..split].concat();
        let graphics: Vec<u8> = streams[split..].concat();
        let candidate = Opened {
            system,
            graphics,
            consumed: streams.len(),
            system_streams: split,
        };
        if probe(&candidate.resource()) {
            return Some(candidate);
        }
    }
    None
}

/// The same, trying longer runs first: adds streams one at a time until a split parses.
///
/// A stream run is not known to be one resource's: the next resource starts where this
/// one's streams end. So the run is grown from the first stream, and the shortest run
/// that parses is the resource — the first answer that works is also the smallest, so a
/// resource is not made to swallow its neighbour.
/// Whether a stream's first bytes look like a resource's system segment: an engine
/// pointer (`0x5000_0000`-segment, high word zero) among the first words. A graphics
/// stream starts with index or buffer data and does not.
pub fn starts_resource(bytes: &[u8]) -> bool {
    bytes.chunks_exact(8).take(16).any(|word| {
        let value = u64::from_le_bytes([word[0], word[1], word[2], word[3], word[4], word[5], word[6], word[7]]);
        let segment = (value >> 28) as u8;
        word[7] == 0 && (segment == 0x05 || segment == 0x06) && value & 0x0FFF_FFFF != 0
    })
}

pub fn open_run(
    streams: &[Vec<u8>],
    probe: impl Fn(&crate::Resource) -> bool,
    starts_resource: impl Fn(&[u8]) -> bool,
) -> Option<Opened> {
    open_run_checked(streams, probe, starts_resource, |_| false)
}

/// As [`open_run`], and keeps growing while `needs_more` says the resource is incomplete.
///
/// A graphics segment is written in as many streams as it takes, and the resource parses
/// before the last of them arrives: the structures name bytes the segment does not hold
/// yet. `needs_more` is that question asked of a parsed resource — for a drawable
/// dictionary, "does any geometry name a byte past the graphics segment?".
pub fn open_run_checked(
    streams: &[Vec<u8>],
    probe: impl Fn(&crate::Resource) -> bool,
    starts_resource: impl Fn(&[u8]) -> bool,
    needs_more: impl Fn(&crate::Resource) -> bool,
) -> Option<Opened> {
    let mut len = (1..=streams.len()).find(|&len| open(&streams[..len], &probe).is_some())?;
    // The run that parsed may be only the system segment: a graphics segment is not
    // needed to parse a dictionary, only to read its buffers. Take the streams that
    // follow for as long as they are not a resource of their own — the point at which
    // they are is where this one ends and the next begins.
    // The run that parsed may be only the system segment: a graphics segment is needed to
    // read a dictionary's buffers, not to parse its tree. Take the streams after it until
    // one of them starts a resource — that is where this one ends and the next begins,
    // whether or not that next one parses on its own (a dictionary whose LOD list sits in
    // its second page does not) — or until the resource names bytes it does not hold.
    // Take the streams after it while they are not a resource of their own — and, when
    // the resource names bytes it does not hold yet, even then: a graphics segment can be
    // written as several streams and its continuation need not look unlike a resource.
    while len < streams.len() {
        let incomplete = open(&streams[..len], &probe).is_some_and(|o| needs_more(&o.resource()));
        if !incomplete && starts_resource(&streams[len]) {
            break;
        }
        if open(&streams[..len + 1], &probe).is_none() {
            break;
        }
        len += 1;
    }
    let mut opened = open(&streams[..len], &probe)?;
    opened.consumed = len;
    Some(opened)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Pointer, Segment};

    /// A system segment holding one `pgObjectArray` of one pointer, and a drawable that
    /// parses: a centre, bounds and four empty LOD lists.
    fn drawable_system(size: usize) -> Vec<u8> {
        let mut system = vec![0u8; size.max(0x40) + 0x80];
        let put = |system: &mut Vec<u8>, at: usize, value: u64| {
            system[at..at + 8].copy_from_slice(&value.to_le_bytes());
        };
        // dictionary: a pgObjectArray at 0x30 with one item, at 0x38.
        put(&mut system, 0x30, 0x5000_0038);
        system[0x38..0x3A].copy_from_slice(&1u16.to_le_bytes());
        system[0x3A..0x3C].copy_from_slice(&1u16.to_le_bytes());
        put(&mut system, 0x3C, 0x5000_0060);
        // drawable at 0x60: centre, bounds, no LOD lists.
        for offset in [0x20, 0x30, 0x40] {
            put(&mut system, 0x60 + offset, 0);
        }
        system
    }

    #[test]
    fn the_split_that_parses_is_the_one_that_is_kept() {
        let streams = vec![drawable_system(0x80), vec![0xAB; 0x40], vec![0xCD; 0x40]];
        let probe = |r: &crate::Resource| {
            let pointers = r.object_array(Pointer { segment: Segment::System, offset: 0x30 });
            pointers.is_some_and(|p| !p.is_empty())
        };
        let opened = open(&streams, probe).expect("a split parses");
        assert_eq!(opened.system_streams, 1);
        assert_eq!(opened.system, streams[0]);
        assert_eq!(opened.graphics.len(), 0x80);
    }

    #[test]
    fn a_graphics_stream_is_taken_too_unless_it_is_a_resource_of_its_own() {
        // The system segment parses on its own; the stream after it does not, so it is
        // this resource's graphics segment and belongs to it.
        let mut next_dictionary = drawable_system(0x80);
        next_dictionary[0x3C..0x44].copy_from_slice(&0x5000_0060u64.to_le_bytes());
        let streams = vec![drawable_system(0x80), vec![0x11; 0x40], next_dictionary];
        let probe = |r: &crate::Resource| {
            r.object_array(Pointer { segment: Segment::System, offset: 0x30 })
                .is_some_and(|p| !p.is_empty())
        };
        let opened = open_run(&streams, probe, starts_resource).expect("the run parses");
        assert_eq!(opened.consumed, 2, "the graphics stream was taken with it");
        assert_eq!(opened.system_streams, 1);
        assert_eq!(opened.graphics.len(), 0x40);
    }

    #[test]
    fn a_run_with_no_split_that_parses_is_reported_rather_than_guessed() {
        let streams = vec![vec![0u8; 0x40], vec![0u8; 0x40]];
        let opened = open(&streams, |_| false);
        assert!(opened.is_none());
    }
}
