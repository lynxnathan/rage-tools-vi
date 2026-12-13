//! `rage-view` — one mesh, one picture.
//!
//! Usage:
//!   rage-view <model.obj> [--albedo tex.raw] [--tint r,g,b] [--yaw deg] [--pitch deg]
//!             [--zoom 1.0] [--size 900x900] [--out view.png] [--views 4]

use rage_view::render::{render, Paint};
use rage_view::{frame, obj, read_raw, write_png, Look};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(model) = args.first().cloned() else {
        eprintln!("usage: rage-view <model.obj> [--albedo tex.raw] [--tint r,g,b] [--yaw deg] [--pitch deg] [--zoom 1.0] [--size 900x900] [--out view.png] [--views 4]");
        std::process::exit(2);
    };
    if model == "--help" || model == "-h" {
        println!("usage: rage-view <model.obj> [--albedo tex.raw] [--tint r,g,b] [--yaw deg] [--pitch deg] [--zoom 1.0] [--size 900x900] [--out view.png] [--views 4]");
        return;
    }

    let mut look = Look::default();
    let mut views = 1u32;
    let mut index = 1;
    while index < args.len() {
        let value = args.get(index + 1).cloned().unwrap_or_default();
        match args[index].as_str() {
            "--albedo" => look.albedo = Some(value),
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
            _ => {}
        }
        index += 2;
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
        texture: look.albedo.as_deref().and_then(read_raw),
    };
    if look.albedo.is_some() && paint.texture.is_none() {
        eprintln!("rage-view: that albedo file is not a `width|height|RGBA` raw image");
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
                    "rage-view: {out} {}x{} from {triangles} triangles ({} drawn), {} pixels covered, yaw {:.0} deg",
                    result.image.width,
                    result.image.height,
                    result.triangles_drawn,
                    result.pixels_covered,
                    yaw.to_degrees()
                );
            }
            Err(error) => {
                eprintln!("rage-view: {out}: {error}");
                std::process::exit(1);
            }
        }
    }
    if drawn == 0 {
        std::process::exit(1);
    }
}
