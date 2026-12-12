# /// script
# requires-python = ">=3.11"
# dependencies = ["numpy>=2", "pillow>=10.1"]
# ///
"""Build a color timeline from an existing video_palette.py report.

    uv run --script tools/color_timeline.py cache/video-palettes/Youtube-SgmACRru3oE
"""

import argparse
import csv
import math
import tempfile
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFont, ImageOps


# Linear sRGB to Oklab, from https://bottosson.github.io/posts/oklab/
RGB_TO_LMS = np.array([
    [0.4122214708, 0.5363325363, 0.0514459929],
    [0.2119034982, 0.6806995451, 0.1073969566],
    [0.0883024619, 0.2817188376, 0.6299787005],
])
LMS_ROOT_TO_LAB = np.array([
    [0.2104542553, 0.7936177850, -0.0040720468],
    [1.9779984951, -2.4285922050, 0.4505937099],
    [0.0259040371, 0.7827717662, -0.8086757660],
])
CHANNEL = np.arange(256) / 255
LINEAR = np.where(CHANNEL <= 0.04045, CHANNEL / 12.92, ((CHANNEL + 0.055) / 1.055) ** 2.4)
BANDS = ("Shadows", "Midtones", "Highlights", "Accent")


def frame_bands(frame):
    """Pick observed thumbnail pixels near each group's median Oklab coordinates."""
    sample = frame.convert("RGB")
    sample.thumbnail((320, 320), Image.Resampling.BOX)
    rgb = np.asarray(sample).reshape(-1, 3)
    lab = np.cbrt(LINEAR[rgb] @ RGB_TO_LMS.T) @ LMS_ROOT_TO_LAB.T
    light = lab[:, 0]
    chroma = np.hypot(lab[:, 1], lab[:, 2])
    order = np.argsort(light, kind="stable")
    n = len(order)

    def representative(mask):
        group = lab[mask]
        center = np.median(group, axis=0)
        index = np.argmin(np.sum((group - center) ** 2, axis=1))
        return "#" + rgb[mask][index].tobytes().hex().upper()

    accent = ""
    eligible = np.flatnonzero(chroma >= 0.05)
    tail = math.ceil(0.02 * n)
    if len(eligible) >= math.ceil(0.005 * n):
        ranked = np.argsort(chroma[eligible], kind="stable")
        accent = representative(eligible[ranked[-tail:]])
    return (representative(order[:math.ceil(0.1 * n)]),
            representative(order[math.floor(0.4 * n):math.ceil(0.6 * n)]),
            representative(order[-tail:]), accent)


def clock(ms):
    minutes, seconds = divmod(ms // 1000, 60)
    milliseconds = ms % 1000
    return f"{minutes}:{seconds:02d}" + (f".{milliseconds:03d}" if milliseconds else "")


def draw_timeline(path, name, rows):
    width, left, right = 1440, 150, 1408
    canvas = Image.new("RGB", (width, 510), "#FAF9F6")
    draw = ImageDraw.Draw(canvas)
    ink = "#202323"
    title, label, small = [ImageFont.load_default(size=s) for s in (32, 19, 16)]
    draw.text((28, 16), "Color through time", fill=ink, font=title)
    draw.text((30, 64), f"{name}   /   {len(rows)} sampled frames", fill=ink, font=label)
    times = np.array([row[0] for row in rows])
    span = max(1, times[-1] - times[0])

    def position(t):
        return left + round((t - times[0]) / span * (right - left))

    # Each column represents the closest sample in time, including the endpoints.
    edges = [left, *(position(t) for t in (times[1:] + times[:-1]) / 2), right]
    for j, band in enumerate(BANDS):
        top = 112 + j * 40
        draw.text((30, top + 5), band, fill=ink, font=label)
        for x, end, (_, _, colors) in zip(edges, edges[1:], rows):
            if x < end:
                draw.rectangle((x, top, end - 1, top + 31), fill=colors[j] or "#E4E4E4")
    for target in np.linspace(times[0], times[-1], min(6, len(rows))):
        idx = np.abs(times - target).argmin()
        t = times[idx]
        x = position(t)
        draw.line((x, 268, x, 276), fill=ink)
        anchor = "ra" if t == times[-1] else "la" if t == times[0] else "ma"
        draw.text((x, 278), clock(t), fill=ink, font=small, anchor=anchor)
    draw.text((30, 313), "Frames", fill=ink, font=label)
    # Show reference frames inside the time span, keeping each thumbnail readable.
    count = min(5, len(rows))
    for i in range(count):
        target = times[0] + (i + 0.5) * span / count
        ms, frame, _ = rows[np.abs(times - target).argmin()]
        center = left + round((i + 0.5) * (right - left) / count)
        with Image.open(frame) as image:
            thumb = ImageOps.contain(image.convert("RGB"), (212, 112), Image.Resampling.LANCZOS)
            x = center - thumb.width // 2
            canvas.paste(thumb, (x, 316))
        draw.text((x, 432), clock(ms), fill=ink, font=small)
    draw.text((30, 478), "Highlights use the brightest 2% of pixels. Gray gaps in the accent band mark low-chroma samples.",
              fill=ink, font=small)
    canvas.save(path)


def build_timeline(report, name=None):
    frames = sorted((report / "frames").glob("*.png"), key=lambda p: int(p.stem))
    if not frames:
        raise ValueError(f"No timestamped PNG files in {report / 'frames'}")
    rows = []
    for path in frames:
        with Image.open(path) as frame:
            rows.append((int(path.stem), path, frame_bands(frame)))
    with tempfile.TemporaryDirectory(dir=report) as tmp:
        stage = Path(tmp)
        draw_timeline(stage / "timeline.png", name or report.name, rows)
        with (stage / "timeline.tsv").open("w", newline="", encoding="utf-8") as out:
            writer = csv.writer(out, delimiter="\t", lineterminator="\n")
            writer.writerow(["timestamp_ms", "frame", *(b.lower() + "_hex" for b in BANDS)])
            for ms, frame, bands in rows:
                writer.writerow([ms, frame.relative_to(report), *bands])
        for filename in ("timeline.tsv", "timeline.png"):
            (stage / filename).replace(report / filename)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("report", type=Path)
    args = parser.parse_args()
    try:
        build_timeline(args.report)
    except (ValueError, OSError) as exc:
        parser.exit(1, f"{exc}\n")
    print(args.report / "timeline.png")
