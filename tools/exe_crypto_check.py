#!/usr/bin/env python3
"""Independent recount of an `exe_crypto_fingerprint_scanner` census JSON.

The windowed scanner from PR #1 advances its reported base by `len(buf) - tail_len`
while the file pointer advances by `len(buf)`, so every offset after the first 4 MiB
window is short by 255 bytes per window, and the last 255 bytes of each window are
never searched. Counts and offsets of a windowed census are therefore re-derived here
from a single mmap scan over the whole file.

    python3 tools/exe_crypto_check.py --exe /path/game.exe \\
        --census cache/census/run/exe_crypto_census.json

The pattern set and the definition are taken from vladbondarenko97's
`thirdparty_findings/2026-11-23_game_exe_crypto_census/exe_crypto_fingerprint_scanner.py`
(PR #1), so a disagreement is a disagreement with that method, not with a new one.
"""

import argparse
import json
import mmap
import struct
from pathlib import Path

CONST = bytes.fromhex("5f08daabecbdd40258c3516807024c24fb9f756755ef4be458785bfed8aa6989")
SHA256_K = bytes.fromhex("67e6096a43d86a61020960d2d839d1117b9dbd0a56bc64d01093bcdd")
CHACHA_RAW = struct.pack("<4I", 0x61707865, 0x3320646E, 0x79622D32, 0x6B206574)
CHACHA_ASCII = b"expand 32-byte t"
FOURCC = ["KB2", "RPF", "PSIN", "RDS5", "ETPF", "RBF0", "AES", "RC4"]
OPCODES = {
    "aesenc": b"\x66\x0f\x38\xdc",
    "aesenclast": b"\x66\x0f\x38\xdd",
    "aesdec": b"\x66\x0f\x38\xde",
    "aesdeclast": b"\x66\x0f\x38\xdf",
    "aesimc": b"\x66\x0f\x38\xdb",
    "aeskeygenassist": b"\x66\x0f\x3a\xdf",
}


def gfmul(a, b):
    result = 0
    while b:
        if b & 1:
            result ^= a
        b >>= 1
        a <<= 1
        if a & 0x100:
            a ^= 0x11B
    return result


def aes_sbox():
    """The standard AES forward S-box (left-rotation affine form), generated."""
    inverse = [0] * 256
    for x in range(1, 256):
        for y in range(1, 256):
            if gfmul(x, y) == 1:
                inverse[x] = y
                break

    def rotl(v, n):
        return ((v << n) | (v >> (8 - n))) & 0xFF

    return bytes(
        (lambda v: v ^ rotl(v, 1) ^ rotl(v, 2) ^ rotl(v, 3) ^ rotl(v, 4) ^ 0x63)(inverse[x])
        for x in range(256))


def invert(box):
    out = bytearray(256)
    for index, value in enumerate(box):
        out[value] = index
    return bytes(out)


def dword_swap(b):
    return b"".join(b[i:i + 4][::-1] for i in range(0, len(b), 4))


def qword_swap(b):
    return b"".join(b[i:i + 8][::-1] for i in range(0, len(b), 8))


def signatures():
    sbox = aes_sbox()
    inv = invert(sbox)
    assert sbox[0] == 0x63 and sbox[1] == 0x7C
    return {
        "CONST32_raw": CONST,
        "CONST32_rev": CONST[::-1],
        "CONST32_dwordswap": dword_swap(CONST),
        "CONST32_qwordswap": qword_swap(CONST),
        "CONST_lo16_raw": CONST[:16],
        "CONST_hi16_raw": CONST[16:],
        "aes_sbox_full": sbox,
        "aes_sbox_first64": sbox[:64],
        "aes_sbox_first32": sbox[:32],
        "aes_inv_sbox_full": inv,
        "aes_inv_sbox_first64": inv[:64],
        "sha256_K12": SHA256_K,
        "chacha_const_raw": CHACHA_RAW,
        "chacha_const_ascii": CHACHA_ASCII,
    }


def find_all(buf, pattern, cap=10000):
    hits = []
    start = 0
    while len(hits) < cap:
        index = buf.find(pattern, start)
        if index < 0:
            break
        hits.append(index)
        start = index + 1
    return hits


