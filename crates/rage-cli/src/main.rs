//! `rage`: the command line over every library this project has.
//!
//! Each crate keeps its own binary for its own job; this one is the front door
//! the viewer and the scripts use, so a thing is reachable from one place.

mod scan;

use rage_cli::{hashscan, resource, skelscan};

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
