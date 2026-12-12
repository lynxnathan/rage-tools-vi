//! A neutral scene the formats decode into and the viewer draws from.
//!
//! Positions are the game's own units (metres), normals and tangents are
//! unit-length, indices are `u32` and triangles are wound as the game winds them.
//! Nothing here knows about RPF9 or the title's containers: that is
//! `rage-formats`' job, and this is what both it and the viewer agree on.

/// One vertex of one primitive.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
    /// Four bone indices into the skeleton, and their weights, already normalised.
    pub joints: [u16; 4],
    pub weights: [f32; 4],
}

/// One drawable primitive: a triangle list with one material.
#[derive(Clone, Debug, Default)]
pub struct Primitive {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
    /// Index into [`Scene::materials`].
    pub material: usize,
}

/// One named part (a drawable entry): the title draws these as separate models.
#[derive(Clone, Debug, Default)]
pub struct Mesh {
    pub name: String,
    pub primitives: Vec<Primitive>,
}

/// A material as the viewer needs it: what to draw with, not how the title shades.
#[derive(Clone, Debug, Default)]
pub struct Material {
    pub name: String,
    /// Diffuse texture, as a decoded RGBA8 image, if the container had one.
    pub diffuse: Option<Image>,
}

/// An RGBA8 image, top row first.
#[derive(Clone, Debug, Default)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// One bone of a skeleton: its name (from the title's hash when known), its
/// parent, and its bind pose.
#[derive(Clone, Debug, Default)]
pub struct Bone {
    pub name: String,
    pub parent: Option<usize>,
    pub bind: [[f32; 4]; 4],
}

#[derive(Clone, Debug, Default)]
pub struct Scene {
    pub meshes: Vec<Mesh>,
    pub materials: Vec<Material>,
    pub bones: Vec<Bone>,
}

impl Scene {
    /// Total vertices and triangles, for a one-line report.
    pub fn counts(&self) -> (usize, usize) {
        let mut vertices = 0;
        let mut triangles = 0;
        for mesh in &self.meshes {
            for primitive in &mesh.primitives {
                vertices += primitive.vertices.len();
                triangles += primitive.indices.len() / 3;
            }
        }
        (vertices, triangles)
    }
}

/// glTF 2.0, as one `.gltf` file with its buffers in a sibling `.bin`.
///
/// Written by hand rather than through a dependency: the output is small, and a
/// viewer that can read it is the first thing this project needs.
pub mod gltf;
