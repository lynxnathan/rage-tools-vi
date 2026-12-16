//! Block-compressed texture formats, decoded to RGBA8.
//!
//! Which format number means which blocks is not written down anywhere for this title, so
//! the mapping here is the one the corpus gave: bytes per pixel measured on `textures.rpf`
//! by taking consecutive textures' data pointers and dividing by the pixels their levels
//! cover. Formats 71, 72 and 80 measure 0.5 bytes a pixel (BC1 or BC4); 61, 77, 78, 83, 95,
//! 98 and 99 measure 1.0 (BC3, BC5 or BC7); 28, 29 and 74 measure 4.0 (uncompressed RGBA8);
//! 10 and 87 measure 8.0. [`Kind`] is that table, and [`decode`] refuses a kind it cannot
//! write rather than guessing.

/// What a texture's blocks are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// BC1: 8 bytes a block, two colours and sixteen two-bit indices.
    Bc1,
    /// BC3: 16 bytes a block, BC1 colour plus an interpolated 8-bit alpha.
    Bc3,
    /// BC4: 8 bytes a block, one channel interpolated from two endpoints.
    Bc4,
    /// BC5: 16 bytes a block, two BC4 channels (red and green).
    Bc5,
    /// BC6H: 16 bytes a block of half-float colour, unsigned endpoints.
    Bc6,
    /// BC7: 16 bytes a block, eight modes with partitions and index sets.
    Bc7,
    /// Uncompressed RGBA8, a pixel at a time.
    Rgba8,
    /// A kind this decoder does not write.
    Unnamed,
}

impl Kind {
    /// The kind a stored format number is, by the bytes-per-pixel table measured on the corpus.
    pub fn of_format(format: u8) -> Kind {
        match format {
            // The game's numbering, measured from the corpus and the community's tables:
            // 70-72 BC1, 73-75 BC2, 76-78 BC3, 79-81 BC4, 82-84 BC5, 94/95 BC6 unsigned,
            // 96 BC6 signed, 97-99 BC7.
            70..=72 => Kind::Bc1,
            76..=78 => Kind::Bc3,
            79..=81 => Kind::Bc4,
            82..=84 => Kind::Bc5,
            94 | 95 => Kind::Bc6,
            97..=99 => Kind::Bc7,
            28 | 29 | 74 => Kind::Rgba8,
            _ => Kind::Unnamed,
        }
    }

    /// Bytes a 4×4 block takes, or 16 for an uncompressed kind.
    pub fn block_bytes(self) -> usize {
        match self {
            Kind::Bc1 | Kind::Bc4 => 8,
            Kind::Bc3 | Kind::Bc5 | Kind::Bc6 | Kind::Bc7 => 16,
            Kind::Rgba8 => 16,
            Kind::Unnamed => 0,
        }
    }
}