def sections_of(buf):
    pe_off = struct.unpack_from("<I", buf, 0x3C)[0]
    coff = buf[pe_off + 4:pe_off + 24]
    nsec, optsz = struct.unpack_from("<H", coff, 2)[0], struct.unpack_from("<H", coff, 16)[0]
    table = pe_off + 24 + optsz
    out = {}
    for index in range(nsec):
        entry = buf[table + index * 40: table + index * 40 + 40]
        name = entry[:8].rstrip(b"\x00").decode("latin1", "replace")
        vsz, va, rsz, roff = struct.unpack_from("<IIII", entry, 8)
        out[name] = (roff, rsz)
    return out


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--exe", type=Path, required=True)
    parser.add_argument("--census", type=Path, required=True)
    args = parser.parse_args()

    census = json.loads(args.census.read_text())
    with args.exe.open("rb") as handle:
        buf = mmap.mmap(handle.fileno(), 0, access=mmap.ACCESS_READ)
        print(f"file {len(buf):,} B; census claims {census['size']:,} B")
        sigs = signatures()

        print("\n-- signatures: claimed vs recount --")
        claimed = {**census["const_search"], **census["sig_hits"]}
        for name, pattern in sigs.items():
            true_hits = find_all(buf, pattern)
            entry = claimed.get(name, {})
            claim_offsets = [int(o, 16) for o in entry.get("first_offsets_hex", [])]
            status = "same" if len(true_hits) == entry.get("count_found") else "COUNT DIFFERS"
            print(f"  {name:<22} claimed={entry.get('count_found')!s:>4} true={len(true_hits):>4}  {status}")
            for offset in claim_offsets[:5]:
                where = "exact" if offset in true_hits else "WRONG OFFSET"
                print(f"      claimed 0x{offset:x} -> {where}")

        print("\n-- fourCC: claimed ascii/le vs recount --")
        for token in FOURCC:
            for label, pattern, key in (("ascii", token.encode(), "fourcc_ascii_counts_uncapped_offsets_capped"),
                                        ("le", token.encode()[::-1], "fourcc_le_store_counts_uncapped_offsets_capped")):
                true_hits = find_all(buf, pattern)
                print(f"  {token:<5} {label:<5} claimed={census[key][token]:>4} true={len(true_hits):>4}", end="")
                if len(true_hits) != census[key][token]:
                    print("  COUNT DIFFERS")
                else:
                    print()

        print("\n-- AES-NI opcodes in .text and .pdata --")
        secs = sections_of(buf)
        for section, tag in ((".text", "text"), (".pdata", "pdata")):
            if section not in secs:
                continue
            roff, rsz = secs[section]
            region = buf[roff:roff + rsz]
            for name, pattern in OPCODES.items():
                true_count = region.count(pattern)
                claim = next((v for k, v in census["aesni_histogram"][tag].items() if k.startswith(name)), 0)
                flag = "" if true_count == claim else "  COUNT DIFFERS"
                print(f"  {section:<7} {name:<16} claimed={claim:>4} true={true_count:>4}{flag}")

        print("\n-- .pdb --")
        for pattern in (b".pdb", b"p\x00d\x00b\x00"):
            hits = find_all(buf, pattern)
            print(f"  {pattern!r:<18} true hits={len(hits)} {[hex(h) for h in hits[:5]]}")
        claimed_pdb = [int(entry["off"], 16) for entry in census.get("pdb_candidates", [])]
        print(f"  census offsets: {[hex(o) for o in claimed_pdb[:5]]}")

        print("\n-- window-stepping check --")
        win, tail = census["method"]["window_bytes"], census["method"]["overlap_tail_bytes"]
        span = win - tail
        true_offsets = find_all(buf, sigs["aes_inv_sbox_full"])
        for offset in [int(o, 16) for o in census["sig_hits"].get("aes_inv_sbox_full", {}).get("first_offsets_hex", [])][:3]:
            window = offset // span
            candidate = window * win + (offset - window * span)
            print(f"  claimed 0x{offset:x} -> 0x{candidate:x} at window {window}"
                  f" (shift {candidate - offset} = {window} x {tail});"
                  f" true hit there: {candidate in true_offsets};"
                  f" true hit: {[hex(o) for o in true_offsets]}")
        buf.close()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
