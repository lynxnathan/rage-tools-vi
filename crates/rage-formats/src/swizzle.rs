//! Undoing the tile swizzle that the console build stored textures in.
//!
//! Block-compressed textures are stored in Gfx10 `SW_4KB_S`: 16×16-element tiles (a "element" is
//! one 8- or 16-byte block) in row-major order, with the elements *inside* a tile permuted by a
//! fixed bit pattern. The pattern for 16-byte blocks is `[(false,0),(false,1),(true,0),(true,1),
//! (false,2),(true,2),(false,3),(true,3)]`: element index bit k sets x or y at the bit the pair
//! names.
//!
//! The description is `holdmysocks/SixNG`'s (GPL-3.0; the layout is the hardware's, the code here
//! is ours). Only the single-mip, two-dimensional case is handled: the mip chain's smallest-first
//! order and its packed 4 KiB tail are the next step.

/// The element bit pattern for a given bytes-per-element.
fn pattern4() -> [(bool, u32); 10] {
    // 4-byte elements (RGBA8, and the tint palettes): the same `SW_4KB_S` idea with 1,024 elements
    // per 4 KiB tile, so the pattern is ten bits wide — the tint layouts this project reads are
    // exactly this case.
    [(true, 0), (true, 1), (false, 0), (false, 1), (false, 2), (true, 2), (false, 3), (true, 3), (false, 4), (true, 4)]
}

fn pattern(bytes_per_element: u32) -> [(bool, u32); 8] {
    match bytes_per_element {
        8 => [(true, 0), (false, 0), (false, 1), (true, 1), (true, 2), (false, 2), (true, 3), (false, 3)],
        16 => [(false, 0), (false, 1), (true, 0), (true, 1), (false, 2), (true, 2), (false, 3), (true, 3)],
        _ => [(true, 0), (false, 0), (true, 1), (false, 1), (true, 2), (false, 2), (true, 3), (false, 3)],
    }
}

