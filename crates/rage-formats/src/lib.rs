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

/// What the bytes look like, by the cheapest evidence there is: a `pgObjectArray`
/// at `0x30` whose items resolve, and whether its first object reads as a drawable.
pub fn identify(r: &Resource) -> Container {
    let header = Pointer {
        segment: Segment::System,
        offset: 0x30,
    };
    let Some(pointers) = r.object_array(header) else {
        return Container::Unknown;
    };
    let Some(first) = pointers.first().and_then(|&raw| Pointer::decode(raw)) else {
        return Container::Unknown;
    };
    if drawable::drawable(r, first).is_ok() {
        Container::DrawableDictionary
    } else {
        Container::Unknown
    }
}
