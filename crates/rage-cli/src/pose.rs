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
    println!(
        "clip {}: {} frames, {:.3}s, {} tracks; block {} frames",
        clip.path,
        animation.frames,
        animation.duration,
        animation.tracks.len(),
        block.frames
    );

    // The model side, and the skeleton the caller names.
    let system = std::fs::read(system)?;
    let graphics = std::fs::read(graphics)?;
    let resource = Resource { system: &system, graphics: &graphics };
    let walk = rage_formats::scene::walk(&resource, Pointer { segment: Segment::System, offset: drawable });
    // The skeleton's own bytes: a fragment's pages, joined.
    let blob = std::fs::read(skeleton_blob)?;
    let Some(at) = rage_formats::skeleton::find(&blob) else {
        return Err(std::io::Error::other("no skeleton header in that blob"));
    };
    let Some(skeleton) = rage_formats::skeleton::skeleton_at(
        &Resource { system: &blob, graphics: &[] },
        Pointer { segment: Segment::System, offset: at },
    ) else {
        return Err(std::io::Error::other("that skeleton does not parse"));
    };
    println!("skeleton: {} bones at {at:#x}", skeleton.bones.len());
    let mut parts = 0usize;
    for part in &walk.parts {
        if part.palette.is_empty() || part.mesh.joints.is_empty() {
            continue;
        }
        let binding = rage_formats::skin::bind(&part.palette, &skeleton);
        // Do the weights behave like weights? A skinned mesh's four bytes are a UNORM sum of 255;
        // anything else means the streams were read from the wrong sections and the pose will fly.
        let mut bad_weights = 0usize;
        let mut worst_sum = 0i32;
        for weights in &part.mesh.weights {
            let sum: i32 = weights.iter().map(|w| i32::from(*w)).sum();
            if (sum - 255).abs() > 2 {
                bad_weights += 1;
                worst_sum = worst_sum.max((sum - 255).abs());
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
            "  weights: {} vertices, {bad_weights} whose four bytes do not sum to 255 (worst off by {worst_sum}), {out_of_range} joint indices past the palette",
            part.mesh.weights.len()
        );
        for &frame in frames {
            let frame = frame.min(usize::from(animation.frames.saturating_sub(1)));
            // Quaternion sign continuity: a reconstructed or delta-coded component can flip
            // hemispheres between frames, which is a 360° snap for one frame if it is not corrected.
            let posed = rage_formats::skin::animate(&skeleton, &animation, block, &clip_pages, frame);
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
            println!(
                "  part {parts} frame {frame}: {} bone(s) moved, {} orphan track(s), vertices travel {:.4} m, finite {finite} -> {}",
                posed.moved,
                posed.orphan_tracks,
                travelled,
                path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()
            );
        }
        parts += 1;
        if parts >= 4 {
            break;
        }
    }
    if parts == 0 {
        return Err(std::io::Error::other("no skinned part in that drawable"));
    }
    Ok(())
}
