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

/// Reads every palette PNG in a directory, sorted by name: the catalog the window steps through.
pub fn read_palette_dir(dir: &str) -> Vec<(String, Image)> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut paths: Vec<std::path::PathBuf> = entries
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.extension().and_then(|e| e.to_str()) == Some("png"))
        .collect();
    paths.sort();
    paths
        .into_iter()
        .filter_map(|path| {
            let name = path.file_stem().and_then(|s| s.to_str())?.to_string();
            let image = read_palette(&path.to_string_lossy())?;
            Some((name, image))
        })
        .collect()
}

/// A mask, the palette it samples and the rows in use: enough to re-bake on every change.
#[derive(Clone)]
pub struct Tint {
    pub mask: Image,
    pub palette: Image,
    /// The palette's file stem, shown in the title bar beside the swatch.
    pub palette_name: String,
    /// The palettes found beside this one, for the window's palette key.
    pub palettes: Vec<(String, Image)>,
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

    /// Picks the next palette in the catalog, wrapping through it, and keeps its name.
    pub fn step_palette(&mut self, delta: i32) {
        if self.palettes.is_empty() {
            return;
        }
        let count = self.palettes.len() as i32;
        let current = self
            .palettes
            .iter()
            .position(|(name, _)| *name == self.palette_name)
            .unwrap_or(0) as i32;
        let next = (current + delta).rem_euclid(count) as usize;
        self.palette_name = self.palettes[next].0.clone();
        self.palette = self.palettes[next].1.clone();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A palette whose row y at texels 2..=55 is the flat colour `(y, 2y, 3y)`.
    fn ramp_palette() -> Image {
        let mut rgba = vec![0u8; 64 * 4 * 4];
        for row in 0..4usize {
            for x in 2..=55usize {
                let offset = (row * 64 + x) * 4;
                rgba[offset..offset + 3].copy_from_slice(&[row as u8 * 40, row as u8 * 30, row as u8 * 10]);
                rgba[offset + 3] = 255;
            }
        }
        Image { width: 64, height: 4, rgba }
    }

    #[test]
    fn stepping_the_palette_walks_the_catalog_and_keeps_the_rows() {
        let palette = ramp_palette();
        let catalog = vec![("a".to_string(), palette.clone()), ("b".to_string(), palette.clone())];
        let mut tint = Tint {
            mask: Image { width: 1, height: 1, rgba: vec![255; 4] },
            palette: palette.clone(),
            palette_name: "a".to_string(),
            palettes: catalog,
            rows: [1, 2, 3],
            layer: 0,
        };
        tint.step_palette(1);
        assert_eq!(tint.palette_name, "b");
        assert_eq!(tint.rows, [1, 2, 3], "rows are the item's colour and do not move with the palette");
        tint.step_palette(1);
        assert_eq!(tint.palette_name, "a", "the catalog wraps");
        tint.step_palette(-1);
        assert_eq!(tint.palette_name, "b");
    }

    #[test]
    fn the_swatch_is_the_row_sampled_at_mid_shade() {
        let palette = ramp_palette();
        let tint = Tint {
            mask: Image { width: 1, height: 1, rgba: vec![255; 4] },
            palette,
            palette_name: "ramp".to_string(),
            palettes: Vec::new(),
            rows: [2, 255, 255],
            layer: 0,
        };
        // Row 2 is flat (80, 60, 20); the ramp is flat across shade as well.
        assert_eq!(tint.swatch(0), [80, 60, 20]);
    }
}
