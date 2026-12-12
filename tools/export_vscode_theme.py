"""Export a video color timeline as an installable dark VS Code theme.

    python3 tools/export_vscode_theme.py cache/video-palettes/Youtube-SgmACRru3oE --name Afterimage

Requires Python 3.11+ and vsce on PATH, or npm to run the pinned packager.
"""

import argparse
import colorsys
import csv
import json
import re
import shutil
import subprocess
import tempfile
from collections import defaultdict
from pathlib import Path
from statistics import median


def luminance(rgb):
    channels = [x / 255 for x in rgb]
    linear = [v / 12.92 if v <= 0.04045 else ((v + 0.055) / 1.055) ** 2.4 for v in channels]
    return sum(v * w for v, w in zip(linear, (0.2126, 0.7152, 0.0722)))


def mix(a, b, ratio):
    return tuple(round(x + ratio * (y - x)) for x, y in zip(a, b))


def hexcolor(rgb):
    return "#" + bytes(rgb).hex().upper()


def readable(rgb, bg, target=4.5):
    floor = target * (luminance(bg) + 0.05) - 0.05
    for percent in range(101):
        candidate = mix(rgb, (255, 255, 255), percent / 100)
        if luminance(candidate) >= floor:
            return hexcolor(candidate)
    raise ValueError("Background too light for the target text contrast")


def representative(colors):
    center = tuple(median(channel) for channel in zip(*colors))
    return min(colors, key=lambda c: sum((a - b) ** 2 for a, b in zip(c, center)))


def load_bands(report):
    bands = {k: [] for k in ("shadows", "midtones", "highlights", "accent")}
    with (report / "timeline.tsv").open(encoding="utf-8", newline="") as handle:
        reader = csv.DictReader(handle, delimiter="\t")
        for row in reader:
            for band, colors in bands.items():
                value = row.get(band + "_hex")
                if band == "accent" and value == "":
                    continue
                if not re.fullmatch(r"#[0-9a-fA-F]{6}", value or ""):
                    raise ValueError(f"Invalid {band} on timeline line {reader.line_num}")
                colors.append(tuple(bytes.fromhex(value[1:])))
    if not bands["shadows"]:
        raise ValueError("Timeline has no samples")
    return bands


def accent_colors(bands):
    # Each timestamp votes for its accent hue. Choose common, distinct hue families.
    buckets = defaultdict(list)
    for c in bands["accent"]:
        hue = colorsys.rgb_to_hsv(*(v / 255 for v in c))[0]
        buckets[round(hue * 12) % 12].append(c)
    selected = []
    for bucket in sorted(buckets, key=lambda k: -len(buckets[k])):
        if all(min(abs(bucket - k), 12 - abs(bucket - k)) >= 2 for k in selected):
            selected.append(bucket)
    accents = [representative(buckets[k]) for k in selected[:3]]
    # Neutral and monochromatic videos use different tonal values from the source.
    for band in ("highlights", "midtones", "shadows"):
        if len(accents) == 3:
            break
        accents.append(representative(bands[band]))
    return accents


