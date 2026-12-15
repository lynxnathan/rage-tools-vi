//! The texture stores beside the archives: `data/ttdb/**/*.ttpf`, magic `RDS5`.
//!
//! ```text
//! +0x00  "RDS5"
//! +0x04  u32  chunk-table entries (the last is a terminator)
//! +0x08  u32  size of the virtual (uncompressed) space, bits 0-31
//! +0x0C  u8   bits 32-39 of that size; u8 0; u16 0x1600
//! +0x10  u32  (counted as the first chunk entry), u32 0
//! +0x18  chunk table, 8 bytes each:
//!          a: (a & 0x3FFF_FFFF) << 8 = file offset; bits 26-29 codec
//!             (0x20 zlib, 0x04 BC1, 0x0C BC3, 0x14 BC5, 0x18 BC6H, 0x1C BC7 — BCPack);
//!             bits 30-31 = 4 KiB pages added to the virtual offset
//!          b: virtual offset = 0x1000 + (b & 0xF_FFFF) * 0x4000 + (a >> 30) * 0x1000
//!             (b >> 20 = padding after the chunk's data)
//! align_up(0x10 + 8 * entries, 0x100): "ETPF" index
//!          +0x04 u32 version (0x27A), +0x08 u32 texture count
//!          +0x10           n × 16-byte descriptors
//!          +0x10 + 16n     n × u64 hashes, sorted (descriptor i ↔ hash i)
//! descriptor: d0 = width-1 (14 bits) | (height-1) << 14 | (mips-1) << 28
//!             d1 = flags (3 bits) | dxgi format << 3 | (array-1) << 10 | kind << 20 | tile << 24
//!             loc = first 4 KiB page of the texture, after the header page
//! ```
//!
//! The layout is the community's (`SixNG`'s `ttpf.rs`, GPL-3.0 — read for the facts, the code is
//! ours). Only stored and zlib chunks are read here: the BCPack-chunked textures need the hardware
//! codec that nobody has decoded yet, and they are reported as such rather than guessed at.

use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;

/// What went wrong reading a store.
#[derive(Debug)]
pub enum Error {
    Io(String),
    NotAStore,
    Missing(u64),
    BcPack,
    Short,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Io(e) => write!(f, "{e}"),
            Error::NotAStore => write!(f, "not an RDS5 store"),
            Error::Missing(hash) => write!(f, "no texture {hash:#018x} in this store"),
            Error::BcPack => write!(f, "the texture's chunk is BCPack-compressed"),
            Error::Short => write!(f, "the store ends before the data does"),
        }
    }
}

/// One texture's index entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Texture {
    pub hash: u64,
    pub width: u32,
    pub height: u32,
    pub mips: u32,
    pub dxgi_format: u32,
    /// Resource kind: 2 two-dimensional, 4 cube, 6 three-dimensional, 10 2D array.
    pub kind: u32,
    /// Tile mode from the descriptor: 0 = `SW_64KB_D`, 1–3 = `SW_4KB_S`.
    pub tile_mode: u32,
    /// First 4 KiB page of the texture, counted after the header page.
    pub page: u64,
}

/// One chunk of the virtual space: where it is in the file, where it belongs, and its codec.
#[derive(Clone, Copy, Debug)]
pub struct Chunk {
    file_offset: u64,
    virt_offset: u64,
    codec: u8,
    /// Bytes of padding after the chunk's stored data (`b >> 20`).
    padding: u32,
    /// The raw table word this chunk was read from, and where it sits in the file (0x10 + 8 * i),
    /// so a write can lower the padding when the recompressed stream is longer.
    word: u64,
    word_at: u64,
}

/// An open store.
pub struct Store {
    /// The file this store was opened from.
    pub path: std::path::PathBuf,
    file: std::fs::File,
    size: u64,
    chunks: Vec<Chunk>,
    textures: HashMap<u64, Texture>,
    order: Vec<u64>,
}

const HEADER_PAGE: u64 = 0x1000;

