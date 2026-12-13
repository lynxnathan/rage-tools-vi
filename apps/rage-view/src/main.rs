//! `rage-view` — one mesh, one picture.
//!
//! Usage:
//!   rage-view <model.obj> [--albedo tex.raw] [--tint r,g,b] [--yaw deg] [--pitch deg]
//!             [--zoom 1.0] [--size 900x900] [--out view.png] [--views 4]

use rage_view::render::{render, Corner, Paint};
use rage_view::{frame, obj, read_raw, write_png, Look};

/// Colours a mask with a tint palette when both are given; otherwise the texture stands as it is.
fn tint_of(
    texture: Option<rage_view::render::Image>,
    palette: &Option<String>,
    rows: Option<[u8; 3]>,
) -> Option<rage_view::tint::Tint> {
    let mask = texture?;
    let (Some(path), Some(rows)) = (palette.as_deref(), rows) else {
        return None;
    };
    let Some(palette) = rage_view::tint::read_palette(path) else {
        eprintln!("rage-view: {path}: not a palette this reader understands");
        return None;
    };
    Some(rage_view::tint::Tint { mask, palette, rows, layer: 0 })
}

fn baked(
    texture: Option<rage_view::render::Image>,
    palette: &Option<String>,
    rows: Option<[u8; 3]>,
) -> Option<rage_view::render::Image> {
    match tint_of(texture.clone(), palette, rows) {
        Some(tint) => Some(tint.baked()),
        None => texture,
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // The model is optional: `--archive` supplies the triangles instead.
    let model = args.first().filter(|arg| !arg.starts_with("--")).cloned();
    let Some(model) = model.clone().or_else(|| if args.iter().any(|a| a == "--archive") { Some(String::from("--archive")) } else { None }) else {
        eprintln!("usage: rage-view <model.obj> [--albedo tex.raw] [--tint r,g,b] [--yaw deg] [--pitch deg] [--zoom 1.0] [--size 900x900] [--out view.png] [--views 4]");
        std::process::exit(2);
    };
    if model == "--help" || model == "-h" {
        println!("usage: rage-view <model.obj> [--albedo tex.raw] [--tint r,g,b] [--yaw deg] [--pitch deg] [--zoom 1.0] [--size 900x900] [--out view.png] [--views 4]");
        return;
    }

    let mut look = Look::default();
    let mut views = 1u32;
    // An archive offset is the real entry point: extract, walk, draw — no files in between.
    let mut archive: Option<(String, String, String)> = None;
    let mut part_filter: Option<usize> = None;
    let mut store_dirs: Vec<std::path::PathBuf> = Vec::new();
    let mut slot: Option<usize> = None;
    let mut show_window = false;
    let mut tint_palette: Option<String> = None;
    let mut tint_rows: Option<[u8; 3]> = None;
    let mut index = if model.starts_with("--") { 0 } else { 1 };
    while index < args.len() {
        let value = args.get(index + 1).cloned().unwrap_or_default();
        match args[index].as_str() {
            "--albedo" => look.albedo = Some(value),
            "--normal" => look.normal = Some(value),
            "--tint" => {
                let parts: Vec<f32> = value.split(',').filter_map(|v| v.trim().parse().ok()).collect();
                if parts.len() == 3 {
                    look.tint = Some([parts[0], parts[1], parts[2]]);
                }
            }
            "--yaw" => look.yaw = value.parse::<f32>().ok().map(f32::to_radians),
            "--pitch" => look.pitch = value.parse::<f32>().ok().map(f32::to_radians),
            "--zoom" => look.zoom = value.parse().unwrap_or(1.0),
            "--size" => {
                let parts: Vec<u32> = value.split('x').filter_map(|v| v.parse().ok()).collect();
                if parts.len() == 2 {
                    look.size = (parts[0], parts[1]);
                }
            }
            "--out" => look.out = value,
            "--views" => views = value.parse().unwrap_or(1),
            "--archive" => {
                let ranges = args.get(index + 2).cloned().unwrap_or_default();
                let at = args.get(index + 3).cloned().unwrap_or_default();
                archive = Some((value, ranges, at));
                index += 2;
            }
            "--part" => part_filter = value.parse().ok(),
            "--window" => {
                show_window = true;
                index -= 1; // a flag with no value
            }
            "--tint-palette" => tint_palette = Some(value),
            "--tint-rows" => {
                let rows: Vec<u8> = value.split(',').filter_map(|v| v.trim().parse().ok()).collect();
                if rows.len() == 3 {
                    tint_rows = Some([rows[0], rows[1], rows[2]]);
                }
            }
            "--slot" => slot = value.parse().ok(),
            "--stores" => {
                for dir in value.split(',') {
                    let path = std::path::PathBuf::from(dir.trim());
                    if !path.as_os_str().is_empty() {
                        store_dirs.push(path);
                    }
                }
            }
            _ => {}
        }
        index += 2;
    }

    // An archive resource replaces the OBJ as the source of triangles.
    if let Some((archive, ranges, at)) = &archive {
        let Ok(ranges) = std::fs::read_to_string(ranges) else {
            eprintln!("rage-view: {ranges}: cannot read the range table");
            std::process::exit(1);
        };
        let Ok(start) = u64::from_str_radix(at.trim_start_matches("0x"), 16) else {
            eprintln!("rage-view: {at}: not an offset");
            std::process::exit(1);
        };
        let opened = match rage_cli::resource::open(std::path::Path::new(archive), &ranges, start) {
            Ok(opened) => opened,
            Err(error) => {
                eprintln!("rage-view: {archive} at {at}: {error}");
                std::process::exit(1);
            }
        };
        let resource = opened.resource();
        let report = rage_formats::identify(&resource);
        println!("rage-view: {archive} at {at}: {report:?}");
        let walk = rage_formats::scene::walk(&resource, rage_formats::Pointer { segment: rage_formats::Segment::System, offset: 0 });
        for reason in &walk.skipped {
            eprintln!("  skipped {reason}");
        }
        if walk.parts.is_empty() {
            eprintln!("rage-view: that resource built no mesh");
            std::process::exit(1);
        }
        // One picture per part unless a part is named or a single view was asked for.
        let chosen: Vec<usize> = match part_filter {
            Some(index) => vec![index],
            None => {
                let mut indices: Vec<usize> = (0..walk.parts.len()).collect();
                indices.sort_by_key(|&index| std::cmp::Reverse(walk.parts[index].mesh.triangles.len()));
                indices.into_iter().take(if views == 1 { 1 } else { views as usize }).collect()
            }
        };
        // The stores, opened once: a part's texture slots are keys into them.
        let mut stores = if store_dirs.is_empty() {
            None
        } else {
            let stores = rage_formats::ttdb::Stores::open_dirs(&store_dirs);
            println!("rage-view: {} stores under {} director(ies)", stores.len(), store_dirs.len());
            Some(stores)
        };
        let (width, height) = look.size;
        for (order, index) in chosen.iter().enumerate() {
            let Some(part) = walk.parts.get(*index) else {
                eprintln!("rage-view: no part {index}");
                continue;
            };
            let mesh = &part.mesh;
            // The mesh is corner soup only after expansion; one corner per triangle vertex.
            let mut corners = Vec::with_capacity(mesh.triangles.len() * 3);
            for triangle in &mesh.triangles {
                for &corner in triangle {
                    let corner = corner as usize;
                    corners.push(Corner {
                        position: mesh.positions[corner],
                        normal: mesh.normals.get(corner).copied().unwrap_or_default(),
                        uv: mesh.uvs.get(corner).copied().unwrap_or_default(),
                    });
                }
            }
            // A texture given on the command line wins; otherwise the part's own largest colour
            // slot is the albedo. A part whose keys resolve nowhere is drawn flat and says so.
            let mut chosen_texture = look.albedo.as_deref().and_then(read_raw);
            let mut normal_note = String::from("no normal map");
            let mut albedo_note = match &look.albedo {
                Some(path) => format!("albedo {path}"),
                None => "no albedo".to_string(),
            };
            if chosen_texture.is_none() {
                if let Some(stores) = stores.as_mut() {
                    // A slot named on the command line wins; then the shader's own `diffusetex`
                    // when it is a real image rather than a 16x16 tint palette; then any colour
                    // slot big enough to be a picture. Small colour slots are kept only as the
                    // last resort, because this corpus uses them for tints and masks.
                    let mut order: Vec<u64> = Vec::new();
                    if let Some(index) = slot {
                        order.extend(part.textures.get(index).copied());
                    }
                    // The diffuse family first (a shader may name its print `diffusetex2`), then
                    // everything else.
                    order.extend(part.diffuse.iter().copied());
                    order.extend(part.albedo);
                    order.extend(part.textures.iter().copied());
                    order.dedup();

                    let mut best: Option<(u64, u32, rage_formats::block::Decoded)> = None;
                    let mut small: Option<(u64, u32, rage_formats::block::Decoded)> = None;
                    for &key in &order {
                        if key == 0 {
                            continue;
                        }
                        let Some(decoded) = stores.image(key) else {
                            continue;
                        };
                        // Colour formats only: BC4/BC5 carry one or two channels, and a mask or a
                        // normal map is not an albedo however large it is.
                        let colour = matches!(decoded.texture.dxgi_format, 70..=78 | 97..=99 | 28 | 29 | 74);
                        if !colour {
                            continue;
                        }
                        let area = decoded.texture.width * decoded.texture.height;
                        let target = if area >= 64 * 64 { &mut best } else { &mut small };
                        if target.as_ref().is_none_or(|(_, best_area, _)| area > *best_area) {
                            *target = Some((key, area, decoded.image));
                        }
                    }
                    let chosen = match (best, small) {
                        (Some(best), _) => Some(best),
                        (None, Some(small)) => Some(small),
                        (None, None) => None,
                    };
                    if let Some((key, area, image)) = chosen {
                        albedo_note = format!("albedo {key:016x} ({area} px)");
                        chosen_texture = Some(rage_view::render::Image {
                            width: image.width,
                            height: image.height,
                            rgba: image.rgba,
                        });
                    } else if !part.textures.is_empty() {
                        albedo_note = format!("{} texture slots, none of them in these stores", part.textures.len());
                    }
                }
            }
            // The normal map, when the shader names one and the stores hold it.
            let mut normal_map = look.normal.as_deref().and_then(read_raw);
            if normal_map.is_none() {
                if let (Some(stores), Some(key)) = (stores.as_mut(), part.normal) {
                    // A named `bumptex` of 16x16 is a palette, not a surface: a normal map has to
                    // have detail to add, so anything smaller than 64x64 is left alone.
                    let big_enough = stores
                        .texture(key)
                        .is_some_and(|(_, texture)| texture.width >= 64 && texture.height >= 64);
                    let decoded = if big_enough { stores.image(key) } else { None };
                    if let Some(decoded) = decoded {
                        normal_map = Some(rage_view::render::Image {
                            width: decoded.image.width,
                            height: decoded.image.height,
                            rgba: decoded.image.rgba,
                        });
                        normal_note = format!("normal {key:016x} ({})", decoded.texture.width);
                    }
                }
            }
            let paint = Paint {
                tint: look.tint.unwrap_or([0.72, 0.72, 0.74]),
                texture: baked(chosen_texture, &tint_palette, tint_rows),
                normal: normal_map,
            };
            let yaw = look.yaw.unwrap_or(0.6);
            let pitch = look.pitch.unwrap_or(0.22);
            let mut camera = frame(&corners, yaw, pitch, 0.62);
            camera.distance /= look.zoom.max(0.05);
            let result = render(&corners, &paint, camera, width, height, 2);
            let out = if chosen.len() == 1 {
                look.out.clone()
            } else {
                look.out.replace(".png", &format!("-{order}.png"))
            };
            match write_png(&out, &result.image) {
                Ok(()) => println!(
                    "rage-view: {out} {}x{} from {} ({} v, {} tri, {albedo_note}, {normal_note}), {} pixels, {} normal-mapped, yaw {:.0} deg",
                    result.image.width,
                    result.image.height,
                    part.name,
                    mesh.positions.len(),
                    mesh.triangles.len(),
                    result.pixels_covered,
                    result.normal_mapped,
                    yaw.to_degrees()
                ),
                Err(error) => eprintln!("rage-view: {out}: {error}"),
            }
        }
        return;
    }

    if model.starts_with("--") {
        eprintln!("rage-view: --archive needs an archive, a range table and an offset");
        std::process::exit(2);
    }
    let text = match std::fs::read_to_string(&model) {
        Ok(text) => text,
        Err(error) => {
            eprintln!("rage-view: {model}: {error}");
            std::process::exit(1);
        }
    };
    let corners = obj::parse(&text);
    if corners.is_empty() {
        eprintln!("rage-view: {model} has no triangles this reader understands");
        std::process::exit(1);
    }

    let paint = Paint {
        tint: look.tint.unwrap_or([0.72, 0.72, 0.74]),
        texture: baked(look.albedo.as_deref().and_then(read_raw), &tint_palette, tint_rows),
        normal: look.normal.as_deref().and_then(read_raw),
    };
    if look.albedo.is_some() && paint.texture.is_none() {
        eprintln!("rage-view: that albedo file is not a `width|height|RGBA` raw image");
    }

    let (usable, total) = rage_view::render::frames(&corners);
    if paint.normal.is_some() && usable < total {
        eprintln!("rage-view: only {usable} of {total} triangles have a tangent frame; the normal map is ignored on the rest");
    }
    let triangles = corners.len() / 3;
    let (width, height) = look.size;
    let mut drawn = 0;
    for view in 0..views {
        let yaw = look.yaw.unwrap_or(0.6 + view as f32 * std::f32::consts::TAU / views.max(1) as f32);
        let pitch = look.pitch.unwrap_or(0.22);
        let mut camera = frame(&corners, yaw, pitch, 0.62);
        camera.distance /= look.zoom.max(0.05);
        let result = render(&corners, &paint, camera, width, height, 2);
        let out = if views == 1 {
            look.out.clone()
        } else {
            look.out.replace(".png", &format!("-{view}.png"))
        };
        match write_png(&out, &result.image) {
            Ok(()) => {
                drawn += 1;
                println!(
                    "rage-view: {out} {}x{} from {triangles} triangles ({} drawn), {} pixels covered, {} normal-mapped, yaw {:.0} deg",
                    result.image.width,
                    result.image.height,
                    result.triangles_drawn,
                    result.pixels_covered,
                    result.normal_mapped,
                    yaw.to_degrees()
                );
            }
            Err(error) => {
                eprintln!("rage-view: {out}: {error}");
                std::process::exit(1);
            }
        }
    }
    if show_window {
        let yaw = look.yaw.unwrap_or(0.6);
        let pitch = look.pitch.unwrap_or(0.22);
        let mut camera = frame(&corners, yaw, pitch, 0.62);
        camera.distance /= look.zoom.max(0.05);
        let tint = tint_of(look.albedo.as_deref().and_then(read_raw), &tint_palette, tint_rows);
        if let Err(error) = rage_view::window::show(corners.clone(), paint.clone(), camera, &model, tint) {
            eprintln!("rage-view: window: {error}");
            std::process::exit(1);
        }
    }
    if drawn == 0 {
        std::process::exit(1);
    }
}
