//! Bakes a ped garment's colour: the albedo is a tint mask, the palette is a 64 × 256 ramp atlas.
//!
//! `col = palette[G][r0]`, then lerp toward `palette[G][r1]` by `R`, then toward `palette[G][r2]` by
//! `B` — the formula the community's reader uses and the one that makes a mask look like fabric.
//! `255` in a row means "off". The palette's rows are colours as dark→light ramps in texels 2..=55,
//! so a mask texel's green channel picks the shade along that ramp.

use crate::render::Image;

fn srgb_to_linear(v: u8) -> f32 {
    let c = f32::from(v) / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn linear_to_srgb(v: f32) -> u8 {
    let c = v.clamp(0.0, 1.0);
    let s = if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    };
    (s.clamp(0.0, 1.0) * 255.0).round() as u8
}

/// One palette texel at `(row, u)` sampled the way the hardware samples the palette:
/// direct `u` across the full palette width, clamp-to-edge bilinear, in linear RGB.
///
/// Ported from SixNG `pedtint::Palette::sample_direct` (GPL-3.0, credited in CREDITS.md):
/// the game samples the palette as an sRGB texture at `u = G` with no `2..=55` remapping.
pub fn sample_direct(palette: &Image, row: u8, shade: u8) -> [f32; 3] {
    if palette.width == 0 || palette.height == 0 {
        return [1.0; 3];
    }
    let y = usize::from(row).min(palette.height as usize - 1);
    let u = f32::from(shade) / 255.0;
    let x = (u * palette.width as f32 - 0.5).clamp(0.0, (palette.width - 1) as f32);
    let x0 = x.floor() as usize;
    let x1 = (x0 + 1).min(palette.width as usize - 1);
    let weight = x - x0 as f32;
    let at = |x: usize| -> [f32; 3] {
        let offset = (y * palette.width as usize + x) * 4;
        match palette.rgba.get(offset..offset + 4) {
            Some(px) => [srgb_to_linear(px[0]), srgb_to_linear(px[1]), srgb_to_linear(px[2])],
            None => [1.0; 3],
        }
    };
    let (a, b) = (at(x0), at(x1));
    [0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * weight)
}

/// The mask, coloured by the palette's three rows, the way `PS_DeferredPedTexturedNC` does it:
/// linear RGB, `col = palette(G, r0)`, lerp toward `palette(G, r1)` by R, toward `palette(G, r2)`
/// by B, then back to sRGB. Ported from SixNG `pedtint::bake_tint_3row`.
pub fn bake(mask: &Image, palette: &Image, rows: [u8; 3]) -> Image {
    let mut out = Image { width: mask.width, height: mask.height, rgba: vec![255; mask.rgba.len()] };
    if rows[0] == 255 {
        for (index, texel) in mask.rgba.chunks_exact(4).enumerate() {
            out.rgba[index * 4..index * 4 + 4].copy_from_slice(&[texel[0], texel[1], texel[2], texel[3]]);
        }
        return out;
    }
    let lut = |row: u8| -> Vec<[f32; 3]> { (0..=255u8).map(|g| sample_direct(palette, row, g)).collect() };
    let lut0 = lut(rows[0]);
    let lut1 = (rows[1] != 255 && rows[1] != rows[0]).then(|| lut(rows[1]));
    let lut2 = (rows[2] != 255).then(|| lut(rows[2]));
    for (index, texel) in mask.rgba.chunks_exact(4).enumerate() {
        let g = usize::from(texel[1]);
        let mut colour = lut0[g];
        if let Some(toward) = &lut1 {
            let weight = f32::from(texel[0]) / 255.0;
            for k in 0..3 {
                colour[k] += (toward[g][k] - colour[k]) * weight;
            }
        }
        if let Some(toward) = &lut2 {
            let weight = f32::from(texel[2]) / 255.0;
            for k in 0..3 {
                colour[k] += (toward[g][k] - colour[k]) * weight;
            }
        }
        for k in 0..3 {
            out.rgba[index * 4 + k] = linear_to_srgb(colour[k]);
        }
        out.rgba[index * 4 + 3] = texel[3];
    }
    out
}

/// The colour words an item's colour tag uses, with the sRGB colour each names:
/// SixNG `pedtint::COLOUR_WORDS`.
pub const COLOUR_WORDS: &[(&str, [u8; 3])] = &[
    ("black", [28, 28, 30]),
    ("blue", [52, 84, 150]),
    ("white", [235, 235, 232]),
    ("brown", [104, 72, 48]),
    ("gold", [201, 162, 74]),
    ("grey", [128, 130, 133]),
    ("khaki", [176, 158, 116]),
    ("red", [170, 36, 40]),
    ("silver", [186, 188, 192]),
    ("navy", [30, 42, 84]),
    ("pink", [224, 140, 168]),
    ("green", [56, 118, 70]),
    ("purple", [110, 62, 140]),
    ("olive", [98, 104, 58]),
    ("yellow", [224, 196, 64]),
    ("orange", [220, 120, 40]),
    ("cream", [236, 226, 198]),
    ("beige", [212, 196, 164]),
];