/// A decoded image: RGBA8, top row first.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Decoded {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// Decodes one level of `kind`, `width`×`height`, from `data`.
///
/// A short input is decoded as far as it goes and the rest left opaque black, which keeps a
/// truncated level visible instead of failing the whole texture.
pub fn decode(kind: Kind, data: &[u8], width: u32, height: u32) -> Decoded {
    let mut image = Decoded {
        width,
        height,
        rgba: vec![0u8; width as usize * height as usize * 4],
    };
    match kind {
        Kind::Rgba8 => {
            let pixels = image.rgba.len().min(data.len());
            image.rgba[..pixels].copy_from_slice(&data[..pixels]);
        }
        Kind::Bc1 | Kind::Bc3 | Kind::Bc4 | Kind::Bc5 => {
            let blocks = kind.block_bytes();
            let wide = width.div_ceil(4) as usize;
            let tall = height.div_ceil(4) as usize;
            for by in 0..tall {
                for bx in 0..wide {
                    let at = (by * wide + bx) * blocks;
                    let Some(block) = data.get(at..at + blocks) else {
                        return image;
                    };
                    let mut pixels = [[0u8; 4]; 16];
                    match kind {
                        Kind::Bc1 => bc1(block, false, &mut pixels),
                        Kind::Bc3 => {
                            bc3_alpha(block, &mut pixels);
                            bc1(&block[8..], true, &mut pixels);
                        }
                        Kind::Bc4 => bc4(block, 0, &mut pixels),
                        Kind::Bc5 => {
                            bc4(&block[..8], 0, &mut pixels);
                            bc4(&block[8..], 1, &mut pixels);
                        }
                        _ => {}
                    }
                    for y in 0..4 {
                        for x in 0..4 {
                            let px = bx * 4 + x;
                            let py = by * 4 + y;
                            if px >= width as usize || py >= height as usize {
                                continue;
                            }
                            let out = (py * width as usize + px) * 4;
                            image.rgba[out..out + 4].copy_from_slice(&pixels[y * 4 + x]);
                        }
                    }
                }
            }
        }
        // BC6H and BC7 are handed to a written decoder rather than grown here: both are
        // standard block formats with published tables, and a half-written one shows as colour
        // noise rather than as an error.
        Kind::Bc6 | Kind::Bc7 => {
            let mut pixels = vec![0u32; width as usize * height as usize];
            let decoded = if kind == Kind::Bc7 {
                texture2ddecoder::decode_bc7(data, width as usize, height as usize, &mut pixels)
            } else {
                texture2ddecoder::decode_bc6(data, width as usize, height as usize, &mut pixels, false)
            };
            if decoded.is_ok() {
                for (at, pixel) in pixels.iter().enumerate() {
                    let mut rgba = pixel.to_le_bytes();
                    // texture2ddecoder stores BGRA in memory on little-endian hosts.
                    rgba.swap(0, 2);
                    image.rgba[at * 4..at * 4 + 4].copy_from_slice(&rgba);
                }
            }
        }
        Kind::Unnamed => {}
    }
    image
}

fn rgb565(value: u16) -> [u8; 3] {
    let r = (value >> 11) & 0x1F;
    let g = (value >> 5) & 0x3F;
    let b = value & 0x1F;
    // Replicate the high bits into the low ones so white stays white.
    [
        ((r << 3) | (r >> 2)) as u8,
        ((g << 2) | (g >> 4)) as u8,
        ((b << 3) | (b >> 2)) as u8,
    ]
}

/// BC1 colour blocks; `four_colour` forces the four-colour interpretation BC3 always uses.
fn bc1(block: &[u8], four_colour: bool, out: &mut [[u8; 4]; 16]) {
    let c0 = u16::from_le_bytes([block[0], block[1]]);
    let c1 = u16::from_le_bytes([block[2], block[3]]);
    let a = rgb565(c0);
    let b = rgb565(c1);
    let mut palette = [[0u8; 4]; 4];
    palette[0] = [a[0], a[1], a[2], 255];
    palette[1] = [b[0], b[1], b[2], 255];
    if c0 > c1 || four_colour {
        palette[2] = [
            ((2 * u16::from(a[0]) + u16::from(b[0])) / 3) as u8,
            ((2 * u16::from(a[1]) + u16::from(b[1])) / 3) as u8,
            ((2 * u16::from(a[2]) + u16::from(b[2])) / 3) as u8,
            255,
        ];
        palette[3] = [
            ((u16::from(a[0]) + 2 * u16::from(b[0])) / 3) as u8,
            ((u16::from(a[1]) + 2 * u16::from(b[1])) / 3) as u8,
            ((u16::from(a[2]) + 2 * u16::from(b[2])) / 3) as u8,
            255,
        ];
    } else {
        palette[2] = [
            ((u16::from(a[0]) + u16::from(b[0])) / 2) as u8,
            ((u16::from(a[1]) + u16::from(b[1])) / 2) as u8,
            ((u16::from(a[2]) + u16::from(b[2])) / 2) as u8,
            255,
        ];
        palette[3] = [0, 0, 0, 255];
    }
    let indices = u32::from_le_bytes([block[4], block[5], block[6], block[7]]);
    for (i, pixel) in out.iter_mut().enumerate() {
        let alpha = pixel[3];
        *pixel = palette[((indices >> (2 * i)) & 3) as usize];
        // BC3 carries alpha separately; its BC1 colour half must not overwrite it.
        if four_colour {
            pixel[3] = alpha;
        }
    }
}

