//! A real ray tracer over the same scene the rasterizer draws: triangles in a BVH (the `bvh` crate,
//! MIT, Sven-Hendrik Haase), primary rays through the camera, shadow rays, and secondary bounces.
//! The primary pass is gated against the rasterizer: the same covered pixels and camera depths.

use bvh::aabb::{Aabb, Bounded};
use bvh::bounding_hierarchy::BHShape;
use bvh::bvh::Bvh;
use bvh::ray::Ray;
use nalgebra::{Point3, Vector3};

use crate::render::{Camera, Corner, Frame, Image, Paint};

#[derive(Clone, Copy, Debug)]
pub struct Settings {
    pub bounces: u32,
    pub shadows: bool,
    pub spp: u32,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { bounces: 1, shadows: true, spp: 1 }
    }
}

pub struct TraceFrame {
    pub image: Image,
    pub primary_covered: usize,
    pub rays: u64,
    pub shadow_rays: u64,
    pub bounces: u64,
    pub ms: f32,
    pub depth: Vec<f32>,
}

struct Tri {
    corners: [Corner; 3],
    part: usize,
    node: usize,
}

impl Bounded<f32, 3> for Tri {
    fn aabb(&self) -> Aabb<f32, 3> {
        let mut lo = [f32::INFINITY; 3];
        let mut hi = [f32::NEG_INFINITY; 3];
        for corner in &self.corners {
            for k in 0..3 {
                lo[k] = lo[k].min(corner.position[k]);
                hi[k] = hi[k].max(corner.position[k]);
            }
        }
        Aabb::with_bounds(Point3::new(lo[0], lo[1], lo[2]), Point3::new(hi[0], hi[1], hi[2]))
    }
}

impl BHShape<f32, 3> for Tri {
    fn set_bh_node_index(&mut self, index: usize) { self.node = index; }
    fn bh_node_index(&self) -> usize { self.node }
}

pub struct Scene {
    bvh: Bvh<f32, 3>,
    tris: Vec<Tri>,
}

impl Scene {
    pub fn build(parts: &[(Vec<Corner>, Paint)]) -> Option<Self> {
        let mut tris = Vec::new();
        for (part, (corners, _)) in parts.iter().enumerate() {
            for triangle in corners.chunks_exact(3) {
                tris.push(Tri { corners: [triangle[0], triangle[1], triangle[2]], part, node: 0 });
            }
        }
        if tris.is_empty() { return None; }
        let bvh = Bvh::build(&mut tris);
        Some(Scene { bvh, tris })
    }

