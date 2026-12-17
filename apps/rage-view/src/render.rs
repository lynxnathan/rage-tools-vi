//! A software rasterizer: one mesh, an orbit camera, a z-buffer, a texture.
//!
//! Written by hand for the same reason the glTF writer was: the first thing this project needs is a
//! picture of its own data, and a picture needs no driver, no window and no library. The title's
//! world is z-up and its units are metres, so the camera orbits the vertical axis and "up" is +z.
//!
//! Every triangle is drawn twice-sided and shaded with a headlight plus a light from above; a
//! primitive with UVs and a texture is sampled nearest, because a viewer's job here is to say
//! whether a texture lines up, not to filter it.

/// One triangle corner: a position, a normal and a UV.
#[derive(Clone, Copy, Debug, Default)]
pub struct Corner {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
}

/// RGBA8, top row first.
#[derive(Clone, Debug, Default)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl Image {
    pub fn new(width: u32, height: u32) -> Self {
        Image { width, height, rgba: vec![0; (width * height * 4) as usize] }
    }

    /// Nearest sample, wrapping, in UV space.
    pub fn sample(&self, u: f32, v: f32) -> [f32; 3] {
        if self.width == 0 || self.height == 0 || self.rgba.len() < 4 {
            return [1.0, 1.0, 1.0];
        }
        let u = u - u.floor();
        // SixNG writes OBJ UVs bottom-left (v up); PNG/raw pixels are stored top-left first.
        let v = 1.0 - (v - v.floor());
        let x = ((u * self.width as f32) as u32).min(self.width - 1);
        let y = ((v * self.height as f32) as u32).min(self.height - 1);
        let at = ((y * self.width + x) * 4) as usize;
        match self.rgba.get(at..at + 4) {
            Some(px) => [px[0] as f32 / 255.0, px[1] as f32 / 255.0, px[2] as f32 / 255.0],
            None => [1.0, 1.0, 1.0],
        }
    }
}

/// Where the camera stands and what it looks at.
#[derive(Clone, Copy, Debug)]
pub struct Camera {
    pub target: [f32; 3],
    /// Metres from the target.
    pub distance: f32,
    /// Radians around the vertical axis, and above the horizon.
    pub yaw: f32,
    pub pitch: f32,
    /// Vertical field of view, radians.
    pub fov: f32,
}

impl Default for Camera {
    fn default() -> Self {
        Camera { target: [0.0; 3], distance: 3.0, yaw: 0.6, pitch: 0.25, fov: 0.6 }
    }
}

/// What a drawn mesh is made of.
#[derive(Clone, Debug, Default)]
pub struct Paint {
    /// Colour when there is no texture.
    pub tint: [f32; 3],
    pub texture: Option<Image>,
    /// A tangent-space normal map: two channels stored, the third reconstructed. This is what a
    /// BC5 `bumptex` slot holds, and it is the difference between a grey shape and a surface.
    pub normal: Option<Image>,
}

/// The frame an orbit camera drew, and how much of it was covered.
pub struct Frame {
    pub image: Image,
    pub triangles_drawn: usize,
    pub pixels_covered: usize,
    /// Pixels whose normal came from the normal map rather than the mesh.
    pub normal_mapped: usize,
    /// Per pixel, the depth of whatever was drawn there (`INFINITY` where nothing was) — what lets
    /// several parts share one picture without guessing an order.
    pub depth: Vec<f32>,
}

/// A vertex after the camera: screen position, depth and the values to interpolate.
#[derive(Clone, Copy)]
struct Projected {
    x: f32,
    y: f32,
    depth: f32,
    inverse_depth: f32,
    corner: Corner,
}

/// Several parts into one frame: one image and one depth buffer, so parts occlude each other the way
/// they do in the game rather than being composited per part.
pub fn render_many(parts: &[(Vec<Corner>, Paint)], camera: Camera, width: u32, height: u32, supersample: u32) -> Frame {
    let mut composed = Frame {
        image: Image::new(width, height),
        triangles_drawn: 0,
        pixels_covered: 0,
        normal_mapped: 0,
        depth: vec![f32::INFINITY; (width * height) as usize],
    };
    for pixel in composed.image.rgba.chunks_mut(4) {
        pixel.copy_from_slice(&[18, 20, 24, 255]);
    }
    for (corners, paint) in parts {
        let part = render(corners, paint, camera, width, height, supersample);
        composed.triangles_drawn += part.triangles_drawn;
        composed.normal_mapped += part.normal_mapped;
        // The nearer sample keeps the pixel: a body and the trousers over it resolve by depth, not
        // by the order the parts were read.
        for index in 0..composed.depth.len() {
            if part.depth[index] < composed.depth[index] {
                composed.depth[index] = part.depth[index];
                composed.image.rgba[index * 4..index * 4 + 4].copy_from_slice(&part.image.rgba[index * 4..index * 4 + 4]);
            }
        }
    }
    composed.pixels_covered = composed.depth.iter().filter(|d| d.is_finite()).count();
    composed
}

