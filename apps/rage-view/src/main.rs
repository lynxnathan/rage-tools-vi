//! `rage-view` — one mesh, one picture.
//!
//! Usage:
//!   rage-view <model.obj> [--albedo tex.raw] [--tint r,g,b] [--yaw deg] [--pitch deg]
//!             [--zoom 1.0] [--size 900x900] [--out view.png] [--views 4] [--y-up]

use rage_view::render::{render, render_many, Corner, Paint};
use rage_view::{frame, obj, read_raw, write_png, Look};

/// The palettes found in a directory, or in the directory of the palette a path names.
fn palette_catalog(dir: &Option<String>, palette: &Option<String>) -> Vec<(String, rage_view::render::Image)> {
    if let Some(dir) = dir {
        return rage_view::tint::read_palette_dir(dir);
    }
    if let Some(path) = palette.as_deref().and_then(|p| std::path::Path::new(p).parent()) {
        return rage_view::tint::read_palette_dir(&path.to_string_lossy());
    }
    rage_view::tint::read_palette_dir("handoff/tint/palettes")
}

/// Resolves a palette given by path or by name in the catalog.
fn palette_image(path: &str, catalog: &[(String, rage_view::render::Image)]) -> Option<(String, rage_view::render::Image)> {
    let stem = std::path::Path::new(path).file_stem().and_then(|s| s.to_str()).unwrap_or(path).to_string();
    if let Some((name, image)) = catalog.iter().find(|(name, _)| *name == stem) {
        return Some((name.clone(), image.clone()));
    }
    rage_view::tint::read_palette(path).map(|image| (stem, image))
}

/// Colours a mask with a tint palette when both are given; otherwise the texture stands as it is.
fn tint_of(
    texture: Option<rage_view::render::Image>,
    palette: &Option<String>,
    rows: Option<[u8; 3]>,
    palette_dir: &Option<String>,
) -> Option<rage_view::tint::Tint> {
    let mask = texture?;
    let (Some(path), Some(rows)) = (palette.as_deref(), rows) else {
        return None;
    };
    let catalog = palette_catalog(palette_dir, palette);
    let Some((palette_name, palette)) = palette_image(path, &catalog) else {
        eprintln!("rage-view: {path}: not a palette this reader understands");
        return None;
    };
    Some(rage_view::tint::Tint { mask, palette, palette_name, palettes: catalog, rows, layer: 0 })
}

fn baked(
    texture: Option<rage_view::render::Image>,
    palette: &Option<String>,
    rows: Option<[u8; 3]>,
    palette_dir: &Option<String>,
) -> Option<rage_view::render::Image> {
    match tint_of(texture.clone(), palette, rows, palette_dir) {
        Some(tint) => Some(tint.baked()),
        None => texture,
    }
}