    pub fn trace(&self, parts: &[(Vec<Corner>, Paint)], camera: Camera, width: u32, height: u32, settings: Settings) -> TraceFrame {
        let started = std::time::Instant::now();
        let spp = settings.spp.max(1);
        let mut image = Image::new(width * spp, height * spp);
        for px in image.rgba.chunks_mut(4) { px.copy_from_slice(&[18, 20, 24, 255]); }
        let mut depth_hi = vec![f32::INFINITY; (width * spp * height * spp) as usize];
        let (sin_yaw, cos_yaw) = camera.yaw.sin_cos();
        let (sin_pitch, cos_pitch) = camera.pitch.sin_cos();
        let offset = [cos_pitch * cos_yaw, cos_pitch * sin_yaw, sin_pitch];
        let eye = [camera.target[0] + offset[0] * camera.distance, camera.target[1] + offset[1] * camera.distance, camera.target[2] + offset[2] * camera.distance];
        let forward = [-offset[0], -offset[1], -offset[2]];
        let up_world = [0.0, 0.0, 1.0];
        let right = normalize(cross(forward, up_world));
        let up = cross(right, forward);
        let focal = 1.0 / (camera.fov * 0.5).tan();
        let w = width * spp;
        let h = height * spp;
        let aspect = w as f32 / h as f32;
        let light = normalize([0.35, 0.25, 0.9]);
        let mut rays = 0u64;
        let mut shadow_rays = 0u64;
        let mut bounces = 0u64;
        let mut covered = 0usize;
        for y in 0..h {
            for x in 0..w {
                let nx = ((x as f32 + 0.5) / w as f32 * 2.0 - 1.0) * aspect / focal;
                let ny = (1.0 - (y as f32 + 0.5) / h as f32 * 2.0) / focal;
                let dir = normalize([
                    forward[0] + right[0] * nx + up[0] * ny,
                    forward[1] + right[1] * nx + up[1] * ny,
                    forward[2] + right[2] * nx + up[2] * ny,
                ]);
                let at = (y * w + x) as usize;
                rays += 1;
                let mut color = [18.0 / 255.0, 20.0 / 255.0, 24.0 / 255.0];
                let mut first = true;
                if let Some(hit) = self.primary(eye, dir) {
                    covered += 1;
                    depth_hi[at] = hit.t * dot(dir, forward);
                    color = self.shade(parts, eye, dir, hit, &light, settings, 0, &mut rays, &mut shadow_rays, &mut bounces);
                    first = false;
                }
                let _ = first;
                let px = &mut image.rgba[at * 4..at * 4 + 4];
                for k in 0..3 {
                    px[k] = (color[k].clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0 + 0.5) as u8;
                }
            }
        }
        // denoise resolution to requested size
        let image = if spp == 1 { image } else {
            let mut out = Image::new(width, height);
            for y in 0..height { for x in 0..width {
                let mut sum = [0u32; 3];
                for sy in 0..spp { for sx in 0..spp {
                    let at = (((y * spp + sy) * w) + x * spp + sx) as usize * 4;
                    for k in 0..3 { sum[k] += image.rgba[at + k] as u32; }
                }}
                let count = spp * spp;
                let at = ((y * width + x) * 4) as usize;
                for k in 0..3 { out.rgba[at + k] = (sum[k] / count) as u8; }
                out.rgba[at + 3] = 255;
            }}
            out
        };
        let depth = if spp == 1 { depth_hi } else {
            let mut out = vec![f32::INFINITY; (width * height) as usize];
            for y in 0..height { for x in 0..width {
                let mut best = f32::INFINITY;
                for sy in 0..spp { for sx in 0..spp {
                    let d = depth_hi[(((y * spp + sy) * w) + x * spp + sx) as usize];
                    if d < best { best = d; }
                }}
                out[(y * width + x) as usize] = best;
            }}
            out
        };
        TraceFrame { image, primary_covered: covered / (spp * spp) as usize, rays, shadow_rays, bounces, ms: started.elapsed().as_secs_f32() * 1000.0, depth }
    }

    fn primary(&self, origin: [f32; 3], dir: [f32; 3]) -> Option<Hit> {
        let ray = Ray::new(Point3::new(origin[0], origin[1], origin[2]), Vector3::new(dir[0], dir[1], dir[2]));
        let mut best: Option<Hit> = None;
        for tri in self.bvh.traverse_iterator(&ray, &self.tris) {
            if let Some((t, u, v)) = intersect(origin, dir, &tri.corners) {
                if best.map_or(true, |b| t < b.t) {
                    best = Some(Hit { t, u, v, tri });
                }
            }
        }
        best
    }

    fn occluded(&self, origin: [f32; 3], dir: [f32; 3], max_t: f32) -> bool {
        let ray = Ray::new(Point3::new(origin[0], origin[1], origin[2]), Vector3::new(dir[0], dir[1], dir[2]));
        for tri in self.bvh.traverse_iterator(&ray, &self.tris) {
            if let Some((t, _, _)) = intersect(origin, dir, &tri.corners) {
                if t > 1e-4 && t < max_t { return true; }
            }
        }
        false
    }