pub fn render(corners: &[Corner], paint: &Paint, camera: Camera, width: u32, height: u32, supersample: u32) -> Frame {
    let scale = supersample.max(1);
    let (w, h) = (width * scale, height * scale);
    let mut image = Image::new(w, h);
    // The background: a dark flat field, so an unlit silhouette is still a shape.
    for pixel in image.rgba.chunks_mut(4) {
        pixel.copy_from_slice(&[18, 20, 24, 255]);
    }

    let (sin_yaw, cos_yaw) = camera.yaw.sin_cos();
    let (sin_pitch, cos_pitch) = camera.pitch.sin_cos();
    let offset = [cos_pitch * cos_yaw, cos_pitch * sin_yaw, sin_pitch];
    let eye = [
        camera.target[0] + offset[0] * camera.distance,
        camera.target[1] + offset[1] * camera.distance,
        camera.target[2] + offset[2] * camera.distance,
    ];
    // Camera basis: it looks along -forward, with +z of the world for its up.
    let forward = [-offset[0], -offset[1], -offset[2]];
    let up_world = [0.0, 0.0, 1.0];
    let right = normalize(cross(forward, up_world));
    let up = cross(right, forward);
    let focal = 1.0 / (camera.fov * 0.5).tan();
    let aspect = w as f32 / h as f32;

    let to_view = |p: [f32; 3]| -> [f32; 3] {
        let d = [p[0] - eye[0], p[1] - eye[1], p[2] - eye[2]];
        [dot(d, right), dot(d, up), dot(d, forward)]
    };
    let to_screen = |v: [f32; 3]| -> Option<Projected> {
        // A point at or behind the eye cannot be projected.
        if v[2] <= 1e-4 {
            return None;
        }
        let inverse_depth = 1.0 / v[2];
        let ndc_x = v[0] * focal / aspect * inverse_depth;
        let ndc_y = v[1] * focal * inverse_depth;
        Some(Projected {
            x: (ndc_x * 0.5 + 0.5) * w as f32,
            y: (0.5 - ndc_y * 0.5) * h as f32,
            depth: v[2],
            inverse_depth,
            corner: Corner::default(),
        })
    };

    let mut depth_buffer = vec![f32::INFINITY; (w * h) as usize];
    let light = normalize([0.35, 0.25, 0.9]);
    let mut triangles_drawn = 0usize;
    let mut pixels_covered = 0usize;
    let mut normal_mapped = 0usize;

    for triangle in corners.chunks_exact(3) {
        // The camera-space points, and their normals turned the same way by the shading below.
        let mut screen = [Projected::default(); 3];
        let mut visible = true;
        for (index, corner) in triangle.iter().enumerate() {
            let view = to_view(corner.position);
            match to_screen(view) {
                Some(mut projected) => {
                    projected.corner = *corner;
                    screen[index] = projected;
                }
                None => {
                    visible = false;
                    break;
                }
            }
        }
        if !visible {
            continue;
        }
        triangles_drawn += 1;

        // The face normal, flipped toward the eye, is the fallback when a mesh has none.
        let a = triangle[0].position;
        let b = triangle[1].position;
        let c = triangle[2].position;
        let face = normalize(cross([b[0] - a[0], b[1] - a[1], b[2] - a[2]], [c[0] - a[0], c[1] - a[1], c[2] - a[2]]));
        // A tangent frame from the triangle's own UVs, so a normal map can be turned into the
        // surface's space. Degenerate UVs leave it zero and the map is ignored for this triangle.
        let (tangent, bitangent) = tangent_frame(triangle);
        let center = [(a[0] + b[0] + c[0]) / 3.0, (a[1] + b[1] + c[1]) / 3.0, (a[2] + b[2] + c[2]) / 3.0];
        let to_eye = normalize([eye[0] - center[0], eye[1] - center[1], eye[2] - center[2]]);
        let facing = if dot(face, to_eye) < 0.0 { [-face[0], -face[1], -face[2]] } else { face };

        let area = (screen[1].x - screen[0].x) * (screen[2].y - screen[0].y) - (screen[2].x - screen[0].x) * (screen[1].y - screen[0].y);
        if area.abs() < 1e-7 {
            continue;
        }
        let minimum_x = screen.iter().map(|p| p.x).fold(f32::INFINITY, f32::min).max(0.0).floor() as i64;
        // `ceil` of `h - 0.001` is `h`, one row past the buffer: a triangle touching the bottom edge
        // indexed out of range and took the window down. The last addressable pixel is `h - 1`.
        let maximum_x = screen.iter().map(|p| p.x).fold(f32::NEG_INFINITY, f32::max).min((w.saturating_sub(1)) as f32) as i64;
        let minimum_y = screen.iter().map(|p| p.y).fold(f32::INFINITY, f32::min).max(0.0).floor() as i64;
        let maximum_y = screen.iter().map(|p| p.y).fold(f32::NEG_INFINITY, f32::max).min((h.saturating_sub(1)) as f32) as i64;

        for y in minimum_y..=maximum_y {
            for x in minimum_x..=maximum_x {
                let px = x as f32 + 0.5;
                let py = y as f32 + 0.5;
                // Barycentrics by edge functions, normalised by the signed area.
                let w0 = ((screen[1].x - px) * (screen[2].y - py) - (screen[2].x - px) * (screen[1].y - py)) / area;
                let w1 = ((screen[2].x - px) * (screen[0].y - py) - (screen[0].x - px) * (screen[2].y - py)) / area;
                let w2 = 1.0 - w0 - w1;
                if w0 < 0.0 || w1 < 0.0 || w2 < 0.0 {
                    continue;
                }
                // Perspective-correct depth, then the attributes.
                let inverse = w0 * screen[0].inverse_depth + w1 * screen[1].inverse_depth + w2 * screen[2].inverse_depth;
                if inverse <= 0.0 {
                    continue;
                }
                let depth = 1.0 / inverse;
                let at = (y * w as i64 + x) as usize;
                if depth >= depth_buffer[at] {
                    continue;
                }
                let (b0, b1, b2) = (w0 * screen[0].inverse_depth * depth, w1 * screen[1].inverse_depth * depth, w2 * screen[2].inverse_depth * depth);

                let normal = normalize([
                    triangle[0].normal[0] * b0 + triangle[1].normal[0] * b1 + triangle[2].normal[0] * b2,
                    triangle[0].normal[1] * b0 + triangle[1].normal[1] * b1 + triangle[2].normal[1] * b2,
                    triangle[0].normal[2] * b0 + triangle[1].normal[2] * b1 + triangle[2].normal[2] * b2,
                ]);
                // A mesh without normals (or a degenerate set) falls back to the face.
                let normal = if normal[0].is_nan() || (normal[0] == 0.0 && normal[1] == 0.0 && normal[2] == 0.0) {
                    facing
                } else if dot(normal, to_eye) < 0.0 {
                    [-normal[0], -normal[1], -normal[2]]
                } else {
                    normal
                };

                let u = triangle[0].uv[0] * b0 + triangle[1].uv[0] * b1 + triangle[2].uv[0] * b2;
                let v = triangle[0].uv[1] * b0 + triangle[1].uv[1] * b1 + triangle[2].uv[1] * b2;
                let base = match &paint.texture {
                    Some(texture) => texture.sample(u, v),
                    None => paint.tint,
                };

                // The normal map bends the vertex normal: two stored channels, the third rebuilt
                // from the unit length the map implies, then rotated into the surface's frame.
                let shaded_normal = match &paint.normal {
                    Some(map) if dot(tangent, tangent) > 0.0 => {
                        normal_mapped += 1;
                        let sample = map.sample(u, v);
                        let (x, y) = (sample[0] * 2.0 - 1.0, sample[1] * 2.0 - 1.0);
                        let z = (1.0 - x * x - y * y).max(0.0).sqrt();
                        normalize([
                            tangent[0] * x + bitangent[0] * y + normal[0] * z,
                            tangent[1] * x + bitangent[1] * y + normal[1] * z,
                            tangent[2] * x + bitangent[2] * y + normal[2] * z,
                        ])
                    }
                    _ => normal,
                };
                let lambert = dot(shaded_normal, light).max(0.0);
                let headlight = dot(shaded_normal, to_eye).max(0.0);
                let shade = 0.15 + 0.55 * lambert + 0.30 * headlight;
                depth_buffer[at] = depth;
                let pixel = &mut image.rgba[at * 4..at * 4 + 4];
                for channel in 0..3 {
                    pixel[channel] = (base[channel] * shade).clamp(0.0, 1.0).powf(1.0 / 2.2).mul_add(255.0, 0.5) as u8;
                }
                pixel[3] = 255;
                pixels_covered += 1;
            }
        }
    }

    // Depth at the final resolution: the nearest supersampled sample wins, which is what decides
    // which part is in front.
    let depth_out = if scale == 1 {
        depth_buffer.clone()
    } else {
        let mut out = vec![f32::INFINITY; (width * height) as usize];
        for y in 0..height {
            for x in 0..width {
                let mut nearest = f32::INFINITY;
                for sy in 0..scale {
                    for sx in 0..scale {
                        let sample = depth_buffer[(((y * scale + sy) * w) + x * scale + sx) as usize];
                        if sample < nearest {
                            nearest = sample;
                        }
                    }
                }
                out[(y * width + x) as usize] = nearest;
            }
        }
        out
    };

    // Downsample by averaging, which is the cheapest antialiasing there is.
    let image = if scale == 1 {
        image
    } else {
        let mut out = Image::new(width, height);
        for y in 0..height {
            for x in 0..width {
                let mut sum = [0u32; 3];
                for sy in 0..scale {
                    for sx in 0..scale {
                        let at = (((y * scale + sy) * w) + x * scale + sx) as usize * 4;
                        for channel in 0..3 {
                            sum[channel] += image.rgba[at + channel] as u32;
                        }
                    }
                }
                let count = (scale * scale) as u32;
                let at = ((y * width + x) * 4) as usize;
                for channel in 0..3 {
                    out.rgba[at + channel] = (sum[channel] / count) as u8;
                }
                out.rgba[at + 3] = 255;
            }
        }
        out
    };

    Frame { image, triangles_drawn, pixels_covered, normal_mapped, depth: depth_out }
}

