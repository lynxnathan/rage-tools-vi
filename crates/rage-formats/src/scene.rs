//! A dictionary's models, assembled: drawable → LOD models → geometries → meshes.
//!
//! Every offset here comes from a structure that names it — the geometry names its vertex blob and
//! its meshlet descriptor, the descriptor names its buffer, the model names its box. Nothing is
//! typed in, which is what makes this the path a viewer can use: the archive moves, the structures
//! move, and the walk follows them.

use crate::drawable::{self, Drawable};
use crate::mesh::Mesh;
use crate::{Container, Pointer, Resource, Segment};

/// One texture slot of a shader: what its parameter is called, and what it binds.
#[derive(Clone, Copy, Debug)]
pub struct Slot {
    pub index: usize,
    /// `joaat` of the parameter's name.
    pub name: u32,
    pub key: u64,
}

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
    /// The drawable's own skeleton (its `+0x18`), which names the bones a garment adds to the body.
    /// Characters leave that pointer zero; parts that add cloth bones do not.
    pub local_bones: Vec<u32>,
    /// The model's local bone palette: `joaat32` per bone, ascending. A vertex's joint index
    /// points into this, and each hash names a bone in the skeleton.
    pub palette: Vec<u32>,
    /// Every slot: its parameter's name hash and the key it binds.
    pub slots: Vec<Slot>,
    /// The slots the shader names as diffuse: `diffusetex`, `diffusetex2` and any further
    /// numbered sibling. A shader whose base print is the second one is common — the first is
    /// then a small tint palette — so the choice needs the family, not one name.
    pub diffuse: Vec<u64>,
    /// The slot whose parameter is named `diffusetex` alone.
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

/// Every geometry of **one** drawable, at every LOD.
///
/// `walk` expands a dictionary into all of its members, which is right for a coverage scan and wrong for
/// posing a named part: a dictionary of twelve wear variants then puts twelve bodies in one frame.
pub fn walk_one(r: &Resource, start: Pointer) -> Walk {
    let mut walk = Walk::default();
    match drawable::drawable(r, start) {
        Ok(found) => {
            walk.drawables.push(start.offset);
            walk_drawable(r, &found, &mut walk);
        }
        Err(error) => walk.skipped.push(format!("{:#x}: {error}", start.offset)),
    }
    walk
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
    // A part's own skeleton, when the drawable names one: it carries the bones the body does not.
    let local_bones: Vec<u32> = Pointer::decode(r.u64_at(found.pointer, 0x18).unwrap_or(0))
        .and_then(|at| crate::skeleton::skeleton_at(r, at))
        .map(|skeleton| skeleton.bones.iter().map(|bone| bone.name_hash).collect())
        .unwrap_or_default();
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
                        palette: entry.bone_hashes.clone(),
                        local_bones: local_bones.clone(),
                        slots: shader.map(|shader| slots_of(r, shader)).unwrap_or_default(),
                        albedo: shader.and_then(|shader| slot_key(r, shader, crate::joaat("diffusetex"))),
                        diffuse: shader.map(|shader| diffuse_keys(r, shader)).unwrap_or_default(),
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

/// Every slot a shader binds, with the parameter name that names it.
fn slots_of(r: &Resource, shader: &crate::material::Shader) -> Vec<Slot> {
    use crate::material::Kind;
    let mut slots: Vec<Slot> = shader
        .parameters
        .iter()
        .filter_map(|parameter| match parameter.kind {
            Kind::Texture(index) if index < shader.textures.len() => {
                let key = slot_key_index(r, shader, index).unwrap_or(0);
                Some(Slot { index, name: parameter.name, key })
            }
            _ => None,
        })
        .collect();
    slots.sort_by_key(|slot| slot.index);
    slots
}

/// The key at one texture index.
fn slot_key_index(r: &Resource, shader: &crate::material::Shader, index: usize) -> Option<u64> {
    let reference = *shader.textures.get(index)?;
    Pointer::decode(reference)
        .and_then(|at| Pointer::decode(r.u64_at(at, 0x30)?))
        .and_then(|block| r.u64_at(block, 0x08))
        .filter(|key| *key != 0)
}

/// The keys of every slot whose parameter is named `diffusetex` or a numbered sibling.
fn diffuse_keys(r: &Resource, shader: &crate::material::Shader) -> Vec<u64> {
    use crate::material::Kind;
    let (diffuse, first, second) = (
        crate::joaat("diffusetex"),
        crate::joaat("diffusetex2"),
        crate::joaat("diffusetex3"),
    );
    shader
        .parameters
        .iter()
        .filter(|parameter| matches!(parameter.name, name if name == diffuse || name == first || name == second))
        .filter_map(|parameter| match parameter.kind {
            Kind::Texture(index) => slot_key_index(r, shader, index),
            _ => None,
        })
        .collect()
}
