//! The title's containers, decoded against the engine's own layouts.
//!
//! The engine here is the **RDR2** generation, not GTA V's Enhanced one, and the
//! two disagree exactly where it matters for models (a geometry's vertex buffer is
//! at `0x08` here, `0x18` there). The offsets used are the ones condensed in
//! `docs/reference/rdr2-formats.md`; the journal records which of them have been
//! checked against this corpus.
//!
//! Nothing here reads archives: `rage-rpf` gives bytes, this turns them into a
//! scene, `rage-scene` carries it, and the viewer draws it.

pub mod anim;
pub mod anim_sixng;
// Ported but not yet wired: SixNG's drawable.rs needs three adapters (their Resource, texture, meta7a)
// before it compiles here. Kept in tree so the port is a wiring job, not a re-derivation.
pub mod drawable_sixng;
pub mod block;
mod bc6h_enc;
mod bc7_enc;
pub mod drawable;
pub mod material;
pub mod mesh;
pub mod meshblob;
pub mod meshlet;
pub mod meta7a;
pub mod open;
pub mod streams;
pub mod ttdb;
pub mod swizzle;
pub mod textures;
pub mod rsc;
pub mod scene;
pub mod skeleton;
pub mod skin;

pub use drawable::{Drawable, Element, Geometry, Layout, Model, VertexBuffer};
pub use rsc::{ArrayHeader, Pointer, Resource, Segment};
pub use streams::{Coverage, Stream};

/// Which container a range is, if the bytes say so.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Container {
    /// A drawable dictionary: `pgObjectArray` of drawable pointers.
    DrawableDictionary,
    /// A texture dictionary: a system/descriptor stream and its graphics chunks.
    TextureDictionary,
    /// Not anything this crate knows yet.
    Unknown,
}

/// How an identification was reached: what was checked, and what held up.
///
/// `identify` returning a kind is a *claim*, and claims are what went wrong before, so the
/// evidence travels with it: how many objects the array held, how many of the sampled ones
/// read as the thing they claim to be, and how many of those were convincing (a drawable
/// with a LOD model, a texture with a power-of-two size and a format this reader knows).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Report {
    pub kind: Container,
    /// Objects the array claims.
    pub objects: usize,
    /// Sampled objects that read as the container's element at all.
    pub parsed: usize,
    /// Sampled objects that were convincing.
    pub convincing: usize,
}

impl Report {
    pub fn is_confident(&self) -> bool {
        self.kind != Container::Unknown && self.convincing > 0
    }
}

impl std::fmt::Display for Report {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{} objects={} parsed={} convincing={}",
            match self.kind {
                Container::DrawableDictionary => "drawable-dictionary",
                Container::TextureDictionary => "texture-dictionary",
                Container::Unknown => "unknown",
            },
            self.objects,
            self.parsed,
            self.convincing
        )
    }
}

/// `joaat`, the Jenkins one-at-a-time hash the engine names things with, case-insensitive.
///
/// It is how a name becomes a number: every name this project "recovers" is only recovered when
/// `joaat(name)` equals the stored hash, so the function belongs here rather than in a script.
pub fn joaat(name: &str) -> u32 {
    let mut hash: u32 = 0;
    for byte in name.bytes() {
        let byte = byte.to_ascii_lowercase();
        hash = hash.wrapping_add(u32::from(byte));
        hash = hash.wrapping_add(hash << 10);
        hash ^= hash >> 6;
    }
    hash = hash.wrapping_add(hash << 3);
    hash ^= hash >> 11;
    hash.wrapping_add(hash << 15)
}

/// The `pgObjectArray` every dictionary of this generation starts its contents with.
fn contents(r: &Resource) -> Option<Vec<u64>> {
    let header = Pointer {
        segment: Segment::System,
        offset: 0x30,
    };
    r.object_array(header)
}

