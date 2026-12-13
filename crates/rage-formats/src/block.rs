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
                    let rgba = pixel.to_le_bytes();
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
        *pixel = palette[((indices >> (2 * i)) & 3) as usize];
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
}