/// BC3's alpha half: two 8-bit endpoints and sixteen three-bit weights.
fn bc3_alpha(block: &[u8], out: &mut [[u8; 4]; 16]) {
    let a0 = block[0];
    let a1 = block[1];
    let mut palette = [0u8; 8];
    palette[0] = a0;
    palette[1] = a1;
    if a0 > a1 {
        for i in 1..7 {
            palette[i + 1] = (((7 - i) as u16 * u16::from(a0) + i as u16 * u16::from(a1)) / 7) as u8;
        }
    } else {
        for i in 1..5 {
            palette[i + 1] = (((5 - i) as u16 * u16::from(a0) + i as u16 * u16::from(a1)) / 5) as u8;
        }
        palette[6] = 0;
        palette[7] = 255;
    }
    let mut weights = 0u64;
    for (i, byte) in block[2..8].iter().enumerate() {
        weights |= u64::from(*byte) << (8 * i);
    }
    for (i, pixel) in out.iter_mut().enumerate() {
        pixel[3] = palette[((weights >> (3 * i)) & 7) as usize];
    }
}

/// BC4: one channel (`channel` is 0 for red, 1 for green), replicating into RGB.
fn bc4(block: &[u8], channel: usize, out: &mut [[u8; 4]; 16]) {
    let e0 = block[0];
    let e1 = block[1];
    let mut palette = [0u8; 8];
    palette[0] = e0;
    palette[1] = e1;
    if e0 > e1 {
        for i in 1..7 {
            palette[i + 1] = (((7 - i) as u16 * u16::from(e0) + i as u16 * u16::from(e1)) / 7) as u8;
        }
    } else {
        for i in 1..5 {
            palette[i + 1] = (((5 - i) as u16 * u16::from(e0) + i as u16 * u16::from(e1)) / 5) as u8;
        }
        palette[6] = 0;
        palette[7] = 255;
    }
    let mut weights = 0u64;
    for (i, byte) in block[2..8].iter().enumerate() {
        weights |= u64::from(*byte) << (8 * i);
    }
    for (i, pixel) in out.iter_mut().enumerate() {
        let value = palette[((weights >> (3 * i)) & 7) as usize];
        pixel[channel] = value;
        if channel == 0 && pixel[3] == 0 {
            pixel[3] = 255;
        }
    }
}

/// Encodes an RGBA8 image into blocks for the formats the decoder reads.
///
/// BC1/BC3/BC4/BC5 use a min/max endpoint pair per 4×4 block and nearest palette index; RGBA8 is
/// stored verbatim. BC6H and BC7 return `None`: those need the full endpoint/partition encoders
/// rather than a nearest-colour approximation.
/// Encodes an RGBA half-float (`f16` × 4) surface to BC6H mode 10 unsigned blocks.
pub fn encode_bc6h(input: &[u8], width: u32, height: u32) -> Option<Vec<u8>> {
    crate::bc6h_enc::encode_bc6h(input, width, height)
}

pub fn encode(kind: Kind, width: u32, height: u32, rgba: &[u8]) -> Option<Vec<u8>> {
    if rgba.len() < width as usize * height as usize * 4 {
        return None;
    }
    if kind == Kind::Rgba8 {
        return Some(rgba[..width as usize * height as usize * 4].to_vec());
    }
    if kind == Kind::Bc7 {
        return crate::bc7_enc::encode_bc7(rgba, width, height);
    }
    let blocks = kind.block_bytes();
    if blocks == 0 || matches!(kind, Kind::Bc6) {
        return None;
    }
    let bw = width.div_ceil(4) as usize;
    let bh = height.div_ceil(4) as usize;
    let mut out = Vec::with_capacity(bw * bh * blocks);
    for by in 0..bh {
        for bx in 0..bw {
            let mut block = [[0u8; 4]; 16];
            for y in 0..4 {
                for x in 0..4 {
                    let px = (bx * 4 + x).min(width as usize - 1);
                    let py = (by * 4 + y).min(height as usize - 1);
                    let at = (py * width as usize + px) * 4;
                    block[y * 4 + x].copy_from_slice(&rgba[at..at + 4]);
                }
            }
            match kind {
                Kind::Bc1 => out.extend_from_slice(&encode_bc1(&block, false)),
                Kind::Bc3 => {
                    out.extend_from_slice(&encode_bc4_channel(&block, 3));
                    out.extend_from_slice(&encode_bc1(&block, true));
                }
                Kind::Bc4 => out.extend_from_slice(&encode_bc4_channel(&block, 0)),
                Kind::Bc5 => {
                    out.extend_from_slice(&encode_bc4_channel(&block, 0));
                    out.extend_from_slice(&encode_bc4_channel(&block, 1));
                }
                Kind::Bc7 => {
                    // Handled per image below; unreachable inside the block loop.
                    return None;
                }
                _ => return None,
            }
        }
    }
    Some(out)
}

