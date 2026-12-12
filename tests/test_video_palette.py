"""Exercise the local video CLI with lossless, known-color frames."""

import csv
import shutil
import subprocess
import sys
import tempfile
import unittest
from importlib.util import find_spec
from pathlib import Path

from PIL import Image


@unittest.skipUnless(shutil.which("ffmpeg"), "requires FFmpeg")
class TestVideoPalette(unittest.TestCase):
    @unittest.skipUnless(find_spec("numpy"), "requires NumPy for timelines")
    def test_timeline_separates_white_light_and_colored_accent(self):
        script = Path(__file__).resolve().parents[1] / "tools/video_palette.py"
        with tempfile.TemporaryDirectory() as tmp:
            video = Path(tmp) / "accents.mkv"
            report = Path(tmp) / "report"
            gray = bytes([48, 48, 48])
            mixed = gray * 9500 + bytes([255, 255, 255]) * 300 + bytes([255, 0, 0]) * 200
            subprocess.run([
                "ffmpeg", "-v", "error", "-f", "rawvideo", "-pixel_format", "rgb24",
                "-video_size", "100x100", "-framerate", "1", "-i", "-", "-c:v", "ffv1", str(video),
            ], input=gray * 10000 + mixed, check=True)
            subprocess.run([sys.executable, str(script), str(video), "--out", str(report),
                            "--interval", "1", "--timeline"], capture_output=True, check=True)
            with (report / "timeline.tsv").open() as handle:
                neutral, colored = csv.DictReader(handle, delimiter="\t")
            self.assertEqual(neutral["accent_hex"], "")
            self.assertEqual(neutral["highlights_hex"], "#303030")
            self.assertEqual(colored["timestamp_ms"], "1000")
            self.assertEqual(colored["midtones_hex"], "#303030")
            self.assertEqual(colored["highlights_hex"], "#FFFFFF")
            self.assertEqual(colored["accent_hex"], "#FF0000")
            with Image.open(report / "timeline.png") as chart:
                chart.verify()

    def test_two_second_samples_include_short_final_scene(self):
        script = Path(__file__).resolve().parents[1] / "tools/video_palette.py"
        with tempfile.TemporaryDirectory() as tmp:
            video = Path(tmp) / "three-scenes.mkv"
            report = Path(tmp) / "report"
            red = bytes.fromhex("FF0000") * 64
            green = bytes.fromhex("00FF00") * 64
            blue = bytes.fromhex("0000FF") * 64
            subprocess.run([
                "ffmpeg", "-v", "error", "-f", "rawvideo", "-pixel_format", "rgb24",
                "-video_size", "8x8", "-framerate", "4", "-i", "-", "-c:v", "ffv1", str(video),
            ], input=red * 8 + green * 8 + blue, check=True)
            result = subprocess.run([sys.executable, str(script), str(video), "--out", str(report)],
                                    capture_output=True, text=True, check=True)
            with (report / "palette.tsv").open() as handle:
                rows = list(csv.DictReader(handle, delimiter="\t"))
            expected = [(0, "#FF0000"), (2000, "#00FF00"), (4000, "#0000FF")]
            self.assertEqual([(int(row["timestamp_ms"]), row["hex"]) for row in rows], expected)
            for row in rows:
                self.assertEqual(float(row["pixel_fraction"]), 1)
                self.assertTrue((report / row["frame"]).is_file())
                self.assertIn(row["hex"], result.stdout)
            with Image.open(report / "sheet-001.png") as sheet:
                sheet.verify()


if __name__ == "__main__":
    unittest.main()