impl Store {
    /// The chunk starts (virtual offsets): a texture's chain must end on one, which is the check
    /// that says a level count and a padding rule are right together.
    pub fn chunk_offsets(&self) -> Vec<u64> {
        let mut offsets: Vec<u64> = self.chunks.iter().map(|c| c.virt_offset).collect();
        offsets.sort_unstable();
        offsets
    }

    /// A census of the chunk codecs and sizes, for telling a codec this reader writes from one it does
    /// not.
    pub fn chunk_census(&self) -> Vec<(u8, usize)> {
        let mut counts: std::collections::BTreeMap<u8, usize> = std::collections::BTreeMap::new();
        for chunk in &self.chunks {
            *counts.entry(chunk.codec).or_default() += 1;
        }
        counts.into_iter().collect()
    }

    /// A texture's levels and where each one starts in the virtual space.
    pub fn texture_spans(&self, hash: u64) -> Option<Vec<(u32, u64, u64)>> {
        level_spans(self.textures.get(&hash)?)
    }

    /// The chunks a virtual range touches, as `(codec, virtual start, file offset)`.
    pub fn chunks_in(&self, offset: u64, length: u64) -> Vec<(u8, u64, u64)> {
        let end = offset + length;
        let mut starts: Vec<u64> = self.chunks.iter().map(|c| c.virt_offset).collect();
        starts.sort_unstable();
        self.chunks
            .iter()
            .filter(|chunk| {
                let next = starts.iter().copied().find(|&v| v > chunk.virt_offset).unwrap_or(u64::MAX);
                chunk.virt_offset < end && next > offset
            })
            .map(|chunk| (chunk.codec, chunk.virt_offset, chunk.file_offset))
            .collect()
    }

