//! Bakes a ped garment's colour: the albedo is a tint mask, the palette is a 64 × 256 ramp atlas.
//!
//! `col = palette[G][r0]`, then lerp toward `palette[G][r1]` by `R`, then toward `palette[G][r2]` by
//! `B` — the formula the community's reader uses and the one that makes a mask look like fabric.
//! `255` in a row means "off". The palette's rows are colours as dark→light ramps in texels 2..=55,
//! so a mask texel's green channel picks the shade along that ramp.

use crate::render::Image;

/// Where a row's colour ramp starts and ends inside the palette.
const RAMP: (usize, usize) = (2, 55);

/// One palette texel at `(row, shade)`, sampled with clamping inside the ramp.
fn sample(palette: &Image, row: u8, shade: u8) -> [f32; 3] {
    if palette.width == 0 || palette.height == 0 {
        return [1.0; 3];
    }
    let y = usize::from(row).min(palette.height as usize - 1);
    let (from, to) = RAMP;
    let x = from as f32 + f32::from(shade) * (to - from) as f32 / 255.0;
    let x0 = x.floor() as usize;
    let x1 = (x0 + 1).min(to);
    let weight = x - x0 as f32;
    let at = |x: usize| -> [f32; 3] {
        let offset = (y * palette.width as usize + x.min(palette.width as usize - 1)) * 4;
        match palette.rgba.get(offset..offset + 4) {
            Some(px) => [px[0] as f32 / 255.0, px[1] as f32 / 255.0, px[2] as f32 / 255.0],
            None => [1.0; 3],
        }
    };
    let (a, b) = (at(x0), at(x1));
    [0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * weight)
}

/// The mask, coloured by the palette's three rows.
pub fn bake(mask: &Image, palette: &Image, rows: [u8; 3]) -> Image {
    let mut out = Image { width: mask.width, height: mask.height, rgba: vec![255; mask.rgba.len()] };
    for (index, texel) in mask.rgba.chunks_exact(4).enumerate() {
        let (r, g, b) = (texel[0], texel[1], texel[2]);
        // A row of 255 means the item stores no colour on that layer.
        if rows[0] == 255 {
            out.rgba[index * 4..index * 4 + 3].copy_from_slice(&[r, g, b]);
            continue;
        }
        let mut colour = sample(palette, rows[0], g);
        if rows[1] != 255 && rows[1] != rows[0] {
            let weight = f32::from(r) / 255.0;
            let toward = sample(palette, rows[1], g);
            for k in 0..3 {
                colour[k] += (toward[k] - colour[k]) * weight;
            }
        }
        if rows[2] != 255 {
            let weight = f32::from(b) / 255.0;
            let toward = sample(palette, rows[2], g);
            for k in 0..3 {
                colour[k] += (toward[k] - colour[k]) * weight;
            }
        }
        for k in 0..3 {
            out.rgba[index * 4 + k] = (colour[k].clamp(0.0, 1.0) * 255.0).round() as u8;
        }
        out.rgba[index * 4 + 3] = texel[3];
    }
    out
}

/// Reads a palette PNG.
pub fn read_palette(path: &str) -> Option<Image> {
    let file = std::fs::File::open(path).ok()?;
    let decoder = png::Decoder::new(std::io::BufReader::new(file));
    let mut reader = decoder.read_info().ok()?;
    let mut buffer = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buffer).ok()?;
    let bytes = &buffer[..info.buffer_size()];
    let (width, height) = (info.width, info.height);
    let mut rgba = Vec::with_capacity((width * height * 4) as usize);
    match info.color_type {
        png::ColorType::Rgba => rgba.extend_from_slice(bytes),
        png::ColorType::Rgb => {
            for pixel in bytes.chunks_exact(3) {
                rgba.extend_from_slice(&[pixel[0], pixel[1], pixel[2], 255]);
            }
        }
        _ => return None,
    }
    Some(Image { width, height, rgba })
}

/// A mask, the palette it samples and the rows in use: enough to re-bake on every change.
#[derive(Clone)]
pub struct Tint {
    pub mask: Image,
    pub palette: Image,
    pub rows: [u8; 3],
    /// Which of the three layers the keyboard is editing.
    pub layer: usize,
}

impl Tint {
    pub fn baked(&self) -> Image {
        bake(&self.mask, &self.palette, self.rows)
    }

    /// The colour a layer currently resolves to, for the title bar.
    pub fn swatch(&self, layer: usize) -> [u8; 3] {
        let row = self.rows[layer.min(2)];
        let colour = sample(&self.palette, row, 128);
        [0, 1, 2].map(|k| (colour[k].clamp(0.0, 1.0) * 255.0).round() as u8)
    }

    pub fn rows_text(&self) -> String {
        format!("{},{},{}", self.rows[0], self.rows[1], self.rows[2])
    }
}
