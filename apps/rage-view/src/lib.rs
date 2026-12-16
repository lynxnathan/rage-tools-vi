//! `rage-view`: one decoded mesh, drawn by our own rasterizer, written as a PNG.
//!
//! The viewer exists to answer one question per iteration — does this model, this normal, this UV,
//! this texture actually line up — so it takes a file and gives a picture, with no window in the
//! way. The archive-to-scene step feeds the same entry point.

pub mod obj;
pub mod window;
pub mod render;
pub mod tint;
pub mod webglb;

use render::{Camera, Image};

/// A `.raw` image as the decoders write it: `u32 width | u32 height | RGBA8`.
pub fn read_raw(path: &str) -> Option<Image> {
    let bytes = std::fs::read(path).ok()?;
    if bytes.len() < 8 {
        return None;
    }
    let width = u32::from_le_bytes(bytes[0..4].try_into().ok()?);
    let height = u32::from_le_bytes(bytes[4..8].try_into().ok()?);
    let rgba = bytes.get(8..)?.to_vec();
    if rgba.len() < (width * height * 4) as usize {
        return None;
    }
    Some(Image { width, height, rgba })
}

/// Writes an RGBA8 image as a PNG.
pub fn write_png(path: &str, image: &Image) -> Result<(), String> {
    let file = std::fs::File::create(path).map_err(|e| e.to_string())?;
    let writer = std::io::BufWriter::new(file);
    let mut encoder = png::Encoder::new(writer, image.width, image.height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
    writer.write_image_data(&image.rgba).map_err(|e| e.to_string())?;
    Ok(())
}

/// Framing that fits a box in the view, whatever its size: the camera sits far enough that the
/// box's diagonal fills the field of view.
pub fn frame(corners: &[render::Corner], yaw: f32, pitch: f32, fov: f32) -> Camera {
    let (minimum, maximum) = obj::bounds(corners);
    let center = [
        (minimum[0] + maximum[0]) * 0.5,
        (minimum[1] + maximum[1]) * 0.5,
        (minimum[2] + maximum[2]) * 0.5,
    ];
    let size = [maximum[0] - minimum[0], maximum[1] - minimum[1], maximum[2] - minimum[2]];
    let radius = (size[0] * size[0] + size[1] * size[1] + size[2] * size[2]).sqrt() * 0.5;
    let distance = (radius / (fov * 0.5).tan()).max(0.5) * 1.15;
    Camera { target: center, distance, yaw, pitch, fov }
}

/// What a model's material is allowed to say.
#[derive(Clone, Debug)]
pub struct Look {
    pub albedo: Option<String>,
    pub normal: Option<String>,
    pub tint: Option<[f32; 3]>,
    pub yaw: Option<f32>,
    pub pitch: Option<f32>,
    pub zoom: f32,
    pub size: (u32, u32),
    pub out: String,
}

impl Default for Look {
    fn default() -> Self {
        Look { albedo: None, normal: None, tint: None, yaw: None, pitch: None, zoom: 1.0, size: (900, 900), out: "view.png".into() }
    }
}
pub mod trace;