/// The objects a dictionary holds: the `pgObjectArray` at `0x30` of the dictionary object.
pub fn object_pointers(r: &Resource, dictionary: Pointer) -> Option<Vec<Pointer>> {
    let header = Pointer { segment: dictionary.segment, offset: dictionary.offset + 0x30 };
    let raw = r.object_array(header)?;
    let decoded: Vec<Pointer> = raw
        .into_iter()
        .filter_map(Pointer::decode)
        .map(|p| Pointer { segment: Segment::System, offset: p.offset })
        .collect();
    if decoded.is_empty() {
        None
    } else {
        Some(decoded)
    }
}

/// What the bytes look like, with the evidence.
///
/// Two shapes are known, and both begin the same way — a `pgObjectArray` at `0x30` of
/// pointers to objects — so the objects decide: a drawable carries four LOD lists and at
/// least one model; a texture carries a power-of-two size and a known element format. The
/// shape that holds up on more of its sampled objects wins, and a shape that holds up on
/// none means the bytes are not identified, however plausible the array looked.
pub fn identify_report(r: &Resource) -> Report {
    let mut report = Report {
        kind: Container::Unknown,
        objects: 0,
        parsed: 0,
        convincing: 0,
    };
    let Some(pointers) = contents(r) else {
        return report;
    };
    report.objects = pointers.len();
    if pointers.is_empty() {
        return report;
    }

    let mut drawables = 0usize;
    for raw in pointers.iter().take(4).copied() {
        let Some(pointer) = Pointer::decode(raw) else {
            continue;
        };
        let pointer = Pointer { segment: Segment::System, offset: pointer.offset };
        if let Ok(found) = drawable::drawable(r, pointer) {
            report.parsed += 1;
            if found.lods.iter().any(|lod| !lod.is_empty()) {
                drawables += 1;
            }
        }
    }

    let textures = pointers
        .iter()
        .take(8)
        .filter_map(|&raw| Pointer::decode(raw))
        .filter_map(|at| textures::texture(r, at).ok())
        .filter(|texture| texture.plausible())
        .count();

    if textures > drawables {
        report.kind = Container::TextureDictionary;
        report.parsed = report.parsed.max(textures);
        report.convincing = textures;
    } else if drawables > 0 {
        report.kind = Container::DrawableDictionary;
        report.convincing = drawables;
    }
    report
}

/// The furthest byte of the graphics segment that any structure in `r` names.
///
/// A resource's stream run is not necessarily complete at the point where it parses: a
/// graphics segment is written in as many streams as it takes, and the last vertex buffer
/// can sit in the second one. This is the check that catches that — compare it with
/// `graphics.len()`, and a segment that is too short says so instead of quietly reading a
/// buffer that is not there.
pub fn graphics_reach(r: &Resource) -> Option<usize> {
    let report = identify_report(r);
    if report.kind != Container::DrawableDictionary {
        return None;
    }
    let pointers = contents(r)?;
    let mut reach = 0usize;
    for raw in pointers {
        let Some(at) = Pointer::decode(raw) else {
            continue;
        };
        let pointer = Pointer { segment: Segment::System, offset: at.offset };
        let Ok(found) = drawable::drawable(r, pointer) else {
            continue;
        };
        for lod in &found.lods {
            for model in lod {
                for geometry in &model.geometries {
                    if let Some(vertex) = geometry.vertex.as_ref().filter(|v| v.data.segment == Segment::Graphics) {
                        reach = reach.max(vertex.data.offset + vertex.count as usize * usize::from(vertex.stride));
                    }
                    if let Some(index) = geometry.index.as_ref().filter(|i| i.data.segment == Segment::Graphics) {
                        reach = reach.max(index.data.offset + index.count as usize * usize::from(index.size));
                    }
                }
            }
        }
    }
    Some(reach)
}

/// What the bytes look like, if the evidence supports it.
pub fn identify(r: &Resource) -> Container {
    let report = identify_report(r);
    if report.is_confident() {
        report.kind
    } else {
        Container::Unknown
    }
}