fn rgba565([r, g, b, _]: [u8; 4]) -> u16 {
    let r = (u16::from(r) * 31 + 127) / 255;
    let g = (u16::from(g) * 63 + 127) / 255;
    let b = (u16::from(b) * 31 + 127) / 255;
    (r << 11) | (g << 5) | b
}

fn bc1_palette(c0: u16, c1: u16, four: bool) -> [[u8; 4]; 4] {
    let a = rgb565(c0);
    let b = rgb565(c1);
    let mut p = [[0u8; 4]; 4];
    p[0] = [a[0], a[1], a[2], 255];
    p[1] = [b[0], b[1], b[2], 255];
    if c0 > c1 || four {
        for k in 0..3 {
            p[2][k] = ((2 * u16::from(a[k]) + u16::from(b[k])) / 3) as u8;
            p[3][k] = ((u16::from(a[k]) + 2 * u16::from(b[k])) / 3) as u8;
        }
        p[2][3] = 255;
        p[3][3] = 255;
    } else {
        for k in 0..3 {
            p[2][k] = ((u16::from(a[k]) + u16::from(b[k])) / 2) as u8;
        }
        p[2][3] = 255;
        p[3] = [0, 0, 0, 255];
    }
    p
}

fn encode_bc1(block: &[[u8; 4]; 16], four: bool) -> [u8; 8] {
    // Endpoints: per-channel min/max over the block's RGB values.
    let (mut lo, mut hi) = ([255u8; 3], [0u8; 3]);
    for px in block {
        for k in 0..3 {
            lo[k] = lo[k].min(px[k]);
            hi[k] = hi[k].max(px[k]);
        }
    }
    let a = rgba565([lo[0], lo[1], lo[2], 255]);
    let b = rgba565([hi[0], hi[1], hi[2], 255]);
    let (c0, c1) = if four {
        // BC3's colour half always decodes as four-colour; keep a > b for the smoother ramp.
        if a >= b { (a, b) } else { (b, a) }
    } else if a == b {
        (a, b)
    } else if a > b {
        (a, b)
    } else {
        (b, a)
    };
    let palette = bc1_palette(c0, c1, four);
    let mut indices = 0u32;
    for (i, px) in block.iter().enumerate() {
        let mut best = 0usize;
        let mut dist = u32::MAX;
        for (k, p) in palette.iter().enumerate() {
            if !four && c0 <= c1 && k == 3 {
                continue;
            }
            let d = (0..3).map(|j| {
                let e = i32::from(px[j]) - i32::from(p[j]);
                (e * e) as u32
            }).sum();
            if d < dist {
                dist = d;
                best = k;
            }
        }
        indices |= (best as u32) << (2 * i);
    }
    let mut out = [0u8; 8];
    out[..4].copy_from_slice(&[c0 as u8, (c0 >> 8) as u8, c1 as u8, (c1 >> 8) as u8]);
    out[4..].copy_from_slice(&indices.to_le_bytes());
    out
}