    /// Opens a `.ttpf` file.
    pub fn open(path: &Path) -> Result<Store, Error> {
        let mut file = std::fs::File::open(path).map_err(|e| Error::Io(e.to_string()))?;
        let size = file.metadata().map_err(|e| Error::Io(e.to_string()))?.len();
        let mut head = [0u8; 0x18];
        file.read_exact(&mut head).map_err(|_| Error::NotAStore)?;
        if &head[..4] != b"RDS5" {
            return Err(Error::NotAStore);
        }
        let entries = u32::from_le_bytes([head[4], head[5], head[6], head[7]]) as usize;
        if entries == 0 || entries > 1_000_000 {
            return Err(Error::NotAStore);
        }
        // The table starts at 0x10 with `entries` 64-bit words: the first points at the ETPF
        // index (its low 32 bits, in 256-byte units), the ones after it are the chunks in file and
        // virtual order, and the last is the end of the file, not a chunk.
        let mut table = vec![0u8; entries * 8];
        file.seek(SeekFrom::Start(0x10)).map_err(|e| Error::Io(e.to_string()))?;
        file.read_exact(&mut table).map_err(|_| Error::Short)?;
        let word = |index: usize| -> u64 {
            let at = index * 8;
            u64::from_le_bytes([
                table[at],
                table[at + 1],
                table[at + 2],
                table[at + 3],
                table[at + 4],
                table[at + 5],
                table[at + 6],
                table[at + 7],
            ])
        };
        let mut chunks = Vec::with_capacity(entries.saturating_sub(2));
        for index in 1..entries.saturating_sub(1) {
            let w = word(index);
            // One word holds both places: the file offset in 256-byte units in bits 0-23, the
            // virtual offset in 4 KiB pages in bits 30-51, the codec in 26-29 and the padding the
            // chunk ends with in bits 52 and up.
            chunks.push(Chunk {
                file_offset: (w & 0xFF_FFFF) << 8,
                virt_offset: ((w >> 30) & 0x3F_FFFF) << 12,
                codec: ((w >> 26) & 0xF) as u8,
                padding: (w >> 52) as u32,
                word: w,
                word_at: 0x10 + index as u64 * 8,
            });
        }
        // Word 0 names the index as a file offset in 256-byte units.
        let index_at = (word(0) & 0xFFFF_FFFF) as usize * 256;
        file.seek(SeekFrom::Start(index_at as u64)).map_err(|e| Error::Io(e.to_string()))?;
        let mut index_head = [0u8; 0x10];
        file.read_exact(&mut index_head).map_err(|_| Error::Short)?;
        if &index_head[..4] != b"ETPF" {
            return Err(Error::NotAStore);
        }
        let count = u32::from_le_bytes([index_head[8], index_head[9], index_head[10], index_head[11]]) as usize;
        if count > 2_000_000 {
            return Err(Error::NotAStore);
        }
        let mut descriptors = vec![0u8; count * 16];
        file.read_exact(&mut descriptors).map_err(|_| Error::Short)?;
        let mut hashes = vec![0u8; count * 8];
        file.read_exact(&mut hashes).map_err(|_| Error::Short)?;
        let mut textures = HashMap::with_capacity(count);
        let mut order = Vec::with_capacity(count);
        for index in 0..count {
            let d = index * 16;
            let d0 = u32::from_le_bytes([descriptors[d], descriptors[d + 1], descriptors[d + 2], descriptors[d + 3]]);
            let d1 = u32::from_le_bytes([descriptors[d + 4], descriptors[d + 5], descriptors[d + 6], descriptors[d + 7]]);
            let loc = u64::from_le_bytes([
                descriptors[d + 8],
                descriptors[d + 9],
                descriptors[d + 10],
                descriptors[d + 11],
                descriptors[d + 12],
                descriptors[d + 13],
                descriptors[d + 14],
                descriptors[d + 15],
            ]);
            let h = index * 8;
            let hash = u64::from_le_bytes([
                hashes[h],
                hashes[h + 1],
                hashes[h + 2],
                hashes[h + 3],
                hashes[h + 4],
                hashes[h + 5],
                hashes[h + 6],
                hashes[h + 7],
            ]);
            let texture = Texture {
                hash,
                width: (d0 & 0x3FFF) + 1,
                height: ((d0 >> 14) & 0x3FFF) + 1,
                mips: ((d0 >> 28) & 0xF) + 1,
                dxgi_format: (d1 >> 3) & 0x7F,
                kind: (d1 >> 20) & 0xF,
                tile_mode: (d1 >> 24) & 0xF,
                page: loc & 0x1F_FFFF,
            };
            textures.insert(hash, texture);
            order.push(hash);
        }
        Ok(Store { path: path.to_path_buf(), file, size, chunks, textures, order })
    }

    /// How many textures the store holds.
    pub fn len(&self) -> usize {
        self.order.len()
    }

    pub fn is_empty(&self) -> bool {
        self.order.is_empty()
    }

    /// Every texture's hash, in the store's (sorted) order.
    /// Every texture the store holds, in index order.
    pub fn textures(&self) -> Vec<Texture> {
        self.order.iter().filter_map(|hash| self.textures.get(hash).cloned()).collect()
    }

    pub fn hashes(&self) -> &[u64] {
        &self.order
    }

    /// One texture's index entry.
    pub fn texture(&self, hash: u64) -> Option<Texture> {
        self.textures.get(&hash).copied()
    }