/// Turns a tiled level of `width`×`height` elements into a linear one.
pub fn untiled(src: &[u8], width: u32, height: u32, bytes_per_element: u32) -> Vec<u8> {
    if bytes_per_element == 4 {
        return swizzle4(src, width, height, false);
    }
    let bpe = bytes_per_element as usize;
    let pat = pattern(bytes_per_element);
    let mut lut = [(0u32, 0u32); 256];
    for (element, slot) in lut.iter_mut().enumerate() {
        let (mut x, mut y) = (0u32, 0u32);
        for (bit, &(is_x, target)) in pat.iter().enumerate() {
            if (element >> bit) & 1 == 1 {
                if is_x {
                    x |= 1 << target;
                } else {
                    y |= 1 << target;
                }
            }
        }
        *slot = (x, y);
    }
    let tiles_x = width.div_ceil(16);
    let tiles_y = height.div_ceil(16);
    let mut out = vec![0u8; width as usize * height as usize * bpe];
    for ty in 0..tiles_y {
        for tx in 0..tiles_x {
            let tile = ((ty * tiles_x + tx) * 256) as usize * bpe;
            for (element, &(lx, ly)) in lut.iter().enumerate() {
                let (x, y) = (tx * 16 + lx, ty * 16 + ly);
                if x >= width || y >= height {
                    continue;
                }
                let from = tile + element * bpe;
                let to = (y * width + x) as usize * bpe;
                if from + bpe <= src.len() && to + bpe <= out.len() {
                    out[to..to + bpe].copy_from_slice(&src[from..from + bpe]);
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_single_tile_round_trips_through_its_own_pattern() {
        // Fill a 16×16-element tile with element index in the first bytes, swizzle it by the
        // inverse of the pattern, then check `untiled` restores row-major order.
        let bpe = 16usize;
        let (width, height) = (16u32, 16u32);
        let pat = pattern(bpe as u32);
        let mut tiled = vec![0u8; 256 * bpe];
        for (element, &(lx, ly)) in {
            let mut lut = [(0u32, 0u32); 256];
            for (e, slot) in lut.iter_mut().enumerate() {
                let (mut x, mut y) = (0u32, 0u32);
                for (bit, &(is_x, target)) in pat.iter().enumerate() {
                    if (e >> bit) & 1 == 1 {
                        if is_x { x |= 1 << target } else { y |= 1 << target }
                    }
                }
                *slot = (x, y);
            }
            lut
        }.iter().enumerate() {
            let value = (ly * width + lx) as u8;
            tiled[element * bpe] = value;
        }
        let linear = untiled(&tiled, width, height, bpe as u32);
        for y in 0..height {
            for x in 0..width {
                let at = (y * width + x) as usize * bpe;
                assert_eq!(linear[at], (y * width + x) as u8, "element ({x},{y})");
            }
        }
    }

    #[test]
    fn a_short_source_leaves_the_rest_zero() {
        let linear = untiled(&[1u8; 8], 32, 32, 16);
        assert_eq!(linear.len(), 32 * 32 * 16);
        assert!(linear[8..].iter().all(|&b| b == 0), "only what was there is filled");
    }
}

/// One level of a mip chain: where it starts and how big it is, in blocks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Level {
    pub offset: usize,
    pub blocks_x: u32,
    pub blocks_y: u32,
}

/// The levels of a block-compressed texture, largest last.
///
/// The console layout stores the mip chain **smallest first**, each level padded to whole 4 KiB
/// tiles (16×16 blocks for 16-byte formats, 32×16 for 8-byte ones), and the levels too small to
/// fill a tile packed together into one 4 KiB tail at the front. So level 0 — the one worth
/// showing — sits at the end, `total - padded(size of level 0)`.
pub fn levels(width: u32, height: u32, mips: u32, bytes_per_element: u32) -> Vec<Level> {
    levels_blocked(width, height, mips, bytes_per_element, 0x1000)
}

/// The same, with the block a store pads to: 4 KiB in the archives' single pages, **64 KiB** in
/// the `RDS5` stores (measured: tail `0x10000`, level 2 `0x10000`, level 1 `0x40000`, level 0
/// `0x100000` on a 1024×1024 BC5 texture).
pub fn levels_blocked(
    width: u32,
    height: u32,
    mips: u32,
    bytes_per_element: u32,
    block: usize,
) -> Vec<Level> {
    let tiles_x = |w: u32| w.div_ceil(16);
    let tiles_y = |h: u32| h.div_ceil(16);
    let mut sized: Vec<(u32, u32, usize, bool)> = Vec::new();
    for level in 0..mips {
        let bx = width.div_ceil(4).max(1) >> level;
        let by = height.div_ceil(4).max(1) >> level;
        let bx = bx.max(1);
        let by = by.max(1);
        let bytes = (tiles_x(bx) * tiles_y(by) * 256) as usize * bytes_per_element as usize;
        // A level smaller than one block goes into the packed tail; everything else is padded to
        // whole blocks. The block is 64 KiB in the texture stores (`RDS5`), which is what the chain
        // measured there shows: tail 0x10000, level 2 0x10000, level 1 0x40000, level 0 0x100000.
        let tail = bytes < block;
        let padded = if tail { bytes } else { bytes.div_ceil(block) * block };
        sized.push((bx, by, padded, tail));
    }
    // Smallest first: the tail levels (in any order but packed), then the padded ones ascending.
    let mut ordered: Vec<(u32, u32, usize, bool)> = Vec::new();
    // The tail is one block whatever it holds.
    if sized.iter().any(|s| s.3) {
        ordered.push((0, 0, block, true));
    }
    ordered.extend(sized.iter().filter(|s| !s.3).rev());
    let mut at = 0usize;
    let mut out = Vec::with_capacity(ordered.len());
    for (bx, by, padded, _) in ordered {
        out.push(Level { offset: at, blocks_x: bx, blocks_y: by });
        at += padded;
    }
    out
}

#[cfg(test)]
mod level_tests {
    use super::*;

    #[test]
    fn level_zero_is_the_biggest_and_comes_last() {
        // A 512x512 BC3 texture with five mips: 128x128 blocks down to 8x8.
        let chain = levels(512, 512, 5, 16);
        assert_eq!(chain.len(), 5);
        let last = chain.last().unwrap();
        assert_eq!((last.blocks_x, last.blocks_y), (128, 128), "level 0 is the biggest, last");
        assert!(
            chain.windows(2).all(|pair| pair[0].blocks_x <= pair[1].blocks_x),
            "the chain is stored smallest first: {chain:?}"
        );
        assert_eq!(chain[0].offset, 0, "the packed tail is at the front");
    }

    #[test]
    fn a_single_level_starts_at_zero() {
        let chain = levels(256, 256, 1, 8);
        assert_eq!(chain.len(), 1);
        assert_eq!(chain[0], Level { offset: 0, blocks_x: 64, blocks_y: 64 });
    }
}

/// The bit order of a 64 KiB `SW_64KB_D` block, low bit first: (axis, coordinate bit).
fn equation_64k(bytes_per_element: u32) -> Option<&'static [(u8, u8)]> {
    Some(match bytes_per_element {
        // 4,096 elements of 16 bytes: 64 x 64 blocks
        16 => &[(0, 0), (1, 0), (0, 1), (1, 1), (1, 2), (0, 2), (1, 3), (0, 3), (1, 4), (0, 4), (1, 5), (0, 5)],
        // 8,192 elements of 8 bytes: 64 x 128 blocks
        8 => &[(0, 0), (1, 0), (0, 1), (0, 2), (1, 1), (1, 2), (0, 3), (1, 3), (0, 4), (1, 4), (0, 5), (1, 5), (0, 6)],
        _ => return None,
    })
}

/// Turns one level of a `SW_64KB_D` surface into a linear one, 64 KiB blocks row-major.
pub fn untiled_64k(src: &[u8], width: u32, height: u32, bytes_per_element: u32) -> Vec<u8> {
    let bpe = bytes_per_element as usize;
    let Some(equation) = equation_64k(bytes_per_element) else {
        return vec![0u8; width as usize * height as usize * bpe];
    };
    // The block's shape is what the equation's bit counts say.
    let mut block_w = 0u32;
    let mut block_h = 0u32;
    for &(axis, bit) in equation {
        let extent = 1u32 << bit;
        if axis == 0 {
            block_w = block_w.max(extent * 2);
        } else {
            block_h = block_h.max(extent * 2);
        }
    }
    let elements = block_w * block_h;
    let mut lut = vec![(0u32, 0u32); elements as usize];
    for (element, slot) in lut.iter_mut().enumerate() {
        let (mut x, mut y) = (0u32, 0u32);
        for (index, &(axis, bit)) in equation.iter().enumerate() {
            if (element >> index) & 1 == 1 {
                if axis == 0 {
                    x |= 1 << bit;
                } else {
                    y |= 1 << bit;
                }
            }
        }
        *slot = (x, y);
    }
    let tiles_x = width.div_ceil(block_w);
    let tiles_y = height.div_ceil(block_h);
    let mut out = vec![0u8; width as usize * height as usize * bpe];
    for ty in 0..tiles_y {
        for tx in 0..tiles_x {
            let tile = (ty * tiles_x + tx) as usize * elements as usize * bpe;
            for (element, &(lx, ly)) in lut.iter().enumerate() {
                let (x, y) = (tx * block_w + lx, ty * block_h + ly);
                if x >= width || y >= height {
                    continue;
                }
                let from = tile + element * bpe;
                let to = (y * width + x) as usize * bpe;
                if from + bpe <= src.len() && to + bpe <= out.len() {
                    out[to..to + bpe].copy_from_slice(&src[from..from + bpe]);
                }
            }
        }
    }
    out
}

/// The inverse of [`untiled`]: a linear level back into the `SW_4KB_S` tiles the console stores.
///
/// This is the write side of the same permutation — the same LUT, the two ends swapped — and it is
/// what makes a texture editable at all: a patched pixel has to go back where the game will read it.
pub fn tiled(src: &[u8], width: u32, height: u32, bytes_per_element: u32) -> Vec<u8> {
    if bytes_per_element == 4 {
        return swizzle4(src, width, height, true);
    }
    let bpe = bytes_per_element as usize;
    let pattern = pattern(bytes_per_element);
    let mut lut = [(0u32, 0u32); 256];
    for (element, slot) in lut.iter_mut().enumerate() {
        let (mut x, mut y) = (0u32, 0u32);
        for (bit, &(is_x, target)) in pattern.iter().enumerate() {
            if (element >> bit) & 1 == 1 {
                if is_x {
                    x |= 1 << target;
                } else {
                    y |= 1 << target;
                }
            }
        }
        *slot = (x, y);
    }
    let tiles_x = width.div_ceil(16);
    let tiles_y = height.div_ceil(16);
    let mut out = vec![0u8; width as usize * height as usize * bpe];
    for ty in 0..tiles_y {
        for tx in 0..tiles_x {
            let tile = ((ty * tiles_x + tx) * 256) as usize * bpe;
            for (element, &(lx, ly)) in lut.iter().enumerate() {
                let (x, y) = (tx * 16 + lx, ty * 16 + ly);
                if x >= width || y >= height {
                    continue;
                }
                let from = (y * width + x) as usize * bpe;
                let to = tile + element * bpe;
                if from + bpe <= src.len() && to + bpe <= out.len() {
                    out[to..to + bpe].copy_from_slice(&src[from..from + bpe]);
                }
            }
        }
    }
    out
}

/// The inverse of [`untiled_64k`], for the stores' swizzle.
pub fn tiled_64k(src: &[u8], width: u32, height: u32, bytes_per_element: u32) -> Vec<u8> {
    let bpe = bytes_per_element as usize;
    let Some(equation) = equation_64k(bytes_per_element) else {
        return vec![0u8; width as usize * height as usize * bpe];
    };
    let mut block_w = 0u32;
    let mut block_h = 0u32;
    for &(axis, bit) in equation {
        let extent = 1u32 << bit;
        if axis == 0 {
            block_w = block_w.max(extent * 2);
        } else {
            block_h = block_h.max(extent * 2);
        }
    }
    let elements = block_w * block_h;
    let mut lut = vec![(0u32, 0u32); elements as usize];
    for (element, slot) in lut.iter_mut().enumerate() {
        let (mut x, mut y) = (0u32, 0u32);
        for (index, &(axis, bit)) in equation.iter().enumerate() {
            if (element >> index) & 1 == 1 {
                if axis == 0 {
                    x |= 1 << bit;
                } else {
                    y |= 1 << bit;
                }
            }
        }
        *slot = (x, y);
    }
    let tiles_x = width.div_ceil(block_w);
    let tiles_y = height.div_ceil(block_h);
    let mut out = vec![0u8; width as usize * height as usize * bpe];
    for ty in 0..tiles_y {
        for tx in 0..tiles_x {
            let tile = (ty * tiles_x + tx) as usize * elements as usize * bpe;
            for (element, &(lx, ly)) in lut.iter().enumerate() {
                let (x, y) = (tx * block_w + lx, ty * block_h + ly);
                if x >= width || y >= height {
                    continue;
                }
                let from = (y * width + x) as usize * bpe;
                let to = tile + element * bpe;
                if from + bpe <= src.len() && to + bpe <= out.len() {
                    out[to..to + bpe].copy_from_slice(&src[from..from + bpe]);
                }
            }
        }
    }
    out
}

/// The 4-byte element case: 32 × 32 texels per 4 KiB tile, permuted by the ten-bit pattern.
fn swizzle4(src: &[u8], width: u32, height: u32, to_tiles: bool) -> Vec<u8> {
    let pattern = pattern4();
    let mut lut = [(0u32, 0u32); 1024];
    for (element, slot) in lut.iter_mut().enumerate() {
        let (mut x, mut y) = (0u32, 0u32);
        for (bit, &(is_x, target)) in pattern.iter().enumerate() {
            if (element >> bit) & 1 == 1 {
                if is_x {
                    x |= 1 << target;
                } else {
                    y |= 1 << target;
                }
            }
        }
        *slot = (x, y);
    }
    let tiles_x = width.div_ceil(32);
    let tiles_y = height.div_ceil(32);
    let mut out = vec![0u8; width as usize * height as usize * 4];
    for ty in 0..tiles_y {
        for tx in 0..tiles_x {
            let tile = ((ty * tiles_x + tx) * 1024) as usize * 4;
            for (element, &(lx, ly)) in lut.iter().enumerate() {
                let (x, y) = (tx * 32 + lx, ty * 32 + ly);
                if x >= width || y >= height {
                    continue;
                }
                let linear = (y * width + x) as usize * 4;
                let tiled_at = tile + element * 4;
                let (from, to) = if to_tiles { (linear, tiled_at) } else { (tiled_at, linear) };
                if from + 4 <= src.len() && to + 4 <= out.len() {
                    out[to..to + 4].copy_from_slice(&src[from..from + 4]);
                }
            }
        }
    }
    out
}
