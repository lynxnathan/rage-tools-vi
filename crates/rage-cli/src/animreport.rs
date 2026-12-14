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
    for slice in &clip.slices {
        // Each slice can name its own animation: the count of its tracks is what says which one a
        // pose has to be read from.
        let named = Pointer::decode(slice.animation).and_then(|pointer| {
            rage_formats::anim::animation(&pages, pointer.offset)
                .map(|a| format!("anim {:#x}: {} frames, {:.3}s, {} tracks", pointer.offset, a.frames, a.duration, a.tracks.len()))
        });
        println!(
            "  slice: {:.3}s .. {:.3}s at rate {:.3} -> {:.3}s of clip time{}",
            slice.start,
            slice.end,
            slice.rate,
            slice.duration(),
            named.map(|n| format!(" [{n}]")).unwrap_or_default()
        );
    }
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
    if std::env::var("RAGE_ANIM_SCAN").is_ok_and(|v| !v.is_empty()) {
        // Every animation header the pages hold, not only the one this slice names: a clip can name
        // one of several takes and the fuller take is what says whether a track table was
        // under-read.
        let mut found = 0;
        let mut at = 0;
        while at + 0x80 < pages.len() {
            let frames = u16::from_le_bytes([pages[at + 0x24], pages[at + 0x25]]);
            let duration = f32::from_le_bytes([
                pages[at + 0x28],
                pages[at + 0x29],
                pages[at + 0x2A],
                pages[at + 0x2B],
            ]);
            let tracks = u16::from_le_bytes([pages[at + 0x68], pages[at + 0x69]]);
            let blocks = u16::from_le_bytes([pages[at + 0x58], pages[at + 0x59]]);
            if frames > 0
                && tracks > 0
                && blocks > 0
                && blocks < 8
                && duration > 0.1
                && duration < 120.0
                && (f32::from(frames) / duration - 30.0).abs() < 2.0
            {
                if let Some(parsed) = rage_formats::anim::animation(&pages, at) {
                    let strides: Vec<String> = parsed
                        .blocks
                        .iter()
                        .map(|b| format!("{}f/{}slot/{}descriptor", b.frames, b.frame_stride, b.descriptors))
                        .collect();
                    println!(
                        "  animation @{at:#08x}: {} frames, {:.3}s, {} tracks, block {}",
                        parsed.frames,
                        parsed.duration,
                        parsed.tracks.len(),
                        strides.join(" ")
                    );
                    found += 1;
                }
            }
            at += 4;
        }
        println!("  {found} animation header(s) in these pages");
    }
    if std::env::var("RAGE_ANIM_CHANNELS").is_ok_and(|v| !v.is_empty()) {
        let blocks = &animation.blocks;
        let block = blocks.first().expect("a block");
        let mut by_class: std::collections::BTreeMap<&str, Vec<u16>> = std::collections::BTreeMap::new();
        for channel in &block.channels {
            let (kind, slot) = match channel {
                rage_formats::anim::Channel::StaticQuaternion { track: _, .. } => ("static quat", 0),
                rage_formats::anim::Channel::StaticVector { .. } => ("static vec3", 0),
                rage_formats::anim::Channel::StaticFloat { .. } => ("static float", 0),
                rage_formats::anim::Channel::Quantized { slot, .. } => ("quantised", *slot),
                rage_formats::anim::Channel::Lookup { slot, .. } => ("lookup", *slot),
                rage_formats::anim::Channel::Reconstruct { slot, .. } => ("reconstruct", *slot),
                rage_formats::anim::Channel::Delta { slot, .. } => ("delta", *slot),
            };
            by_class.entry(kind).or_default().push(slot);
        }
        for (kind, slots) in by_class {
            let mut sorted = slots.clone();
            sorted.sort_unstable();
            println!("  {kind}: {} slot(s) {}", sorted.len(), sorted.iter().map(|s| s.to_string()).collect::<Vec<_>>().join(","));
        }
    }
    if std::env::var("RAGE_ANIM_TRACKSCAN").is_ok_and(|v| !v.is_empty()) {
        // The declared track count is one number; the table itself can say a different one. Walk past
        // the declared count while the entries still look like (bone hash, kind, value type) triples.
        const KNOWN: [u32; 6] = [0x98e1_750c, 0xf791_a95f, 0x7aaa_9f60, 0x7e58_c0a0, 0x103c_a38a, 0xbd8d_191d];
        let at = animation_at.offset + 0x60;
        if let Some(pointer) = rage_formats::Pointer::decode(
            u64::from_le_bytes(pages.get(at..at + 8).and_then(|b| b.try_into().ok()).unwrap_or([0; 8])),
        ) {
            let mut extra = 0usize;
            for i in 0..400usize {
                let entry = pointer.offset + i * 12;
                let Some(bytes) = pages.get(entry..entry + 12) else { break };
                let bone = u32::from_le_bytes(bytes[0..4].try_into().unwrap());
                let kind = u32::from_le_bytes(bytes[4..8].try_into().unwrap());
                let typed = u32::from_le_bytes(bytes[8..12].try_into().unwrap());
                if !KNOWN.contains(&kind) || typed > 3 {
                    break;
                }
                if i >= animation.tracks.len() {
                    extra += 1;
                    if extra <= 8 {
                        println!("  track past the declared {}: {i} bone 0x{bone:08x} kind 0x{kind:08x}", animation.tracks.len());
                    }
                }
            }
            println!("  track table: declared {}, {extra} more entry(ies) read cleanly past it", animation.tracks.len());
        }
    }
    if std::env::var("RAGE_ANIM_TRACKS").is_ok_and(|v| !v.is_empty()) {
        let block = animation.blocks.first().expect("a block");
        for (index, track) in animation.tracks.iter().enumerate() {
            let callers: Vec<String> = block
                .channels
                .iter()
                .filter(|channel| channel.track() == index)
                .map(|channel| match channel {
                    rage_formats::anim::Channel::StaticQuaternion { .. } => "staticq".to_string(),
                    rage_formats::anim::Channel::StaticVector { .. } => "staticv".to_string(),
                    rage_formats::anim::Channel::StaticFloat { .. } => "staticf".to_string(),
                    rage_formats::anim::Channel::Quantized { slot, bits, .. } => format!("q{bits}@{slot}"),
                    rage_formats::anim::Channel::Lookup { slot, .. } => format!("lut@{slot}"),
                    rage_formats::anim::Channel::Reconstruct { slot, .. } => format!("rec@{slot}"),
                    rage_formats::anim::Channel::Delta { slot, .. } => format!("delta@{slot}"),
                })
                .collect();
            println!("TRACK {index} {:#010x} {}", track.bone, track.kind);
            if !callers.is_empty() {
                println!("  channels {}", callers.join(" "));
            }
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
                rage_formats::anim::Channel::Reconstruct { .. } => "7 reconstruct",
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
    // The bind rotations, keyed by bone hash, for the component-order check below.
    let rest_rotations = std::env::var("RAGE_ANIM_SKELETON").ok().and_then(|path| {
        let blob = std::fs::read(path).ok()?;
        let at = rage_formats::skeleton::find(&blob)?;
        let skeleton = rage_formats::skeleton::skeleton_at(
            &Resource { system: &blob, graphics: &[] },
            Pointer { segment: Segment::System, offset: at },
        )?;
        Some(
            skeleton
                .bones
                .iter()
                .map(|bone| (bone.name_hash, bone.rotation))
                .collect::<std::collections::HashMap<u32, [f32; 4]>>(),
        )
    });
    // The per-frame reads: assemble each rotation track's quaternion and see whether it behaves like
    // one — unit length in, unit length out, and no frame where the value explodes.
    if let Some(block) = animation.blocks.first() {
        let rotation_tracks: Vec<usize> = animation
            .tracks
            .iter()
            .enumerate()
            .filter(|(_, track)| track.kind == 0x98e1750c)
            .map(|(index, _)| index)
            .collect();
        let mut worst = 0.0f32;
        let mut samples: Vec<[f32; 4]> = Vec::new();
        for track in rotation_tracks.iter().copied().take(3) {
            let mut previous: Option<[f32; 4]> = None;
            let mut biggest_step = 0.0f32;
            for frame in (0..usize::from(animation.frames)).step_by(7) {
                let Some(quaternion) = block.quaternion(&pages, frame, animation.tracks.len(), track) else {
                    continue;
                };
                let length = (quaternion[0] * quaternion[0]
                    + quaternion[1] * quaternion[1]
                    + quaternion[2] * quaternion[2]
                    + quaternion[3] * quaternion[3])
                    .sqrt();
                worst = worst.max((length - 1.0).abs());
                if let Some(last) = previous {
                    let dot = (0..4).map(|k| last[k] * quaternion[k]).sum::<f32>().abs();
                    biggest_step = biggest_step.max(2.0 * dot.min(1.0).acos().to_degrees());
                }
                if samples.len() < 4 {
                    samples.push(quaternion);
                }
                previous = Some(quaternion);
            }
            println!(
                "  rotation track {track} (bone {:#010x}): largest step between sampled frames {biggest_step:.1}°",
                animation.tracks[track].bone
            );
        }
        // Which component order do these quaternions use? Compare both readings against the skeleton's
        // own bind rotation: the right order is the one whose rotations sit closer to rest.
        if let Some(rest) = &rest_rotations {
            let (mut as_xyzw, mut as_wxyz, mut checked) = (0.0f32, 0.0f32, 0usize);
            let slots = block.values(&pages, 0, animation.tracks.len());
            for track in rotation_tracks.iter().copied() {
                let base = track * 4;
                if base + 4 > slots.len() {
                    continue;
                }
                let Some(&bone) = rest.get(&animation.tracks[track].bone) else {
                    continue;
                };
                let candidate = [slots[base], slots[base + 1], slots[base + 2], slots[base + 3]];
                let alt = [slots[base + 3], slots[base], slots[base + 1], slots[base + 2]];
                let distance = |q: [f32; 4]| -> f32 {
                    let dot = (0..4).map(|k| q[k] * bone[k]).sum::<f32>().abs().min(1.0);
                    2.0 * dot.acos().to_degrees()
                };
                as_xyzw += distance(candidate);
                as_wxyz += distance(alt);
                checked += 1;
            }
            if checked > 0 {
                println!(
                    "  mean angle from the bind rotation at frame 0: as (x,y,z,w) {:.1}°, as (w,x,y,z) {:.1}° over {checked} tracks",
                    as_xyzw / checked as f32,
                    as_wxyz / checked as f32
                );
            }
        }
        println!("rotation tracks: {}, worst unit-length error after normalising {worst:.3e}", rotation_tracks.len());
        if let Some(first) = samples.first() {
            println!("  first sampled quaternion: [{:.4}, {:.4}, {:.4}, {:.4}]", first[0], first[1], first[2], first[3]);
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