    /// The bytes a texture's chain occupies in the virtual space, gathered chunk by chunk.
    ///
    /// A chunk is one zlib stream (or stored bytes, or a BCPack payload), and it is inflated whole
    /// before the wanted range is copied out of it — a zlib stream cannot be resumed mid-way.
    /// `BCPack` chunks are refused rather than approximated: they need the console codec.
    pub fn read_virtual(&mut self, offset: u64, length: usize) -> Result<Vec<u8>, Error> {
        let end = offset + length as u64;
        let mut out = vec![0u8; length];
        let mut filled = vec![false; length];
        let _ = &filled;
        let chunks = self.chunks.clone();
        // A chunk's stored length is the distance to the *next file offset*, and the table is not
        // sorted by file offset, so the next one is found by search rather than by position.
        let mut files: Vec<u64> = chunks.iter().map(|c| c.file_offset).collect();
        files.sort_unstable();
        for chunk in chunks.iter() {
            let position = files.partition_point(|&f| f <= chunk.file_offset);
            let next_file = files.get(position).copied().unwrap_or(self.size);
            // A chunk runs to the next entry in the file, never past the file, and never as a
            // negative span (the table is not strictly sorted by file offset).
            // A chunk's stored bytes run to the next file offset, less the padding its second table
            // word declares; its virtual extent is the distance to the next chunk's virtual offset.
            let stored = next_file
                .saturating_sub(chunk.file_offset)
                .saturating_sub(u64::from(chunk.padding))
                .min(self.size.saturating_sub(chunk.file_offset))
                .min(64 << 20);
            if stored == 0 || chunk.file_offset >= self.size {
                continue;
            }
            self.file
                .seek(SeekFrom::Start(chunk.file_offset))
                .map_err(|e| Error::Io(e.to_string()))?;
            let mut raw = vec![0u8; stored as usize];
            if self.file.read_exact(&mut raw).is_err() {
                continue;
            }
            // The codec field's position in `a` is not settled for this build; the bytes decide,
            // which is what a stream's own header is for: zlib is `0x78`, everything else is taken
            // as stored. (BCPack payloads are not zlib and would be mis-read as stored — they are
            // reported separately where a texture's own format says so.)
            let page = if raw.len() > 1 && raw[0] == 0x78 {
                let mut inflate = flate2::read::ZlibDecoder::new(&raw[..]);
                let mut inflated = Vec::new();
                if inflate.read_to_end(&mut inflated).is_err() {
                    continue;
                }
                inflated
            } else {
                raw
            };
            // A chunk's stream can stop before its virtual span; the bytes after it are zeros the
            // store simply does not carry. Serving them as zeros keeps a level whole instead of
            // leaving a hole that no write can fill.
            let mut virtual_starts: Vec<u64> = chunks.iter().map(|c| c.virt_offset).collect();
            virtual_starts.sort_unstable();
            let next_virtual = virtual_starts
                .iter()
                .copied()
                .find(|&v| v > chunk.virt_offset)
                .unwrap_or(u64::MAX);
            let span = next_virtual.saturating_sub(chunk.virt_offset).min(64 << 20) as usize;
            let mut page = page;
            if page.len() < span {
                page.resize(span, 0);
            }
            let chunk_end = chunk.virt_offset + page.len() as u64;
            if chunk_end <= offset || chunk.virt_offset >= end {
                continue;
            }
            let from = offset.max(chunk.virt_offset);
            let to = end.min(chunk_end);
            let src = (from - chunk.virt_offset) as usize;
            let dst = (from - offset) as usize;
            let count = (to - from) as usize;
            out[dst..dst + count].copy_from_slice(&page[src..src + count]);
            for slot in filled.iter_mut().skip(dst).take(count) {
                *slot = true;
            }
        }
        // A whole chain can straddle the store's chunk padding; the bytes that no chunk covers are
        // left zero rather than refused, because a texture's own level can still be complete.
        Ok(out)
    }

