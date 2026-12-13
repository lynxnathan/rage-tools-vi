//! `rage patchstream <archive> <ranges.tsv> <start-hex> <payload-file>`: replace one stored stream.
//!
//! The primitive the loop needs for archives (the `.ttpf` stores have their own writer). A stream is
//! an offset range holding a zlib stream; a new payload is compressed at maximum and written into the
//! same room, and re-inflating proves it. If it does not fit, nothing is written — a mod that silently
//! cannot load is worse than one that fails here.

/// Replaces the stream at `start` with `payload`, and says whether it took.
pub fn patch(archive: &std::path::Path, ranges: &str, start: u64, payload: &[u8]) -> std::io::Result<()> {
    let mut stored = Vec::new();
    for (index, line) in ranges.lines().enumerate() {
        if index == 0 || !line.starts_with("zlib\t") {
            continue;
        }
        let fields: Vec<&str> = line.split('\t').collect();
        let parse = |value: &&str| u64::from_str_radix(value.trim_start_matches("0x"), 16);
        if let (Some(from), Some(to)) = (fields.get(1), fields.get(2)) {
            if let (Ok(from), Ok(to)) = (parse(from), parse(to)) {
                stored.push((from, to));
            }
        }
    }
    let Some(&(from, to)) = stored.iter().find(|(from, _)| *from == start) else {
        return Err(std::io::Error::other(format!("{start:#x} is not a stored stream")));
    };
    let room = (to - from) as usize;
    let mut compressor = libdeflater::Compressor::new(libdeflater::CompressionLvl::new(12).unwrap_or_default());
    let mut encoded = vec![0u8; compressor.zlib_compress_bound(payload.len())];
    let length = compressor
        .zlib_compress(payload, &mut encoded)
        .map_err(|e| std::io::Error::other(format!("{e:?}")))?;
    encoded.truncate(length);
    if encoded.len() > room {
        return Err(std::io::Error::other(format!(
            "the payload packs to {} bytes into a {room}-byte stream",
            encoded.len()
        )));
    }
    let mut padded = encoded;
    padded.resize(room, 0);
    let mut handle = std::fs::OpenOptions::new().read(true).write(true).open(archive)?;
    {
        use std::io::{Seek, SeekFrom, Write};
        handle.seek(SeekFrom::Start(from))?;
        handle.write_all(&padded)?;
        handle.flush()?;
    }
    // Prove it by inflating what is now on disk.
    let check = rage_rpf::decode_stream_in(&mut handle, from, to).map_err(|e| std::io::Error::other(e.to_string()))?;
    if check != payload {
        return Err(std::io::Error::other("the stream does not read back as written".to_string()));
    }
    println!(
        "patchstream: {start:#x} replaced {} bytes with {} stored ({} payload), read back identical",
        room,
        length,
        payload.len()
    );
    Ok(())
}