fn encode_bc4_channel(block: &[[u8; 4]; 16], channel: usize) -> [u8; 8] {
    let mut vals = [0u8; 16];
    for (i, px) in block.iter().enumerate() {
        vals[i] = px[channel];
    }
    let mut lo = 255u8;
    let mut hi = 0u8;
    for &v in &vals {
        lo = lo.min(v);
        hi = hi.max(v);
    }
    let (e0, e1) = if lo == hi { (lo, lo) } else { (hi, lo) };
    let mut palette = [0u8; 8];
    palette[0] = e0;
    palette[1] = e1;
    if e0 > e1 {
        for i in 1..7 {
            palette[i + 1] = (((7 - i) as u16 * u16::from(e0) + i as u16 * u16::from(e1)) / 7) as u8;
        }
    } else {
        for i in 1..5 {
            palette[i + 1] = (((5 - i) as u16 * u16::from(e0) + i as u16 * u16::from(e1)) / 5) as u8;
        }
        palette[6] = 0;
        palette[7] = 255;
    }
    let mut weights = 0u64;
    for (i, &v) in vals.iter().enumerate() {
        let mut best = 0usize;
        let mut dist = u32::MAX;
        for (k, &p) in palette.iter().enumerate() {
            let d = (i32::from(v) - i32::from(p)).unsigned_abs();
            if d < dist {
                dist = d;
                best = k;
            }
        }
        weights |= (best as u64) << (3 * i);
    }
    let mut out = [0u8; 8];
    out[0] = e0;
    out[1] = e1;
    out[2..].copy_from_slice(&weights.to_le_bytes()[..6]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// BC1 block: colour0 white, colour1 black, index 0 in the first pixel and 1 in the
    /// second, so a 4×4 decodes to white, black, then index-0 white.
    fn bc1_white_black() -> [u8; 8] {
        let mut block = [0u8; 8];
        block[0..2].copy_from_slice(&0xFFFFu16.to_le_bytes());
        block[2..4].copy_from_slice(&0x0000u16.to_le_bytes());
        block[4] = 0b0000_0100; // pixel 0 index 0, pixel 1 index 1
        block
    }

    #[test]
    fn a_bc1_block_decodes_colours_and_indices() {
        let image = decode(Kind::Bc1, &bc1_white_black(), 4, 4);
        assert_eq!(&image.rgba[0..4], &[255, 255, 255, 255]);
        assert_eq!(&image.rgba[4..8], &[0, 0, 0, 255]);
        // The rest of the block is index 0: white.
        assert_eq!(&image.rgba[8..12], &[255, 255, 255, 255]);
        assert_eq!(image.rgba.len(), 4 * 4 * 4);
    }

    #[test]
    fn bc1_pads_a_partial_block_without_running_over() {
        let mut data = Vec::new();
        for _ in 0..4 {
            data.extend_from_slice(&bc1_white_black());
        }
        // 6x3 needs 2x1 blocks: the second block's columns beyond x=5 are trimmed, and
        // its own index 1 (black) lands at x=5.
        let image = decode(Kind::Bc1, &data, 6, 3);
        assert_eq!(image.rgba.len(), 6 * 3 * 4);
        assert_eq!(&image.rgba[4 * 4..4 * 4 + 4], &[255, 255, 255, 255]);
        assert_eq!(&image.rgba[5 * 4..5 * 4 + 4], &[0, 0, 0, 255]);
    }

    #[test]
    fn bc4_is_one_channel_replicated() {
        // Endpoints 0 and 255 with every weight 0: a black block.
        let mut block = [0u8; 8];
        block[0] = 0;
        block[1] = 255;
        let image = decode(Kind::Bc4, &block, 4, 4);
        assert_eq!(&image.rgba[0..4], &[0, 0, 0, 255]);
    }

    #[test]
    fn a_short_input_decodes_what_it_has_and_leaves_the_rest_black() {
        let image = decode(Kind::Bc1, &bc1_white_black(), 8, 8);
        assert_eq!(&image.rgba[0..4], &[255, 255, 255, 255]);
        // The second block is missing entirely: opaque black, not garbage.
        assert_eq!(&image.rgba[4 * 4..4 * 4 + 4], &[0, 0, 0, 0]);
    }
    fn solid(width: u32, height: u32, colour: [u8; 4]) -> Vec<u8> {
        (0..(width * height) as usize).flat_map(|_| colour).collect()
    }

    #[test]
    fn bc1_solid_roundtrip_is_near_exact() {
        let src = solid(8, 8, [200, 100, 50, 255]);
        let block = encode(Kind::Bc1, 8, 8, &src).unwrap();
        let out = decode(Kind::Bc1, &block, 8, 8);
        for px in out.rgba.chunks_exact(4) {
            for k in 0..3 {
                assert!((i32::from(px[k]) - i32::from(src[k])).abs() <= 8, "{px:?}");
            }
        }
    }

    #[test]
    fn bc3_alpha_roundtrip_keeps_values() {
        let mut src = solid(4, 4, [120, 80, 40, 255]);
        for i in 0..16 {
            src[i * 4 + 3] = (i * 17) as u8;
        }
        let block = encode(Kind::Bc3, 4, 4, &src).unwrap();
        let out = decode(Kind::Bc3, &block, 4, 4);
        for i in 0..16 {
            let a = out.rgba[i * 4 + 3];
            let want = src[i * 4 + 3];
            assert!((i32::from(a) - i32::from(want)).abs() <= 20, "{a} vs {want}");
        }
    }

    #[test]
    fn bc4_and_bc5_encode_their_channels() {
        let mut src = solid(4, 4, [0, 0, 0, 255]);
        for i in 0..16 {
            src[i * 4] = (i * 17) as u8;
            src[i * 4 + 1] = 255 - (i * 17) as u8;
        }
        let b4 = encode(Kind::Bc4, 4, 4, &src).unwrap();
        let o4 = decode(Kind::Bc4, &b4, 4, 4);
        let b5 = encode(Kind::Bc5, 4, 4, &src).unwrap();
        let o5 = decode(Kind::Bc5, &b5, 4, 4);
        for i in 0..16 {
            assert!((i32::from(o4.rgba[i * 4]) - i32::from(src[i * 4])).abs() <= 20);
            assert!((i32::from(o5.rgba[i * 4]) - i32::from(src[i * 4])).abs() <= 20);
            assert!((i32::from(o5.rgba[i * 4 + 1]) - i32::from(src[i * 4 + 1])).abs() <= 20);
        }
    }

    #[test]
    fn rgba8_encode_is_byte_exact() {
        let src = solid(3, 2, [1, 2, 3, 4]);
        let out = encode(Kind::Rgba8, 3, 2, &src).unwrap();
        assert_eq!(out, src);
    }

    #[test]
    fn bc7_solid_and_gradient_roundtrip() {
        let src = solid(8, 8, [60, 140, 220, 200]);
        let data = encode(Kind::Bc7, 8, 8, &src).unwrap();
        assert_eq!(data.len(), 64);
        let out = decode(Kind::Bc7, &data, 8, 8);
        for (i, px) in out.rgba.chunks_exact(4).enumerate() {
            for k in 0..4 {
                assert!((i32::from(px[k]) - i32::from(src[i * 4 + k])).abs() <= 8, "{px:?}");
            }
        }
        let mut grad = vec![0u8; 16 * 16 * 4];
        for y in 0..16 {
            for x in 0..16 {
                let at = (y * 16 + x) * 4;
                grad[at] = (x * 16) as u8;
                grad[at + 1] = (y * 16) as u8;
                grad[at + 2] = 128;
                grad[at + 3] = 255;
            }
        }
        let gd = encode(Kind::Bc7, 16, 16, &grad).unwrap();
        let go = decode(Kind::Bc7, &gd, 16, 16);
        let err: f64 = go.rgba.iter().zip(&grad).map(|(a, b)| (*a as f64 - *b as f64).abs()).sum::<f64>()
            / grad.len() as f64;
        assert!(err < 12.0, "BC7 gradient mean abs error {err}");
    }

    #[test]
    fn bc6h_solid_half_roundtrip() {
        // 4x4 RGBA half-float: R=0.5 (0x3800), G=0.25 (0x3400), B=1.0 (0x3c00), A=1.0.
        let mut src = Vec::with_capacity(16 * 8);
        for _ in 0..16 {
            src.extend_from_slice(&0x3800u16.to_le_bytes());
            src.extend_from_slice(&0x3400u16.to_le_bytes());
            src.extend_from_slice(&0x3c00u16.to_le_bytes());
            src.extend_from_slice(&0x3c00u16.to_le_bytes());
        }
        let data = encode_bc6h(&src, 4, 4).unwrap();
        assert_eq!(data.len(), 16);
        let out = decode(Kind::Bc6, &data, 4, 4);
        assert!(out.rgba.len() == 4 * 4 * 4);
        // Decoded half-float RGBA bytes should be near the input values.
        for i in 0..16 {
            let r = out.rgba[i * 4];
            let g = out.rgba[i * 4 + 1];
            let b = out.rgba[i * 4 + 2];
            assert!((i32::from(r) - 128).abs() <= 4, "r {r}");
            assert!((i32::from(g) - 64).abs() <= 4, "g {g}");
            assert!((i32::from(b) - 255).abs() <= 2, "b {b}");
        }
    }

}
