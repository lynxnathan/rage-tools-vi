//! A dictionary's models, assembled: drawable → LOD models → geometries → meshes.
//!
//! Every offset here comes from a structure that names it — the geometry names its vertex blob and
//! its meshlet descriptor, the descriptor names its buffer, the model names its box. Nothing is
//! typed in, which is what makes this the path a viewer can use: the archive moves, the structures
//! move, and the walk follows them.

use crate::drawable::{self, Drawable};
use crate::mesh::Mesh;
use crate::{Container, Pointer, Resource, Segment};

/// One geometry, decoded.
#[derive(Clone, Debug)]
pub struct Part {
    /// `lod<lod>_model<model>_geometry<geometry>`, in the order the structures list them.
    pub name: String,
    pub lod: usize,
    pub model: usize,
    pub geometry: usize,
    /// The model's own bounding box, which the positions were quantised against.
    pub bounds: ([f32; 3], [f32; 3]),
    pub mesh: Mesh,
}

/// What a walk over a resource found, and what it could not read.
#[derive(Clone, Debug, Default)]
pub struct Walk {
    pub parts: Vec<Part>,
    /// One line per geometry that did not build, with the reason.
    pub skipped: Vec<String>,
}

/// Every geometry of every drawable the resource holds, at every LOD.
pub fn walk(r: &Resource, start: Pointer) -> Walk {
    let mut walk = Walk::default();
    let drawables: Vec<Pointer> = match crate::object_pointers(r, start) {
        Some(objects) if crate::identify(r) == Container::DrawableDictionary => objects,
        _ => vec![Pointer { segment: Segment::System, offset: start.offset }],
    };
    for pointer in drawables {
        let Ok(found) = drawable::drawable(r, pointer) else {
            walk.skipped.push(format!("{:#x}: not a drawable", pointer.offset));
            continue;
        };
        walk_drawable(r, &found, &mut walk);
    }
    walk
}

/// Adds one drawable's geometries to the walk.
pub fn walk_drawable(r: &Resource, found: &Drawable, walk: &mut Walk) {
    for (lod, models) in found.lods.iter().enumerate() {
        for (model, entry) in models.iter().enumerate() {
            let Some(bounds) = entry.bounds else {
                walk.skipped.push(format!("lod {lod} model {model}: the model names no box"));
                continue;
            };
            for (index, geometry) in entry.geometries.iter().enumerate() {
                let name = format!("lod{lod}_model{model}_geometry{index}");
                let Some(vertex) = &geometry.vertex else {
                    walk.skipped.push(format!("{name}: no vertex blob"));
                    continue;
                };
                let Some(blob) = r.graphics.get(vertex.data.offset..) else {
                    walk.skipped.push(format!("{name}: blob {:#x} is past the graphics segment", vertex.data.offset));
                    continue;
                };
                let Some(stream) = &geometry.meshlets else {
                    walk.skipped.push(format!("{name}: blob {:#x} has no meshlet descriptor", vertex.data.offset));
                    continue;
                };
                let Some(meshlets) = r.graphics.get(stream.data.offset..) else {
                    walk.skipped.push(format!("{name}: meshlets {:#x} are past the graphics segment", stream.data.offset));
                    continue;
                };
                match crate::mesh::build(blob, meshlets, bounds) {
                    Some(mesh) => walk.parts.push(Part { name, lod, model, geometry: index, bounds, mesh }),
                    None => walk.skipped.push(format!(
                        "{name}: blob {:#x} and meshlets {:#x} make no mesh",
                        vertex.data.offset, stream.data.offset
                    )),
                }
            }
        }
    }
}