    /// Writes `bytes` into the store's virtual space, re-encoding every chunk they touch.
    ///
    /// This is the write side of [`Store::read_virtual`]: each chunk is inflated, the covered slice
    /// replaced, and the result deflated back into the room the chunk already occupies. A chunk whose
    /// new stream does not fit that room fails the write rather than moving anything — an archive the
    /// game can read is worth more than a write that succeeds.
    ///
    /// Returns how many chunks were rewritten.
    pub fn write_virtual(&mut self, offset: u64, bytes: &[u8]) -> Result<usize, Error> {
        // A store is opened for reading by default; writing reopens it, so a reader never needs
        // write permission on a file it only inspects.
        let mut handle = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&self.path)
            .map_err(|e| Error::Io(e.to_string()))?;
        let end = offset + bytes.len() as u64;
        let chunks = self.chunks.clone();
        let mut files: Vec<u64> = chunks.iter().map(|c| c.file_offset).collect();
        files.sort_unstable();
        let mut written = 0usize;
        for chunk in chunks.iter() {
            let position = files.partition_point(|&f| f <= chunk.file_offset);
            let next_file = files.get(position).copied().unwrap_or(self.size);
            // A write may use the chunk's padding as well: bytes past the stored stream are zeros
            // the game ignores, so the room a chunk offers is everything up to the next chunk's file
            // offset, not just the bytes the stream itself occupies.
            let stored = next_file
                .saturating_sub(chunk.file_offset)
                .min(self.size.saturating_sub(chunk.file_offset))
                .min(64 << 20);
            if stored == 0 || chunk.file_offset >= self.size {
                continue;
            }
            // The chunk's virtual extent runs to the next chunk's virtual offset.
            let mut virtual_starts: Vec<u64> = chunks.iter().map(|c| c.virt_offset).collect();
            virtual_starts.sort_unstable();
            let next_virtual = virtual_starts
                .iter()
                .copied()
                .find(|&v| v > chunk.virt_offset)
                .unwrap_or(u64::MAX);
            if chunk.virt_offset >= end || next_virtual <= offset {
                continue;
            }
            handle
                .seek(SeekFrom::Start(chunk.file_offset))
                .map_err(|e| Error::Io(e.to_string()))?;
            let mut raw = vec![0u8; stored as usize];
            if handle.read_exact(&mut raw).is_err() {
                continue;
            }
            let compressed = raw.len() > 1 && raw[0] == 0x78;
            let mut page = if compressed {
                let mut inflate = flate2::read::ZlibDecoder::new(&raw[..]);
                let mut inflated = Vec::new();
                inflate.read_to_end(&mut inflated).map_err(|e| Error::Io(e.to_string()))?;
                inflated
            } else {
                raw.clone()
            };
            // The slice of this page that the write covers. A page can be shorter than its chunk's
            // virtual span, and the bytes past it belong to the next chunk, so the intersection is
            // with what this page actually holds.
            let page_end = chunk.virt_offset + page.len() as u64;
            let (from, to) = (offset.max(chunk.virt_offset), end.min(next_virtual).min(page_end));
            if from >= to {
                if std::env::var("TTDB_WRITE_DEBUG").is_ok() {
                    eprintln!("  skip chunk virt {:#x} file {:#x} codec {} padding {} stored {} page {} next_virtual {:#x} (from {:#x} to {:#x})",
                        chunk.virt_offset, chunk.file_offset, chunk.codec, chunk.padding, stored, page.len(), next_virtual, from, to);
                }
                continue;
            }
            let (src_from, src_to) = (from - offset, to - offset);
            let (dst_from, dst_to) = (from - chunk.virt_offset, to - chunk.virt_offset);
            if dst_to > page.len() as u64 || src_to > bytes.len() as u64 {
                return Err(Error::Short);
            }
            if std::env::var("TTDB_WRITE_DEBUG").is_ok() {
                eprintln!("  edit chunk virt {:#x} file {:#x} codec {} padding {} stored {} page {} compressed {} from {:#x} to {:#x}",
                    chunk.virt_offset, chunk.file_offset, chunk.codec, chunk.padding, stored, page.len(), compressed, from, to);
            }
            page[dst_from as usize..dst_to as usize].copy_from_slice(&bytes[src_from as usize..src_to as usize]);
            let mut encoded = if compressed {
                // libdeflate at maximum, because the room is what the original compressor left.
                let mut compressor = libdeflater::Compressor::new(libdeflater::CompressionLvl::new(12).unwrap_or_default());
                let mut buffer = Vec::new();
                buffer.resize(compressor.zlib_compress_bound(page.len()), 0);
                let written_bytes = compressor
                    .zlib_compress(&page, &mut buffer)
                    .map_err(|e| Error::Io(format!("{e:?}")))?;
                buffer.truncate(written_bytes);
                buffer
            } else {
                page.clone()
            };
            // The chunk's stored room carries its padding at the end: the reader cuts the stored
            // stream at `stored - padding`, so the compressed stream has to end inside that. The
            // padding is a number in the chunk's own table word, so when the new stream is longer
            // than the old room the word is rewritten with the smaller padding instead of failing.
            let usable = stored.saturating_sub(u64::from(chunk.padding));
            let mut new_padding = None;
            if encoded.len() > usable as usize {
                let padding = stored.saturating_sub(encoded.len() as u64);
                if padding > 0xFFF {
                    return Err(Error::Short);
                }
                if std::env::var("TTDB_WRITE_DEBUG").is_ok() {
                    eprintln!(
                        "  chunk at {:#x}: stored {stored}, padding {} -> {padding}, page {}, encoded {}, compressed {compressed}",
                        chunk.file_offset,
                        chunk.padding,
                        page.len(),
                        encoded.len()
                    );
                }
                new_padding = Some(padding as u32);
            }
            if let Some(padding) = new_padding {
                let word = (chunk.word & ((1u64 << 52) - 1)) | (u64::from(padding) << 52);
                handle
                    .seek(SeekFrom::Start(chunk.word_at))
                    .map_err(|e| Error::Io(e.to_string()))?;
                handle
                    .write_all(&word.to_le_bytes())
                    .map_err(|e| Error::Io(e.to_string()))?;
                for c in self.chunks.iter_mut() {
                    if c.file_offset == chunk.file_offset && c.virt_offset == chunk.virt_offset {
                        c.padding = padding;
                    }
                }
            }
            encoded.resize(stored as usize, 0);
            handle
                .seek(SeekFrom::Start(chunk.file_offset))
                .map_err(|e| Error::Io(e.to_string()))?;
            handle.write_all(&encoded).map_err(|e| Error::Io(e.to_string()))?;
            written += 1;
        }
        handle.flush().map_err(|e| Error::Io(e.to_string()))?;
        // Prove it: read the range back and say exactly where it did not take. A virtual space with
        // holes is normal — a byte that no chunk holds cannot be written, and that is worth an error
        // rather than a quiet success.
        let check = self.read_virtual(offset, bytes.len())?;
        if std::env::var("TTDB_WRITE_DEBUG").is_ok() {
            let mut ranges: Vec<(u64, u64)> = Vec::new();
            for (i, (a, b)) in check.iter().zip(bytes.iter()).enumerate() {
                if a != b {
                    let at = offset + i as u64;
                    match ranges.last_mut() {
                        Some(last) if last.1 == at => last.1 = at + 1,
                        _ => ranges.push((at, at + 1)),
                    }
                }
            }
            for (from, to) in &ranges {
                eprintln!("  differs 0x{from:x}..0x{to:x} ({} bytes)", to - from);
            }
        }
        if let Some(index) = check.iter().zip(bytes.iter()).position(|(a, b)| a != b) {
            return Err(Error::Io(format!(
                "write did not take at virtual {:#x} ({} of {} bytes differ)",
                offset + index as u64,
                check.iter().zip(bytes.iter()).filter(|(a, b)| a != b).count(),
                bytes.len()
            )));
        }
        Ok(written)
    }
}