def build_theme(bands, name):
    base = representative(bands["shadows"])
    while luminance(base) > 0.02:
        base = mix(base, (0, 0, 0), 0.15)
    highlight = representative(bands["highlights"])
    primary, secondary, tertiary = accent_colors(bands)
    light_ink = mix(highlight, (255, 255, 255), 0.57)
    surface = mix(base, light_ink, 0.08)
    selection_ink = tuple(bytes.fromhex(readable(primary, surface)[1:]))
    selection = mix(surface, selection_ink, 0.31)
    # Cap the selected background so even muted text can remain readable.
    while luminance(selection) > 0.08:
        selection = mix(selection, base, 0.15)
    backdrop = max((selection, surface, base), key=luminance)
    fg = readable(light_ink, backdrop, 7)
    muted = readable(mix(base, highlight, 0.42), backdrop)
    key, string, function = [readable(c, backdrop) for c in (primary, secondary, tertiary)]
    literal = readable(highlight, backdrop)
    bg, panel, selected = map(hexcolor, (base, surface, selection))
    border = hexcolor(mix(surface, light_ink, 0.16))
    colors = {
        "foreground": fg, "descriptionForeground": muted, "focusBorder": key,
        "editor.background": bg, "editor.foreground": fg, "editorCursor.foreground": literal,
        "editor.selectionBackground": selected, "editor.lineHighlightBackground": panel,
        "editorLineNumber.foreground": muted, "editorLineNumber.activeForeground": literal,
        "activityBar.background": panel, "activityBar.foreground": fg,
        "activityBar.activeBorder": key, "sideBar.background": panel, "sideBar.foreground": fg,
        "titleBar.activeBackground": panel, "titleBar.activeForeground": fg,
        "tab.activeBackground": bg, "tab.activeForeground": fg, "tab.activeBorderTop": key,
        "tab.inactiveBackground": panel, "tab.inactiveForeground": muted,
        "editorGroupHeader.tabsBackground": panel, "statusBar.background": panel,
        "statusBar.foreground": fg, "statusBar.noFolderBackground": panel,
        "input.background": bg, "input.foreground": fg, "list.activeSelectionBackground": selected,
        "list.activeSelectionForeground": fg, "textLink.foreground": function,
        "button.background": key, "button.foreground": bg,
        "activityBar.inactiveForeground": muted, "activityBarBadge.background": key,
        "activityBarBadge.foreground": bg, "sideBar.border": border,
        "panel.background": bg, "panel.border": border, "panelTitle.activeBorder": key,
        "panelTitle.activeForeground": fg, "panelTitle.inactiveForeground": muted,
        "editorGroup.border": border, "editorWidget.background": panel, "editorWidget.border": border,
        "dropdown.background": panel, "dropdown.foreground": fg, "dropdown.border": border,
        "button.secondaryBackground": selected, "button.secondaryForeground": fg,
        "extensionButton.prominentBackground": key, "extensionButton.prominentForeground": bg,
        "textCodeBlock.background": panel, "textPreformat.foreground": string,
        "textBlockQuote.background": panel, "textBlockQuote.border": key,
        "terminal.background": bg, "terminal.foreground": fg, "terminalCursor.foreground": fg,
        "terminal.selectionBackground": selected + "B0", "terminal.ansiBlack": bg,
        "terminal.ansiBrightBlack": muted, "terminal.ansiWhite": fg,
        "terminal.ansiBrightWhite": hexcolor(mix(light_ink, (255, 255, 255), 0.65)),
    }
    # ANSI hues convey meaning in shells and tools. Tint each with a nearby source color.
    ansi = {"Red": (208, 118, 119), "Green": (150, 179, 131), "Yellow": (208, 179, 114),
            "Blue": (136, 157, 199), "Magenta": (185, 142, 180), "Cyan": (134, 180, 182)}
    for label, anchor in ansi.items():
        nearest = min((primary, secondary, tertiary),
                      key=lambda c: sum((x - y) ** 2 for x, y in zip(c, anchor)))
        tone = mix(anchor, nearest, 0.2)
        colors["terminal.ansi" + label] = readable(tone, base)
        colors["terminal.ansiBright" + label] = readable(mix(tone, (255, 255, 255), 0.28), base)
    groups = [
        (["comment", "punctuation.definition.comment"], muted, "italic"),
        (["keyword", "storage", "storage.type"], key, ""),
        (["string", "markup.inline.raw"], string, ""),
        (["entity.name.function", "support.function"], function, ""),
        (["constant", "entity.name.type", "support.type"], literal, ""),
        (["markup.heading.markdown", "entity.name.section.markdown"], key, "bold"),
        (["markup.bold.markdown"], fg, "bold"),
        (["markup.italic.markdown"], fg, "italic"),
        (["markup.underline.link.markdown"], string, "underline"),
        (["punctuation.definition.list.begin.markdown", "fenced_code.block.language.markdown"], function, ""),
    ]
    semantic = {"keyword": key, "string": string, "function": function, "method": function,
                "type": literal, "class": literal, "number": literal, "comment": {"foreground": muted, "italic": True}}
    return {"name": name, "type": "dark", "colors": colors, "semanticHighlighting": True,
            "semanticTokenColors": semantic,
            "tokenColors": [{"scope": scopes, "settings": {"foreground": color, "fontStyle": style}}
                            for scopes, color, style in groups]}


def export(report, name, vsce):
    slug = re.sub("[^a-z0-9]+", "-", name.lower()).strip("-")
    if not slug:
        raise ValueError("Choose a name containing a letter or digit")
    theme = build_theme(load_bands(report), name)
    manifest = {
        "name": slug, "displayName": name, "version": "0.1.1", "publisher": "video-palette",
        "description": f"A dark theme drawn from the {report.name} color timeline.",
        "license": "MIT", "engines": {"vscode": "^1.75.0"}, "categories": ["Themes"], "files": ["theme.json", "LICENSE"],
        "contributes": {"themes": [{"label": name, "uiTheme": "vs-dark", "path": "./theme.json"}]},
    }
    packager = [vsce] if vsce else ["npm", "exec", "--yes", "--package=@vscode/vsce@4.1.1", "--", "vsce"]
    output = report / f"{slug}.vsix"
    with tempfile.TemporaryDirectory(dir=report) as tmp:
        stage = Path(tmp).resolve()
        extension = stage / "extension"
        extension.mkdir()
        for filename, data in (("theme.json", theme), ("package.json", manifest)):
            (extension / filename).write_text(json.dumps(data, indent=2) + "\n", encoding="utf-8")
        shutil.copyfile(Path(__file__).resolve().parents[1] / "LICENSE", extension / "LICENSE")
        subprocess.run(packager + ["package", "--no-dependencies", "--allow-missing-repository",
                                   "--out", str(stage / output.name)], cwd=extension, check=True)
        (stage / output.name).replace(output)
    return output


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("report", type=Path, help="report directory containing timeline.tsv")
    parser.add_argument("--name", help="theme name shown in the VS Code picker")
    parser.add_argument("--vsce", type=Path, help="path to the vsce packager")
    args = parser.parse_args()
    try:
        packager = str(args.vsce.resolve()) if args.vsce else shutil.which("vsce")
        print(export(args.report, args.name or args.report.name, packager))
    except (OSError, ValueError, subprocess.CalledProcessError) as exc:
        parser.exit(1, f"{exc}\n")
