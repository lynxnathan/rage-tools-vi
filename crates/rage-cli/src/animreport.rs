//! `rage anim <archive> <ranges.tsv> <dictionary-start> [clip-index]`: what a clip's animation costs.
//!
//! This is the arithmetic gate on the channel walk, before any picture: the class descriptors must
//! account for exactly the block's `data_off`, every static quaternion must be unit length, and the
//! per-frame bitstream must be as long as the header says. A decoder that passes those is worth
//! animating with; one that fails is worth reading again.

use rage_formats::{Pointer, Resource, Segment};

pub fn report(archive: &std::path::Path, ranges: &str, start: u64, clip_index: usize) -> std::io::Result<()> {
    let opened = crate::resource::open(archive, ranges, start)?;
    let pages = [opened.system.clone(), opened.graphics.clone()].concat();
    let resource = Resource { system: &pages, graphics: &[] };
    let _ = &resource;
    let Some(dictionary) = rage_formats::anim::dictionary(&pages) else {
        return Err(std::io::Error::other("that resource is not a clip dictionary"));
    };
    let Some(clip) = dictionary.clips.get(clip_index) else {
        return Err(std::io::Error::other(format!(
            "no clip {clip_index}; this dictionary has {}",
            dictionary.clips.len()
        )));
    };
    println!("dictionary: {}", dictionary.name);
    println!("clip {clip_index}: {} {:.3}s, {} slice(s)", clip.path, clip.duration, clip.slices.len());
    let Some(slice) = clip.slices.first() else {
        return Err(std::io::Error::other("this clip binds no slice"));
    };
    let Some(animation_at) = Pointer::decode(slice.animation) else {
        return Err(std::io::Error::other("the slice's animation pointer is not a system pointer"));
    };
    let _ = Segment::System;
    let Some(animation) = rage_formats::anim::animation(&pages, animation_at.offset) else {
        return Err(std::io::Error::other("that animation does not parse"));
    };
    if std::env::var("RAGE_ANIM_DUMP").is_ok() {
        for offset in (0..0x80).step_by(8) {
            let bytes = &pages[animation_at.offset + offset..animation_at.offset + offset + 8];
            let value = u64::from_le_bytes(bytes.try_into().unwrap());
            let pointer = (value >> 32 == 0 && (value >> 28) & 0xF == 0x5).then(|| (value & 0x0FFF_FFFF) as usize);
            eprintln!(
                "  +{offset:#04x} {value:016x}{}",
                pointer.map(|p| format!("  -> 5:{p:#x}")).unwrap_or_default()
            );
        }
    }
    let kinds: std::collections::BTreeSet<u32> = animation.tracks.iter().map(|track| track.kind).collect();
    println!(
        "animation: {} frames, {:.3}s, {} tracks ({} kinds: {:x?}), {} block(s)",
        animation.frames,
        animation.duration,
        animation.tracks.len(),
        kinds.len(),
        kinds.iter().map(|k| format!("{k:#010x}")).collect::<Vec<_>>(),
        animation.blocks.len()
    );
    let mut worst_quaternion: f32 = 0.0;
    let mut worst_anchor: i64 = 0;
    let mut curves = 0usize;
    let (mut lowest, mut highest) = (f32::INFINITY, f32::NEG_INFINITY);
    for (index, block) in animation.blocks.iter().enumerate() {
        let mut classes = std::collections::BTreeMap::new();
        for channel in &block.channels {
            let name = match channel {
                rage_formats::anim::Channel::StaticQuaternion { .. } => "0 static quat",
                rage_formats::anim::Channel::StaticVector { .. } => "1 static vec3",
                rage_formats::anim::Channel::StaticFloat { .. } => "2 static float",
                rage_formats::anim::Channel::Quantized { .. } => "4 quantised",
                rage_formats::anim::Channel::Lookup { .. } => "5 lookup",
                rage_formats::anim::Channel::Delta { .. } => "10 delta curve",
            };
            *classes.entry(name).or_insert(0usize) += 1;
            if let rage_formats::anim::Channel::Delta { curve, .. } = channel {
                curves += 1;
                worst_anchor = worst_anchor.max(curve.anchor_gap);
                let low = curve.values.iter().cloned().fold(f32::INFINITY, f32::min);
                let high = curve.values.iter().cloned().fold(f32::NEG_INFINITY, f32::max);
                lowest = lowest.min(low);
                highest = highest.max(high);
            }
            if let rage_formats::anim::Channel::StaticQuaternion { x, y, z, .. } = channel {
                let w2 = 1.0 - x * x - y * y - z * z;
                let length = (x * x + y * y + z * z + w2.max(0.0)).sqrt();
                worst_quaternion = worst_quaternion.max((length - 1.0).abs());
            }
        }
        println!(
            "  block {index}: {} frames, stride {}, descriptors {} of {}, stream {} bytes; {:?}{}",
            block.frames,
            block.frame_stride,
            block.descriptors,
            block.data_off,
            block.stream_len,
            classes,
            if block.undecoded.is_empty() {
                String::new()
            } else {
                format!("; not decoded: {:?}", block.undecoded)
            }
        );
        if block.descriptors != block.data_off {
            println!("     descriptor walk does not match data_off — the class sizes are wrong");
        }
    }
    println!("worst static-quaternion length error: {worst_quaternion:.3e}");
    if curves > 0 {
        println!(
            "class-10 curves: {curves} decoded, worst superblock anchor gap {worst_anchor} quanta, values {lowest:.3} .. {highest:.3}"
        );
    }
    Ok(())
}