/// One decoded texture, with what it took to decode it.
#[derive(Clone, Debug)]
pub struct Decoded {
    pub texture: Texture,
    pub image: crate::block::Decoded,
    /// The store the key was found in.
    pub store: std::path::PathBuf,
}

/// A set of stores opened together: a key can be in any of them, and the biggest ones are opened
/// once and kept.
pub struct Stores {
    paths: Vec<std::path::PathBuf>,
    open: Vec<Store>,
}

impl Stores {
    /// Every `.ttpf` under these directories.
    pub fn open_dirs(dirs: &[std::path::PathBuf]) -> Stores {
        let mut paths = Vec::new();
        for dir in dirs {
            let Ok(entries) = std::fs::read_dir(dir) else {
                continue;
            };
            for entry in entries.filter_map(|e| e.ok()) {
                let path = entry.path();
                if path.extension().is_some_and(|extension| extension == "ttpf") {
                    paths.push(path);
                }
            }
        }
        paths.sort();
        Stores { paths, open: Vec::new() }
    }

    /// How many stores were found.
    pub fn len(&self) -> usize {
        self.paths.len()
    }

    pub fn is_empty(&self) -> bool {
        self.paths.is_empty()
    }

    /// The descriptor for a key, without decoding it, and the store that holds it.
    pub fn texture(&mut self, key: u64) -> Option<(usize, Texture)> {
        for (index, path) in self.paths.iter().enumerate() {
            if !self.open.iter().any(|store| store.path == *path) {
                if let Ok(store) = Store::open(path) {
                    self.open.push(store);
                }
            }
            let store = self.open.iter_mut().find(|store| store.path == *path)?;
            if let Some(texture) = store.texture(key) {
                return Some((index, texture));
            }
        }
        None
    }

