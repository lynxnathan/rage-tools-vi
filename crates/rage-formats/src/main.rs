//! `rage-formats`: the containers' own command line.
//!
//! `rage-formats drawable <system.bin> <graphics.bin> <at-hex>` reads one drawable
//! from two decoded segments and prints its tree. The segments are what a resource
//! inflates to; the archive side (`rage-rpf`) produces them.

use rage_formats::{Pointer, Resource, Segment, drawable};
use std::env;

const USAGE: &str = "Usage:
  rage-formats drawable <system.bin> <graphics.bin> <at-hex>   decode a drawable";

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("drawable") if args.len() == 4 => {
            let system = std::fs::read(&args[1]).expect("system segment");
            let graphics = std::fs::read(&args[2]).expect("graphics segment");
            let at = usize::from_str_radix(args[3].trim_start_matches("0x"), 16).expect("offset");
            let resource = Resource { system: &system, graphics: &graphics };
            let pointer = Pointer { segment: Segment::System, offset: at };
            match drawable::drawable(&resource, pointer) {
                Ok(d) => {
                    println!("drawable at {at:#x}: centre {:?} radius {:.4}", &d.centre[..3], d.centre[3]);
                    println!("  bounds {:?} .. {:?}", &d.min[..3], &d.max[..3]);
                    for (index, lod) in d.lods.iter().enumerate() {
                        for (m, model) in lod.iter().enumerate() {
                            println!(
                                "  LOD {index} model {m}: {} geometries, {} bone tags, skinned {}",
                                model.geometries.len(),
                                model.bone_tags.len(),
                                model.skinned
                            );
                            for (g, geometry) in model.geometries.iter().enumerate() {
                                let Some(vertex) = &geometry.vertex else {
                                    println!(
                                        "    geometry {g}: no vertex buffer in this resource; \
                                         declaration {:?}, indices {}",
                                        geometry.layout.as_ref().map(|l| (l.stride, l.vertex_count)),
                                        geometry.index.as_ref().map_or(0, |i| i.count)
                                    );
                                    continue;
                                };
                                let elements = vertex.layout.elements();
                                println!(
                                    "    geometry {g}: {}{} vertices stride {}, declared {:?} agree {}, \
                                     {} elements {}, data {:#x}, indices {}",
                                    vertex.count,
                                    if vertex.count > 0 { "" } else { "" },
                                    vertex.stride,
                                    geometry.declared,
                                    geometry.declared.agrees(geometry),
                                    elements.len(),
                                    elements
                                        .iter()
                                        .map(|e| format!(
                                            "{}:{}/{}@{}",
                                            e.slot,
                                            e.format,
                                            vertex.layout.sizes[e.slot],
                                            e.offset
                                        ))
                                        .collect::<Vec<_>>()
                                        .join(" "),
                                    vertex.data.offset,
                                    geometry.index.as_ref().map_or(0, |i| i.count)
                                );
                                if let Some(index) = &geometry.index {
                                    println!(
                                        "      index data {:#x} ({} bytes each)",
                                        index.data.offset, index.size
                                    );
                                }
                            }
                        }
                    }
                }
                Err(error) => {
                    eprintln!("rage-formats: {error}");
                    std::process::exit(1);
                }
            }
        }
        _ => println!("{USAGE}"),
    }
}