/// The triangle's tangent and bitangent, from its positions and UVs.
/// How many triangles have a usable tangent frame, and how many pixels took the normal-map path.
/// Kept as a check: a normal map that changes nothing is either absent or has no frame to work in.
pub fn frames(corners: &[Corner]) -> (usize, usize) {
    let total = corners.len() / 3;
    let usable = corners
        .chunks_exact(3)
        .filter(|triangle| {
            let (tangent, _) = tangent_frame(triangle);
            dot(tangent, tangent) > 0.0
        })
        .count();
    (usable, total)
}

fn tangent_frame(triangle: &[Corner]) -> ([f32; 3], [f32; 3]) {
    let [a, b, c] = [triangle[0], triangle[1], triangle[2]];
    let edge1 = [b.position[0] - a.position[0], b.position[1] - a.position[1], b.position[2] - a.position[2]];
    let edge2 = [c.position[0] - a.position[0], c.position[1] - a.position[1], c.position[2] - a.position[2]];
    let du1 = [b.uv[0] - a.uv[0], b.uv[1] - a.uv[1]];
    let du2 = [c.uv[0] - a.uv[0], c.uv[1] - a.uv[1]];
    let determinant = du1[0] * du2[1] - du2[0] * du1[1];
    if determinant.abs() < 1e-9 {
        return ([0.0; 3], [0.0; 3]);
    }
    let r = 1.0 / determinant;
    let tangent = [
        (edge1[0] * du2[1] - edge2[0] * du1[1]) * r,
        (edge1[1] * du2[1] - edge2[1] * du1[1]) * r,
        (edge1[2] * du2[1] - edge2[2] * du1[1]) * r,
    ];
    let bitangent = [
        (edge2[0] * du1[0] - edge1[0] * du2[0]) * r,
        (edge2[1] * du1[0] - edge1[1] * du2[0]) * r,
        (edge2[2] * du1[0] - edge1[2] * du2[0]) * r,
    ];
    (normalize(tangent), normalize(bitangent))
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn normalize(v: [f32; 3]) -> [f32; 3] {
    let length = dot(v, v).sqrt();
    if length <= 1e-12 {
        [0.0, 0.0, 0.0]
    } else {
        [v[0] / length, v[1] / length, v[2] / length]
    }
}

impl Default for Projected {
    fn default() -> Self {
        Projected { x: 0.0, y: 0.0, depth: 0.0, inverse_depth: 0.0, corner: Corner::default() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sample_reads_obj_bottom_left_uvs_from_top_down_rows() {
        // Two rows: top red, bottom blue. OBJ/glTF UVs are bottom-left: v=0 is the bottom
        // row, v=0.99 the top row.
        let img = Image {
            width: 1,
            height: 2,
            rgba: vec![255, 0, 0, 255, 0, 0, 255, 255],
        };
        assert_eq!(img.sample(0.5, 0.0), [0.0, 0.0, 1.0]);
        assert_eq!(img.sample(0.5, 0.99), [1.0, 0.0, 0.0]);
    }
}