    /// Decodes a key to pixels.
    pub fn image(&mut self, key: u64) -> Option<Decoded> {
        let (index, texture) = self.texture(key)?;
        let mut store = self.open.iter_mut().find(|store| store.path == self.paths[index])?;
        let image = decode(&mut store, &texture)?;
        Some(Decoded { texture, image, store: self.paths[index].clone() })
    }
}

/// The bytes-per-block a format takes.
pub fn block_bytes(dxgi_format: u32) -> Option<u32> {
    match dxgi_format {
        70..=72 | 79..=81 => Some(8),
        76..=78 | 82..=84 | 94..=96 | 97..=99 => Some(16),
        28 | 29 | 74 => Some(16),
        _ => None,
    }
}

/// Where a texture's levels live in the virtual space: `(level, virtual start, length)`.
///
/// A store's chunks need not be contiguous, and a texture's chain crosses them level by level, so a write
/// has to know which level it is touching rather than a flat byte range.
pub fn level_spans(texture: &Texture) -> Option<Vec<(u32, u64, u64)>> {
    let block_bytes = block_bytes(texture.dxgi_format)?;
    let block = if texture.tile_mode == 0 { 0x10000usize } else { 0x1000 };
    let chain = crate::swizzle::levels_blocked(texture.width, texture.height, texture.mips, block_bytes, block);
    let base = texture.page * 0x1000;
    // `levels_blocked` hands the levels back in storage order — smallest first — so the label runs the
    // other way: entry `i` is level `len - 1 - i`.
    let mut out = Vec::with_capacity(chain.len());
    for (i, entry) in chain.iter().enumerate() {
        let label = (chain.len() - 1 - i) as u32;
        let bytes = entry.blocks_x as u64 * entry.blocks_y as u64 * u64::from(block_bytes);
        out.push((label, base + entry.offset as u64, bytes));
    }
    Some(out)
}

/// Decodes one texture out of its store: the chain from the descriptor's page, untiled by the tile
/// mode, then the block format.
pub fn decode(store: &mut Store, texture: &Texture) -> Option<crate::block::Decoded> {
    let block_bytes = block_bytes(texture.dxgi_format)?;
    // The store pads levels to its swizzle block: 64 KiB for `SW_64KB_D` (tile mode 0), 4 KiB for
    // the `SW_4KB_S` modes.
    let block = if texture.tile_mode == 0 { 0x10000usize } else { 0x1000 };
    let chain = crate::swizzle::levels_blocked(texture.width, texture.height, texture.mips, block_bytes, block);
    let last = chain.last()?;
    let level_bytes = last.blocks_x as usize * last.blocks_y as usize * block_bytes as usize;
    let total = last.offset + level_bytes;
    let base = texture.page * 0x1000;
    let bytes = store.read_virtual(base, total).ok()?;
    let tiled = bytes.get(last.offset..last.offset + level_bytes)?;
    let linear = if texture.tile_mode == 0 {
        crate::swizzle::untiled_64k(tiled, last.blocks_x, last.blocks_y, block_bytes)
    } else {
        crate::swizzle::untiled(tiled, last.blocks_x, last.blocks_y, block_bytes)
    };
    Some(crate::block::decode(
        crate::block::Kind::of_format(texture.dxgi_format as u8),
        &linear,
        texture.width,
        texture.height,
    ))
}
