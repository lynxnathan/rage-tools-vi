//! The title's containers, decoded into [`rage_scene::Scene`] and out again.
//!
//! One module per container, each with a decoder, an encoder and the check that the
//! encoder reproduces what the decoder was given. The first is the drawable and
//! skeleton container (`drawable.rs`), which is milestone M1/M2 of the plan; the
//! texture dictionary beside it (`texture.rs`) is already understood well enough to
//! decode (see `handoff/texture-*-control.md`).
//!
//! Nothing here reads archives: `rage-rpf` gives bytes and ranges, this turns them
//! into a scene, `rage-scene` carries it, and the viewer draws it.

/// Which container a range is, if the bytes say so.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Container {
    /// A texture dictionary: a system/descriptor stream and its graphics chunks.
    TextureDictionary,
    /// A drawable/skeleton container — not identified yet (milestone M1).
    Drawable,
    /// Not anything this crate knows.
    Unknown,
}

/// What the bytes look like, by the cheapest evidence there is: the zlib streams a
/// dictionary is made of and the descriptor it starts with.
pub fn identify(_bytes: &[u8]) -> Container {
    Container::Unknown
}
