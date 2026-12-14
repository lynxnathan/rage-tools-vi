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

/// One binding of a clip: the animation a slice names, the block that carries its frames, and the
/// window of animation time the slice plays.
///
/// A clip's tracks are the **union of all its bindings**, first binding winning for a given
/// `(bone, kind)`. A single animation is one level of detail of the pose and carries only part of it,
/// so posing from the first binding alone moves a third of the bones.
#[derive(Clone, Debug)]
pub struct Piece {
    pub animation: Animation,
    pub block: Block,
    pub slice: Slice,
}

impl Piece {
    /// Seconds between two stored frames: the samples are the endpoints, `frames - 1` intervals.
    pub fn step(&self) -> f32 {
        if self.animation.frames > 1 {
            self.animation.duration / f32::from(self.animation.frames - 1)
        } else {
            0.0
        }
    }

    /// The clock the clip states turns animation seconds into clip seconds; the window is in
    /// animation time, so a clip second has to be carried through the rate first.
    pub fn frame_at_clip(&self, clip_seconds: f32) -> Option<usize> {
        let rate = if self.slice.rate.abs() > 1e-6 { self.slice.rate } else { 1.0 };
        self.frame_at(self.slice.start + clip_seconds * rate)
    }

    /// The stored frame that plays at `seconds` of animation time, when the window covers it.
    pub fn frame_at(&self, seconds: f32) -> Option<usize> {
        let step = self.step();
        if step <= 0.0 || seconds < self.slice.start - 1e-4 || seconds > self.slice.end + 1e-4 {
            return None;
        }
        let frame = ((seconds - self.slice.start) / step).round();
        let frame = frame.max(0.0).min(f32::from(self.animation.frames.saturating_sub(1)));
        Some(frame as usize)
    }
}

