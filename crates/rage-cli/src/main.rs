//! `rage`: the command line over every library this project has.
//!
//! Each crate keeps its own binary for its own job; this one is the front door
//! the viewer and the scripts use, so a thing is reachable from one place.

mod scan;

use std::env;

const USAGE: &str = "Usage:
  rage archive <list|map|packs|partition|sections|extract|extract-zlib|extract-raw> …   (see `rage-tools-vi --help`)
  rage scan <archive> <ranges.tsv>       how much of the archive the readers explain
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
            let archive = std::fs::read(&args[1]).expect("an archive");
            let ranges = std::fs::read_to_string(&args[2]).expect("a range table");
            if let Err(error) = scan::scan(&archive, &ranges) {
                eprintln!("rage scan: {error}");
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
