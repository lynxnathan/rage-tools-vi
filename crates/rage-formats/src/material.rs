//! A drawable's materials: its shader group, the parameters each shader carries, and the textures
//! they bind.
//!
//! ```text
//! shader group (0x10 of a drawable)
//!   +0x08  pointer to an embedded texture dictionary (0: the textures live elsewhere)
//!   +0x10  pointer array of shaders    +0x18 count (u16)  +0x1A capacity (u16)
//! shader (0x40)
//!   +0x00  u32   the effect's name hash (joaat of the .sps name, e.g. ped_standard_muv.sps)
//!   +0x08  u64   pointer to the constant-buffer pointers
//!   +0x10  u64   pointer to the texture references
//!   +0x20  u64   pointer to the parameter infos
//!   +0x39  u8    render bucket
//! parameter info (8 bytes each, after an 8-byte header)
//!   +0x00  u32   the parameter's name hash
//!   +0x04  u32   info: kind in bits 0-1; then for a texture a texture index (bits 2-9), for a
//!                constant a buffer index (bits 2-7), byte offset (bits 8-19) and length (20-31)
//! ```
//!
//! Names are joaat hashes; `tools/name_recover.py` turns them back into strings where the string is
//! in its pool, and this module only ever reports what the file states plus whatever the caller's
//! name table can settle.

use crate::rsc::{Pointer, Resource};

/// What a parameter holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// An index into the shader's texture references.
    Texture(usize),
    /// A constant in the shader's buffer `buffer`, bytes `offset..offset+length`.
    Constant { buffer: usize, offset: usize, length: usize },
    /// A kind this reader does not name (a sampler or an "other" index).
    Other(u8),
}

/// One shader parameter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Parameter {
    /// `joaat` of the parameter's name.
    pub name: u32,
    pub kind: Kind,
    /// The info word exactly as stored, for anything the reading above cannot explain.
    pub info: u32,
}

/// One shader.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shader {
    /// `joaat` of the effect name; for this corpus it is the `.sps` preset's name.
    pub name: u32,
    pub render_bucket: u8,
    pub parameters: Vec<Parameter>,
    /// Pointer to each texture the parameters index, as stored (0: none bound).
    pub textures: Vec<u64>,
    /// Where an embedded texture dictionary is, if the shader group carries one.
    pub texture_dictionary: Option<Pointer>,
}

/// The shader group of a drawable.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Materials {
    pub shaders: Vec<Shader>,
}

/// Reads the shader group a drawable points at (its `0x10`), if it has one.
pub fn materials_at(resource: &Resource, pointer: Pointer) -> Option<Materials> {
    let textures = Pointer::decode(resource.u64_at(pointer, 0x08).unwrap_or(0));
    let pointers = Pointer::decode(resource.u64_at(pointer, 0x10).unwrap_or(0))?;
    let count = usize::from(resource.u16_at(pointer, 0x18)?);
    if count == 0 || count > 512 {
        return None;
    }
    let mut shaders = Vec::with_capacity(count);
    for index in 0..count {
        let Some(at) = Pointer::decode(resource.u64_at(pointers, index * 8)?) else {
            continue;
        };
        shaders.push(shader_at(resource, at, textures));
    }
    Some(Materials { shaders })
}

fn shader_at(resource: &Resource, pointer: Pointer, textures: Option<Pointer>) -> Shader {
    let name = resource.u32_at(pointer, 0x00).unwrap_or(0);
    let bucket = resource.u8_at(pointer, 0x39).unwrap_or(0);
    let mut parameters = Vec::new();
    if let Some(infos) = Pointer::decode(resource.u64_at(pointer, 0x20).unwrap_or(0)) {
        // The info block starts with counts: buffers, textures, others, samplers, params, ?, ?, copies
        let count = usize::from(resource.u8_at(infos, 4).unwrap_or(0));
        for index in 0..count {
            let at = infos.plus(8 + index * 8);
            let (Some(parameter), Some(info)) = (
                resource.u32_at(at, 0),
                resource.u32_at(at, 4),
            ) else {
                continue;
            };
            parameters.push(Parameter {
                name: parameter,
                kind: kind_of(info),
                info,
            });
        }
    }
    let mut bound = Vec::new();
    if let Some(refs) = Pointer::decode(resource.u64_at(pointer, 0x10).unwrap_or(0)) {
        let texture_count = Pointer::decode(resource.u64_at(pointer, 0x20).unwrap_or(0))
            .and_then(|infos| resource.u8_at(infos, 1))
            .unwrap_or(0) as usize;
        for index in 0..texture_count {
            bound.push(resource.u64_at(refs, index * 8).unwrap_or(0));
        }
    }
    Shader {
        name,
        render_bucket: bucket,
        parameters,
        textures: bound,
        texture_dictionary: textures,
    }
}

fn kind_of(info: u32) -> Kind {
    match info & 3 {
        0 => Kind::Texture(((info >> 2) & 0xFF) as usize),
        3 => Kind::Constant {
            buffer: ((info >> 2) & 0x3F) as usize,
            offset: ((info >> 8) & 0xFFF) as usize,
            length: ((info >> 20) & 0xFFF) as usize,
        },
        other => Kind::Other(other as u8),
    }
}