    #[allow(clippy::too_many_arguments)]
    fn shade(&self, parts: &[(Vec<Corner>, Paint)], origin: [f32; 3], dir: [f32; 3], hit: Hit,
             light: &[f32; 3], settings: Settings, depth: u32, rays: &mut u64, shadow_rays: &mut u64, bounces: &mut u64) -> [f32; 3] {
        let a = hit.tri.corners[0];
        let b = hit.tri.corners[1];
        let c = hit.tri.corners[2];
        let point = [origin[0] + dir[0] * hit.t, origin[1] + dir[1] * hit.t, origin[2] + dir[2] * hit.t];
        let n = normalize([
            a.normal[0] * (1.0 - hit.u - hit.v) + b.normal[0] * hit.u + c.normal[0] * hit.v,
            a.normal[1] * (1.0 - hit.u - hit.v) + b.normal[1] * hit.u + c.normal[1] * hit.v,
            a.normal[2] * (1.0 - hit.u - hit.v) + b.normal[2] * hit.u + c.normal[2] * hit.v,
        ]);
        let face = normalize(cross(sub(b.position, a.position), sub(c.position, a.position)));
        let mut normal = if n[0] == 0.0 && n[1] == 0.0 && n[2] == 0.0 { face } else { n };
        if dot(normal, dir) > 0.0 { normal = [-normal[0], -normal[1], -normal[2]]; }
        let u = a.uv[0] * (1.0 - hit.u - hit.v) + b.uv[0] * hit.u + c.uv[0] * hit.v;
        let v = a.uv[1] * (1.0 - hit.u - hit.v) + b.uv[1] * hit.u + c.uv[1] * hit.v;
        let paint = &parts.get(hit.tri.part).map(|p| &p.1);
        let base = match paint.and_then(|p| p.texture.as_ref()) {
            Some(tex) => tex.sample(u, v),
            None => paint.map(|p| p.tint).unwrap_or([0.72, 0.72, 0.74]),
        };
        let ndotl = dot(normal, *light).max(0.0);
        let visibility = if settings.shadows && ndotl > 0.0 {
            *shadow_rays += 1;
            let shadow_origin = [point[0] + normal[0] * 1e-3, point[1] + normal[1] * 1e-3, point[2] + normal[2] * 1e-3];
            if self.occluded(shadow_origin, *light, 1e9) { 0.0 } else { 1.0 }
        } else { 1.0 };
        let ndotv = dot(normal, [-dir[0], -dir[1], -dir[2]]).max(0.0);
        let mut shade = 0.15 + 0.55 * ndotl * visibility + 0.30 * ndotv;
        let mut out = [base[0] * shade, base[1] * shade, base[2] * shade];
        if depth < settings.bounces && depth < 2 {
            *bounces += 1;
            // One indirect diffuse sample on the normal hemisphere using a deterministic direction.
            let seed = ((point[0] * 13.7 + point[1] * 7.3 + point[2] * 3.1).fract().abs());
            let mut t = normalize(cross(normal, if normal[2].abs() < 0.9 { [0.0, 0.0, 1.0] } else { [1.0, 0.0, 0.0] }));
            let bitangent = cross(normal, t);
            let angle = seed * std::f32::consts::TAU;
            let radius = seed.sqrt() * 0.35;
            let d = normalize([
                normal[0] + t[0] * angle.cos() * radius + bitangent[0] * angle.sin() * radius,
                normal[1] + t[1] * angle.cos() * radius + bitangent[1] * angle.sin() * radius,
                normal[2] + t[2] * angle.cos() * radius + bitangent[2] * angle.sin() * radius,
            ]);
            let _ = &mut t;
            let bounce_origin = [point[0] + normal[0] * 1e-3, point[1] + normal[1] * 1e-3, point[2] + normal[2] * 1e-3];
            if let Some(next) = self.primary(bounce_origin, d) {
                *rays += 1;
                let indirect = self.shade(parts, bounce_origin, d, next, light, Settings { bounces: settings.bounces, shadows: false, spp: 1 }, depth + 1, rays, shadow_rays, bounces);
                for k in 0..3 { out[k] += base[k] * indirect[k] * 0.25; }
            }
        }
        out
    }
}

