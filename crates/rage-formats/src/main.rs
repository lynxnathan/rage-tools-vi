//! `rage-formats`: the containers' own command line.
//!
//! `rage-formats drawable <system.bin> <graphics.bin> <at-hex>` reads one drawable
//! from two decoded segments and prints its tree. The segments are what a resource
//! inflates to; the archive side (`rage-rpf`) produces them.

use rage_formats::{Pointer, Resource, Segment, drawable};
use std::env;

const USAGE: &str = "Usage:
  rage-formats drawable <system.bin> <graphics.bin> <at-hex>   decode a drawable
  rage-formats split <stream.bin>...                          find the segment split
  rage-formats textures <system.bin> <graphics.bin> <at-hex>   decode a texture dictionary
  rage-formats image <system.bin> <graphics.bin> <at-hex> <n> <out.raw>   decode one texture";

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
                                    if let Some(index) = &geometry.index {
                                        println!(
                                            "      index data {:#x} ({} bytes each)",
                                            index.data.offset, index.size
                                        );
                                    }
                                    println!("      declared {:?}", geometry.declared);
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
                                println!("      declared {:?}", geometry.declared);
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
        Some("textures") if args.len() == 4 => {
            let system = std::fs::read(&args[1]).expect("system segment");
            let graphics = std::fs::read(&args[2]).expect("graphics segment");
            let at = usize::from_str_radix(args[3].trim_start_matches("0x"), 16).expect("offset");
            let resource = Resource { system: &system, graphics: &graphics };
            let pointer = Pointer { segment: Segment::System, offset: at };
            match rage_formats::textures::dictionary(&resource, pointer) {
                Ok(found) => {
                    println!(
                        "dictionary at {at:#x}: {} objects, {} plausible textures",
                        found.claimed, found.plausible
                    );
                    for (index, texture) in found.textures.iter().take(24).enumerate() {
                        let dollars = texture.largest_bytes();
                        let _ = dollars;
                        println!(
                            "  {index}: {}x{}{} format {} levels {}{} at most {} bytes at {}",
                            texture.width,
                            texture.height,
                            if texture.depth > 1 { format!("x{}", texture.depth) } else { String::new() },
                            texture.format,
                            texture.levels,
                            if texture.flagged { " (flagged)" } else { "" },
                            dollars,
                            match texture.data {
                                Some(data) => format!("{:#x}:{:#x}", data.segment as u8, data.offset),
                                None => "none".to_owned(),
                            }
                        );
                    }
                }
                Err(error) => {
                    eprintln!("rage-formats: {error}");
                    std::process::exit(1);
                }
            }
        }
        Some("image") if args.len() == 6 => {
            let system = std::fs::read(&args[1]).expect("system segment");
            let graphics = std::fs::read(&args[2]).expect("graphics segment");
            let at = usize::from_str_radix(args[3].trim_start_matches("0x"), 16).expect("offset");
            let which: usize = args[4].parse().expect("texture index");
            let resource = Resource { system: &system, graphics: &graphics };
            let pointer = Pointer { segment: Segment::System, offset: at };
            let found = rage_formats::textures::dictionary(&resource, pointer).expect("a dictionary");
            let Some(texture) = found.textures.get(which) else {
                eprintln!("rage-formats: dictionary has {} textures", found.textures.len());
                std::process::exit(1);
            };
            let Some(data) = texture.data else {
                eprintln!("rage-formats: texture {which} has no data pointer");
                std::process::exit(1);
            };
            let kind = rage_formats::block::Kind::of_format(texture.format);
            let bytes = match data.segment {
                Segment::Graphics => graphics.get(data.offset..).unwrap_or(&[]),
                Segment::System => system.get(data.offset..).unwrap_or(&[]),
            };
            let image = rage_formats::block::decode(
                kind,
                bytes,
                u32::from(texture.width),
                u32::from(texture.height),
            );
            let mut out = Vec::with_capacity(8 + image.rgba.len());
            out.extend_from_slice(&image.width.to_le_bytes());
            out.extend_from_slice(&image.height.to_le_bytes());
            out.extend_from_slice(&image.rgba);
            std::fs::write(&args[5], &out).expect("the image file");
            println!(
                "texture {which}: {}x{} format {} kind {:?} levels {} -> {} ({} bytes rgba)",
                texture.width, texture.height, texture.format, kind, texture.levels, args[5], image.rgba.len()
            );
        }
        Some("split") if args.len() >= 2 => {
            let streams: Vec<Vec<u8>> = args[1..]
                .iter()
                .map(|path| std::fs::read(path).expect("a decoded stream"))
                .collect();
            let probe = |r: &Resource| rage_formats::identify(r) != rage_formats::Container::Unknown;
            let needs_more = |r: &Resource| {
                rage_formats::graphics_reach(r).is_some_and(|reach| reach > r.graphics.len())
            };
            match rage_formats::open::open_run_checked(
                &streams,
                probe,
                rage_formats::open::starts_resource,
                needs_more,
            ) {
                Some(opened) => {
                    println!(
                        "{} of {} streams parse: system = {:#x} bytes from {} stream(s), \
                         graphics = {:#x} bytes",
                        opened.consumed,
                        streams.len(),
                        opened.system.len(),
                        opened.system_streams,
                        opened.graphics.len()
                    );
                    println!("  container: {:?}", rage_formats::identify(&opened.resource()));
                }
                None => println!(
                    "no split of these {} streams parses as a dictionary",
                    streams.len()
                ),
            }
        }
        _ => println!("{USAGE}"),
    }
}
