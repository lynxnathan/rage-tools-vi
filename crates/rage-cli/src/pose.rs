//! `rage pose`: one frame of a clip, skinned into an OBJ (or a numbered sequence).
//!
//! This is where the animation chain becomes something a person can look at: dictionary → clip →
//! animation → channels → track values → skeleton world matrices → skinned vertices → OBJ. The numbers
//! it prints are the check that the pose is a pose: how many bones the clip moved, how far the vertices
//! travelled from rest, and whether any vertex came out non-finite.

use rage_formats::{Pointer, Resource, Segment};

pub fn run(
    archive: &std::path::Path,
    ranges: &str,
    dictionary_start: u64,
    clip_index: usize,
    frames: &[usize],
    system: &std::path::Path,
    graphics: &std::path::Path,
    drawable: usize,
    skeleton_blob: &std::path::Path,
    out: &std::path::Path,
) -> std::io::Result<()> {
    let opened = crate::resource::open(archive, ranges, dictionary_start)?;
    let clip_pages = [opened.system.clone(), opened.graphics.clone()].concat();
    let Some(dictionary) = rage_formats::anim::dictionary(&clip_pages) else {
        return Err(std::io::Error::other("that resource is not a clip dictionary"));
    };
    let Some(clip) = dictionary.clips.get(clip_index) else {
        return Err(std::io::Error::other("no such clip in that dictionary"));
    };
    let Some(slice) = clip.slices.first() else {
        return Err(std::io::Error::other("that clip binds no slice"));
    };
    let Some(animation_at) = Pointer::decode(slice.animation) else {
        return Err(std::io::Error::other("the slice's animation pointer is not a system pointer"));
    };
    let Some(animation) = rage_formats::anim::animation(&clip_pages, animation_at.offset) else {
        return Err(std::io::Error::other("that animation does not parse"));
    };
    let Some(block) = animation.blocks.first() else {
        return Err(std::io::Error::other("that animation has no sequence block"));
    };
    // The ported decoder's view of the same clip: union over bindings, windows, mover, facial.
    let port_tracks = if std::env::var("RAGE_POSE_NO_CLIP").is_ok_and(|v| !v.is_empty()) {
        Vec::new()
    } else {
        match rage_formats::anim_sixng::ClipDictionary::parse(&clip_pages)
            .ok()
            .and_then(|dictionary| rage_formats::anim_sixng::tracks_of(&dictionary, None))
        {
            Some(tracks) => {
                println!("ported decoder: {} track(s) over the clip's bindings", tracks.len());
                tracks
            }
            None => {
                println!("ported decoder: that dictionary did not parse; using this crate's own reader");
                Vec::new()
            }
        }
    };

    // A pose with no clips at all: the rest pose, whose ground truth is the mesh itself.
    let pieces = if std::env::var("RAGE_POSE_NO_CLIP").is_ok_and(|v| !v.is_empty()) {
        Vec::new()
    } else {
        rage_formats::anim::pieces(&clip_pages, clip)
    };
    println!(
        "clip: {} piece(s) [{}]",
        pieces.len(),
        pieces
            .iter()
            .map(|p| format!("{} tracks over {:.3}..{:.3}s", p.animation.tracks.len(), p.slice.start, p.slice.end))
            .collect::<Vec<_>>()
            .join(", ")
    );
    println!(
        "clip {}: {} frames, {:.3}s, {} tracks; block {} frames",
        clip.path,
        animation.frames,
        animation.duration,
        animation.tracks.len(),
        block.frames
    );

    // A frame number is clip time. The animation it plays holds several slices, each a window of the
    // same block: clip frame 0 is the first block frame inside the slice, so a pose taken at clip
    // frame n is taken at block frame `base + n`. Posing block frame n instead plays the block's
    // other takes, which is neither this clip nor a pose.
    let fps = if animation.duration > 0.0 {
        f32::from(animation.frames) / animation.duration
    } else {
        30.0
    };
    let base = (slice.start * fps).round() as usize;
    let window = ((slice.end - slice.start) * fps).round() as usize + 1;
    println!(
        "slice: {:.3}s..{:.3}s at rate {:.3} -> block frames {base}..{} of {} at {fps:.2} fps",
        slice.start,
        slice.end,
        slice.rate,
        base + window - 1,
        animation.frames
    );

    // The model side, and the skeleton the caller names.
    let system = std::fs::read(system)?;
    let graphics = std::fs::read(graphics)?;
    let resource = Resource { system: &system, graphics: &graphics };
    let walk = rage_formats::scene::walk_one(&resource, Pointer { segment: Segment::System, offset: drawable });
    // The skeleton's own bytes: a fragment's pages, joined.
    let blob = std::fs::read(skeleton_blob)?;
    let Some(at) = rage_formats::skeleton::find(&blob) else {
        return Err(std::io::Error::other("no skeleton header in that blob"));
    };
    let Some(base_skeleton) = rage_formats::skeleton::skeleton_at(
        &Resource { system: &blob, graphics: &[] },
        Pointer { segment: Segment::System, offset: at },
    ) else {
        return Err(std::io::Error::other("that skeleton does not parse"));
    };
    // Ped clothing carries its helper/cloth bones as additional arrays in the drawable resource;
    // merge them so every weighted palette bone is a real joint and the clip drives the chains by
    // name. Body parts whose resource has no helper arrays keep the shared skeleton unchanged.
    let ported = rage_formats::drawable_sixng::Resource { sys: system.clone(), gfx: Vec::new(), gfx_base: 0 };
    let helper_arrays = rage_formats::drawable_sixng::find_skeletons(&ported);
    let (skeleton, merge) = rage_formats::skin::with_helpers(&base_skeleton, &helper_arrays);
    println!(
        "skeleton: {} bones at {at:#x} ({} base + {} helper bones in {} arrays, {} attached, {} unattached, {} duplicate hashes)",
        skeleton.bones.len(), base_skeleton.bones.len(), merge.bones, merge.arrays, merge.attached, merge.unattached, merge.duplicate_hashes
    );
    {
        // What the union of the bindings actually offers, and how much of it this skeleton can take.
        let known: std::collections::HashSet<u32> = skeleton.bones.iter().map(|b| b.name_hash).collect();
        let mut bones: std::collections::HashSet<u32> = std::collections::HashSet::new();
        let mut tracks = 0usize;
        let mut unresolved = 0usize;
        let mut missing: Vec<u32> = Vec::new();
        for piece in &pieces {
            for track in &piece.animation.tracks {
                tracks += 1;
                if track.bone == 0 {
                    continue;
                }
                if known.contains(&track.bone) {
                    bones.insert(track.bone);
                } else {
                    unresolved += 1;
                    if !missing.contains(&track.bone) {
                        missing.push(track.bone);
                    }
                }
            }
        }
        println!(
            "union: {tracks} track(s) over {} piece(s), {} distinct bone(s) this skeleton has, {unresolved} unresolved",
            pieces.len(),
            bones.len()
        );
        if let Ok(list) = std::env::var("RAGE_UNION_FIND") {
            for token in list.split(',').filter_map(|h| u32::from_str_radix(h.trim().trim_start_matches("0x"), 16).ok()) {
                let mut found = Vec::new();
                for (index, piece) in pieces.iter().enumerate() {
                    for track in &piece.animation.tracks {
                        if track.bone == token {
                            found.push(format!("piece{index}/track?/{:#010x}", track.kind));
                        }
                    }
                }
                println!(
                    "find 0x{token:08x}: {}{}",
                    if found.is_empty() { "not in any piece".to_string() } else { found.join(" ") },
                    if known.contains(&token) { "  (skeleton has it)" } else { "  (skeleton lacks it)" }
                );
            }
        }
        println!(
            "union unresolved: {}",
            missing
                .iter()
                .map(|hash| format!("0x{hash:08x}"))
                .collect::<Vec<_>>()
                .join(" ")
        );
    }

    {
        // Scale multiplies the rotation's rows in the composition; anything but 1 distorts, and it
        // only shows once a bone is animated.
        let mut off = Vec::new();
        for bone in &skeleton.bones {
            let s = bone.scale;
            if (s[0] - 1.0).abs() > 1e-4 || (s[1] - 1.0).abs() > 1e-4 || (s[2] - 1.0).abs() > 1e-4 {
                off.push(format!("0x{:08x}:{:?}", bone.name_hash, s));
            }
        }
        println!("scale: {} bone(s) not unit{}", off.len(), if off.is_empty() { String::new() } else { format!(" [{}]", off.iter().take(6).cloned().collect::<Vec<_>>().join(" ")) });
        // A child before its parent in storage would compose against a world that is still zero.
        let mut late = 0usize;
        for (position, bone) in skeleton.bones.iter().enumerate() {
            if let Some(parent) = bone.parent {
                if usize::from(parent) > position {
                    late += 1;
                }
            }
        }
        println!("order: {late} bone(s) whose parent sits later in the array");
        let mismatched = skeleton
            .bones
            .iter()
            .enumerate()
            .filter(|(position, bone)| usize::from(bone.index) != *position)
            .count();
        println!("index: {mismatched} bone(s) whose own index differs from its place in the array");
    }
    {
        // Two bones under one name hash: a clip track naming that hash drives whichever came first in
        // the palette join, and the other keeps its bind — a limb that flies apart while the rest of
        // the pose is right.
        let mut counts: std::collections::HashMap<u32, usize> = std::collections::HashMap::new();
        for bone in &skeleton.bones {
            *counts.entry(bone.name_hash).or_default() += 1;
        }
        let mut duplicates: Vec<(usize, u32)> = counts.iter().filter(|(_, n)| **n > 1).map(|(h, n)| (*n, *h)).collect();
        duplicates.sort_by(|a, b| b.0.cmp(&a.0));
        println!(
            "skeleton names: {} distinct hash(es), {} shared by more than one bone{}",
            counts.len(),
            duplicates.len(),
            duplicates
                .iter()
                .take(6)
                .map(|(n, h)| format!(" 0x{h:08x}x{n}"))
                .collect::<String>()
        );
    }
    let mut parts = 0usize;
    let mut aggregate: std::collections::BTreeMap<usize, Vec<f32>> = std::collections::BTreeMap::new();
    // One level of detail: the walk lists every LOD of every model, and posing them all puts three
    // copies of the same garment in the same place — the "bunch of meshes together".
    let lod_filter: Option<usize> = std::env::var("RAGE_POSE_LOD")
        .ok()
        .and_then(|v| v.parse().ok())
        .or(Some(0));
    for part in &walk.parts {
        if part.palette.is_empty() || part.mesh.joints.is_empty() {
            continue;
        }
        if lod_filter.is_some_and(|lod| part.lod != lod) {
            continue;
        }
        let mut binding = rage_formats::skin::bind(&part.palette, &skeleton);
        // A garment's own bones are not in the body fragment, so they would keep the rest pose and the
        // cloth would stay where it was while the limb moved out of it. Place each one on the bound
        // bone whose weighted vertices sit nearest: the cloth then rides the limb it hangs from, which
        // is what the game's cloth bones do with a hierarchy we do not have here.
        // Measured: no palette bone of a garment is animated by this clip, so a part is rigid with its
        // ancestors unless the mapping puts its vertices on bones from different branches — which is
        // what sheared the panels. The mapping is opt-in now.
        if std::env::var("RAGE_NEAREST_BONE").is_ok() {
            let entries = part.palette.len();
            let mut sum = vec![[0.0f64; 3]; entries];
            let mut weight = vec![0.0f64; entries];
            for (vertex, position) in part.mesh.positions.iter().enumerate() {
                for corner in 0..4 {
                    let w = f32::from(part.mesh.weights[vertex][corner]);
                    if w == 0.0 {
                        continue;
                    }
                    let entry = usize::from(part.mesh.joints[vertex][corner]);
                    if entry >= entries {
                        continue;
                    }
                    for k in 0..3 {
                        sum[entry][k] += f64::from(position[k]) * f64::from(w);
                    }
                    weight[entry] += f64::from(w);
                }
            }
            let average: Vec<Option<[f64; 3]>> = (0..entries)
                .map(|entry| (weight[entry] > 0.0).then(|| [sum[entry][0] / weight[entry], sum[entry][1] / weight[entry], sum[entry][2] / weight[entry]]))
                .collect();
            // Anchors: the palette entries that bound. When a part has none (the trousers bind zero of
            // their 58), the skeleton's own bones are the anchors.
            // Votes first: a vertex that carries an unresolved entry is usually also weighted to a
            // resolved bone, and that bone is the one the cloth actually hangs from. A whole entry
            // taking one bone keeps neighbouring vertices together, where a per-vertex nearest bone
            // splits them and draws a fan.
            let mut votes: std::collections::HashMap<usize, std::collections::HashMap<u16, f32>> =
                std::collections::HashMap::new();
            for (vertex, _) in part.mesh.positions.iter().enumerate() {
                for corner in 0..4 {
                    let weight = f32::from(part.mesh.weights[vertex][corner]);
                    if weight == 0.0 {
                        continue;
                    }
                    let entry = usize::from(part.mesh.joints[vertex][corner]);
                    if binding.joints.get(entry).copied().flatten().is_some() {
                        continue;
                    }
                    for other in 0..4 {
                        let other_entry = usize::from(part.mesh.joints[vertex][other]);
                        if let Some(joint) = binding.joints.get(other_entry).copied().flatten() {
                            *votes.entry(entry).or_default().entry(joint).or_default() += weight;
                        }
                    }
                }
            }
            for (entry, tally) in &votes {
                if binding.joints.get(*entry).copied().flatten().is_some() {
                    continue;
                }
                if let Some((joint, _)) = tally.iter().max_by(|a, b| a.1.partial_cmp(b.1).unwrap_or(std::cmp::Ordering::Equal)) {
                    binding.joints[*entry] = Some(*joint);
                }
            }
            let mut anchors: Vec<usize> = (0..entries)
                .filter(|entry| binding.joints.get(*entry).copied().flatten().is_some() && average[*entry].is_some())
                .collect();
            let skeleton_positions = if anchors.is_empty() {
                rage_formats::skin::bind_positions(&skeleton)
            } else {
                Vec::new()
            };
            let mut placed = 0usize;
            for entry in 0..entries {
                if binding.joints.get(entry).copied().flatten().is_some() {
                    continue;
                }
                let Some(here) = average[entry] else { continue };
                let nearest = anchors
                    .iter()
                    .min_by(|a, b| {
                        let d = |i: &usize| {
                            let p = average[*i].unwrap_or([0.0; 3]);
                            (p[0] - here[0]).powi(2) + (p[1] - here[1]).powi(2) + (p[2] - here[2]).powi(2)
                        };
                        d(a).partial_cmp(&d(b)).unwrap_or(std::cmp::Ordering::Equal)
                    })
                    .copied();
                if let Some(source) = nearest {
                    if let Some(joint) = binding.joints.get(source).copied().flatten() {
                        binding.joints[entry] = Some(joint);
                        placed += 1;
                    }
                } else if !skeleton_positions.is_empty() {
                    // Nearest skeleton bone by bind position.
                    let nearest_bone = skeleton_positions
                        .iter()
                        .enumerate()
                        .filter(|(_, p)| p[0] != f32::MAX)
                        .min_by(|a, b| {
                            let d = |p: &[f32; 3]| {
                                (f64::from(p[0]) - here[0]).powi(2)
                                    + (f64::from(p[1]) - here[1]).powi(2)
                                    + (f64::from(p[2]) - here[2]).powi(2)
                            };
                            d(a.1).partial_cmp(&d(b.1)).unwrap_or(std::cmp::Ordering::Equal)
                        })
                        .map(|(index, _)| index);
                    if let Some(bone) = nearest_bone {
                        binding.joints[entry] = Some(bone as u16);
                        placed += 1;
                    }
                }
            }
            if placed > 0 {
                println!("  nearest bone: {placed} unresolved palette entr(ies) placed on a bound bone");
            }
        }
        // Do the weights behave like weights? A skinned mesh's four bytes are a UNORM sum of 255;
        // anything else means the streams were read from the wrong sections and the pose will fly.
        let mut bad_weights = 0usize;
        let mut worst_sum = 0i32;
        for vertex in 0..part.mesh.weights.len() {
            let mut sum: i32 = part.mesh.weights[vertex].iter().map(|w| i32::from(*w)).sum();
            if let Some(second) = part.mesh.weights2.get(vertex) {
                sum += second.iter().map(|w| i32::from(*w)).sum::<i32>();
            }
            if (sum - 255).abs() > 2 {
                bad_weights += 1;
                worst_sum = worst_sum.max((sum - 255).abs());
            }
        }
        {
            // How much of the mesh hangs off bones the fragment does not name: the number that says
            // whether the cloth join can be the cause of a tear at all.
            let resolved = binding.joints.iter().filter(|j| j.is_some()).count();
            let mut carried = 0usize;
            let mut total = 0usize;
            for vertex in 0..part.mesh.positions.len() {
                let pairs = [
                    (part.mesh.joints.get(vertex), part.mesh.weights.get(vertex)),
                    (part.mesh.joints2.get(vertex), part.mesh.weights2.get(vertex)),
                ];
                for (joints, weights) in pairs {
                    let (Some(joints), Some(weights)) = (joints, weights) else { continue };
                    for corner in 0..4 {
                        let weight = usize::from(weights[corner]);
                        if weight == 0 {
                            continue;
                        }
                        total += weight;
                        if binding.joints.get(usize::from(joints[corner])).copied().flatten().is_none() {
                            carried += weight;
                        }
                    }
                }
            }
            if std::env::var("RAGE_PALETTE_LIST").is_ok_and(|v| !v.is_empty()) {
                let missing: Vec<String> = part
                    .palette
                    .iter()
                    .enumerate()
                    .map(|(_, hash)| format!("{hash:08x}"))
                    .take(200)
                    .collect();
                println!("  palette all: {}", missing.join(" "));
            }
            {
                let animated: std::collections::HashSet<u32> = port_tracks.iter().map(|t| t.bone).collect();
                let hits = part.palette.iter().filter(|hash| animated.contains(hash)).count();
                println!("  animated: {hits} of {} palette bone(s) are driven by this clip", part.palette.len());
            }
            println!(
                "  palette: {} entries, {resolved} bound, {} unresolved; weight off the skeleton {:.1}% of {total}",
                part.palette.len(),
                part.palette.len() - resolved,
                if total > 0 { carried as f32 * 100.0 / total as f32 } else { 0.0 }
            );
        }
        println!(
            "  sections: {}",
            part.mesh
                .sections
                .iter()
                .map(|(slot, format)| format!("{slot:#04x}:{format:#04x}"))
                .collect::<Vec<_>>()
                .join(" ")
        );
        if let Ok(count) = std::env::var("RAGE_POSE_INFLUENCE_DUMP").map(|v| v.parse::<usize>().unwrap_or(0)) {
            for vertex in 0..count.min(part.mesh.weights.len()) {
                let palette = |joint: u8| {
                    part.palette
                        .get(usize::from(joint))
                        .map(|bone| format!("{bone:08x}"))
                        .unwrap_or_else(|| "--------".into())
                };
                let first: Vec<String> = (0..4)
                    .map(|c| format!("{}:{}", palette(part.mesh.joints[vertex][c]), part.mesh.weights[vertex][c]))
                    .collect();
                let second: Vec<String> = if part.mesh.joints2.is_empty() {
                    Vec::new()
                } else {
                    (0..4)
                        .map(|c| format!("{}:{}", palette(part.mesh.joints2[vertex][c]), part.mesh.weights2[vertex][c]))
                        .collect()
                };
                println!("    v{vertex}: {} | {}", first.join(" "), second.join(" "));
            }
        }
        let out_of_range = part
            .mesh
            .joints
            .iter()
            .flatten()
            .filter(|&&joint| usize::from(joint) >= part.palette.len())
            .count();
        println!(
            "  weights: {} vertices, {bad_weights} whose influences do not sum to 255 (worst off by {worst_sum}), {out_of_range} joint indices past the palette",
            part.mesh.weights.len()
        );
        for &frame in frames {
            // The clip's own time line: frame numbers run 0 .. clip_frames-1 over the clip's duration.
            let _ = (base, window);
            let frame = if std::env::var("RAGE_POSE_RAW").is_ok_and(|v| !v.is_empty()) {
                frame.min(usize::from(animation.frames.saturating_sub(1)))
            } else {
                frame.min(window.saturating_sub(1))
            };
            let seconds = frame as f32 * clip.duration / (window.saturating_sub(1).max(1)) as f32;
            // Quaternion sign continuity: a reconstructed or delta-coded component can flip
            // hemispheres between frames, which is a 360° snap for one frame if it is not corrected.
            let posed = if std::env::var("RAGE_POSE_OWN_DECODER").is_ok_and(|v| !v.is_empty()) {
                rage_formats::skin::animate_clip(&skeleton, &pieces, &clip_pages, seconds)
            } else {
                rage_formats::skin::animate_tracks(&skeleton, &port_tracks, seconds)
            };
            let positions = rage_formats::skin::skin_with(&skeleton, &binding, &part.mesh, &posed.world);
            let mut travelled = 0.0f32;
            let mut finite = true;
            for (index, position) in positions.iter().enumerate() {
                if !position.iter().all(|value| value.is_finite()) {
                    finite = false;
                    continue;
                }
                let rest = part.mesh.positions[index];
                travelled = travelled.max((0..3).map(|k| (position[k] - rest[k]).abs()).fold(0.0, f32::max));
            }
            // Which vertices leave the mesh's own box: the diagonal is the largest distance any
            // legitimate pose can put a vertex from rest on a rigid part, so a vertex past it is
            // driven by the wrong bone rather than moved by the clip.
            let diagonal = {
                let mut low = [f32::MAX; 3];
                let mut high = [f32::MIN; 3];
                for position in &part.mesh.positions {
                    for k in 0..3 {
                        low[k] = low[k].min(position[k]);
                        high[k] = high[k].max(position[k]);
                    }
                }
                ((high[0] - low[0]).powi(2) + (high[1] - low[1]).powi(2) + (high[2] - low[2]).powi(2)).sqrt()
            };
            let mut out_of_box = 0usize;
            let mut worst = (0usize, 0.0f32);
            for (index, position) in positions.iter().enumerate() {
                if !position.iter().all(|value| value.is_finite()) {
                    continue;
                }
                let rest = part.mesh.positions[index];
                let away = ((0..3).map(|k| (position[k] - rest[k]).powi(2)).sum::<f32>()).sqrt();
                if away > diagonal {
                    out_of_box += 1;
                }
                if away > worst.1 {
                    worst = (index, away);
                }
            }
            // Shape preservation: skinning rotates and translates, so triangle edge lengths come
            // through unchanged. A ratio far from one is a vertex pulled by a bone that does not
            // belong to it, whatever the overall transform does.
            let mut ratios: Vec<f32> = Vec::with_capacity(part.mesh.triangles.len() * 3);
            for triangle in &part.mesh.triangles {
                for (a, b) in [(triangle[0], triangle[1]), (triangle[1], triangle[2]), (triangle[2], triangle[0])] {
                    let (a, b) = (a as usize, b as usize);
                    let rest = {
                        let (p, q) = (part.mesh.positions[a], part.mesh.positions[b]);
                        ((0..3).map(|k| (p[k] - q[k]).powi(2)).sum::<f32>()).sqrt()
                    };
                    if rest < 1e-5 {
                        continue;
                    }
                    let posed_length = {
                        let (p, q) = (positions[a], positions[b]);
                        ((0..3).map(|k| (p[k] - q[k]).powi(2)).sum::<f32>()).sqrt()
                    };
                    ratios.push(posed_length / rest);
                }
            }
            // Which bones the stretched edges belong to, by palette entry then skeleton bone.
            let mut stretched: Vec<(f32, usize, usize)> = Vec::new();
            for triangle in &part.mesh.triangles {
                for (a, b) in [(triangle[0], triangle[1]), (triangle[1], triangle[2]), (triangle[2], triangle[0])] {
                    let (a, b) = (a as usize, b as usize);
                    let rest = {
                        let (p, q) = (part.mesh.positions[a], part.mesh.positions[b]);
                        ((0..3).map(|k| (p[k] - q[k]).powi(2)).sum::<f32>()).sqrt()
                    };
                    if rest < 1e-5 {
                        continue;
                    }
                    let posed_length = {
                        let (p, q) = (positions[a], positions[b]);
                        ((0..3).map(|k| (p[k] - q[k]).powi(2)).sum::<f32>()).sqrt()
                    };
                    let ratio = posed_length / rest;
                    if ratio > 2.0 {
                        stretched.push((ratio, a, b));
                    }
                }
            }
            stretched.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
            let bones_of = |vertex: usize| -> Vec<u32> {
                let mut out = Vec::new();
                let pairs = [
                    (part.mesh.joints.get(vertex), part.mesh.weights.get(vertex)),
                    (part.mesh.joints2.get(vertex), part.mesh.weights2.get(vertex)),
                ];
                for (joints, weights) in pairs {
                    if let (Some(joints), Some(weights)) = (joints, weights) {
                        for corner in 0..4 {
                            let weight = weights[corner];
                            if weight < 8 {
                                continue;
                            }
                            if let Some(entry) = part.palette.get(usize::from(joints[corner])) {
                                out.push(*entry);
                            }
                        }
                    }
                }
                out
            };
            println!(
                "    stretched: {} edge(s) past 2x; the worst: {}",
                stretched.len(),
                stretched
                    .iter()
                    .take(4)
                    .map(|(ratio, a, b)| format!("{ratio:.1}x v{a}{:?}-v{b}{:?}", bones_of(*a), bones_of(*b)))
                    .collect::<Vec<_>>()
                    .join(" ")
            );
            ratios.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            let at = |f: f32| ratios.get(((ratios.len() - 1) as f32 * f).round() as usize).copied().unwrap_or(f32::NAN);
            // Bones that ended far from where their bind put them: the ones a wrong track lands on.
            let mut flown: Vec<(f32, usize)> = Vec::new();
            for (index, bone) in skeleton.bones.iter().enumerate() {
                let posed_at = posed.world[index][3];
                // The bind's own world position, composed the same way the pose composes.
                let rest_at = {
                    let mut at = [bone.translation[0], bone.translation[1], bone.translation[2], 1.0];
                    let mut parent = bone.parent;
                    let mut guard = 0;
                    while let Some(up) = parent {
                        if guard > 64 || usize::from(up) == index {
                            break;
                        }
                        let up = usize::from(up);
                        let above = &skeleton.bones[up];
                        let [x, y, z, w] = above.rotation;
                        let (xx, yy, zz) = (x * x, y * y, z * z);
                        let (xy, xz, yz) = (x * y, x * z, y * z);
                        let (wx, wy, wz) = (w * x, w * y, w * z);
                        let (s0, s1, s2) = (above.scale[0], above.scale[1], above.scale[2]);
                        let rotation = [
                            [(1.0 - 2.0 * (yy + zz)) * s0, 2.0 * (xy + wz) * s0, 2.0 * (xz - wy) * s0, 0.0],
                            [2.0 * (xy - wz) * s1, (1.0 - 2.0 * (xx + zz)) * s1, 2.0 * (yz + wx) * s1, 0.0],
                            [2.0 * (xz + wy) * s2, 2.0 * (yz - wx) * s2, (1.0 - 2.0 * (xx + yy)) * s2, 0.0],
                            [above.translation[0], above.translation[1], above.translation[2], 1.0],
                        ];
                        at = [
                            at[0] * rotation[0][0] + at[1] * rotation[1][0] + at[2] * rotation[2][0] + rotation[3][0],
                            at[0] * rotation[0][1] + at[1] * rotation[1][1] + at[2] * rotation[2][1] + rotation[3][1],
                            at[0] * rotation[0][2] + at[1] * rotation[1][2] + at[2] * rotation[2][2] + rotation[3][2],
                            1.0,
                        ];
                        parent = above.parent;
                        guard += 1;
                    }
                    at
                };
                let away = (0..3)
                    .map(|k| (posed_at[k] - rest_at[k]).powi(2))
                    .sum::<f32>()
                    .sqrt();
                flown.push((away, index));
            }
            flown.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
            if std::env::var("RAGE_POSE_REST").is_ok_and(|v| !v.is_empty()) {
                // The rest transform a bone's own pair should produce: bind world times the stored
                // inverse bind, which is the identity when the two were written by the same layout.
                // Positions reproduce either way; the rotation part is what a position check misses.
                let multiply = |a: [[f32; 4]; 4], b: [[f32; 4]; 4]| {
                    let mut out = [[0.0f32; 4]; 4];
                    for (row, line) in out.iter_mut().enumerate() {
                        for (column, cell) in line.iter_mut().enumerate() {
                            *cell = (0..4).map(|k| a[row][k] * b[k][column]).sum();
                        }
                    }
                    out
                };
                let rest = rage_formats::skin::animate_clip(&skeleton, &[], &clip_pages, 0.0);
                let mut worst: Vec<(f32, u32)> = Vec::new();
                for (index, bone) in skeleton.bones.iter().enumerate() {
                    // The inverse-bind table is indexed by the bone's own index, not by its place in
                    // the vector: the two differ for 43 bones, and reading by place put a quarter turn
                    // into the gate while the skinning path — which uses `bone.index` — was exact.
                    let Some(inverse) = skeleton.inverse_bind.get(usize::from(bone.index)) else {
                        continue;
                    };
                    let flat = [
                        [inverse[0], inverse[1], inverse[2], inverse[3]],
                        [inverse[4], inverse[5], inverse[6], inverse[7]],
                        [inverse[8], inverse[9], inverse[10], inverse[11]],
                        [inverse[12], inverse[13], inverse[14], inverse[15]],
                    ];
                    // The same product with the inverse bind's 3x3 read the other way round: a
                    // quarter turn that disappears says the layout, not the rotation, is wrong.
                    let flat_t = {
                        let mut t = flat;
                        for row in 0..3 {
                            for column in 0..3 {
                                t[row][column] = flat[column][row];
                            }
                        }
                        t
                    };
                    let swapped = std::env::var("RAGE_IB_TRANSPOSE").is_ok_and(|v| !v.is_empty());
                    let all = std::env::var("RAGE_IB_TRANSPOSE_ALL").is_ok_and(|v| !v.is_empty());
                    let mut flat_a = flat;
                    if all {
                        for row in 0..4 {
                            for column in 0..4 {
                                flat_a[row][column] = flat[column][row];
                            }
                        }
                    }
                    let m = multiply(
                        rest.world[index],
                        if all {
                            flat_a
                        } else if swapped {
                            flat_t
                        } else {
                            flat
                        },
                    );
                    let trace = m[0][0] + m[1][1] + m[2][2];
                    let angle = (trace - 1.0).div_euclid(2.0).clamp(-1.0, 1.0).acos().to_degrees();
                    worst.push((angle.abs(), bone.name_hash));
                }
                worst.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
                    // Decompose the quarter turn: the world rotation a stored inverse bind implies,
                    // then the local it implies for each bone, beside the local the records state.
                    // Equal locals with a 90 degree product name the parent chain; unequal locals name
                    // the record itself.
                    let inverse = |m: [[f32; 4]; 4]| -> [[f32; 4]; 4] {
                        // Row-vector affine inverse: [[A, 0], [t, 1]] inverse is [[A^-1, 0], [-t A^-1, 1]].
                        let (a00, a01, a02) = (m[0][0], m[0][1], m[0][2]);
                        let (a10, a11, a12) = (m[1][0], m[1][1], m[1][2]);
                        let (a20, a21, a22) = (m[2][0], m[2][1], m[2][2]);
                        let det = a00 * (a11 * a22 - a12 * a21) - a01 * (a10 * a22 - a12 * a20)
                            + a02 * (a10 * a21 - a11 * a20);
                        let d = if det.abs() < 1e-12 { 1.0 } else { 1.0 / det };
                        let i00 = (a11 * a22 - a12 * a21) * d;
                        let i01 = (a02 * a21 - a01 * a22) * d;
                        let i02 = (a01 * a12 - a02 * a11) * d;
                        let i10 = (a12 * a20 - a10 * a22) * d;
                        let i11 = (a00 * a22 - a02 * a20) * d;
                        let i12 = (a02 * a10 - a00 * a12) * d;
                        let i20 = (a10 * a21 - a11 * a20) * d;
                        let i21 = (a01 * a20 - a00 * a21) * d;
                        let i22 = (a00 * a11 - a01 * a10) * d;
                        let (tx, ty, tz) = (m[3][0], m[3][1], m[3][2]);
                        [
                            [i00, i01, i02, 0.0],
                            [i10, i11, i12, 0.0],
                            [i20, i21, i22, 0.0],
                            [
                                -(tx * i00 + ty * i10 + tz * i20),
                                -(tx * i01 + ty * i11 + tz * i21),
                                -(tx * i02 + ty * i12 + tz * i22),
                                1.0,
                            ],
                        ]
                    };
                    let world_ib: Vec<[[f32; 4]; 4]> = skeleton
                        .bones
                        .iter()
                        .enumerate()
                        .map(|(index, _)| {
                            skeleton
                                .inverse_bind
                                .get(index)
                                .map(|stored| {
                                    let flat = [
                                        [stored[0], stored[1], stored[2], stored[3]],
                                        [stored[4], stored[5], stored[6], stored[7]],
                                        [stored[8], stored[9], stored[10], stored[11]],
                                        [stored[12], stored[13], stored[14], stored[15]],
                                    ];
                                    inverse(flat)
                                })
                                .unwrap_or([[0.0; 4]; 4])
                        })
                        .collect();
                if std::env::var("RAGE_IB_LOCAL").is_ok() || std::env::var("RAGE_IB_WALK").is_ok() {
                    // Decompose the quarter turn: the world rotation a stored inverse bind implies,
                    // then the local it implies for each bone, beside the local the records state.
                    // Equal locals with a 90 degree product name the parent chain; unequal locals name
                    // the record itself.
                    let inverse = |m: [[f32; 4]; 4]| -> [[f32; 4]; 4] {
                        // Row-vector affine inverse: [[A, 0], [t, 1]] inverse is [[A^-1, 0], [-t A^-1, 1]].
                        let (a00, a01, a02) = (m[0][0], m[0][1], m[0][2]);
                        let (a10, a11, a12) = (m[1][0], m[1][1], m[1][2]);
                        let (a20, a21, a22) = (m[2][0], m[2][1], m[2][2]);
                        let det = a00 * (a11 * a22 - a12 * a21) - a01 * (a10 * a22 - a12 * a20)
                            + a02 * (a10 * a21 - a11 * a20);
                        let d = if det.abs() < 1e-12 { 1.0 } else { 1.0 / det };
                        let i00 = (a11 * a22 - a12 * a21) * d;
                        let i01 = (a02 * a21 - a01 * a22) * d;
                        let i02 = (a01 * a12 - a02 * a11) * d;
                        let i10 = (a12 * a20 - a10 * a22) * d;
                        let i11 = (a00 * a22 - a02 * a20) * d;
                        let i12 = (a02 * a10 - a00 * a12) * d;
                        let i20 = (a10 * a21 - a11 * a20) * d;
                        let i21 = (a01 * a20 - a00 * a21) * d;
                        let i22 = (a00 * a11 - a01 * a10) * d;
                        let (tx, ty, tz) = (m[3][0], m[3][1], m[3][2]);
                        [
                            [i00, i01, i02, 0.0],
                            [i10, i11, i12, 0.0],
                            [i20, i21, i22, 0.0],
                            [
                                -(tx * i00 + ty * i10 + tz * i20),
                                -(tx * i01 + ty * i11 + tz * i21),
                                -(tx * i02 + ty * i12 + tz * i22),
                                1.0,
                            ],
                        ]
                    };
                    let world_ib: Vec<[[f32; 4]; 4]> = skeleton
                        .bones
                        .iter()
                        .enumerate()
                        .map(|(index, _)| {
                            skeleton
                                .inverse_bind
                                .get(index)
                                .map(|stored| {
                                    let flat = [
                                        [stored[0], stored[1], stored[2], stored[3]],
                                        [stored[4], stored[5], stored[6], stored[7]],
                                        [stored[8], stored[9], stored[10], stored[11]],
                                        [stored[12], stored[13], stored[14], stored[15]],
                                    ];
                                    inverse(flat)
                                })
                                .unwrap_or([[0.0; 4]; 4])
                        })
                        .collect();
                    for (angle, hash) in worst.iter().filter(|w| w.0 > 1.0).take(6) {
                        let Some(bone) = skeleton.bones.iter().find(|b| b.name_hash == *hash) else {
                            continue;
                        };
                        let index = usize::from(bone.index);
                        let own_ib = world_ib[index];
                        let local_ib = match bone.parent {
                            Some(parent) if usize::from(parent) != index => {
                                multiply(own_ib, inverse(world_ib[usize::from(parent)]))
                            }
                            _ => own_ib,
                        };
                        let trace = local_ib[0][0] + local_ib[1][1] + local_ib[2][2];
                        let told = (trace - 1.0).div_euclid(2.0).clamp(-1.0, 1.0).acos().to_degrees();
                        let ours = &skeleton.bones[index].rotation;
                        let dot = ours[3].abs().clamp(-1.0, 1.0);
                        let recorded = 2.0 * dot.acos().to_degrees();
                        println!(
                            "      {angle:.0}deg 0x{hash:08x} local from inverse bind {:.1}deg, local from record {:.1}deg  (ib t {:?} vs record t {:?})",
                            told.abs(),
                            recorded,
                            [local_ib[3][0], local_ib[3][1], local_ib[3][2]],
                            bone.translation
                        );
                    }
                }
                if let Ok(wanted) = std::env::var("RAGE_IB_WALK") {
                    // Walk up from a joint and name the first bone whose local rotation the inverse
                    // binds and the records disagree about: that bone's record is the convention.
                    if let Some(start) = skeleton
                        .bones
                        .iter()
                        .position(|b| b.name_hash == u32::from_str_radix(wanted.trim().trim_start_matches("0x"), 16).unwrap_or(0))
                    {
                        let mut at = Some(start);
                        let mut depth = 0;
                        while let Some(index) = at {
                            let bone = &skeleton.bones[index];
                            let own_ib = world_ib[index];
                            let local_ib = match bone.parent {
                                Some(parent) if usize::from(parent) != index => {
                                    multiply(own_ib, inverse(world_ib[usize::from(parent)]))
                                }
                                _ => own_ib,
                            };
                            let [x, y, z, w] = bone.rotation;
                            let recorded = [
                                [1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y + w * z), 2.0 * (x * z - w * y)],
                                [2.0 * (x * y - w * z), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z + w * x)],
                                [2.0 * (x * z + w * y), 2.0 * (y * z - w * x), 1.0 - 2.0 * (x * x + y * y)],
                            ];
                            let mut trace = 0.0;
                            for row in 0..3 {
                                for column in 0..3 {
                                    let mut sum = 0.0;
                                    for k in 0..3 {
                                        sum += local_ib[k][row] * recorded[k][column];
                                    }
                                    if row == column {
                                        trace += sum;
                                    }
                                }
                            }
                            let apart = ((trace - 1.0) / 2.0).clamp(-1.0, 1.0).acos().to_degrees();
                            println!(
                                "      depth {depth} 0x{:08x} local ib vs record differ by {apart:.1} deg",
                                bone.name_hash
                            );
                            at = bone.parent.map(usize::from).filter(|&up| up != index);
                            depth += 1;
                            if depth > 12 {
                                break;
                            }
                        }
                    }
                }
                if let Ok(list) = std::env::var("RAGE_POSE_REST_LIST") {
                    let _ = list;
                    let over: Vec<String> = worst
                        .iter()
                        .filter(|w| w.0 > 1.0)
                        .map(|(angle, hash)| format!("0x{hash:08x}:{angle:.0}"))
                        .collect();
                    println!("    rest orientation over 1 deg: {} joints [{}]", over.len(), over.join(" "));
                }
                if std::env::var("RAGE_POSE_REST_LIST").is_ok() {
                    for (angle, hash) in worst.iter().filter(|w| w.0 > 1.0).take(4) {
                        if let Some(bone) = skeleton.bones.iter().find(|b| b.name_hash == *hash) {
                            println!(
                                "      {angle:.0}deg 0x{hash:08x} index {} parent {:?} rotation {:?} translation {:?} scale {:?}",
                                bone.index, bone.parent, bone.rotation, bone.translation, bone.scale
                            );
                        }
                    }
                }
                println!(
                    "    rest orientation: median {:.3} deg, worst {}",
                    worst.get(worst.len() / 2).map(|w| w.0).unwrap_or(0.0),
                    worst
                        .iter()
                        .take(5)
                        .map(|(angle, hash)| format!("0x{hash:08x}:{angle:.1}"))
                        .collect::<Vec<_>>()
                        .join(" ")
                );
            }
            if std::env::var("RAGE_POSE_BIND").is_ok_and(|v| !v.is_empty()) {
                // The skeleton at rest, composed the same way: if this already sits away from the
                // mesh's own box, the bone matrix layout is what is wrong, not the clip.
                let rest = rage_formats::skin::animate_clip(
                    &skeleton,
                    &[],
                    &clip_pages,
                    0.0,
                );
                for wanted in ["89ea2ed6", "6686685c", "f242374f", "e07293b0", "3394b95b"] {
                    let hash = u32::from_str_radix(wanted, 16).unwrap_or(0);
                    if let Some(index) = skeleton.bones.iter().position(|bone| bone.name_hash == hash) {
                        let at = rest.world[index][3];
                        println!("    bind {wanted}: {:.4} {:.4} {:.4}", at[0], at[1], at[2]);
                    }
                }
            }
            if let Ok(wanted) = std::env::var("RAGE_POSE_TRACK") {
                let hash = u32::from_str_radix(wanted.trim().trim_start_matches("0x"), 16).unwrap_or(0);
                for (index, track) in animation.tracks.iter().enumerate() {
                    if track.bone != hash {
                        continue;
                    }
                    let callers: Vec<String> = block
                        .channels
                        .iter()
                        .filter(|channel| channel.track() == index)
                        .map(|channel| format!("{channel:?}"))
                        .collect();
                    let values = block.values(&clip_pages, 315.min(usize::from(animation.frames) - 1), animation.tracks.len());
                    let base = index * 4;
                    let slots = values.get(base..base + 4).map(|s| format!("{s:?}")).unwrap_or_default();
                    let quaternion = block.quaternion(&clip_pages, 315.min(usize::from(animation.frames) - 1), animation.tracks.len(), index);
                    println!("    track {index} kind {:#010x} slots {slots} quat {quaternion:?}", track.kind);
                    for channel in callers {
                        println!("      driven by {channel}");
                    }
                }
            }
            for wanted in std::env::var("RAGE_POSE_TRACE").unwrap_or_default().split(',').filter_map(|h| u32::from_str_radix(h.trim().trim_start_matches("0x"), 16).ok()) {
                if let Some(bone) = skeleton.bones.iter().position(|bone| bone.name_hash == wanted) {
                    let mut chain = Vec::new();
                    let mut at = Some(bone);
                    while let Some(index) = at {
                        let b = &skeleton.bones[index];
                        chain.push(format!(
                            "{index}:0x{:08x}(parent {:?}, t {:?}, w {:.3},{:.3},{:.3})",
                            b.name_hash, b.parent, b.translation, posed.world[index][3][0], posed.world[index][3][1], posed.world[index][3][2]
                        ));
                        at = b.parent.map(usize::from).filter(|&up| up != index);
                    }
                    println!("    trace 0x{wanted:08x}: {}", chain.join(" <- "));
                }
            }
            println!(
                "    flown: {}",
                flown
                    .iter()
                    .take(6)
                    .map(|(away, index)| format!("{index}:{away:.2}m/0x{:08X}", skeleton.bones[*index].name_hash))
                    .collect::<Vec<_>>()
                    .join(" ")
            );
            let q95 = at(0.95);
            println!(
                "    edges: ratio median {:.3}, p95 {:.3}, p99 {:.3}, max {:.1} over {} edges",
                at(0.5),
                q95,
                at(0.99),
                ratios.last().copied().unwrap_or(f32::NAN),
                ratios.len()
            );
            aggregate.entry(frame).or_default().extend_from_slice(&ratios);
            let mut turned: Vec<(f32, usize)> = posed
                .angles
                .iter()
                .enumerate()
                .filter(|(_, angle)| **angle > 25.0)
                .map(|(bone, angle)| (*angle, bone))
                .collect();
            turned.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
            println!(
                "    turned: {} bone(s) over 25 deg; the largest: {}",
                turned.len(),
                turned
                    .iter()
                    .take(6)
                    .map(|(angle, bone)| format!("{bone}:{angle:.0}/0x{:08X}", skeleton.bones[*bone].name_hash))
                    .collect::<Vec<_>>()
                    .join(" ")
            );
            println!(
                "    box: diagonal {diagonal:.3} m, {out_of_box} of {} vertices past it, worst vertex {} at {:.3} m (joints {:?} weights {:?} / {:?} {:?})",
                positions.len(),
                worst.0,
                worst.1,
                part.mesh.joints.get(worst.0),
                part.mesh.weights.get(worst.0),
                part.mesh.joints2.get(worst.0),
                part.mesh.weights2.get(worst.0),
            );
            let mut obj = String::new();
            for position in &positions {
                obj.push_str(&format!("v {} {} {}\n", position[0], position[1], position[2]));
            }
            if !part.mesh.uvs.is_empty() {
                for uv in &part.mesh.uvs {
                    obj.push_str(&format!("vt {} {}\n", uv[0], uv[1]));
                }
            }
            for normal in &part.mesh.normals {
                obj.push_str(&format!("vn {} {} {}\n", normal[0], normal[1], normal[2]));
            }
            let textured = !part.mesh.uvs.is_empty();
            let shaded = !part.mesh.normals.is_empty();
            for triangle in &part.mesh.triangles {
                let (a, b, c) = (triangle[0] + 1, triangle[1] + 1, triangle[2] + 1);
                obj.push_str(&match (textured, shaded) {
                    (true, true) => format!("f {a}/{a}/{a} {b}/{b}/{b} {c}/{c}/{c}\n"),
                    (true, false) => format!("f {a}/{a} {b}/{b} {c}/{c}\n"),
                    (false, true) => format!("f {a}//{a} {b}//{b} {c}//{c}\n"),
                    (false, false) => format!("f {a} {b} {c}\n"),
                });
            }
            let path = out.with_file_name(format!(
                "{}-p{parts}-f{frame}.obj",
                out.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "pose".into())
            ));
            std::fs::write(&path, obj)?;
            // The joints too: a bone's world position is the number a reference pose can be compared
            // against without a picture in the way.
            let mut joints = String::from("hash\tx\ty\tz\tqx\tqy\tqz\tqw\n");
            for (index, bone) in skeleton.bones.iter().enumerate() {
                let at = posed.world[index][3];
                // The world rotation as a quaternion, read off the composition's 3x3 (row-vector:
                // the matrix is the transpose of the column form).
                let m = posed.world[index];
                // Row-vector composition makes `m` the transpose of the rotation a column-vector
                // reader expects; extracting without transposing returns the conjugate, which is a
                // rotation the other way round and reads as 180 degrees on every bone.
                let (m00, m01, m02, m10, m11, m12, m20, m21, m22) = (
                    m[0][0], m[1][0], m[2][0], m[0][1], m[1][1], m[2][1], m[0][2], m[1][2], m[2][2],
                );
                let trace = m00 + m11 + m22;
                let (mut qx, mut qy, mut qz, mut qw) = if trace > 0.0 {
                    let s = (trace + 1.0).sqrt() * 2.0;
                    ((m12 - m21) / s, (m20 - m02) / s, (m01 - m10) / s, 0.25 * s)
                } else if m00 > m11 && m00 > m22 {
                    let s = (1.0 + m00 - m11 - m22).sqrt() * 2.0;
                    (0.25 * s, (m01 + m10) / s, (m02 + m20) / s, (m12 - m21) / s)
                } else if m11 > m22 {
                    let s = (1.0 + m11 - m00 - m22).sqrt() * 2.0;
                    ((m01 + m10) / s, 0.25 * s, (m12 + m21) / s, (m20 - m02) / s)
                } else {
                    let s = (1.0 + m22 - m00 - m11).sqrt() * 2.0;
                    ((m02 + m20) / s, (m12 + m21) / s, 0.25 * s, (m01 - m10) / s)
                };
                let length = (qx * qx + qy * qy + qz * qz + qw * qw).sqrt().max(1e-9);
                qx /= length;
                qy /= length;
                qz /= length;
                qw /= length;
                joints.push_str(&format!(
                    "{:08x}\t{:.6}\t{:.6}\t{:.6}\t{:.6}\t{:.6}\t{:.6}\t{:.6}\n",
                    bone.name_hash, at[0], at[1], at[2], qx, qy, qz, qw
                ));
            }
            let joints_path = path.with_extension("joints.tsv");
            std::fs::write(&joints_path, joints)?;
            // The local rotation each bone was given: the clip's where a track named it, the bind's
            // otherwise. A reference decoder's per-joint rotation is the one number that does not
            // depend on which skeleton the two sides assembled.
            let mut turns = String::from("hash\tx\ty\tz\tw\n");
            for (index, bone) in skeleton.bones.iter().enumerate() {
                let rotation = posed.rotations.get(&index).copied().unwrap_or(bone.rotation);
                turns.push_str(&format!(
                    "{:08x}\t{:.6}\t{:.6}\t{:.6}\t{:.6}\n",
                    bone.name_hash, rotation[0], rotation[1], rotation[2], rotation[3]
                ));
            }
            std::fs::write(path.with_extension("rot.tsv"), turns)?;
            println!(
                "  part {parts} frame {frame}: {} bone(s) moved, {} orphan track(s), vertices travel {:.4} m, finite {finite} -> {}",
                posed.moved,
                posed.orphan_tracks,
                travelled,
                path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()
            );
        }
        parts += 1;
        // The walk can carry every geometry of a part; a jacket has several. The cap is only a guard
        // against a runaway parse, so it sits well above any real part.
        let limit: usize = std::env::var("RAGE_POSE_LIMIT")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(64);
        if parts >= limit {
            break;
        }
    }
    if parts == 0 {
        return Err(std::io::Error::other("no skinned part in that drawable"));
    }
    for (frame, mut ratios) in aggregate {
        ratios.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let at = |f: f32| ratios.get(((ratios.len() - 1) as f32 * f).round() as usize).copied().unwrap_or(f32::NAN);
        println!(
            "aggregate frame {frame}: {} edges over all parts — ratio median {:.3}, p95 {:.3}, p99 {:.3}, max {:.1}",
            ratios.len(),
            at(0.5),
            at(0.95),
            at(0.99),
            ratios.last().copied().unwrap_or(f32::NAN)
        );
    }
    Ok(())
}