/// The colour word nearest to an sRGB colour: SixNG `pedtint::nearest_word`.
pub fn nearest_word(colour: [u8; 3]) -> &'static str {
    COLOUR_WORDS
        .iter()
        .min_by_key(|(_, word)| {
            (0..3)
                .map(|k| (i32::from(word[k]) - i32::from(colour[k])).pow(2))
                .sum::<i32>()
        })
        .map(|(name, _)| *name)
        .unwrap_or("grey")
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
        let colour = sample_direct(&self.palette, row, 128);
        [0, 1, 2].map(|k| linear_to_srgb(colour[k]))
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
    fn preset_layers_hit_base_and_tint_at_the_ends() {
        let mask_zero = Image { width: 4, height: 4, rgba: vec![0; 4 * 4 * 4] };
        let mask_full = Image { width: 4, height: 4, rgba: vec![255; 4 * 4 * 4] };
        let layer = |mask: Image, opacity: f32, tint: [f32; 3]| LookLayer {
            mask,
            scale: [1.0, 1.0],
            rotation: 0.0,
            opacity,
            tint,
        };
        // Mask zero: the baked texel is the base colour exactly.
        let flat = bake_look([0x49, 0x4b, 0x3e], &[layer(mask_zero, 1.0, [1.0, 0.0, 0.0])], 4, 4);
        assert_eq!(&flat.rgba[0..3], &[0x49, 0x4b, 0x3e]);
        // Mask full, opacity 1: it is the layer's tint exactly.
        let tinted = bake_look([0x49, 0x4b, 0x3e], &[layer(mask_full.clone(), 1.0, [0.4, 0.6, 1.0])], 4, 4);
        assert_eq!(&tinted.rgba[0..3], &[102, 153, 255]);
        // Half opacity: halfway between the two.
        let half = bake_look([0, 0, 0], &[layer(mask_full, 0.5, [1.0, 1.0, 1.0])], 4, 4);
        assert!((half.rgba[0] as i32 - 128).abs() <= 1);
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

/// One tint-mask layer of a `GarmentPreset`: a mask texture tiled at `scale` (rotated) over the
/// garment's UVs, blended toward `tint` by mask × opacity. Numbers come from SixNG's
/// `materials --preset` output through `tools/preset_look.py`.
pub struct LookLayer {
    pub mask: Image,
    pub scale: [f32; 2],
    pub rotation: f32,
    pub opacity: f32,
    pub tint: [f32; 3],
}

fn sample_wrap(image: &Image, u: f32, v: f32) -> f32 {
    if image.width == 0 || image.height == 0 {
        return 0.0;
    }
    let wrap = |x: f32, n: u32| -> f32 {
        let x = x - x.floor();
        let x = if x < 0.0 { x + 1.0 } else { x };
        x * n as f32 - 0.5
    };
    let x = wrap(u, image.width);
    let y = wrap(v, image.height);
    let x0 = x.floor() as i32;
    let y0 = y.floor() as i32;
    let fx = x - x0 as f32;
    let fy = y - y0 as f32;
    let at = |ix: i32, iy: i32| -> f32 {
        let ix = ix.rem_euclid(image.width as i32) as usize;
        let iy = iy.rem_euclid(image.height as i32) as usize;
        let offset = (iy * image.width as usize + ix) * 4;
        match image.rgba.get(offset..offset + 4) {
            Some(p) => (f32::from(p[0]) + f32::from(p[1]) + f32::from(p[2])) / (3.0 * 255.0),
            None => 0.0,
        }
    };
    let (a, b, c, d) = (at(x0, y0), at(x0 + 1, y0), at(x0, y0 + 1), at(x0 + 1, y0 + 1));
    (a * (1.0 - fx) + b * fx) * (1.0 - fy) + (c * (1.0 - fx) + d * fx) * fy
}

/// Bakes a preset's base colour and tint-mask layers into an sRGB albedo in UV space.
///
/// A texel where every mask is zero is the base colour exactly; a mask of 1 and opacity 1 is the
/// layer's tint exactly, so both ends are checkable without a picture.
pub fn bake_look(base: [u8; 3], layers: &[LookLayer], width: u32, height: u32) -> Image {
    let mut rgba = vec![255u8; (width * height * 4) as usize];
    let base = [f32::from(base[0]) / 255.0, f32::from(base[1]) / 255.0, f32::from(base[2]) / 255.0];
    for y in 0..height {
        for x in 0..width {
            let u = (x as f32 + 0.5) / width as f32;
            let v = (y as f32 + 0.5) / height as f32;
            let mut colour = base;
            for layer in layers {
                let (sn, cs) = layer.rotation.sin_cos();
                let px = u * layer.scale[0];
                let py = v * layer.scale[1];
                let rx = px * cs - py * sn;
                let ry = px * sn + py * cs;
                let m = sample_wrap(&layer.mask, rx, ry);
                let t = (m * layer.opacity).clamp(0.0, 1.0);
                for k in 0..3 {
                    colour[k] += (layer.tint[k] - colour[k]) * t;
                }
            }
            let offset = ((y * width + x) * 4) as usize;
            for k in 0..3 {
                rgba[offset + k] = (colour[k].clamp(0.0, 1.0) * 255.0).round() as u8;
            }
        }
    }
    Image { width, height, rgba }
}