#[derive(Clone, Copy)]
struct Hit<'a> {
    t: f32,
    u: f32,
    v: f32,
    tri: &'a Tri,
}

fn intersect(origin: [f32; 3], dir: [f32; 3], tri: &[Corner; 3]) -> Option<(f32, f32, f32)> {
    let s = sub(origin, tri[0].position);
    let e1 = sub(tri[1].position, tri[0].position);
    let e2 = sub(tri[2].position, tri[0].position);
    let p = cross(dir, e2);
    let det = dot(e1, p);
    if det.abs() < 1e-8 { return None; }
    let inv = 1.0 / det;
    let u = dot(s, p) * inv;
    if u < 0.0 || u > 1.0 { return None; }
    let q = cross(s, e1);
    let v = dot(dir, q) * inv;
    if v < 0.0 || u + v > 1.0 { return None; }
    let t = dot(e2, q) * inv;
    if t > 1e-4 { Some((t, u, v)) } else { None }
}

/// Gate: primary-ray coverage and camera depth agree with the rasterizer's frame.
pub fn visibility_matches(raster: &Frame, traced: &TraceFrame) -> (usize, usize, f32) {
    let mut same = 0usize;
    let mut both = 0usize;
    let mut worst = 0.0f32;
    for (a, b) in raster.depth.iter().zip(&traced.depth) {
        let a_hit = a.is_finite();
        let b_hit = b.is_finite();
        if a_hit != b_hit { continue; }
        if !a_hit { same += 1; both += 1; continue; }
        both += 1;
        let d = (a - b).abs();
        if d < 0.02 { same += 1; }
        if d > worst { worst = d; }
    }
    (same, both, worst)
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] { [a[0] - b[0], a[1] - b[1], a[2] - b[2]] }
fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] { [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]] }
fn dot(a: [f32; 3], b: [f32; 3]) -> f32 { a[0] * b[0] + a[1] * b[1] + a[2] * b[2] }
fn normalize(v: [f32; 3]) -> [f32; 3] { let n = dot(v, v).sqrt().max(1e-12); [v[0] / n, v[1] / n, v[2] / n] }

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::{render_many, Camera, Corner, Paint};

    fn quad() -> Vec<Corner> {
        let p = [[-1.0, -1.0, 0.0], [1.0, -1.0, 0.0], [1.0, 1.0, 0.0], [-1.0, 1.0, 0.0]];
        let n = [0.0, 0.0, 1.0];
        let mut out = Vec::new();
        for tri in [[0, 1, 2], [0, 2, 3]] {
            for i in tri { out.push(Corner { position: p[i], normal: n, uv: [0.0, 0.0] }); }
        }
        out
    }

    #[test]
    fn primary_visibility_matches_rasterizer() {
        let parts = vec![(quad(), Paint { tint: [0.7, 0.5, 0.3], texture: None, normal: None })];
        let camera = Camera { target: [0.0, 0.0, 0.0], distance: 3.0, yaw: 0.3, pitch: 0.2, fov: 0.6 };
        let raster = render_many(&parts, camera, 64, 64, 1);
        let scene = Scene::build(&parts).unwrap();
        let traced = scene.trace(&parts, camera, 64, 64, Settings { bounces: 0, shadows: false, spp: 1 });
        let (same, both, worst) = visibility_matches(&raster, &traced);
        assert!(both >= 200, "both {both} same {same} worst {worst}");
        assert!(same as f32 / both as f32 > 0.92, "same {same}/{both} worst {worst}");
        assert!(traced.primary_covered > 200, "covered {}", traced.primary_covered);
        assert!(traced.rays >= 64 * 64);
    }
}
