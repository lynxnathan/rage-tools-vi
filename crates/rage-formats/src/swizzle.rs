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
fn pattern(bytes_per_element: u32) -> [(bool, u32); 8] {
    match bytes_per_element {
        8 => [(true, 0), (false, 0), (false, 1), (true, 1), (true, 2), (false, 2), (true, 3), (false, 3)],
        16 => [(false, 0), (false, 1), (true, 0), (true, 1), (false, 2), (true, 2), (false, 3), (true, 3)],
        _ => [(true, 0), (false, 0), (true, 1), (false, 1), (true, 2), (false, 2), (true, 3), (false, 3)],
    }
}

/// Turns a tiled level of `width`×`height` elements into a linear one.
pub fn untiled(src: &[u8], width: u32, height: u32, bytes_per_element: u32) -> Vec<u8> {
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
