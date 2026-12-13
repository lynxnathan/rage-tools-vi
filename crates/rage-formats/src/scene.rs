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
    /// The shader this geometry draws with, `joaat` of its `.sps` name.
    pub shader: Option<u32>,
    /// The 64-bit keys its texture slots bind, in slot order. Zero is an unbound slot.
    pub textures: Vec<u64>,
    /// The slot whose parameter is named `diffusetex`: the base colour.
    pub albedo: Option<u64>,
    /// The slot whose parameter is named `bumptex`: the normal map.
    pub normal: Option<u64>,
}

/// What a walk over a resource found, and what it could not read.
#[derive(Clone, Debug, Default)]
pub struct Walk {
    pub parts: Vec<Part>,
    /// One line per geometry that did not build, with the reason.
    pub skipped: Vec<String>,
    /// Where each drawable the walk found starts, for reading its other fields.
    pub drawables: Vec<usize>,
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
        walk.drawables.push(pointer.offset);
        walk_drawable(r, &found, &mut walk);
    }
    walk
}

/// Adds one drawable's geometries to the walk.
pub fn walk_drawable(r: &Resource, found: &Drawable, walk: &mut Walk) {
    // The shader group is the drawable's own: `+0x10` names it, and each model says which shader
    // each of its geometries uses.
    let group = Pointer::decode(r.u64_at(found.pointer, 0x10).unwrap_or(0))
        .and_then(|at| crate::material::materials_at(r, at));
    for (lod, models) in found.lods.iter().enumerate() {
        for (model, entry) in models.iter().enumerate() {
            let Some(bounds) = entry.bounds else {
                walk.skipped.push(format!("lod {lod} model {model}: the model names no box"));
                continue;
            };
            for (index, geometry) in entry.geometries.iter().enumerate() {
                // One shader index per geometry, in the model's own list.
                let shader = group.as_ref().and_then(|materials| {
                    let shader_index = usize::from(*entry.shaders.get(index)?);
                    materials.shaders.get(shader_index)
                });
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
                    Some(mesh) => walk.parts.push(Part {
                        name,
                        lod,
                        model,
                        geometry: index,
                        bounds,
                        mesh,
                        shader: shader.map(|shader| shader.name),
                        albedo: shader.and_then(|shader| slot_key(r, shader, crate::joaat("diffusetex"))),
                        normal: shader.and_then(|shader| slot_key(r, shader, crate::joaat("bumptex"))),
                        // A texture reference is a pointer to a block whose `+0x08` is the 64-bit
                        // key the stores are indexed by; the pointer itself names nothing.
                        textures: shader
                            .map(|shader| {
                                shader
                                    .textures
                                    .iter()
                                    .map(|&reference| {
                                        // ref -> (+0x30) the slot block -> (+0x08) the key.
                                        Pointer::decode(reference)
                                            .and_then(|at| Pointer::decode(r.u64_at(at, 0x30)?))
                                            .and_then(|slot| r.u64_at(slot, 0x08))
                                            .unwrap_or(0)
                                    })
                                    .collect()
                            })
                            .unwrap_or_default(),
                    }),
                    None => walk.skipped.push(format!(
                        "{name}: blob {:#x} and meshlets {:#x} make no mesh",
                        vertex.data.offset, stream.data.offset
                    )),
                }
            }
        }
    }
}

/// The key bound to the texture slot whose parameter has this name hash.
fn slot_key(r: &Resource, shader: &crate::material::Shader, name: u32) -> Option<u64> {
    use crate::material::Kind;
    let slot = shader.parameters.iter().find_map(|parameter| match parameter.kind {
        Kind::Texture(slot) if parameter.name == name => Some(slot),
        _ => None,
    })?;
    let reference = *shader.textures.get(slot)?;
    // ref -> (+0x30) the slot block -> (+0x08) the key, the same walk the whole list takes.
    Pointer::decode(reference)
        .and_then(|at| Pointer::decode(r.u64_at(at, 0x30)?))
        .and_then(|block| r.u64_at(block, 0x08))
        .filter(|key| *key != 0)
}
