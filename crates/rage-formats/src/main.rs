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
  rage-formats image <system.bin> <graphics.bin> <at-hex> <n> <out.raw>   decode one texture
  rage-formats mesh <graphics.bin> <blob-at> <meshlets-at> <meshlets-len> <box-min,box-max> <out.obj>
  rage-formats texbc <graphics.bin> <data-at> <w> <h> <block-bytes> <format> <out.raw> [mips]   untiled + decoded
  rage-formats skeleton <system.bin> <at-hex>   read a skeleton header and check its bind pose
  rage-formats materials <system.bin> <gfx.bin> <drawable-at-hex> [names.tsv]   a drawable's shaders
  rage-formats ttdb <store.ttpf> <hash-hex> <out.raw>   a texture out of an RDS5 store
  rage-formats scene <system.bin> <graphics.bin> <at-hex> <out.obj>   every geometry of a drawable";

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
                                let layout = vertex.layout.clone().unwrap_or_else(|| {
                                    // A mesh blob has no separate declaration; the drawable's
                                    // listing still prints what the buffer states about itself.
                                    rage_formats::Layout {
                                        offsets: [0; 52],
                                        sizes: [0; 52],
                                        formats: [0; 52],
                                        soa: true,
                                        stride: vertex.stride,
                                        vertex_count: vertex.count,
                                    }
                                });
                                let elements = layout.elements();
                                println!(
                                    "    geometry {g} at {:#x}: {}{} vertices stride {}, declared {:?} agree {}, \
                                     {} elements {}, data {:#x}, indices {}",
                                    geometry.at,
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
                                            layout.sizes[e.slot],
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
        // `zlibpack <in> <out>`: libdeflate at level 12, the best this repository can do into an
        // existing stream's room.
        Some("zlibpack") if args.len() == 3 => {
            let bytes = std::fs::read(&args[1]).unwrap_or_else(|e| {
                eprintln!("zlibpack: {e}");
                std::process::exit(1);
            });
            let mut compressor = libdeflater::Compressor::new(libdeflater::CompressionLvl::new(12).unwrap());
            let mut buffer = vec![0u8; compressor.zlib_compress_bound(bytes.len())];
            let written = compressor.zlib_compress(&bytes, &mut buffer).unwrap_or_else(|e| {
                eprintln!("zlibpack: {e:?}");
                std::process::exit(1);
            });
            buffer.truncate(written);
            std::fs::write(&args[2], &buffer).unwrap();
            println!("zlibpack: {} bytes -> {} bytes", bytes.len(), written);
        }
        Some("metainfo") if args.len() >= 2 => {
            let Ok(sys) = std::fs::read(&args[1]) else {
                eprintln!("metainfo: cannot read {}", args[1]);
                std::process::exit(1);
            };
            let Some(meta) = rage_formats::meta7a::Meta::parse(&sys) else {
                eprintln!("metainfo: {} is not a 0x7a meta stream", args[1]);
                std::process::exit(1);
            };
            match args.get(2).and_then(|v| u32::from_str_radix(v.trim_start_matches("0x"), 16).ok()) {
                Some(hash) => {
                    let Some(def) = meta.struct_def(hash) else {
                        eprintln!("metainfo: no struct {hash:08x}");
                        std::process::exit(1);
                    };
                    println!("struct {hash:08x} size {} instances {}", def.size, meta.objects(hash).len());
                    for m in &def.members {
                        println!("  +{:<4} {:08x} type {:02x} sub {:02x} ref {:2} extra {:08x}", m.off, m.hash, m.ty, m.sub, m.reference, m.extra);
                    }
                }
                None => {
                    for (hash, size, count) in meta.census() {
                        println!("{hash:08x} size {size:5} x {count}");
                    }
                }
            }
        }
        // `metafield <sys.bin> <struct-hex> <field-hex> [--set value] [--where field=value]`: every
        // instance's scalar value at its byte offset, and — with --set — an in-place write that reads
        // itself back.
        Some("metafield") if args.len() >= 4 => {
            let mut sys = std::fs::read(&args[1]).unwrap_or_else(|_| {
                eprintln!("metafield: cannot read {}", args[1]);
                std::process::exit(1);
            });
            let Some(meta) = rage_formats::meta7a::Meta::parse(&sys) else {
                eprintln!("metafield: {} is not a 0x7a meta stream", args[1]);
                std::process::exit(1);
            };
            let parse = |s: &str| u32::from_str_radix(s.trim_start_matches("0x"), 16).ok();
            let (Some(hash), Some(field)) = (parse(&args[2]), parse(&args[3])) else {
                eprintln!("metafield: struct and field are hex hashes");
                std::process::exit(1);
            };
            let Some(member) = meta.member(hash, field).copied() else {
                eprintln!("metafield: struct {hash:08x} has no member {field:08x}");
                std::process::exit(1);
            };
            let mut value: Option<u64> = None;
            let mut filter: Option<(u32, u64)> = None;
            let mut index = 4;
            while index < args.len() {
                match args[index].as_str() {
                    "--set" => {
                        value = args.get(index + 1).and_then(|v| u64::from_str_radix(v.trim_start_matches("0x"), 16).ok());
                        index += 2;
                    }
                    "--where" => {
                        if let Some((f, v)) = args.get(index + 1).and_then(|s| s.split_once('=')) {
                            filter = parse(f).zip(v.trim_start_matches("0x").parse::<u64>().ok().or_else(|| u64::from_str_radix(v.trim_start_matches("0x"), 16).ok()));
                        }
                        index += 2;
                    }
                    other => {
                        value = u64::from_str_radix(other.trim_start_matches("0x"), 16).ok();
                        index += 1;
                    }
                }
            }
            let objects = meta.objects(hash);
            let mut changed = 0usize;
            for object in &objects {
                let Some((at, _)) = meta.field_offset(hash, *object, field) else {
                    continue;
                };
                if let Some((filter_field, filter_value)) = filter {
                    let Some((filter_at, filter_member)) = meta.field_offset(hash, *object, filter_field) else {
                        continue;
                    };
                    if rage_formats::meta7a::read_scalar(&sys, filter_at, filter_member.ty) != Some(filter_value) {
                        continue;
                    }
                }
                match value {
                    Some(value) => {
                        if !rage_formats::meta7a::write_scalar(&mut sys, at, member.ty, value) {
                            eprintln!("metafield: type {:02x} is not a scalar this writer handles", member.ty);
                            std::process::exit(1);
                        }
                        let back = rage_formats::meta7a::read_scalar(&sys, at, member.ty);
                        if back != Some(value) {
                            eprintln!("metafield: write at 0x{at:x} did not take: read back {back:?}");
                            std::process::exit(1);
                        }
                        changed += 1;
                    }
                    None => {
                        let current = rage_formats::meta7a::read_scalar(&sys, at, member.ty).unwrap_or(0);
                        println!("0x{at:06x} {current:#x}");
                    }
                }
            }
            if let Some(value) = value {
                std::fs::write(&args[1], &sys).unwrap_or_else(|e| {
                    eprintln!("metafield: {e}");
                    std::process::exit(1);
                });
                println!("metafield: wrote {value:#x} into {changed} of {} {hash:08x} instances, read back exact", objects.len());
            }
        }
        Some("storeinfo") if args.len() >= 2 => {
            match rage_formats::ttdb::Store::open(std::path::Path::new(&args[1])) {
                Ok(store) => {
                    println!("store {}: chunk codecs {:?}", args[1], store.chunk_census());
                    if let Some(at) = args.get(2).and_then(|v| u64::from_str_radix(v.trim_start_matches("0x"), 16).ok()) {
                        if let Some(spans) = store.texture_spans(at) {
                            for (level, start, length) in spans {
                                let chunks = store.chunks_in(start, length);
                                println!(
                                    "  level {level}: 0x{start:x} +{length} over {} chunk(s) {:?}",
                                    chunks.len(),
                                    chunks.iter().map(|(codec, virt, _)| format!("{codec}@0x{virt:x}")).collect::<Vec<_>>()
                                );
                            }
                        } else {
                            println!("chunks at 0x{at:x}: {:?}", store.chunks_in(at, 0x9000));
                        }
                    }
                }
                Err(error) => eprintln!("storeinfo: {error}"),
            }
        }
        // Every texture's chain should end exactly where a chunk starts: that is the invariant the
        // community's own reader checks against all 57 stores, and it tests the level count, the
        // padding rule and the base together without decoding a single pixel.
        Some("ttdbcheck") if args.len() == 2 => {
            let store = rage_formats::ttdb::Store::open(std::path::Path::new(&args[1]))
                .unwrap_or_else(|e| { eprintln!("rage-formats: {e}"); std::process::exit(1) });
            let starts = store.chunk_offsets();
            // A texture's end can also be where the *next texture* starts, when one chunk holds more
            // than one: that tells the two ideas apart.
            let mut bases: Vec<u64> = store.textures().iter().map(|t| t.page * 0x1000).collect();
            bases.sort_unstable();
            bases.dedup();
            let (mut end_is_chunk, mut end_is_texture, mut end_is_neither) = (0usize, 0usize, 0usize);
            let (mut aligned, mut short, mut unknown) = (0usize, 0usize, 0usize);
            let mut by_kind: std::collections::BTreeMap<(u32, u32), (usize, usize)> = std::collections::BTreeMap::new();
            for texture in store.textures() {
                if texture.tile_mode > 3 {
                    unknown += 1;
                    continue;
                }
                let block_bytes = match texture.dxgi_format {
                    70..=72 | 79..=81 => 8u32,
                    97..=99 | 94..=96 | 82..=84 | 76..=78 => 16,
                    _ => {
                        unknown += 1;
                        continue;
                    }
                };
                // The padding unit is the swizzle block. `TTDBCHECK_ALT` tests the other reading:
                // one more level than the descriptor states, padded in 64 KiB units.
                let alt = std::env::var("TTDBCHECK_ALT").is_ok();
                let block = if texture.tile_mode == 0 || alt { 0x10000usize } else { 0x1000 };
                let mips = if alt { texture.mips + 1 } else { texture.mips };
                let chain = rage_formats::swizzle::levels_blocked(texture.width, texture.height, mips, block_bytes, block);
                let Some(last) = chain.last() else { continue };
                let total = last.offset as u64 + last.blocks_x as u64 * last.blocks_y as u64 * u64::from(block_bytes);
                let end = texture.page * 0x1000 + total;
                let entry = by_kind.entry((texture.tile_mode, texture.mips)).or_default();
                if starts.binary_search(&end).is_ok() {
                    aligned += 1;
                    end_is_chunk += 1;
                    entry.0 += 1;
                } else {
                    entry.1 += 1;
                    if bases.binary_search(&end).is_ok() {
                        end_is_texture += 1;
                    } else {
                        end_is_neither += 1;
                    }
                    short += 1;
                    if std::env::var("TTDBCHECK_WHY").is_ok() && short <= 12 {
                        // Where the chain lands, and how far from the nearest chunk start.
                        let nearest = starts.binary_search(&end).unwrap_err();
                        let after = starts.get(nearest).copied().unwrap_or(0);
                        println!(
                            "   miss {:#x}: {}x{} mips {} fmt {} tile {} page {:#x} -> end {:#x}, next chunk {:#x} (off {:+#x})",
                            texture.hash,
                            texture.width,
                            texture.height,
                            texture.mips,
                            texture.dxgi_format,
                            texture.tile_mode,
                            texture.page * 0x1000,
                            end,
                            after,
                            after as i64 - end as i64
                        );
                    }
                }
            }
            println!(
                "ttdbcheck: {aligned} of {} laid-out textures end on a chunk start, {short} do not, {unknown} not laid out",
                aligned + short
            );
            println!("   ends: {end_is_chunk} on a chunk start, {end_is_texture} on another texture's start, {end_is_neither} on neither");
            for ((tile, mips), (hit, miss)) in &by_kind {
                println!("   tile {tile} mips {mips}: {hit} ok, {miss} miss");
            }
        }
        // Every texture a store holds matching a filter, one line each: the palettes are the
        // one-row textures, which the game stores linear rather than swizzled.
        Some("list") if args.len() >= 2 => {
            let directory = std::path::Path::new(&args[1]);
            if !directory.is_dir() {
                eprintln!(
                    "rage-formats list: {} is not a directory of `.ttpf` stores; this reads the store directory (e.g. data/ttdb/peds), not an archive",
                    directory.display()
                );
                std::process::exit(2);
            }
            let mut paths: Vec<std::path::PathBuf> = std::fs::read_dir(directory)
                .expect("a directory of stores")
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| p.extension().is_some_and(|x| x == "ttpf"))
                .collect();
            paths.sort();
            let wanted_height: Option<u32> = args.get(2).and_then(|v| v.parse().ok());
            let (mut total, mut matched) = (0usize, 0usize);
            for path in &paths {
                let Ok(store) = rage_formats::ttdb::Store::open(path) else {
                    continue;
                };
                for texture in store.textures() {
                    total += 1;
                    if let Some(height) = wanted_height {
                        if texture.height != height {
                            continue;
                        }
                    }
                    matched += 1;
                    println!(
                        "{:016x}\t{}x{}\tfmt {}\ttile {}\t{}",
                        texture.hash,
                        texture.width,
                        texture.height,
                        texture.dxgi_format,
                        texture.tile_mode,
                        path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()
                    );
                }
            }
            eprintln!("list: {matched} of {total} textures matched");
        }
        // Replace a texture's mip chain in a copy of an RDS5 store, re-encoding from raw RGBA8.
        Some("ttdbreplace") if args.len() == 5 => {
            let key = u64::from_str_radix(args[2].trim_start_matches("0x"), 16).expect("key");
            std::fs::copy(&args[1], &args[3]).expect("copy store to output");
            let mut store = rage_formats::ttdb::Store::open(std::path::Path::new(&args[3]))
                .unwrap_or_else(|e| { eprintln!("rage-formats: {e}"); std::process::exit(1) });
            let Some(texture) = store.texture(key) else {
                eprintln!("rage-formats: no texture {key:#018x} in that store"); std::process::exit(1);
            };
            let Some(block_bytes) = rage_formats::ttdb::block_bytes(texture.dxgi_format) else {
                eprintln!("rage-formats: format {} is not one this reader knows", texture.dxgi_format);
                std::process::exit(1);
            };
            let kind = rage_formats::block::Kind::of_format(texture.dxgi_format as u8);
            if !matches!(kind, rage_formats::block::Kind::Bc1 | rage_formats::block::Kind::Bc3
                    | rage_formats::block::Kind::Bc4 | rage_formats::block::Kind::Bc5
                    | rage_formats::block::Kind::Bc7) {
                eprintln!("rage-formats: {kind:?} store replacement is not supported"); std::process::exit(1);
            }
            let raw = std::fs::read(&args[4]).expect("raw RGBA8 image");
            let base = texture.page * 0x1000;
            let mips = texture.mips.max(1);
            let block = if texture.tile_mode == 0 { 0x10000usize } else { 0x1000 };
            let (bw, bh): (u32, u32) = if texture.tile_mode == 0 {
                match block_bytes { 16 => (64, 64), 8 => (64, 128), _ => { eprintln!("unsupported D64K element size"); std::process::exit(1); } }
            } else {
                match block_bytes { 16 => (16, 16), 8 => (16, 16), 4 => (32, 32), _ => { eprintln!("unsupported S4K element size"); std::process::exit(1); } }
            };
            let bs = (bw * bh * block_bytes) as usize;
            if bs != block { eprintln!("block shape {bw}x{bh}*{block_bytes} != {block}"); std::process::exit(1); }
            let log2 = 63 - (bs as u32).leading_zeros();
            let max_tail = if log2 <= 11 { 1 + (1 << (log2 - 9)) } else { log2 - 4 };
            let dims: Vec<(u32, u32)> = (0..mips).map(|i| {
                let w = ((texture.width >> i).max(1)).div_ceil(4);
                let h = ((texture.height >> i).max(1)).div_ceil(4);
                (w, h)
            }).collect();
            let first = if mips == 1 { 1 } else {
                dims.iter().enumerate().position(|(i, &(mw, mh))| mw <= bw / 2 && mh <= bh && mips - i as u32 <= max_tail).unwrap_or(mips as usize)
            };
            let b256: (u32, u32) = match block_bytes { 16 => (4, 4), 8 => (8, 4), 4 => (8, 8), _ => (16, 16) };
            let mut cur_w = texture.width;
            let mut cur_h = texture.height;
            let mut cur = raw[..cur_w as usize * cur_h as usize * 4].to_vec();
            let mut write_level = |level: u32, encoded: &[u8], ow: u32, oh: u32, store: &mut rage_formats::ttdb::Store| -> bool {
                let tiled = if texture.tile_mode == 0 {
                    rage_formats::swizzle::tiled_64k(encoded, ow, oh, block_bytes)
                } else {
                    rage_formats::swizzle::tiled(encoded, ow, oh, block_bytes)
                };
                let spans = rage_formats::ttdb::level_spans(&texture).unwrap_or_default();
                let Some((_, start, len)) = spans.iter().find(|(l, _, _)| *l == level).copied() else {
                    eprintln!("rage-formats: no span for level {level}"); return false;
                };
                if tiled.len() as u64 != len { eprintln!("rage-formats: level {level} tiled {} != span {len}", tiled.len()); return false; }
                match store.write_virtual(start, &tiled) {
                    Ok(_) => store.read_virtual(start, tiled.len()).map(|b| b == tiled).unwrap_or(false),
                    Err(e) => { eprintln!("rage-formats: level {level}: {e}"); false }
                }
            };
            let mut exact_all = true;
            // Non-tail levels (0..first) in storage order is not needed; write each by label.
            let mut level_raw = cur.clone();
            for label in 0..mips {
                if label as usize >= first { break; }
                let Some(encoded) = rage_formats::block::encode(kind, cur_w, cur_h, &level_raw) else { eprintln!("encode fail"); std::process::exit(1); };
                let (bw_m, bh_m) = dims[label as usize];
                exact_all &= write_level(label, &encoded, bw_m, bh_m, &mut store);
                // downsample one step
                let nw = (cur_w / 2).max(1); let nh = (cur_h / 2).max(1);
                let mut next = vec![0u8; nw as usize * nh as usize * 4];
                for y in 0..nh as usize { for x in 0..nw as usize {
                    let mut sum = [0u32; 4]; let mut n = 0u32;
                    for dy in 0..2 { for dx in 0..2 {
                        let sx = (x * 2 + dx).min(cur_w as usize - 1);
                        let sy = (y * 2 + dy).min(cur_h as usize - 1);
                        let at = (sy * cur_w as usize + sx) * 4;
                        for c in 0..4 { sum[c] += u32::from(level_raw[at + c]); }
                        n += 1;
                    }}
                    let at = (y * nw as usize + x) * 4;
                    for c in 0..4 { next[at + c] = ((sum[c] + n / 2) / n) as u8; }
                }}
                level_raw = next; cur_w = nw; cur_h = nh;
            }
            if (first as u32) < mips {
                // Tail block: untiled linear 64 KiB block, place all tail levels at their AMD origins.
                let tail = store.read_virtual(base, bs).unwrap_or_default();
                let mut linear = if texture.tile_mode == 0 {
                    rage_formats::swizzle::untiled_64k(&tail, bw, bh, block_bytes)
                } else {
                    rage_formats::swizzle::untiled(&tail, bw, bh, block_bytes)
                };
                if linear.len() != bs { eprintln!("tail linear {} != {bs}", linear.len()); std::process::exit(1); }
                for i in first..mips as usize {
                    // derive this level by repeated box downsample from raw each time (small tail levels).
                    let mut lw = texture.width; let mut lh = texture.height; let mut lraw = raw[..lw as usize * lh as usize * 4].to_vec();
                    for _ in 0..i {
                        let nw = (lw / 2).max(1); let nh = (lh / 2).max(1);
                        let mut nx = vec![0u8; nw as usize * nh as usize * 4];
                        for y in 0..nh as usize { for x in 0..nw as usize {
                            let mut sum = [0u32; 4]; let mut n = 0u32;
                            for dy in 0..2 { for dx in 0..2 {
                                let sx = (x * 2 + dx).min(lw as usize - 1); let sy = (y * 2 + dy).min(lh as usize - 1);
                                let at = (sy * lw as usize + sx) * 4;
                                for c in 0..4 { sum[c] += u32::from(lraw[at + c]); }
                                n += 1;
                            }}
                            let at = (y * nw as usize + x) * 4;
                            for c in 0..4 { nx[at + c] = ((sum[c] + n / 2) / n) as u8; }
                        }}
                        lraw = nx; lw = nw; lh = nh;
                    }
                    let Some(encoded) = rage_formats::block::encode(kind, lw, lh, &lraw) else { std::process::exit(1); };
                    let (mw, mh) = dims[i];
                    let mm = max_tail - 1 - (i - first) as u32;
                    let mo: u32 = if mm > 6 { 16 << mm } else { mm << 8 };
                    let (mut mx, mut my) = (0u32, 0u32);
                    for b in 0..6 { mx |= ((mo >> (9 + 2 * b)) & 1) << b; my |= ((mo >> (8 + 2 * b)) & 1) << b; }
                    let (ox, oy) = (mx * b256.0, my * b256.1);
                    for y in 0..mh { for x in 0..mw {
                        let from = ((y * mw + x) * block_bytes) as usize;
                        let at = (((oy + y) * bw + ox + x) * block_bytes) as usize;
                        if from + block_bytes as usize <= encoded.len() && at + block_bytes as usize <= linear.len() {
                            linear[at..at + block_bytes as usize].copy_from_slice(&encoded[from..from + block_bytes as usize]);
                        }
                    }}
                }
                let retiled = if texture.tile_mode == 0 {
                    rage_formats::swizzle::tiled_64k(&linear, bw, bh, block_bytes)
                } else {
                    rage_formats::swizzle::tiled(&linear, bw, bh, block_bytes)
                };
                match store.write_virtual(base, &retiled) {
                    Ok(_) => { let back = store.read_virtual(base, bs).unwrap_or_default(); exact_all &= back == retiled; }
                    Err(e) => { eprintln!("rage-formats: tail write: {e}"); std::process::exit(1); }
                }
            }
            let decoded = rage_formats::ttdb::decode(&mut store, &texture).map(|d| d.rgba).unwrap_or_default();
            let source = &raw[..texture.width as usize * texture.height as usize * 4];
            let mean = if decoded.len() == source.len() && !source.is_empty() {
                decoded.iter().zip(source).map(|(a, b)| (*a as i64 - *b as i64).unsigned_abs()).sum::<u64>() as f64 / source.len() as f64
            } else { f64::NAN };
            println!("ttdbreplace: {key:#018x} {kind:?} {}x{} mips {mips} (tail from {first}) readback exact {exact_all}; level0 mean abs error {mean:.2}", texture.width, texture.height);
            if !exact_all || mean > 40.0 { std::process::exit(1); }
        }
        // Encode raw RGBA8 pixels to block data (BC1/BC3/BC4/BC5/RGBA8/BC7) for a texture write.
        Some("bcencode") if args.len() == 6 => {
            let raw = std::fs::read(&args[1]).expect("raw RGBA8 input");
            let width: u32 = args[2].parse().expect("width");
            let height: u32 = args[3].parse().expect("height");
            let kind = match args[4].to_ascii_lowercase().as_str() {
                "bc1" => rage_formats::block::Kind::Bc1,
                "bc3" => rage_formats::block::Kind::Bc3,
                "bc4" => rage_formats::block::Kind::Bc4,
                "bc5" => rage_formats::block::Kind::Bc5,
                "bc7" => rage_formats::block::Kind::Bc7,
                "rgba8" => rage_formats::block::Kind::Rgba8,
                other => { eprintln!("rage-formats: unknown kind {other}"); std::process::exit(1); }
            };
            let Some(out) = rage_formats::block::encode(kind, width, height, &raw) else {
                eprintln!("rage-formats: cannot encode {kind:?} ({width}x{height})");
                std::process::exit(1);
            };
            std::fs::write(&args[5], &out).expect("encoded output");
            println!("bcencode: {width}x{height} {kind:?} -> {} ({} bytes)", args[5], out.len());
        }
        // The write side: patch one byte of a texture's level 0 and prove it by reading it back.
        // It exercises the whole store path — chain, page, chunk inflate/re-inflate into the same
        // stored room — with the smallest possible change.
        Some("ttpdpatch") if args.len() == 5 => {
            let key = u64::from_str_radix(args[2].trim_start_matches("0x"), 16).expect("key");
            let at: usize = args[3].parse().expect("byte offset");
            let value = u8::from_str_radix(args[4].trim_start_matches("0x"), 16).expect("byte");
            let mut store = rage_formats::ttdb::Store::open(std::path::Path::new(&args[1]))
                .unwrap_or_else(|e| { eprintln!("rage-formats: {e}"); std::process::exit(1) });
            let Some(texture) = store.texture(key) else {
                eprintln!("rage-formats: no texture {key:#018x} in that store");
                std::process::exit(1);
            };
            let Some(block_bytes) = rage_formats::ttdb::block_bytes(texture.dxgi_format) else {
                eprintln!("rage-formats: format {} is not one this reader knows", texture.dxgi_format);
                std::process::exit(1);
            };
            let block = if texture.tile_mode == 0 { 0x10000usize } else { 0x1000 };
            let chain = rage_formats::swizzle::levels_blocked(texture.width, texture.height, texture.mips, block_bytes, block);
            let Some(last) = chain.last() else { std::process::exit(1) };
            let level_bytes = last.blocks_x as usize * last.blocks_y as usize * block_bytes as usize;
            let total = last.offset + level_bytes;
            let base = texture.page * 0x1000;
            if at >= level_bytes {
                eprintln!("rage-formats: offset {at} is past level 0 ({level_bytes} bytes)");
                std::process::exit(1);
            }
            let mut bytes = store.read_virtual(base, total).unwrap_or_else(|e| { eprintln!("rage-formats: {e}"); std::process::exit(1) });
            let before = bytes[last.offset + at];
            bytes[last.offset + at] = value;
            // Write level by level, each inside the chunks that hold it: the chain crosses chunk
            // boundaries and the gaps between chunks belong to no chunk, so one flat range over the
            // whole texture reports holes it can never fill.
            let spans = rage_formats::ttdb::level_spans(&texture).unwrap_or_default();
            let mut written = 0usize;
            for (_, start, length) in spans {
                let from = (start - base) as usize;
                let to = from + length as usize;
                if from >= bytes.len() {
                    continue;
                }
                let to = to.min(bytes.len());
                match store.write_virtual(start, &bytes[from..to]) {
                    Ok(count) => written += count,
                    Err(error) => {
                        eprintln!("rage-formats: level at 0x{start:x}: {error}");
                        std::process::exit(1);
                    }
                }
            }
            let after = store.read_virtual(base, total).unwrap_or_else(|e| { eprintln!("rage-formats: {e}"); std::process::exit(1) });
            println!(
                "ttpdpatch: {key:#018x} byte {at} {before:#04x} -> {:#04x} in {written} chunk(s); read back {:#04x}",
                value, after[last.offset + at]
            );
            if after[last.offset + at] != value {
                std::process::exit(1);
            }
        }
        Some("ttdb") if args.len() == 4 => {
            let hash = u64::from_str_radix(args[2].trim_start_matches("0x"), 16).expect("hash");
            // A key can sit in any store of the set: a hoodie's four slots are spread over four
            // different `.ttpf` files. Give a directory and the store is found.
            let path = std::path::Path::new(&args[1]);
            let mut paths: Vec<std::path::PathBuf> = if path.is_dir() {
                let mut found: Vec<std::path::PathBuf> = std::fs::read_dir(path)
                    .expect("that directory")
                    .filter_map(|e| e.ok().map(|e| e.path()))
                    .filter(|p| p.extension().is_some_and(|e| e == "ttpf"))
                    .collect();
                found.sort();
                found
            } else {
                vec![path.to_path_buf()]
            };
            let mut opened = None;
            for candidate in paths.drain(..) {
                let Ok(mut store) = rage_formats::ttdb::Store::open(&candidate) else {
                    continue;
                };
                if let Some(texture) = store.texture(hash) {
                    opened = Some((store, texture, candidate));
                    break;
                }
            }
            let Some((mut store, texture, from)) = opened else {
                eprintln!("rage-formats: none of those stores holds {hash:#018x}");
                std::process::exit(1);
            };
            let block_bytes = match texture.dxgi_format {
                70..=72 | 79..=81 => 8u32,
                _ => 16,
            };
            // The store pads levels to its swizzle block: 64 KiB for `SW_64KB_D` (tile mode 0),
            // 4 KiB for the `SW_4KB_S` modes.
            let block = if texture.tile_mode == 0 { 0x10000usize } else { 0x1000 };
            let chain = rage_formats::swizzle::levels_blocked(
                texture.width,
                texture.height,
                texture.mips,
                block_bytes,
                block,
            );
            let level = *chain.last().expect("a level");
            let level_bytes = level.blocks_x as usize * level.blocks_y as usize * block_bytes as usize;
            let total = (level.offset + level_bytes) as u64;
            // The descriptor's virtual start is in 4 KiB pages, counted from the file's first page.
            let base = texture.page * 0x1000;
            let bytes = store
                .read_virtual(base, total as usize)
                .unwrap_or_else(|e| { eprintln!("rage-formats: {e}"); std::process::exit(1) });
            let tiled = bytes.get(level.offset..level.offset + level_bytes).unwrap_or(&[]);
            let linear = if texture.tile_mode == 0 {
                rage_formats::swizzle::untiled_64k(tiled, level.blocks_x, level.blocks_y, block_bytes)
            } else {
                rage_formats::swizzle::untiled(tiled, level.blocks_x, level.blocks_y, block_bytes)
            };
            let kind = rage_formats::block::Kind::of_format(texture.dxgi_format as u8);
            let image = rage_formats::block::decode(kind, &linear, texture.width, texture.height);
            let mut out = Vec::with_capacity(8 + image.rgba.len());
            out.extend_from_slice(&image.width.to_le_bytes());
            out.extend_from_slice(&image.height.to_le_bytes());
            out.extend_from_slice(&image.rgba);
            std::fs::write(&args[3], &out).expect("the raw image");
            println!(
                "ttdb: {hash:#018x} {}x{} format {} kind {kind:?} mips {} tile {} page {} {}{}",
                texture.width,
                texture.height,
                texture.dxgi_format,
                texture.mips,
                texture.tile_mode,
                texture.page,
                from.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(),
                format!(" -> {}", args[3])
            );
        }
        // Every geometry of a drawable (or of every drawable in a dictionary) as one OBJ, built
        // from the pointers the structures themselves carry — no offsets typed by hand.
        Some("scene") if args.len() >= 5 => {
            let system = std::fs::read(&args[1]).expect("system segment");
            let graphics = std::fs::read(&args[2]).expect("graphics segment");
            let at = usize::from_str_radix(args[3].trim_start_matches("0x"), 16).expect("offset");
            let resource = Resource { system: &system, graphics: &graphics };
            let walk = rage_formats::scene::walk(&resource, Pointer { segment: Segment::System, offset: at });
            for pointer in &walk.drawables {
                println!("  drawable at {:#x}", pointer);
            }
            for reason in &walk.skipped {
                println!("  skipped {reason}");
            }
            let mut vertices = String::new();
            let mut faces = String::new();
            let mut parts: Vec<String> = Vec::new();
            let mut total = (0usize, 0usize);
            if let Ok(path) = std::env::var("RAGE_SCENE_PALETTE") {
                if let Ok(mut f) = std::fs::File::create(path) {
                    use std::io::Write;
                    for part in &walk.parts {
                        for hash in &part.palette {
                            let _ = writeln!(f, "{hash:08x}");
                        }
                    }
                }
            }
            for part in &walk.parts {
                let mesh = &part.mesh;
                let mut part_vertices = String::new();
                let mut part_faces = String::new();
                for p in &mesh.positions {
                    part_vertices.push_str(&format!("v {} {} {}\n", p[0], p[1], p[2]));
                }
                for uv in &mesh.uvs {
                    part_vertices.push_str(&format!("vt {} {}\n", uv[0], uv[1]));
                }
                for n in &mesh.normals {
                    part_vertices.push_str(&format!("vn {} {} {}\n", n[0], n[1], n[2]));
                }
                let textured = !mesh.uvs.is_empty();
                let shaded = !mesh.normals.is_empty();
                let vertex_line = |t: &[u32], offset: usize| -> String {
                    let (a, b, c) = (t[0] as usize + 1 + offset, t[1] as usize + 1 + offset, t[2] as usize + 1 + offset);
                    match (textured, shaded) {
                        (true, true) => format!("f {a}/{a}/{a} {b}/{b}/{b} {c}/{c}/{c}\n"),
                        (true, false) => format!("f {a}/{a} {b}/{b} {c}/{c}\n"),
                        (false, true) => format!("f {a}//{a} {b}//{b} {c}//{c}\n"),
                        (false, false) => format!("f {a} {b} {c}\n"),
                    }
                };
                for t in &mesh.triangles {
                    part_faces.push_str(&vertex_line(t, 0));
                    faces.push_str(&vertex_line(t, total.0));
                }
                println!(
                    "  {}: {} vertices, {} triangles, palette {} (local {}), shader {}, albedo {}, normal {}, {} textures {:?}, box {:?}..{:?}, {} dropped",
                    part.name,
                    mesh.positions.len(),
                    mesh.triangles.len(),
                    part.palette.len(),
                    part.local_bones.len(),
                    part.shader.map_or("none".to_string(), |name| format!("{name:#010x}")),
                    part.albedo.map_or("none".to_string(), |key| format!("{key:016x}")),
                    part.normal.map_or("none".to_string(), |key| format!("{key:016x}")),
                    part.textures.len(),
                    part.textures.iter().map(|key| format!("{key:016x}")).collect::<Vec<_>>(),
                    part.bounds.0,
                    part.bounds.1,
                    mesh.dropped
                );
                total.0 += mesh.positions.len();
                total.1 += mesh.triangles.len();
                vertices.push_str(&part_vertices);
                parts.push(format!("g {}\n{part_vertices}{part_faces}", part.name));
            }
            if total.0 == 0 {
                eprintln!("rage-formats: nothing in there built a mesh");
                std::process::exit(1);
            }
            // Vertices first, then the faces that index them: one file, both segments.
            let mut obj = String::new();
            for part in &walk.parts {
                obj.push_str(&format!("g {}\n", part.name));
            }
            obj.push_str(&vertices);
            obj.push_str(&faces);
            std::fs::write(&args[4], &obj).expect("the obj file");
            println!("scene: {} vertices, {} triangles -> {}", total.0, total.1, args[4]);
            if args.get(5).map(String::as_str) == Some("each") {
                let stem = args[4].trim_end_matches(".obj");
                for (index, part) in parts.iter().enumerate() {
                    let path = format!("{stem}-{index}.obj");
                    if std::fs::write(&path, part).is_ok() {
                        println!("  part {index} -> {path}");
                    }
                }
            }
        }
        // One machine-readable line per texture slot, so a corpus run can say which slot each
        // shader uses for its base colour instead of a guess per picture.
        Some("slots") if args.len() >= 5 => {
            let system = std::fs::read(&args[1]).expect("system segment");
            let graphics = std::fs::read(&args[2]).expect("graphics segment");
            let at = usize::from_str_radix(args[3].trim_start_matches("0x"), 16).expect("offset");
            let resource = Resource { system: &system, graphics: &graphics };
            let names: std::collections::HashMap<u32, String> = args
                .get(4)
                .filter(|path| path.as_str() != "-")
                .map(|path| {
                    std::fs::read_to_string(path)
                        .unwrap_or_default()
                        .lines()
                        .filter_map(|line| {
                            let mut parts = line.split('\t');
                            let hash = u32::from_str_radix(parts.next()?.trim_start_matches("0x"), 16).ok()?;
                            Some((hash, parts.next()?.to_string()))
                        })
                        .collect()
                })
                .unwrap_or_default();
            // A store directory turns each key into a size and a format, which is what tells a
            // palette from a picture.
            let mut stores = args.get(5).map(|dirs| {
                let paths: Vec<std::path::PathBuf> = dirs
                    .split(',')
                    .map(|dir| std::path::PathBuf::from(dir.trim()))
                    .filter(|path| !path.as_os_str().is_empty())
                    .collect();
                rage_formats::ttdb::Stores::open_dirs(&paths)
            });
            let walk = rage_formats::scene::walk(&resource, Pointer { segment: Segment::System, offset: at });
            for part in &walk.parts {
                let shader = part.shader.map_or("none".to_string(), |name| {
                    names.get(&name).cloned().unwrap_or_else(|| format!("{name:08x}"))
                });
                for slot in &part.slots {
                    let name = names.get(&slot.name).cloned().unwrap_or_else(|| format!("{:08x}", slot.name));
                    let (size, format) = match (stores.as_mut(), slot.key) {
                        (Some(stores), key) if key != 0 => match stores.texture(key) {
                            Some((_, texture)) => (
                                format!("{}x{}", texture.width, texture.height),
                                texture.dxgi_format.to_string(),
                            ),
                            None => ("-".to_string(), "-".to_string()),
                        },
                        _ => ("-".to_string(), "-".to_string()),
                    };
                    println!(
                        "{shader}\t{}\t{name}\t{:#018x}\t{size}\t{format}\t{}v\t{}t",
                        slot.index,
                        slot.key,
                        part.mesh.positions.len(),
                        part.mesh.triangles.len()
                    );
                }
            }
        }
        // A skinned model's local bone palette: the hashes a vertex's blend index indexes into.
        Some("palette") if args.len() == 4 => {
            let system = std::fs::read(&args[1]).expect("system segment");
            let graphics = std::fs::read(&args[2]).expect("graphics segment");
            let at = usize::from_str_radix(args[3].trim_start_matches("0x"), 16).expect("offset");
            let resource = Resource { system: &system, graphics: &graphics };
            let walk = rage_formats::scene::walk(&resource, Pointer { segment: Segment::System, offset: 0 });
            let mut printed = false;
            for pointer in &walk.drawables {
                let Ok(drawable) = rage_formats::drawable::drawable(&resource, Pointer { segment: Segment::System, offset: *pointer }) else {
                    continue;
                };
                for model in drawable.lods.iter().flatten() {
                    if model.bone_hashes.is_empty() {
                        continue;
                    }
                    println!("# drawable {pointer:#x}: {} bones, skinned {}", model.bone_hashes.len(), model.skinned);
                    for hash in &model.bone_hashes {
                        println!("{hash:#010x}");
                    }
                    printed = true;
                }
            }
            if !printed {
                eprintln!("rage-formats: no model in there carries a bone palette");
                std::process::exit(1);
            }
        }
        // Every bone of a skeleton, one hash per line, for joining against a model's palette.
        Some("bones") if args.len() >= 3 => {
            let system = std::fs::read(&args[1]).expect("system segment");
            // `scan` finds the header; a number names it.
            let at = if args[2] == "scan" {
                match rage_formats::skeleton::find(&system) {
                    Some(at) => at,
                    None => {
                        eprintln!("rage-formats: no skeleton header in those {} bytes", system.len());
                        std::process::exit(1);
                    }
                }
            } else {
                usize::from_str_radix(args[2].trim_start_matches("0x"), 16).expect("offset")
            };
            println!("# skeleton at {at:#x}");
            let resource = Resource { system: &system, graphics: &[] };
            match rage_formats::skeleton::skeleton_at(&resource, Pointer { segment: Segment::System, offset: at }) {
                Some(skeleton) => {
                    for bone in &skeleton.bones {
                        println!("{:#010x}\t{}", bone.name_hash, bone.parent.map_or(String::from("-"), |p| p.to_string()));
                    }
                }
                None => {
                    eprintln!("rage-formats: no skeleton at {at:#x}");
                    std::process::exit(1);
                }
            }
        }
        // Every skeleton in an archive, joined against a model's palette: the palette is the probe
        // and the skeleton is the answer. Streams are inflated one at a time; a header whose record
        // table spills into the next stream is checked by appending it, because fragments keep their
        // system segment in more than one stream.
        // What a resource is made of, and what it will cost: meshes, vertices, triangles, and the
        // shaders with the geometry and texture slots behind them. This is the inventory an editor
        // starts from — you cannot edit what you cannot see, and "cost" here is geometry and texture
        // work, not a frame time.
        Some("inventory") if args.len() >= 4 => {
            let system = std::fs::read(&args[1]).expect("system segment");
            let graphics = std::fs::read(&args[2]).expect("graphics segment");
            let at = usize::from_str_radix(args[3].trim_start_matches("0x"), 16).expect("offset");
            let resource = Resource { system: &system, graphics: &graphics };
            let walk = rage_formats::scene::walk(&resource, Pointer { segment: Segment::System, offset: at });
            let mut by_shader: std::collections::BTreeMap<String, (usize, usize, usize, usize)> = std::collections::BTreeMap::new();
            let (mut vertices, mut triangles, mut parts, mut slots_total) = (0usize, 0usize, 0usize, 0usize);
            for part in &walk.parts {
                let shader = part.shader.map_or("none".to_string(), |name| format!("{name:#010x}"));
                let entry = by_shader.entry(shader).or_default();
                entry.0 += 1;
                entry.1 += part.mesh.positions.len();
                entry.2 += part.mesh.triangles.len();
                entry.3 += part.slots.iter().filter(|slot| slot.key != 0).count();
                vertices += part.mesh.positions.len();
                triangles += part.mesh.triangles.len();
                parts += 1;
                slots_total += part.slots.iter().filter(|slot| slot.key != 0).count();
            }
            println!("{parts} meshes, {vertices} vertices, {triangles} triangles, {slots_total} bound texture slots");
            println!();
            println!("{:>5} {:>9} {:>9} {:>7}  shader", "meshes", "vertices", "triangles", "textures");
            for (shader, (meshes, verts, tris, slots)) in &by_shader {
                println!("{meshes:>5} {verts:>9} {tris:>9} {slots:>7}  {shader}");
            }
            // What an edit would touch: the parameters of each distinct shader, with their kinds.
            let group = Pointer::decode(resource.u64_at(Pointer { segment: Segment::System, offset: at }, 0x10).unwrap_or(0))
                .and_then(|group| rage_formats::material::materials_at(&resource, group));
            if let Some(materials) = group {
                println!();
                for shader in &materials.shaders {
                    println!(
                        "shader {:#010x}: bucket {}, {} parameters, {} slots, {} textures bound",
                        shader.name,
                        shader.render_bucket,
                        shader.parameters.len(),
                        shader.textures.len(),
                        shader.textures.iter().filter(|&&key| key != 0).count()
                    );
                }
            }
        }
        Some("materials") if args.len() >= 4 => {
            let system = std::fs::read(&args[1]).expect("system segment");
            let graphics = std::fs::read(&args[2]).expect("graphics segment");
            let at = usize::from_str_radix(args[3].trim_start_matches("0x"), 16).expect("offset");
            let names: std::collections::HashMap<u32, String> = args
                .get(4)
                .map(|path| {
                    std::fs::read_to_string(path)
                        .unwrap_or_default()
                        .lines()
                        .filter_map(|line| {
                            let mut parts = line.split('\t');
                            let hash = u32::from_str_radix(parts.next()?.trim_start_matches("0x"), 16).ok()?;
                            Some((hash, parts.next()?.to_string()))
                        })
                        .collect()
                })
                .unwrap_or_default();
            let name_of = |hash: u32| {
                names
                    .get(&hash)
                    .cloned()
                    .unwrap_or_else(|| format!("{hash:#010x}"))
            };
            let resource = Resource { system: &system, graphics: &graphics };
            let Some(group) = Pointer::decode(resource.u64_at(Pointer { segment: Segment::System, offset: at }, 0x10).unwrap_or(0)) else {
                eprintln!("rage-formats: that drawable has no shader group");
                std::process::exit(1);
            };
            match rage_formats::material::materials_at(&resource, group) {
                Some(materials) => {
                    for shader in &materials.shaders {
                        println!(
                            "shader {} bucket {}: {} parameters, {} textures, embedded dictionary {}",
                            name_of(shader.name),
                            shader.render_bucket,
                            shader.parameters.len(),
                            shader.textures.len(),
                            shader
                                .texture_dictionary
                                .map_or("none".to_string(), |t| format!("{:#x}", t.offset))
                        );
                        for parameter in &shader.parameters {
                            let what = match parameter.kind {
                                rage_formats::material::Kind::Texture(index) => {
                                    let bound = shader.textures.get(index).copied().unwrap_or(0);
                                    format!("texture {index} -> {bound:#x}")
                                }
                                rage_formats::material::Kind::Constant { buffer, offset, length } => {
                                    format!("constant buffer {buffer} at {offset:#x} for {length} bytes")
                                }
                                rage_formats::material::Kind::Other(kind) => format!("kind {kind}"),
                            };
                            println!("    {:32} {what}", name_of(parameter.name));
                        }
                    }
                }
                None => {
                    eprintln!("rage-formats: no shader group at {:#x}", group.offset);
                    std::process::exit(1);
                }
            }
        }
        Some("skeleton") if args.len() == 3 => {
            let system = std::fs::read(&args[1]).expect("system segment");
            let at = usize::from_str_radix(args[2].trim_start_matches("0x"), 16).expect("offset");
            let resource = Resource { system: &system, graphics: &[] };
            let pointer = Pointer { segment: Segment::System, offset: at };
            match rage_formats::skeleton::skeleton_at(&resource, pointer) {
                Some(skeleton) => {
                    let roots = skeleton.bones.iter().filter(|b| b.parent.is_none()).count();
                    println!(
                        "skeleton at {at:#x}: {} bones, {roots} roots, bind error {:.2e} m",
                        skeleton.bones.len(),
                        skeleton.binds()
                    );
                    for bone in skeleton.bones.iter().take(6) {
                        println!(
                            "  {} hash {:#010x} parent {:?} translation {:?}",
                            bone.index, bone.name_hash, bone.parent, bone.translation
                        );
                    }
                }
                None => {
                    eprintln!("rage-formats: no skeleton at {at:#x}");
                    std::process::exit(1);
                }
            }
        }
        Some("texbc") if args.len() >= 8 => {
            let graphics = std::fs::read(&args[1]).expect("graphics segment");
            let at = usize::from_str_radix(args[2].trim_start_matches("0x"), 16).expect("offset");
            let width: u32 = args[3].parse().expect("width");
            let height: u32 = args[4].parse().expect("height");
            let block_bytes: u32 = args[5].parse().expect("block bytes");
            let format: u8 = if args[6].starts_with("0x") {
                u8::from_str_radix(args[6].trim_start_matches("0x"), 16).expect("format")
            } else {
                args[6].parse().expect("format")
            };
            let mips: u32 = args.get(8).and_then(|v| v.parse().ok()).unwrap_or(1);
            let chain = rage_formats::swizzle::levels(width, height, mips, block_bytes);
            let level = *chain.last().expect("a level");
            let blocks_x = level.blocks_x;
            let blocks_y = level.blocks_y;
            let bytes = blocks_x as usize * blocks_y as usize * block_bytes as usize;
            let start = at + level.offset;
            let tiled = graphics.get(start..start + bytes).expect("texture data");
            let linear = rage_formats::swizzle::untiled(tiled, blocks_x, blocks_y, block_bytes);
            let kind = rage_formats::block::Kind::of_format(format);
            let image = rage_formats::block::decode(kind, &linear, width, height);
            let mut out = Vec::with_capacity(8 + image.rgba.len());
            out.extend_from_slice(&image.width.to_le_bytes());
            out.extend_from_slice(&image.height.to_le_bytes());
            out.extend_from_slice(&image.rgba);
            std::fs::write(&args[7], &out).expect("the raw image");
            println!(
                "texbc: {width}x{height} format {format} kind {kind:?} blocks {blocks_x}x{blocks_y} -> {}",
                args[7]
            );
        }
        Some("mesh") if args.len() == 7 => {
            let graphics = std::fs::read(&args[1]).expect("graphics segment");
            let parse = |v: &str| usize::from_str_radix(v.trim_start_matches("0x"), 16).expect("offset");
            let (blob_at, meshlets_at, meshlets_len) = (parse(&args[2]), parse(&args[3]), parse(&args[4]));
            let floats: Vec<f32> = args[5].split(',').map(|v| v.trim().parse().expect("a float")).collect();
            let bbox = (
                [floats[0], floats[1], floats[2]],
                [floats[3], floats[4], floats[5]],
            );
            let blob = graphics.get(blob_at..).expect("blob inside the graphics segment");
            let meshlets = graphics
                .get(meshlets_at..meshlets_at + meshlets_len)
                .expect("meshlet buffer inside the graphics segment");
            match rage_formats::mesh::build(blob, meshlets, bbox) {
                Some(mesh) => {
                    let mut obj = String::new();
                    for p in &mesh.positions {
                        obj.push_str(&format!("v {} {} {}\n", p[0], p[1], p[2]));
                    }
                    for uv in &mesh.uvs {
                        obj.push_str(&format!("vt {} {}\n", uv[0], uv[1]));
                    }
                    for n in &mesh.normals {
                        obj.push_str(&format!("vn {} {} {}\n", n[0], n[1], n[2]));
                    }
                    let textured = !mesh.uvs.is_empty();
                    let shaded = !mesh.normals.is_empty();
                    for t in &mesh.triangles {
                        let (a, b, c) = (t[0] + 1, t[1] + 1, t[2] + 1);
                        obj.push_str(&match (textured, shaded) {
                            (true, true) => format!("f {a}/{a}/{a} {b}/{b}/{b} {c}/{c}/{c}\n"),
                            (true, false) => format!("f {a}/{a} {b}/{b} {c}/{c}\n"),
                            (false, true) => format!("f {a}//{a} {b}//{b} {c}//{c}\n"),
                            (false, false) => format!("f {a} {b} {c}\n"),
                        });
                    }
                    std::fs::write(&args[6], obj).expect("the obj file");
                    println!(
                        "mesh: {} vertices, {} triangles, {} uvs, {} normals, {} joints, {} weights -> {} ({} dropped)",
                        mesh.positions.len(),
                        mesh.triangles.len(),
                        mesh.uvs.len(),
                        mesh.normals.len(),
                        mesh.joints.len(),
                        mesh.weights.len(),
                        args[6],
                        mesh.dropped
                    );
                }
                None => {
                    eprintln!("rage-formats: that blob and meshlet buffer make no mesh");
                    std::process::exit(1);
                }
            }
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
