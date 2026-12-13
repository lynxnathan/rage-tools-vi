//! `anim.rpf` clip dictionaries: the names, durations and slice bindings of animation clips.
//!
//! A clip dictionary is a RAGE9 resource whose pages are read as one blob: the page-map pointer at
//! `+0x08` says how many system pages follow, and every other pointer in it is an offset into the
//! joined pages (`pointer − 0x50000000`). What this module reads is the part that can be checked
//! against itself — each clip states a duration, and each of its animation slices states a start, an
//! end and a rate inside its `.anim`; `(end − start) / rate` has to equal the duration, which is the
//! consistency test that says a dictionary was walked correctly before any keyframe is decoded.
//!
//! Layout facts (offsets, strides, the two array headers) follow the clean-room RAGE9 animation
//! specification published under MIT/Apache-2.0 (`Ahmet-Dedeler/rage9-re`, `docs/ANIM_FORMAT.md`);
//! the reader and every check here are this project's own.

/// One animation slice a clip binds: the `.anim` it lives in, and the window inside it.
#[derive(Clone, Copy, Debug, Default)]
pub struct Slice {
    /// Pointer to the `crAnimation` this slice plays, as stored.
    pub animation: u64,
    pub animation_hash: u32,
    /// Seconds inside the animation.
    pub start: f32,
    pub end: f32,
    /// Playback rate; the window covers `(end − start) / rate` seconds of clip time.
    pub rate: f32,
}

impl Slice {
    /// The clip time this slice covers.
    pub fn duration(&self) -> f32 {
        if self.rate.abs() < 1e-6 {
            return 0.0;
        }
        (self.end - self.start) / self.rate
    }
}

/// One clip: what it is called, how long it runs, and the slices it binds.
#[derive(Clone, Debug, Default)]
pub struct Clip {
    /// `joaat32` of the clip's own name.
    pub hash: u32,
    /// The clip's path, when the dictionary carries the string.
    pub path: String,
    pub duration: f32,
    pub slices: Vec<Slice>,
}

/// A whole clip dictionary.
#[derive(Clone, Debug, Default)]
pub struct Dictionary {
    pub name: String,
    /// The name the dictionary states it has, and the number of buckets it stores clips in.
    pub clip_count: usize,
    pub buckets: usize,
    pub clips: Vec<Clip>,
}

/// Reads a pointer word, if it is a system pointer into the joined pages.
fn pointer(pages: &[u8], at: usize) -> Option<usize> {
    let word = pages.get(at..at + 8)?;
    let value = u64::from_le_bytes([word[0], word[1], word[2], word[3], word[4], word[5], word[6], word[7]]);
    if value >> 32 != 0 || (value >> 28) & 0xF != 0x5 {
        return None;
    }
    Some((value & 0x0FFF_FFFF) as usize)
}

fn u16_at(pages: &[u8], at: usize) -> Option<u16> {
    let bytes = pages.get(at..at + 2)?;
    Some(u16::from_le_bytes([bytes[0], bytes[1]]))
}

fn u32_at(pages: &[u8], at: usize) -> Option<u32> {
    let bytes = pages.get(at..at + 4)?;
    Some(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

fn f32_at(pages: &[u8], at: usize) -> Option<f32> {
    let bytes = pages.get(at..at + 4)?;
    Some(f32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

/// A NUL-terminated string at an offset into the pages.
fn string(pages: &[u8], at: usize) -> String {
    let Some(tail) = pages.get(at..) else {
        return String::new();
    };
    let end = tail.iter().position(|byte| *byte == 0).map(|length| at + length).unwrap_or(pages.len());
    pages
        .get(at..end)
        .map(|bytes| String::from_utf8_lossy(bytes).to_string())
        .unwrap_or_default()
}

/// Reads the clip dictionary that starts at offset 0 of these joined pages.
pub fn dictionary(pages: &[u8]) -> Option<Dictionary> {
    // The page map states how many system pages the resource takes; a caller that joined that many
    // streams has the whole thing.
    if pages.len() < 0x88 {
        return None;
    }
    let name_at = pointer(pages, 0x38)?;
    let buckets_at = pointer(pages, 0x48)?;
    let instance_at = pointer(pages, 0x70)?;
    let _ = instance_at;
    let buckets = usize::from(u16_at(pages, 0x50)?);
    let clip_count = usize::from(u16_at(pages, 0x58)?);
    if buckets == 0 || buckets > 65_536 || clip_count == 0 || clip_count > 65_536 {
        return None;
    }
    let mut dictionary = Dictionary {
        name: string(pages, name_at),
        clip_count,
        buckets,
        clips: Vec::with_capacity(clip_count),
    };
    for bucket in 0..buckets {
        let Some(mut node) = pointer(pages, buckets_at + bucket * 8) else {
            continue;
        };
        // Each bucket is a singly-linked list of 24-byte nodes.
        for _ in 0..256 {
            let Some(target) = pointer(pages, node + 8) else {
                break;
            };
            if let Some(clip) = clip_at(pages, target) {
                dictionary.clips.push(clip);
            }
            match pointer(pages, node + 16) {
                Some(next) => node = next,
                None => break,
            }
        }
        if dictionary.clips.len() >= clip_count {
            break;
        }
    }
    Some(dictionary)
}

/// One `crClip` at this offset.
fn clip_at(pages: &[u8], at: usize) -> Option<Clip> {
    let hash = u32_at(pages, at + 0x58)?;
    let duration = f32_at(pages, at + 0x78)?;
    let path_at = pointer(pages, at + 0x28);
    let slices = match pointer(pages, at + 0x68) {
        // The array header: pointer to the slices, `u16` count, `u16` capacity, `u32` zero.
        Some(header) => {
            let count = usize::from(u16_at(pages, header + 8)?);
            let items = pointer(pages, header);
            match items {
                Some(items) if count > 0 && count <= 64 => (0..count)
                    .filter_map(|index| {
                        let slice = items + index * 0x38;
                        Some(Slice {
                            animation: {
                                let bytes = pages.get(slice..slice + 8)?;
                                u64::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7]])
                            },
                            animation_hash: u32_at(pages, slice + 0x08)?,
                            start: f32_at(pages, slice + 0x28)?,
                            end: f32_at(pages, slice + 0x2C)?,
                            rate: f32_at(pages, slice + 0x30)?,
                        })
                    })
                    .collect(),
                _ => Vec::new(),
            }
        }
        None => Vec::new(),
    };
    Some(Clip {
        hash,
        path: path_at.map(|at| string(pages, at)).unwrap_or_default(),
        duration,
        slices,
    })
}
