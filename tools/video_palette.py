# /// script
# requires-python = ">=3.11"
# dependencies = ["pillow>=10.1", "yt-dlp[default]>=2026.3.17", "numpy>=2"]
# ///
"""Sample a video, write timestamped PNGs, and print its per-frame color palettes.

From the repo root, with FFmpeg on PATH (Node or Deno for YouTube):
    uv run --script tools/video_palette.py --timeline 'https://www.youtube.com/watch?v=SgmACRru3oE'
    python3 tools/video_palette.py clip.mp4 --out cache/my-palettes
"""

import argparse
import csv
import math
import shutil
import subprocess
import sys
import tempfile
from importlib.util import find_spec
from pathlib import Path
from urllib.parse import urlsplit

from PIL import Image, ImageDraw, ImageFont, ImageOps


def fetch(source):
    if urlsplit(source).scheme not in {"https", "http"}:
        path = Path(source).resolve()
        if not path.is_file():
            raise ValueError(f"Video file does not exist: {path}")
        return path
    downloader = [sys.executable, "-m", "yt_dlp"] if find_spec("yt_dlp") else ["yt-dlp"]
    command = downloader + [
        "--ignore-config", "--no-cache-dir", "--no-playlist", "--no-progress",
        "-f", "bv[height<=720]/b[height<=720]/bv/b",
        "-o", "cache/video-sources/%(extractor_key)s-%(id)s.%(ext)s",
        "--print", "after_move:filepath",
    ]
    if shutil.which("node"):
        command.extend(["--js-runtimes", "node"])
    result = subprocess.check_output(command + ["--", source], text=True)
    paths = result.splitlines()
    if len(paths) != 1 or not Path(paths[0]).is_file():
        raise ValueError("Expected one downloaded video")
    return Path(paths[0])


def palette(image):
    sample = image.convert("RGB")
    sample.thumbnail((256, 256), Image.Resampling.BOX)
    indexed = sample.quantize(colors=5, method=Image.Quantize.MEDIANCUT)
    rgb = indexed.getpalette()
    counts = {}
    for count, index in indexed.getcolors():
        color = "#" + bytes(rgb[3 * index:3 * index + 3]).hex().upper()
        counts[color] = counts.get(color, 0) + count
    total = sample.width * sample.height
    return [(color, count / total) for color, count in
            sorted(counts.items(), key=lambda pair: (-pair[1], pair[0]))]


def timestamp(ms):
    minutes, remainder = divmod(ms, 60_000)
    return f"{minutes:02d}:{remainder // 1000:02d}.{remainder % 1000:03d}"


def write_sheet(folder, source_name, rows, page):
    width, height, columns = 360, 276, 3
    nrows = (len(rows) + columns - 1) // columns
    sheet = Image.new("RGB", (columns * width + 16, 60 + nrows * height), "white")
    draw = ImageDraw.Draw(sheet)
    title = ImageFont.load_default(size=22)
    label = ImageFont.load_default(size=16)
    small = ImageFont.load_default(size=13)
    draw.text((16, 14), f"{source_name}   /   {page:02d}", fill="black", font=title)
    for i, (path, ms, colors) in enumerate(rows):
        x = 16 + (i % columns) * width
        y = 60 + (i // columns) * height
        w, h = width - 16, 184
        with Image.open(path) as frame:
            thumb = ImageOps.contain(frame, (w, h), Image.Resampling.LANCZOS)
            sheet.paste(thumb, (x + (w - thumb.width) // 2, y + (h - thumb.height) // 2))
        draw.text((x, y + h + 2), timestamp(ms), fill="black", font=label)
        for j, (color, share) in enumerate(colors):
            left = x + j * w // len(colors)
            right = x + (j + 1) * w // len(colors)
            draw.rectangle((left, y + h + 25, right - 2, y + h + 39), fill=color, outline="#AAAAAA")
            draw.text((left, y + h + 42), color, fill="black", font=small)
            draw.text((left, y + h + 60), f"{share:.1%}", fill="#444444", font=small)
    sheet.save(folder / f"sheet-{page:03d}.png")


def analyze(video, folder, interval):
    frames = folder / "frames"
    frames.mkdir()
    # First decoded frame in each occupied time bucket, measured from video start.
    select = f"isnan(prev_selected_t)+gt(floor(t/{interval}),floor(prev_selected_t/{interval}))"
    subprocess.run([
        "ffmpeg", "-nostdin", "-hide_banner", "-loglevel", "error", "-xerror",
        "-i", str(video.resolve()), "-map", "0:V:0", "-vf", f"setpts=PTS-STARTPTS,select='{select}'",
        "-fps_mode", "vfr", "-enc_time_base", "1:1000", "-frame_pts", "1",
        "-pix_fmt", "rgb24", str(frames / "%012d.png"),
    ], check=True)
    files = sorted(frames.glob("*.png"))
    if not files:
        raise ValueError("FFmpeg produced no frames")
    with (folder / "palette.tsv").open("w", newline="", encoding="utf-8") as table:
        writer = csv.writer(table, delimiter="\t", lineterminator="\n")
        writer.writerow(["timestamp_ms", "frame", "rank", "hex", "pixel_fraction"])
        for start in range(0, len(files), 12):
            page = []
            for frame in files[start:start + 12]:
                ms = int(frame.stem)
                with Image.open(frame) as image:
                    colors = palette(image)
                for rank, (color, share) in enumerate(colors, 1):
                    writer.writerow([ms, frame.relative_to(folder), rank, color, f"{share:.8f}"])
                print(timestamp(ms), "  ".join(f"{c} {s:.1%}" for c, s in colors), sep="\t")
                page.append((frame, ms, colors))
            write_sheet(folder, video.stem, page, start // 12 + 1)
    return len(files)


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("source", help="video URL or local path")
    parser.add_argument("--interval", type=float, default=2, help="seconds between samples (default 2)")
    parser.add_argument("--timeline", action="store_true", help="also chart shadow, midtone, highlight and accent colors (requires NumPy)")
    parser.add_argument("--out", type=Path, help="new report directory (default cache/video-palettes/<source>)")
    args = parser.parse_args()
    if not math.isfinite(args.interval) or args.interval < 0.001:
        parser.error("--interval must be finite and at least 0.001 seconds")
    try:
        video = fetch(args.source)
        out = args.out or Path("cache/video-palettes") / video.stem
        if out.exists():
            raise ValueError(f"Report already exists at {out}. Use --out for another run.")
        out.parent.mkdir(parents=True, exist_ok=True)
        with tempfile.TemporaryDirectory(dir=out.parent) as tmp:
            stage = Path(tmp) / "report"
            stage.mkdir()
            count = analyze(video, stage, args.interval)
            if args.timeline:
                from color_timeline import build_timeline
                build_timeline(stage, video.stem)
            stage.rename(out)
        print(f"{count} frames in {out}", file=sys.stderr)
    except (OSError, ValueError, subprocess.CalledProcessError) as exc:
        parser.exit(1, f"{parser.prog}: {exc}\n")


if __name__ == "__main__":
    main()