/// The pieces a clip plays, in binding order.
pub fn pieces(pages: &[u8], clip: &Clip) -> Vec<Piece> {
    let mut out = Vec::with_capacity(clip.slices.len());
    for slice in &clip.slices {
        let Some(pointer) = crate::Pointer::decode(slice.animation) else {
            continue;
        };
        let Some(animation) = animation(pages, pointer.offset) else {
            continue;
        };
        let Some(block) = animation.blocks.first().cloned() else {
            continue;
        };
        out.push(Piece { animation, block, slice: *slice });
    }
    out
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

// ---------------------------------------------------------------------------------------------
// `crAnimation` and its sequence blocks: the keyframes behind a clip.
//
// The layout facts (header offsets, the block's memory map, the eleven channel classes and their
// descriptors) are the clean-room spec's; the reader, the walking order and every check are ours.
// The checks come first, because they are what says the walk is right before any picture exists:
// the class descriptors must account for exactly the block's `data_off`, and a static quaternion
// channel must decode to a unit vector.
// ---------------------------------------------------------------------------------------------

/// One track of an animation: which bone, which property, and what kind of value it carries.
#[derive(Clone, Copy, Debug, Default)]
pub struct Track {
    /// `joaat32` of the bone name (`0` is the root/mover).
    pub bone: u32,
    /// `joaat32` of the track semantic, e.g. `bonerotation` = `0x98E1750C`.
    pub kind: u32,
    /// `0` quaternion, `2` vector3, `4` float.
    pub value_type: u32,
}

/// One class descriptor of a sequence block.
#[derive(Clone, Debug)]
pub enum Channel {
    /// Class 0: a constant quaternion (three stored, `w` reconstructed).
    StaticQuaternion { track: usize, x: f32, y: f32, z: f32 },
    /// Class 1: a constant vector.
    StaticVector { track: usize, value: [f32; 3] },
    /// Class 2: a constant float.
    StaticFloat { track: usize, value: f32 },
    /// Class 4: per-frame quantised float, read from the block's frame bitstream.
    Quantized { track: usize, slot: u16, bits: u32, quantum: f32, offset: f32 },
    /// Class 5: a lookup table indexed per frame.
    Lookup { track: usize, index_bits: u32, value_bits: u32, quantum: f32, offset: f32, table: Vec<f32>, slot: u16 },
    /// Class 7: a quaternion component reconstructed from the three stored ones, then normalised.
    Reconstruct { track: usize, slot: u16 },
    /// Class 10: a self-contained second-order delta curve, one value per frame.
    Delta { track: usize, slot: u16, curve: Curve },
}

impl Channel {
    /// Which track this channel drives.
    pub fn track(&self) -> usize {
        match self {
            Channel::StaticQuaternion { track, .. }
            | Channel::StaticVector { track, .. }
            | Channel::StaticFloat { track, .. }
            | Channel::Quantized { track, .. }
            | Channel::Lookup { track, .. }
            | Channel::Reconstruct { track, .. }
            | Channel::Delta { track, .. } => *track,
        }
    }
}

/// One sequence block: a run of frames and the channels that describe them.
#[derive(Clone, Debug, Default)]
pub struct Block {
    pub frames: u16,
    pub frame_stride: u16,
    pub bits_per_frame: u16,
    pub classes: u8,
    pub channels: Vec<Channel>,
    /// Where the per-frame bitstream starts, and how long it is.
    pub stream_at: usize,
    pub stream_len: usize,
    /// Classes this reader walks but does not decode yet, with their counts.
    pub undecoded: Vec<(u8, usize)>,
    /// The walk's own check: descriptor bytes seen, against the block's `data_off`.
    pub descriptors: usize,
    pub data_off: usize,
}

/// A whole animation: its frame count, tracks and blocks.
#[derive(Clone, Debug, Default)]
pub struct Animation {
    pub name: String,
    pub frames: u16,
    pub duration: f32,
    pub tracks: Vec<Track>,
    pub blocks: Vec<Block>,
}

fn u16le(pages: &[u8], at: usize) -> Option<u16> {
    let bytes = pages.get(at..at + 2)?;
    Some(u16::from_le_bytes([bytes[0], bytes[1]]))
}

fn u32le(pages: &[u8], at: usize) -> Option<u32> {
    let bytes = pages.get(at..at + 4)?;
    Some(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

fn u8le(pages: &[u8], at: usize) -> Option<u8> {
    pages.get(at).copied()
}

/// Reads the animation a `crAnimation` pointer refers to.
pub fn animation(pages: &[u8], at: usize) -> Option<Animation> {
    let frames = u16le(pages, at + 0x24)?;
    let duration = f32_at(pages, at + 0x28)?;
    let name = pointer(pages, at + 0x30).map(|offset| string(pages, offset)).unwrap_or_default();
    // Tracks: an atArray of 12-byte descriptors. The items pointer is in the animation and the
    // count/capacity sit inline beside it (`+0x60` pointer, `+0x68` two `u16`s), not in a header.
    let mut tracks = Vec::new();
    if let Some(items) = pointer(pages, at + 0x60) {
        let count = usize::from(u16le(pages, at + 0x68)?);
        {
            for index in 0..count.min(4096) {
                let track = items + index * 12;
                tracks.push(Track {
                    bone: u32le(pages, track)?,
                    kind: u32le(pages, track + 4)?,
                    value_type: u32le(pages, track + 8)?,
                });
            }
        }
    }
    // Blocks: same inline count/capacity pattern (`+0x50` pointer, `+0x58` two `u16`s).
    let mut blocks = Vec::new();
    if let Some(items) = pointer(pages, at + 0x50) {
        let count = usize::from(u16le(pages, at + 0x58)?);
        {
            for index in 0..count.min(256) {
                let Some(block) = pointer(pages, items + index * 8) else {
                    continue;
                };
                if let Some(block) = sequence(pages, block, tracks.len()) {
                    blocks.push(block);
                }
            }
        }
    }
    Some(Animation { name, frames, duration, tracks, blocks })
}

/// Reads one `crAnimSequence` block.
///
/// The class counts live *after* the per-frame bitstream, so the walk is: header → `data_off`,
/// `frame_stride`, `frames` → the counts at `0x20 + data_off + frames * stride` → the descriptors,
/// in class order, from `0x20`. `descriptors` against `data_off` is the check that the descriptor
/// sizes are right.
fn sequence(pages: &[u8], at: usize, tracks: usize) -> Option<Block> {
    let payload = u32le(pages, at + 0x04)? as usize;
    let data_off = u32le(pages, at + 0x0C)? as usize;
    let frames = u16le(pages, at + 0x16)?;
    let stride = u16le(pages, at + 0x18)?;
    let bits_per_frame = u16le(pages, at + 0x1C)?;
    let classes = u8le(pages, at + 0x1E)?;
    if frames == 0 || stride == 0 || data_off < 0x40 || payload == 0 {
        return None;
    }
    let stream_at = at + 0x20 + data_off;
    let stream_len = frames as usize * stride as usize;
    let counts_at = stream_at + stream_len + 22;
    if counts_at + 22 > at + 0x20 + payload {
        return None;
    }
    let mut counts = [0usize; 11];
    for (class, count) in counts.iter_mut().enumerate() {
        *count = usize::from(u16le(pages, counts_at - 22 + class * 2)?);
    }
    // Each class with descriptors is followed by a table of target float-slot indices: `count` `u16`s,
    // padded to four bytes. `slot / 4` is the track it drives and, for a reconstructed quaternion,
    // `slot % 4` is the component that is missing.
    let mut slots: [Vec<u16>; 11] = Default::default();
    let mut table_at = counts_at;
    for class in 0..11usize {
        let count = counts[class];
        if count == 0 {
            continue;
        }
        let mut entries = Vec::with_capacity(count);
        for index in 0..count {
            entries.push(u16le(pages, table_at + index * 2)?);
        }
        slots[class] = entries;
        table_at += ((count * 2 + 3) / 4) * 4;
    }
    let mut block = Block {
        frames,
        frame_stride: stride,
        bits_per_frame,
        classes,
        channels: Vec::new(),
        stream_at,
        stream_len,
        undecoded: Vec::new(),
        descriptors: 0,
        data_off,
    };
    let mut cursor = at + 0x20;
    for class in 0..11usize {
        let count = counts[class];
        for index in 0..count {
            let slot = slots[class].get(index).copied().unwrap_or(0);
            let track = usize::from(slot) / 4;
            match class {
                0 => {
                    // Static quaternion: three floats, `w` reconstructed from unit length.
                    let (x, y, z) = (f32_at(pages, cursor)?, f32_at(pages, cursor + 4)?, f32_at(pages, cursor + 8)?);
                    block.channels.push(Channel::StaticQuaternion { track, x, y, z });
                    cursor += 12;
                    block.descriptors += 12;
                }
                1 => {
                    let value = [f32_at(pages, cursor)?, f32_at(pages, cursor + 4)?, f32_at(pages, cursor + 8)?];
                    block.channels.push(Channel::StaticVector { track, value });
                    cursor += 12;
                    block.descriptors += 12;
                }
                2 => {
                    let value = f32_at(pages, cursor)?;
                    block.channels.push(Channel::StaticFloat { track, value });
                    cursor += 4;
                    block.descriptors += 4;
                }
                4 => {
                    let bits = u32le(pages, cursor)?;
                    let quantum = f32_at(pages, cursor + 4)?;
                    let offset = f32_at(pages, cursor + 8)?;
                    block.channels.push(Channel::Quantized { track, slot, bits, quantum, offset });
                    cursor += 12;
                    block.descriptors += 12;
                }
                5 => {
                    let index_bits = u32le(pages, cursor)?;
                    let value_bits = u32le(pages, cursor + 4)?;
                    let lut_dwords = u32le(pages, cursor + 8)? as usize;
                    let quantum = f32_at(pages, cursor + 12)?;
                    let offset = f32_at(pages, cursor + 16)?;
                    let mut table = Vec::with_capacity(lut_dwords * 32 / value_bits.max(1) as usize);
                    let mut bits_left = lut_dwords * 32;
                    let mut word = 0usize;
                    let mut reader = BitReader::new(&pages[cursor + 20..], lut_dwords * 4);
                    while bits_left >= value_bits as usize && value_bits > 0 {
                        let index = reader.read(value_bits)?;
                        table.push(offset + index as f32 * quantum);
                        bits_left -= value_bits as usize;
                        word += 1;
                        if word > 1 << 20 {
                            break;
                        }
                    }
                    block.channels.push(Channel::Lookup { track, index_bits, value_bits, quantum, offset, table, slot });
                    cursor += 20 + lut_dwords * 4;
                    block.descriptors += 20 + lut_dwords * 4;
                }
                7 => {
                    // Reconstructed component: the descriptor is empty; the index table names the
                    // missing component.
                    block.channels.push(Channel::Reconstruct { track, slot });
                }
                8 | 9 => {}
                10 => {
                    // A self-contained curve: decode it at its own length.
                    let total_dwords = u32le(pages, cursor)? as usize;
                    match curve(pages, cursor, frames) {
                        Some(curve) => block.channels.push(Channel::Delta { track, slot, curve }),
                        None => block.undecoded.push((class as u8, total_dwords)),
                    }
                    cursor += total_dwords.saturating_mul(4).max(16);
                    block.descriptors += total_dwords.saturating_mul(4).max(16);
                }
                _ => {
                    block.undecoded.push((class as u8, count));
                }
            }
        }
    }
    Some(block)
}

/// A little-endian bit reader over a byte slice, LSB-first.
pub struct BitReader<'a> {
    bytes: &'a [u8],
    bit: usize,
}

impl<'a> BitReader<'a> {
    pub fn new(bytes: &'a [u8], length: usize) -> BitReader<'a> {
        BitReader { bytes: &bytes[..length.min(bytes.len())], bit: 0 }
    }

    /// Reads `count` bits, least significant first.
    pub fn read(&mut self, count: u32) -> Option<u32> {
        let mut value = 0u32;
        for index in 0..count {
            let at = self.bit + index as usize;
            let byte = *self.bytes.get(at / 8)?;
            let set = (byte >> (at % 8)) & 1;
            value |= u32::from(set) << index;
        }
        self.bit += count as usize;
        Some(value)
    }
}

/// A class-10 curve: a self-contained, randomly accessible second-order delta curve.
///
/// The encoding (superblock anchors, unary bit-widths, eight interleaved lanes, zigzag second-order
/// deltas) is the clean-room spec's; the decoder and its check are ours. The check is the point:
/// integrating a superblock forward must land exactly on the next superblock's anchor, so a curve
/// either reproduces itself or this says it does not.
#[derive(Clone, Debug, Default)]
pub struct Curve {
    /// One value per frame.
    pub values: Vec<f32>,
    /// The largest gap between an integrated position and the next superblock's anchor, in quanta.
    pub anchor_gap: i64,
    pub superblocks: usize,
    pub groups: usize,
    pub quantum: f32,
    pub offset: f32,
}

/// Reads one class-10 channel at `at`, covering `frames` frames.
pub fn curve(pages: &[u8], at: usize, frames: u16) -> Option<Curve> {
    let total_dwords = u32le(pages, at)? as usize;
    if total_dwords < 4 || total_dwords > 1 << 22 {
        return None;
    }
    let offset_bits = u8le(pages, at + 4)? as u32;
    let anchor_bits = u8le(pages, at + 5)? as u32;
    let lane_dwords = u8le(pages, at + 6)? as usize;
    let quantum = f32_at(pages, at + 8)?;
    let offset = f32_at(pages, at + 0x0C)?;
    let frames = frames as usize;
    if frames == 0 {
        return None;
    }
    let superblocks = frames.div_ceil(64);
    let groups = (frames.saturating_sub(1)).div_ceil(8);
    let prefix_dwords = total_dwords.checked_sub(4 + 8 * lane_dwords)?;
    let prefix_at = at + 0x10;
    let lanes_at = prefix_at + prefix_dwords * 4;
    if lanes_at + 8 * lane_dwords * 4 > at + total_dwords * 4 {
        return None;
    }
    let mut reader = BitReader::new(&pages[prefix_at..], prefix_dwords * 4);
    let mut offsets = Vec::with_capacity(superblocks);
    for _ in 0..superblocks {
        offsets.push(if offset_bits == 0 { 0 } else { reader.read(offset_bits)? as usize });
    }
    let mut anchors = Vec::with_capacity(superblocks);
    for _ in 0..superblocks {
        anchors.push(if anchor_bits == 0 { 0 } else { reader.read(anchor_bits)? as u32 });
    }
    let mut runs = Vec::with_capacity(groups);
    for _ in 0..groups {
        let mut width = 0u32;
        loop {
            let bit = reader.read(1)?;
            if bit == 1 {
                break;
            }
            width += 1;
            if width > 64 {
                return None;
            }
        }
        runs.push(width);
    }

    // Each lane is a stack of dwords; a lane's bit `b` is dword `b / 32`, bit `b % 32`.
    let lane_bit = |lane: usize, bit: usize| -> Option<u32> {
        let dword = bit / 32;
        if dword >= lane_dwords {
            return None;
        }
        let at_word = lanes_at + (dword * 8 + lane) * 4;
        let word = u32le(pages, at_word)?;
        Some((word >> (bit % 32)) & 1)
    };
    let read_lane = |lane: usize, from: usize, width: u32| -> Option<u32> {
        let mut value = 0u32;
        for index in 0..width as usize {
            value |= lane_bit(lane, from + index)? << index;
        }
        Some(value)
    };

    // Second-order deltas, group by group, eight lanes at a time.
    let mut deltas = vec![0i64; frames.max(1)];
    let mut lane_positions = vec![0usize; 8];
    for superblock in 0..superblocks {
        for lane in 0..8 {
            lane_positions[lane] = offsets[superblock];
        }
        let last = ((superblock + 1) * 8).min(groups);
        for group in superblock * 8..last {
            let width = runs[group];
            for lane in 0..8 {
                let frame = group * 8 + lane;
                if frame >= deltas.len() {
                    continue;
                }
                let raw = if width == 0 { 0 } else { read_lane(lane, lane_positions[lane], width)? };
                // Zigzag: the low bit is the sign.
                let value = ((raw >> 1) as i64) ^ -((raw & 1) as i64);
                deltas[frame] = value;
                lane_positions[lane] += width as usize;
            }
        }
    }

    let mut positions = vec![0i64; frames];
    let mut gap = 0i64;
    for superblock in 0..superblocks {
        let start = superblock * 64;
        let end = (start + 64).min(frames);
        let mut position = i64::from(anchors[superblock]);
        let mut velocity = 0i64;
        positions[start] = position;
        for frame in start + 1..end {
            velocity += deltas[frame - 1];
            position += velocity;
            positions[frame] = position;
        }
        // The check: one more step has to land on the next anchor.
        if superblock + 1 < superblocks {
            velocity += deltas[end.saturating_sub(1).max(start)];
            let predicted = position + velocity;
            gap = gap.max((predicted - i64::from(anchors[superblock + 1])).abs());
        }
    }

    Some(Curve {
        values: positions.iter().map(|&value| offset + value as f32 * quantum).collect(),
        anchor_gap: gap,
        superblocks,
        groups,
        quantum,
        offset,
    })
}

impl Block {
    /// Every slot's value at `frame`: four slots per track, in track order.
    ///
    /// The per-frame bitstream holds, for each frame, the class-4 fields in descriptor order (that is
    /// `bits_per_frame` bits) and then the class-5 index fields. Everything else — static values,
    /// reconstructed components and the class-10 curves — is known without the bitstream.
    pub fn values(&self, pages: &[u8], frame: usize, tracks: usize) -> Vec<f32> {
        let mut slots = vec![0.0f32; tracks * 4];
        let mut needs_index: Vec<usize> = Vec::new();
        let mut reconstruct: Vec<(usize, usize)> = Vec::new();
        // Static and curve channels first: they do not touch the bitstream.
        for channel in &self.channels {
            match channel {
                Channel::StaticQuaternion { track, x, y, z } => {
                    let base = track * 4;
                    let w = (1.0 - x * x - y * y - z * z).max(0.0).sqrt();
                    if base + 3 < slots.len() {
                        slots[base] = *x;
                        slots[base + 1] = *y;
                        slots[base + 2] = *z;
                        slots[base + 3] = w;
                    }
                }
                Channel::StaticVector { track, value } => {
                    let base = track * 4;
                    for (index, component) in value.iter().enumerate() {
                        if base + index < slots.len() {
                            slots[base + index] = *component;
                        }
                    }
                }
                Channel::StaticFloat { track, value } => {
                    if track * 4 < slots.len() {
                        slots[track * 4] = *value;
                    }
                }
                Channel::Delta { slot, curve, .. } => {
                    if let Some(value) = curve.values.get(frame) {
                        let index = usize::from(*slot);
                        if index < slots.len() {
                            slots[index] = *value;
                        }
                    }
                }
                Channel::Lookup { slot, .. } => needs_index.push(usize::from(*slot)),
                // Class 7 stores no descriptor: the missing component is computed from the other
                // three once they are known, then the four are normalised. Without this a rotation
                // track carries `w = 0`, which is a 180° rotation about the other three.
                Channel::Reconstruct { slot, .. } => reconstruct.push((usize::from(*slot), usize::from(*slot) % 4)),
                _ => {}
            }
        }
        // Then the bitstream: class 4 in descriptor order, then class 5's indices.
        let Some(start) = self.stream_at.checked_add(frame * usize::from(self.frame_stride)) else {
            return slots;
        };
        if start + usize::from(self.frame_stride) > pages.len() {
            return slots;
        }
        let mut reader = BitReader::new(&pages[start..], usize::from(self.frame_stride));
        for channel in &self.channels {
            if let Channel::Quantized { slot, bits, quantum, offset, .. } = channel {
                if let Some(raw) = reader.read(*bits) {
                    let index = usize::from(*slot);
                    if index < slots.len() {
                        slots[index] = offset + raw as f32 * quantum;
                    }
                }
            }
        }
        // Reconstructed components, after every other read has filled the three stored ones.
        for (slot, missing) in reconstruct {
            let base = slot - missing;
            if base + 4 > slots.len() {
                continue;
            }
            // Three components are stored; the fourth is rebuilt from the unit length. **Which**
            // component was dropped is the channel slot's low two bits, not always `w`: a rotation
            // rebuilt in the wrong position is a different rotation, and one whose stored three
            // already exceed unit length clamps to a half turn.
            // The three stored components sit in their own component positions — a channel's word
            // is `track << 2 | component` — so a track whose cached component is 0 stores its three
            // values in `base + 1 .. base + 3`, not in `base .. base + 2`.
            let mut stored = [0.0f32; 3];
            let mut next = 0;
            for component in 0..4 {
                if component == missing.min(3) {
                    continue;
                }
                stored[next] = slots[base + component];
                next += 1;
            }
            let rebuilt = (1.0 - (stored[0] * stored[0] + stored[1] * stored[1] + stored[2] * stored[2]))
                .max(0.0)
                .sqrt();
            let mut quaternion = [0.0f32; 4];
            let mut next = 0;
            for component in 0..4 {
                if component == missing.min(3) {
                    quaternion[component] = rebuilt;
                } else {
                    quaternion[component] = stored[next];
                    next += 1;
                }
            }
            let length = quaternion.iter().map(|value| value * value).sum::<f32>().sqrt();
            if length > 1e-6 {
                for component in 0..4 {
                    slots[base + component] = quaternion[component] / length;
                }
            } else {
                for component in 0..4 {
                    slots[base + component] = quaternion[component];
                }
            }
        }
        for slot in needs_index {
            // The index bits for class 5 come after the class-4 fields, per frame.
            let lookup = self.channels.iter().find_map(|channel| match channel {
                Channel::Lookup { slot: s, index_bits, table, .. } if usize::from(*s) == slot => Some((*index_bits, table)),
                _ => None,
            });
            if let Some((width, table)) = lookup {
                if let Some(index) = reader.read(width) {
                    if let Some(value) = table.get(index as usize) {
                        if slot < slots.len() {
                            slots[slot] = *value;
                        }
                    }
                }
            }
        }
        slots
    }

    /// A track's quaternion at `frame`, normalised — or `None` when the track is not a rotation.
    /// Whether any channel of `track` supplies its fourth component — a stored one, a reconstructed
    /// one, a static quaternion's own w, or a cached component that lands at index 3.
    pub fn supplies_fourth(&self, track: usize) -> bool {
        self.channels.iter().any(|channel| match channel {
            Channel::StaticQuaternion { track: t, .. } => *t == track,
            Channel::StaticVector { .. } | Channel::StaticFloat { .. } => false,
            Channel::Quantized { slot, .. }
            | Channel::Lookup { slot, .. }
            | Channel::Reconstruct { slot, .. }
            | Channel::Delta { slot, .. } => usize::from(*slot) / 4 == track && usize::from(*slot) % 4 == 3,
        })
    }

    pub fn quaternion(&self, pages: &[u8], frame: usize, tracks: usize, track: usize) -> Option<[f32; 4]> {
        let slots = self.values(pages, frame, tracks);
        let base = track * 4;
        let mut components: [f32; 4] = slots.get(base..base + 4)?.try_into().ok()?;
        // Three stored components and a fourth left at zero: the rotation is the unit quaternion
        // through those three, and the missing one is rebuilt from the length. Normalising alone
        // turns `(0.09, -0.03, 0, 0)` into a *half turn*, which is a different rotation by 170
        // degrees — the shape of every "spine bone turned 180" that showed up in the pose.
        // A track with **three channels and no fourth** is a rotation whose w the community decoder
        // defaults to 1.0 — and for `SKEL_Spine2` that gives a 10 degree turn where a stored zero gives
        // a half turn, exactly as the reference reads it. Measured, it does not improve the shape
        // (19.9 mm either way) and it worsens edge lengths against rest (p95 24.40 against 15.97), so
        // it stays behind RAGE_QUAT_W_DEFAULT while the two readings are unresolved.
        if components[3] == 0.0
            && !self.supplies_fourth(track)
            && std::env::var("RAGE_QUAT_W_DEFAULT").is_ok()
        {
            components[3] = 1.0;
        }
        if components[3] == 0.0 && std::env::var("RAGE_QUAT_REBUILD_W").is_ok_and(|v| !v.is_empty()) {
            let squared = components[0] * components[0] + components[1] * components[1] + components[2] * components[2];
            if squared > 1e-12 && squared < 1.0 {
                components[3] = (1.0 - squared).sqrt();
            }
        }
        let length = (components[0] * components[0]
            + components[1] * components[1]
            + components[2] * components[2]
            + components[3] * components[3])
            .sqrt();
        if length < 1e-6 {
            return None;
        }
        Some([
            components[0] / length,
            components[1] / length,
            components[2] / length,
            components[3] / length,
        ])
    }
}
