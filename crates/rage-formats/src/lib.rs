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

pub mod drawable;
pub mod open;
pub mod streams;
pub mod rsc;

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

/// How an identification was reached: what was checked, and what parsed.
///
/// `identify` returning a kind is a *claim*, and claims are what went wrong before, so the
/// evidence travels with it: how many objects the array held, how many of the sampled ones
/// a drawable parsed for, and whether any of them had a LOD model at all. A dictionary with
/// no model anywhere is not a dictionary this reader understands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Report {
    pub kind: Container,
    /// Objects the array claims.
    pub objects: usize,
    /// Objects whose drawable parsed.
    pub parsed: usize,
    /// Sampled objects that carried at least one LOD model.
    pub with_models: usize,
}

impl Report {
    pub fn is_confident(&self) -> bool {
        self.kind != Container::Unknown && self.parsed > 0 && self.with_models > 0
    }
}

/// What the bytes look like, with the evidence.
///
/// The cheap probe is a `pgObjectArray` at `0x30`; the check is that its items resolve, that
/// the objects it names parse as drawables, and that at least one of them has a LOD model.
/// Sampling four objects keeps a big dictionary from being read whole just to name it.
pub fn identify_report(r: &Resource) -> Report {
    let mut report = Report {
        kind: Container::Unknown,
        objects: 0,
        parsed: 0,
        with_models: 0,
    };
    let header = Pointer {
        segment: Segment::System,
        offset: 0x30,
    };
    let Some(pointers) = r.object_array(header) else {
        return report;
    };
    report.objects = pointers.len();
    if pointers.is_empty() {
        return report;
    }
    for raw in pointers.iter().take(4).copied() {
        let Some(pointer) = Pointer::decode(raw) else {
            return report;
        };
        match drawable::drawable(r, pointer) {
            Ok(found) => {
                report.parsed += 1;
                if found.lods.iter().any(|lod| !lod.is_empty()) {
                    report.with_models += 1;
                }
            }
            Err(_) => {}
        }
    }
    if report.parsed > 0 && report.with_models > 0 {
        report.kind = Container::DrawableDictionary;
    }
    report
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