/// Reads a `tools/preset_look.py` listing and bakes it into a texture, sampling its masks from the stores.
fn look_texture(
    path: &str,
    stores: &mut rage_formats::ttdb::Stores,
    size: u32,
) -> Option<(rage_view::render::Image, String)> {
    let listing = std::fs::read_to_string(path).ok()?;
    let mut base = [128u8; 3];
    let mut layers = Vec::new();
    for line in listing.lines() {
        let fields: Vec<&str> = line.split_whitespace().collect();
        if fields.first() == Some(&"base") && fields.len() >= 2 && fields[1].len() == 6 {
            let parse = |i: usize| u8::from_str_radix(&fields[1][i..i + 2], 16).unwrap_or(0);
            base = [parse(0), parse(2), parse(4)];
        }
        if fields.first() == Some(&"layer") && fields.len() >= 7 {
            let Ok(key) = u64::from_str_radix(fields[1], 16) else { continue };
            let Some(decoded) = stores.image(key) else {
                eprintln!("rage-view: preset mask {key:016x} is in none of these stores");
                continue;
            };
            let tint_hex = fields[6];
            let parse = |i: usize| u8::from_str_radix(&tint_hex[i..i + 2], 16).unwrap_or(0) as f32 / 255.0;
            layers.push(rage_view::tint::LookLayer {
                mask: rage_view::render::Image {
                    width: decoded.image.width,
                    height: decoded.image.height,
                    rgba: decoded.image.rgba,
                },
                scale: [fields[2].parse().unwrap_or(1.0), fields[3].parse().unwrap_or(1.0)],
                rotation: fields[4].parse().unwrap_or(0.0),
                opacity: fields[5].parse().unwrap_or(0.0),
                tint: [parse(0), parse(2), parse(4)],
            });
        }
    }
    let image = rage_view::tint::bake_look(base, &layers, size, size);
    let mut at_base = 0usize;
    let mut sum = [0u64; 3];
    let mut texels = 0usize;
    for px in image.rgba.chunks_exact(4) {
        texels += 1;
        if px[0] == base[0] && px[1] == base[1] && px[2] == base[2] {
            at_base += 1;
        }
        for k in 0..3 {
            sum[k] += u64::from(px[k]);
        }
    }
    let mean = [0, 1, 2].map(|k| (sum[k] / texels.max(1) as u64) as u8);
    let nearest = rage_view::tint::nearest_word(mean);
    let note = format!(
        "preset look #{:02x}{:02x}{:02x}, {} layer(s); texels at base {:.0} %, mean #{:02x}{:02x}{:02x} ({nearest})",
        base[0], base[1], base[2], layers.len(),
        100.0 * at_base as f32 / texels.max(1) as f32,
        mean[0], mean[1], mean[2]
    );
    Some((image, note))
}

