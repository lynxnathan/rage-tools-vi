//! `rage`: the command line over every library this project has.
//!
//! Each crate keeps its own binary for its own job; this one is the front door
//! the viewer and the scripts use, so a thing is reachable from one place.

mod scan;

use rage_cli::{animreport, clips, hashscan, patchstream, pose, resource, skelscan};

use std::env;

const USAGE: &str = "Usage:
  rage archive <list|map|packs|partition|sections|extract|extract-zlib|extract-raw> …   (see `rage-tools-vi --help`)
  rage scan <archive> <ranges.tsv>       how much of the archive the readers explain
  rage resource <archive> <ranges.tsv> <start-hex> <system-out> <graphics-out>
                                         cut one resource out, with the split the parse chose
  rage model <archive> [range …]        decode a model container (milestone M1/M2)
  rage view <archive>                    open the viewer (apps/rage-view)";

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("archive") => {
            // The archive work is rage-rpf's; hand it the rest of the line.
            eprintln!("rage archive: run `rage-tools-vi` (crate rage-rpf) for now");
            std::process::exit(2);
        }
        Some("scan") if args.len() == 3 => {
            let ranges = std::fs::read_to_string(&args[2]).expect("a range table");
            if let Err(error) = scan::scan(std::path::Path::new(&args[1]), &ranges) {
                eprintln!("rage scan: {error}");
                std::process::exit(1);
            }
        }
        Some("resource") if args.len() == 6 => {
            let ranges = std::fs::read_to_string(&args[2]).expect("a range table");
            let start = u64::from_str_radix(args[3].trim_start_matches("0x"), 16).expect("offset");
            if let Err(error) = resource::extract(
                std::path::Path::new(&args[1]),
                &ranges,
                start,
                std::path::Path::new(&args[4]),
                std::path::Path::new(&args[5]),
            ) {
                eprintln!("rage resource: {error}");
                std::process::exit(1);
            }
        }
        Some("pose") if args.len() >= 10 => {
            let ranges = std::fs::read_to_string(&args[2]).expect("a range table");
            let dictionary = u64::from_str_radix(args[3].trim_start_matches("0x"), 16).expect("dictionary offset");
            let clip: usize = args[4].parse().expect("clip index");
            let frames: Vec<usize> = args[5].split(',').filter_map(|v| v.trim().parse().ok()).collect();
            let skeleton_blob = std::path::PathBuf::from(&args[6]);
            let drawable = usize::from_str_radix(args[9].trim_start_matches("0x"), 16).expect("drawable offset");
            if let Err(error) = pose::run(
                std::path::Path::new(&args[1]),
                &ranges,
                dictionary,
                clip,
                &frames,
                std::path::Path::new(&args[7]),
                std::path::Path::new(&args[8]),
                drawable,
                &skeleton_blob,
                std::path::Path::new("/tmp/pose"),
            ) {
                eprintln!("rage pose: {error}");
                std::process::exit(1);
            }
        }
        Some("anim") if args.len() >= 4 => {
            let ranges = std::fs::read_to_string(&args[2]).expect("a range table");
            let start = u64::from_str_radix(args[3].trim_start_matches("0x"), 16).expect("offset");
            let clip: usize = args.get(4).and_then(|v| v.parse().ok()).unwrap_or(0);
            if let Err(error) = animreport::report(std::path::Path::new(&args[1]), &ranges, start, clip) {
                eprintln!("rage anim: {error}");
                std::process::exit(1);
            }
        }
        Some("patchstream") if args.len() >= 5 => {
            let ranges = std::fs::read_to_string(&args[2]).expect("a range table");
            let start = u64::from_str_radix(args[3].trim_start_matches("0x"), 16).expect("offset");
            let payload = std::fs::read(&args[4]).expect("a payload file");
            if let Err(error) = patchstream::patch(std::path::Path::new(&args[1]), &ranges, start, &payload) {
                eprintln!("rage patchstream: {error}");
                std::process::exit(1);
            }
        }
        Some("clips") if args.len() >= 3 => {
            let ranges = std::fs::read_to_string(&args[2]).expect("a range table");
            let limit: usize = args.get(3).and_then(|v| v.parse().ok()).unwrap_or(20);
            if let Err(error) = clips::read(std::path::Path::new(&args[1]), &ranges, limit) {
                eprintln!("rage clips: {error}");
                std::process::exit(1);
            }
        }
        Some("bind") if args.len() >= 7 => {
            let ranges = std::fs::read_to_string(&args[2]).expect("a range table");
            let fragment = u64::from_str_radix(args[3].trim_start_matches("0x"), 16).expect("fragment offset");
            let Some(base) = skelscan::read(std::path::Path::new(&args[1]), &ranges, fragment) else {
                eprintln!("rage bind: no skeleton in the stream at {fragment:#x}");
                std::process::exit(1);
            };
            let system = std::fs::read(&args[4]).expect("system segment");
            let graphics = std::fs::read(&args[5]).expect("graphics segment");
            let at = usize::from_str_radix(args[6].trim_start_matches("0x"), 16).expect("drawable offset");
            let resource = rage_formats::Resource { system: &system, graphics: &graphics };
            let ported = rage_formats::drawable_sixng::Resource { sys: system.clone(), gfx: Vec::new(), gfx_base: 0 };
            let arrays = rage_formats::drawable_sixng::find_skeletons(&ported);
            let (skeleton, merge) = rage_formats::skin::with_helpers(&base, &arrays);
            println!("skeleton: {} bones ({} base + {} helper bones in {} arrays, {} attached, {} unattached), bind error {:.2e} m", skeleton.bones.len(), base.bones.len(), merge.bones, merge.arrays, merge.attached, merge.unattached, skeleton.binds());
            let walk = rage_formats::scene::walk(&resource, rage_formats::Pointer { segment: rage_formats::Segment::System, offset: at });
            for part in &walk.parts {
                if part.palette.is_empty() {
                    continue;
                }
                let binding = rage_formats::skin::bind(&part.palette, &skeleton);
                let check = rage_formats::skin::check_rest(&skeleton, &binding, &part.mesh);
                // The drawable's own bones name what the body does not: a garment's cloth and
                // accessory joints. A palette entry that neither names becomes an extra.
                let local = part
                    .palette
                    .iter()
                    .filter(|hash| part.local_bones.contains(hash))
                    .count();
                println!(
                    "  {} ({} v): palette {} — {} of {} bind to the skeleton ({} local), {} extras; rest check on {} vertices: worst {:.2e} m, {} all-extra",
                    part.name,
                    part.mesh.positions.len(),
                    part.palette.len(),
                    binding.resolved(),
                    part.palette.len(),
                    local,
                    binding.extras.len(),
                    check.vertices,
                    check.worst_metres,
                    check.all_extra
                );
                println!("     {} vertices put weight on an extra joint", binding.vertices_with_extras(&part.mesh));
            }
        }
        Some("hashscan") if args.len() >= 4 => {
            let ranges = std::fs::read_to_string(&args[2]).expect("a range table");
            let hashes: Vec<u32> = std::fs::read_to_string(&args[3])
                .expect("a hash list")
                .lines()
                .filter_map(|line| u32::from_str_radix(line.trim().trim_start_matches("0x"), 16).ok())
                .collect();
            let minimum: usize = args.get(4).and_then(|v| v.parse().ok()).unwrap_or(5);
            let context: usize = args.get(5).and_then(|v| v.parse().ok()).unwrap_or(0);
            let window: usize = args.get(6).and_then(|v| v.parse().ok()).unwrap_or(256);
            let clustered: usize = args.get(7).and_then(|v| v.parse().ok()).unwrap_or(4);
            if let Err(error) = hashscan::scan(std::path::Path::new(&args[1]), &ranges, &hashes, minimum, context, window, clustered) {
                eprintln!("rage hashscan: {error}");
                std::process::exit(1);
            }
        }
        Some("skelscan") if args.len() >= 4 => {
            let ranges = std::fs::read_to_string(&args[2]).expect("a range table");
            let palette: Vec<u32> = std::fs::read_to_string(&args[3])
                .expect("a palette")
                .lines()
                .filter_map(|line| u32::from_str_radix(line.trim().trim_start_matches("0x"), 16).ok())
                .collect();
            let share: usize = args.get(4).and_then(|v| v.parse().ok()).unwrap_or(20);
            if let Err(error) = skelscan::scan(std::path::Path::new(&args[1]), &ranges, &palette, share, false) {
                eprintln!("rage skelscan: {error}");
                std::process::exit(1);
            }
        }
        Some("model") => {
            eprintln!("rage model: decoded containers land with milestone M2");
            std::process::exit(2);
        }
        Some("view") => {
            eprintln!("rage view: the viewer is apps/rage-view (makepad), excluded from the default build");
            std::process::exit(2);
        }
        _ => {
            println!("{USAGE}");
        }
    }
}
