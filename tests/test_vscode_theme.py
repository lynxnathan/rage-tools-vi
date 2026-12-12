"""Check exported syntax on a plain line, current line, and selected text."""

import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "tools"))
from export_vscode_theme import build_theme, luminance


def minimum_contrast(theme):
    ui = theme["colors"]
    colors = [ui["editor.foreground"]]
    colors.extend(group["settings"]["foreground"] for group in theme["tokenColors"])
    colors.extend(value if isinstance(value, str) else value["foreground"]
                  for value in theme["semanticTokenColors"].values())
    backgrounds = ["editor.background", "editor.lineHighlightBackground", "editor.selectionBackground"]
    return min((luminance(bytes.fromhex(color[1:])) + 0.05) /
               (luminance(bytes.fromhex(ui[bg][1:])) + 0.05)
               for color in colors for bg in backgrounds)


class TestTheme(unittest.TestCase):
    def test_neutral_and_saturated_timelines(self):
        for pix, accents in [((0, 0, 0), []), ((255, 255, 255), []),
                             ((60, 30, 14), [(28, 0, 233), (240, 75, 31)])]:
            with self.subTest(pix=pix):
                bands = {name: [pix] for name in ("shadows", "midtones", "highlights")}
                theme = build_theme({**bands, "accent": accents}, "Sample")
                ui = theme["colors"]
                self.assertGreaterEqual(minimum_contrast(theme), 4.5)
                self.assertNotEqual(ui["editor.background"], ui["editor.selectionBackground"])
                self.assertEqual(ui["terminal.background"], ui["editor.background"])
                self.assertEqual(len([key for key in ui if key.startswith("terminal.ansi")]), 16)
                headings = next(group["settings"] for group in theme["tokenColors"]
                                if "entity.name.section.markdown" in group["scope"])
                self.assertEqual(headings["fontStyle"], "bold")


if __name__ == "__main__":
    unittest.main()