/// Rotates Y-up geometry (sixng/glTF OBJ) into the viewer's Z-up world.
fn y_up_to_z_up(corners: &mut [Corner]) {
    for corner in corners.iter_mut() {
        let [x, y, z] = corner.position;
        corner.position = [x, -z, y];
        let [nx, ny, nz] = corner.normal;
        corner.normal = [nx, -nz, ny];
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // The model is optional: `--archive` supplies the triangles instead.
    let model = args.first().filter(|arg| !arg.starts_with("--")).cloned();
    let placeholder = args.iter().any(|a| a == "--archive" || a == "--scene" || a == "--catalog");
    let Some(model) = model.clone().or_else(|| if placeholder { Some(String::from("--")) } else { None }) else {
        eprintln!("usage: rage-view <model.obj> [--albedo tex.raw] [--tint r,g,b] [--yaw deg] [--pitch deg] [--zoom 1.0] [--size 900x900] [--out view.png] [--views 4] [--y-up]");
        std::process::exit(2);
    };
    if model == "--help" || model == "-h" {
        println!("usage: rage-view <model.obj> [--albedo tex.raw] [--tint r,g,b] [--yaw deg] [--pitch deg] [--zoom 1.0] [--size 900x900] [--out view.png] [--views 4] [--y-up]");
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
    let mut y_up = false;
    let mut tint_palette: Option<String> = None;
    let mut tint_rows: Option<[u8; 3]> = None;
    let mut palette_dir: Option<String> = None;
    let mut preset_look: Option<String> = None;
    let mut scene: Option<String> = None;
    let mut catalog: Option<String> = None;
    let mut raytrace = true;
    let mut bounces = 1u32;
    let mut shadows = true;
    let mut spp = 1u32;
    let mut fps_cap = 0u32;
    let mut web_glb: Option<String> = None;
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
            "--y-up" => {
                y_up = true;
                index -= 1; // a flag with no value
            }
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
            // The catalog the window steps through: `p`/`P` walk the palettes by name.
            "--palette-dir" => palette_dir = Some(value),
            // A GarmentPreset's look: base colour and tint-mask layers from `tools/preset_look.py`,
            // baked into an albedo with the masks read from `--stores`.
            "--preset-look" => preset_look = Some(value),
            "--scene" => scene = Some(value),
            "--renderer" => raytrace = value != "raster",
            "--bounces" => bounces = value.parse().unwrap_or(1).min(3),
            "--shadows" => shadows = !matches!(value.as_str(), "0" | "off" | "false"),
            "--spp" => spp = value.parse().unwrap_or(1).clamp(1, 4),
            "--fps-cap" => fps_cap = value.parse().unwrap_or(0),
            "--web-glb" => web_glb = Some(value),
            // The wardrobe listing, in the same tool that draws: what there is to wear, and in what
            // colours, before a scene is put together.
            "--catalog" => catalog = Some(value),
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
        let preset_texture = match (preset_look.as_deref(), stores.as_mut()) {
            (Some(path), Some(stores)) => look_texture(path, stores, 1024),
            _ => None,
        };
        let preset_note = preset_texture.as_ref().map(|(_, note)| note.clone()).unwrap_or_default();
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
            let mut chosen_texture = look.albedo.as_deref().and_then(read_raw).or_else(|| preset_texture.as_ref().map(|(image, _)| image.clone()));
            let mut normal_note = String::from("no normal map");
            let mut albedo_note = match &look.albedo {
                Some(path) => format!("albedo {path}"),
                None if !preset_note.is_empty() => preset_note.clone(),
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
                texture: baked(chosen_texture, &tint_palette, tint_rows, &palette_dir),
                normal: normal_map,
            };
            let yaw = look.yaw.unwrap_or(-0.6);
            let pitch = look.pitch.unwrap_or(0.22);
            let mut camera = frame(&corners, yaw, pitch, 0.62);
            camera.distance /= look.zoom.max(0.05);
            let trace_scene = if raytrace { rage_view::trace::Scene::build(&vec![(corners.clone(), paint.clone())]) } else { None };
            let result = if let Some(scene_trace) = trace_scene.as_ref() {
            let parts_trace = vec![(corners.clone(), paint.clone())];
            let t = scene_trace.trace(&parts_trace, camera, width, height, rage_view::trace::Settings { bounces, shadows, spp });
            println!("ray-trace: {} covered, {} rays + {} shadow rays, {} bounces, {:.1} ms", t.primary_covered, t.rays, t.shadow_rays, t.bounces, t.ms);
            let mut frame = render(&corners, &paint, camera, 1, 1, 1);
            frame.image = t.image; frame.pixels_covered = t.primary_covered; frame.depth = t.depth;
            frame
        } else { render(&corners, &paint, camera, width, height, 2) };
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

    if model == "--archive" {
        eprintln!("rage-view: --archive needs an archive, a range table and an offset");
        std::process::exit(2);
    }
    if let Some(path) = &catalog {
        let listing = std::fs::read_to_string(path).unwrap_or_default();
        let catalog_palettes = if palette_dir.is_some() { palette_catalog(&palette_dir, &None) } else { Vec::new() };
        let mut current = String::new();
        let mut items = 0usize;
        let mut tinted = 0usize;
        let mut tagged = 0usize;
        let mut agreed = 0usize;
        for line in listing.lines() {
            let fields: Vec<&str> = line.split('\t').collect();
            if fields.len() < 3 {
                continue;
            }
            if fields[0] != current {
                current = fields[0].to_string();
                println!("\n{current}");
            }
            items += 1;
            let palette = fields.get(3).copied().unwrap_or("");
            let rows = fields.get(4).copied().unwrap_or("");
            let tag = fields.get(5).copied().unwrap_or("").trim();
            let preset_hex = fields.get(6).copied().unwrap_or("").trim();
            let mut swatch_colour: Option<[u8; 3]> = None;
            if preset_hex.len() == 6 {
                if let (Ok(r), Ok(g), Ok(b)) = (
                    u8::from_str_radix(&preset_hex[0..2], 16),
                    u8::from_str_radix(&preset_hex[2..4], 16),
                    u8::from_str_radix(&preset_hex[4..6], 16),
                ) {
                    swatch_colour = Some([r, g, b]);
                }
            }
            let swatch = if swatch_colour.is_some() {
                let colour = swatch_colour.unwrap_or([0, 0, 0]);
                format!("  #{:02x}{:02x}{:02x} preset", colour[0], colour[1], colour[2])
            } else if !palette.is_empty() && !rows.is_empty() && !catalog_palettes.is_empty() {
                let values: Vec<u8> = rows.split(',').filter_map(|v| v.trim().parse().ok()).collect();
                match (palette_image(palette, &catalog_palettes), values.len() == 3) {
                    (Some((_, image)), true) => {
                        tinted += 1;
                        let tint = rage_view::tint::Tint {
                            mask: rage_view::render::Image { width: 1, height: 1, rgba: vec![255; 4] },
                            palette: image,
                            palette_name: palette.to_string(),
                            palettes: Vec::new(),
                            rows: [values[0], values[1], values[2]],
                            layer: 0,
                        };
                        let swatch = tint.swatch(0);
                        swatch_colour = Some(swatch);
                        format!("  #{:02x}{:02x}{:02x}", swatch[0], swatch[1], swatch[2])
                    }
                    _ => "  (palette not in the catalog)".to_string(),
                }
            } else {
                String::new()
            };
            if let (Some(colour), true) = (swatch_colour, !tag.is_empty()) {
                tagged += 1;
                let nearest = rage_view::tint::nearest_word(colour);
                if nearest == tag {
                    agreed += 1;
                }
            }
            println!(
                "  {:44} {:9} {:28} {:12} {:8} {}",
                fields[1],
                fields[2],
                palette,
                rows,
                tag,
                swatch
            );
        }
        if catalog_palettes.is_empty() && tagged == 0 {
            println!("\n{items} items listed from {path}");
        } else {
            println!("\n{items} items listed from {path}, {tinted} with a palette and rows, swatch printed");
            if tagged > 0 {
                println!(
                    "swatch nearest colour word matches the colour tag on {agreed} of {tagged} tinted tagged items ({:.0} %)",
                    100.0 * agreed as f32 / tagged as f32
                );
            }
        }
        return;
    }

    // A scene is several parts, each with its own paint, composed by depth: a character is a body,
    // a head, hair and several clothing layers, not one drawable.
    if let Some(path) = &scene {
        let listing = match std::fs::read_to_string(path) {
            Ok(listing) => listing,
            Err(error) => {
                eprintln!("rage-view: {path}: {error}");
                std::process::exit(1);
            }
        };
        let mut parts: Vec<(Vec<Corner>, Paint, Option<rage_view::tint::Tint>)> = Vec::new();
        let mut part_labels: Vec<String> = Vec::new();
        for (number, line) in listing.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let fields: Vec<&str> = line.split('\t').collect();
            let Ok(text) = std::fs::read_to_string(fields[0]) else {
                eprintln!("rage-view: line {}: cannot read {}", number + 1, fields[0]);
                continue;
            };
            let mut corners = obj::parse(&text);
            if y_up { y_up_to_z_up(&mut corners); }
            // Stand space: the title authors modular parts with the skeleton root a metre up.
            let lift: f32 = fields.get(5).and_then(|v| v.trim().parse().ok()).unwrap_or(0.0);
            if lift != 0.0 {
                for corner in corners.iter_mut() {
                    corner.position[2] += lift;
                }
            }
            let albedo = fields.get(1).map(|v| v.trim()).filter(|v| !v.is_empty()).and_then(read_raw);
            let normal = fields.get(2).map(|v| v.trim()).filter(|v| !v.is_empty()).and_then(read_raw);
            let palette = fields.get(3).map(|v| v.trim()).filter(|v| !v.is_empty());
            let rows = fields.get(4).and_then(|v| {
                let rows: Vec<u8> = v.split(',').filter_map(|x| x.trim().parse().ok()).collect();
                (rows.len() == 3).then(|| [rows[0], rows[1], rows[2]])
            });
            // A palette column that is a `#rrggbb` colour is a flat paint (a preset base colour, for a
            // garment whose colour comes from its GarmentPreset rather than tint rows).
            let flat = palette
                .filter(|p| p.starts_with('#') && p.len() == 7)
                .and_then(|p| {
                    let r = u8::from_str_radix(&p[1..3], 16).ok()?;
                    let g = u8::from_str_radix(&p[3..5], 16).ok()?;
                    let b = u8::from_str_radix(&p[5..7], 16).ok()?;
                    Some([f32::from(r) / 255.0, f32::from(g) / 255.0, f32::from(b) / 255.0])
                });
            let palette = if flat.is_some() { None } else { palette };
            let tint = tint_of(albedo.clone(), &palette.map(str::to_string), rows, &palette_dir);
            let texture = tint.as_ref().map(|t| t.baked()).or(albedo);
            parts.push((corners, Paint { tint: flat.unwrap_or([0.72, 0.72, 0.74]), texture, normal }, tint));
            let label = fields.get(6).map(|v| v.trim()).filter(|v| !v.is_empty())
                .map(str::to_string).unwrap_or_else(|| format!("part{}", parts.len() - 1));
            part_labels.push(label);
        }
        if parts.is_empty() {
            eprintln!("rage-view: {path} lists no parts");
            std::process::exit(1);
        }
        let all: Vec<Corner> = parts.iter().flat_map(|(corners, _, _)| corners.iter().copied()).collect();
        let yaw = look.yaw.unwrap_or(-0.6);
        let pitch = look.pitch.unwrap_or(0.22);
        let mut camera = frame(&all, yaw, pitch, 0.62);
        camera.distance /= look.zoom.max(0.05);
        let (width, height) = look.size;
        let vertices: usize = parts.iter().map(|(corners, _, _)| corners.len()).sum();
        let textured = parts.iter().filter(|(_, paint, _)| paint.texture.is_some()).count();
        let shaded = parts.iter().filter(|(_, paint, _)| paint.normal.is_some()).count();
        println!(
            "rage-view: {} parts, {} vertices, {} with albedo, {} with a normal map",
            parts.len(),
            vertices,
            textured,
            shaded
        );
        let draw_parts: Vec<(Vec<Corner>, Paint)> = parts.iter().map(|(corners, paint, _)| (corners.clone(), paint.clone())).collect();
        if let Some(path) = &web_glb {
            match rage_view::webglb::write_glb_labeled(path, &draw_parts, &part_labels) {
                Ok(()) => println!("web-glb: {path}"),
                Err(error) => eprintln!("rage-view: web-glb: {error}"),
            }
        }
        let settings = rage_view::trace::Settings { bounces, shadows, spp };
        let composed = if raytrace {
            let scene_trace = rage_view::trace::Scene::build(&draw_parts).unwrap_or_else(|| { eprintln!("rage-view: no triangles to ray-trace"); std::process::exit(1); });
            let t = scene_trace.trace(&draw_parts, camera, width, height, settings);
            println!("ray-trace: {} covered, {} rays + {} shadow rays, {} bounces, {:.1} ms ({:.1} MRay/s)", t.primary_covered, t.rays, t.shadow_rays, t.bounces, t.ms, if t.ms > 0.0 { (t.rays + t.shadow_rays) as f64 / (t.ms as f64 * 1000.0) } else { 0.0 });
            render_many(&draw_parts, camera, 1, 1, 1); // only for Frame type fields below replaced
            let mut frame = render_many(&draw_parts, camera, width, height, 1);
            frame.image = t.image; frame.pixels_covered = t.primary_covered; frame.depth = t.depth;
            frame
        } else {
            render_many(&draw_parts, camera, width, height, 2)
        };
        match write_png(&look.out, &composed.image) {
            Ok(()) => println!(
                "rage-view: {} parts -> {} ({} triangles, {} pixels)",
                parts.len(),
                look.out,
                composed.triangles_drawn,
                composed.pixels_covered
            ),
            Err(error) => eprintln!("rage-view: {}: {error}", look.out),
        }
        if show_window {
            // The window shows the same parts, re-composed on every orbit.
            let window_parts: Vec<rage_view::window::Part> = parts
                .iter()
                .map(|(corners, paint, tint)| rage_view::window::Part {
                    corners: corners.clone(),
                    paint: paint.clone(),
                    tint: tint.clone(),
                })
                .collect();
            if let Err(error) = rage_view::window::show_parts_scene(window_parts, camera, "scene", Some(path.clone()), rage_view::window::WindowSettings { raytrace, bounces, shadows, spp, fps_cap }) {
                eprintln!("rage-view: window: {error}");
            }
        }
        return;
    }

    let text = match std::fs::read_to_string(&model) {
        Ok(text) => text,
        Err(error) => {
            eprintln!("rage-view: {model}: {error}");
            std::process::exit(1);
        }
    };
    let mut corners = obj::parse(&text);
    if y_up { y_up_to_z_up(&mut corners); }
    if corners.is_empty() {
        eprintln!("rage-view: {model} has no triangles this reader understands");
        std::process::exit(1);
    }

    let preset_texture = match (preset_look.as_deref(), store_dirs.is_empty()) {
        (Some(path), false) => {
            let mut stores = rage_formats::ttdb::Stores::open_dirs(&store_dirs);
            look_texture(path, &mut stores, 1024).map(|(image, note)| {
                println!("rage-view: {note}");
                image
            })
        }
        _ => None,
    };
    let paint = Paint {
        tint: look.tint.unwrap_or([0.72, 0.72, 0.74]),
        texture: baked(look.albedo.as_deref().and_then(read_raw), &tint_palette, tint_rows, &palette_dir)
            .or(preset_texture),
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
    let trace_scene = if raytrace { rage_view::trace::Scene::build(&vec![(corners.clone(), paint.clone())]) } else { None };
    for view in 0..views {
        let yaw = look.yaw.unwrap_or(-0.6 + view as f32 * std::f32::consts::TAU / views.max(1) as f32);
        let pitch = look.pitch.unwrap_or(0.22);
        let mut camera = frame(&corners, yaw, pitch, 0.62);
        camera.distance /= look.zoom.max(0.05);
        let result = if let Some(scene_trace) = trace_scene.as_ref() {
            let parts_trace = vec![(corners.clone(), paint.clone())];
            let t = scene_trace.trace(&parts_trace, camera, width, height, rage_view::trace::Settings { bounces, shadows, spp });
            println!("ray-trace: {} covered, {} rays + {} shadow rays, {} bounces, {:.1} ms", t.primary_covered, t.rays, t.shadow_rays, t.bounces, t.ms);
            let mut frame = render(&corners, &paint, camera, 1, 1, 1);
            frame.image = t.image; frame.pixels_covered = t.primary_covered; frame.depth = t.depth;
            frame
        } else { render(&corners, &paint, camera, width, height, 2) };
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
        let yaw = look.yaw.unwrap_or(-0.6);
        let pitch = look.pitch.unwrap_or(0.22);
        let mut camera = frame(&corners, yaw, pitch, 0.62);
        camera.distance /= look.zoom.max(0.05);
        let tint = tint_of(look.albedo.as_deref().and_then(read_raw), &tint_palette, tint_rows, &palette_dir);
        let window_parts = vec![rage_view::window::Part { corners: corners.clone(), paint: paint.clone(), tint }];
        if let Err(error) = rage_view::window::show_parts_scene(window_parts, camera, &model, None, rage_view::window::WindowSettings { raytrace, bounces, shadows, spp, fps_cap }) {
            eprintln!("rage-view: window: {error}");
            std::process::exit(1);
        }
    }
    if drawn == 0 {
        std::process::exit(1);
    }
}
