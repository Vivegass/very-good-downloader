#!/usr/bin/env python3
"""Build and install the Castle Funk theme. Requires Python 3 and Pillow."""

import argparse
import hashlib
import json
import os
import string
from io import BytesIO
from pathlib import Path
from tempfile import NamedTemporaryFile
from urllib.request import urlopen

from PIL import Image, ImageDraw, ImageFont


PACK = "deltarune_castle_funk"
NAME = "deltarune — архив castle funk"
SAMPLE = Path(__file__).resolve().parents[1] / "assets" / "sample-themes" / PACK
FONT = "fonts/Determination-Regular.otf"
FONT_SIZE = 24_752
FONT_SHA256 = "d189936765d93972ee4e7241292359bd528834a3da7b7ffc741d532251c94201"
FONT_SOURCE = "https://github.com/StackTheFennec/Determination"
FONT_COMMIT = "f064e5afc1163b8d17c6bdedf6cebe280df892c1"
FONT_URL = (
    "https://raw.githubusercontent.com/StackTheFennec/Determination/"
    f"{FONT_COMMIT}/Determination-Regular.otf"
)

INK = "#10111e"
BAR = "#151626"
PANEL = "#191a2d"
HOVER = "#272741"
RAIL = "#35344f"
RIM = "#605c84"
GROOVE = "#22233a"
LAVENDER = "#9390c4"
MUTED = "#bab5d2"
FAINT = "#9c97bb"
PAPER = "#f4edff"
GOLD = "#f1ca83"
GOLD_LIGHT = "#ffe4ac"
MINT = "#a6d9c2"
ROSE = "#eba6b8"

FRAME = "frames/sleeve.png"
BACKDROP = "art/dubplate.png"
ART = {
    "app_logo_override": "art/save-cue.png",
    "header_mascot": "art/sweet.png",
    "corner_ornament": "art/cd-bagel.png",
    "divider_center_icon": "art/quiet-beat.png",
}

# Each character is one source pixel. Dots leave the background visible.
PIXELS = {
    ".": (0, 0, 0, 0),
    "i": INK,
    "r": RAIL,
    "s": RIM,
    "l": LAVENDER,
    "a": GOLD,
    "h": GOLD_LIGHT,
    "m": MINT,
}


def sprite(rows):
    size = len(rows)
    if any(len(row) != size for row in rows):
        raise ValueError(f"Sprite must be {size} x {size}")
    image = Image.new("RGBA", (size, size))
    draw = ImageDraw.Draw(image)
    for y, row in enumerate(rows):
        for x, pixel in enumerate(row):
            draw.point((x, y), fill=PIXELS[pixel])
    return image


def sleeve():
    """The folded lip of an open record sleeve."""
    image = Image.new("RGBA", (20, 20))
    draw = ImageDraw.Draw(image)
    draw.line((4, 0, 15, 0), fill=RIM)
    for x, inward in ((0, 1), (19, -1)):
        # The engine sizes the frame to the viewport before laying out the
        # content. An open sleeve keeps its sides and base clear of rows.
        draw.line((x + 4 * inward, 0, x + 6 * inward, 0), fill=LAVENDER)
        draw.line((x + 2 * inward, 1, x + 3 * inward, 1), fill=RIM)
        draw.line((x, 2, x + inward, 2), fill=RIM)
    return image


def dubplate(save_mark):
    """A low-contrast, cropped record with the archive stamp on its label."""
    image = Image.new("RGBA", (240, 180))
    draw = ImageDraw.Draw(image)
    x, y = 201, 142
    for radius, color in ((46, GROOVE), (40, PANEL), (33, GROOVE), (19, PANEL)):
        draw.ellipse((x - radius, y - radius, x + radius, y + radius), outline=color)
    image.paste(GROOVE, (x - 8, y - 8), save_mark.getchannel("A"))
    return image


def png_assets():
    images = {
        FRAME: sleeve(),
        # A four-point SAVE glint with the download arrow in its negative space.
        ART["app_logo_override"]: sprite([
            "................",
            ".......hh.......",
            ".......aa.......",
            "......aaaa......",
            "......aiia......",
            ".....aaiiaa.....",
            "...haaaiiaaaa...",
            ".hhaaiiiiiiaaaa.",
            ".aaaaaiiiiaaaaa.",
            "...aaaaiiaaa....",
            ".....aaaaaa.....",
            "......aaaa......",
            ".......aa.......",
            ".......aa.......",
            ".....llllll.....",
            "................",
        ]),
        # Sweet: speaker cone, lilac cabinet and a little stereo headset.
        ART["header_mascot"]: sprite([
            "............",
            "....aaaa....",
            "...a....a...",
            "..alllllla..",
            "..asrrrrsa..",
            ".aarliilraa.",
            ".harlmlirah.",
            ".aarliilraa.",
            "..ssllllss..",
            "...srrrrs...",
            "....l..l....",
            "............",
        ]),
        # CD Bagel: two reflective grooves with the hole cut out.
        ART["corner_ornament"]: sprite([
            "..........",
            "...ssss...",
            "..slrrss..",
            ".slrrrrss.",
            ".srr..rrs.",
            ".srr..rls.",
            ".ssrrrrls.",
            "..ssrrls..",
            "...ssss...",
            "..........",
        ]),
        # Keep the EQ only four pixels tall: this divider recurs in settings.
        ART["divider_center_icon"]: sprite([
            "........",
            "........",
            "...s....",
            ".r.l.s..",
            ".l.l.l..",
            "...s....",
            "........",
            "........",
        ]),
    }
    images[BACKDROP] = dubplate(images[ART["app_logo_override"]])
    files = {}
    for path, image in images.items():
        buffer = BytesIO()
        image.save(buffer, format="PNG", compress_level=9)
        files[path] = buffer.getvalue()
    return files


def load_font():
    cached = SAMPLE / "assets" / FONT
    if cached.is_file():
        data = cached.read_bytes()
    else:
        with urlopen(FONT_URL, timeout=30) as response:
            data = response.read(FONT_SIZE + 1)
    if len(data) != FONT_SIZE or hashlib.sha256(data).hexdigest() != FONT_SHA256:
        raise ValueError(f"Unexpected Determination font bytes: {cached if cached.is_file() else FONT_URL}")

    face = ImageFont.truetype(BytesIO(data), size=24)
    notdef = bytes(face.getmask("\U0010ffff"))
    russian = "".join(chr(codepoint) for codepoint in range(0x410, 0x450)) + "Ёё"
    for char in string.ascii_letters + string.digits + russian:
        mask = face.getmask(char)
        if not mask.getbbox() or bytes(mask) == notdef:
            raise ValueError(f"Determination lacks glyph {char!r} (U+{ord(char):04X})")
    return data


def manifest():
    return {
        "name": NAME,
        "radius": 0,
        "font": "mono",
        "icons": "symbols",
        "bg": INK,
        "sidebar": BAR,
        "sidebar_line": RAIL,
        "surface": PANEL,
        "surface_hi": HOVER,
        "pill": HOVER,
        "border": RIM,
        "divider": RAIL,
        "outline": RIM,
        "window": BAR,
        "field": INK,
        "selection": RIM,
        "text": PAPER,
        "text_hover": "#ffffff",
        "muted": MUTED,
        "faint": FAINT,
        "accent": GOLD,
        "accent_hover": GOLD_LIGHT,
        "on_accent": INK,
        "toggle_off": RAIL,
        "knob_off": LAVENDER,
        "knob_on": INK,
        "track": RAIL,
        "ok": MINT,
        "ok_bg": HOVER,
        "err": ROSE,
        "warn": GOLD,
        "warn_bg": HOVER,
        "layout": {
            "nav": "top",
            "header": "logo",
            "column": 720,
            "cards": "fill",
            "shadow": "none",
            "buttons": "rect",
            "button_radius": 0,
            "field_radius": 0,
            "bold_headings": True,
            "caps": "lower",
        },
        "desktop_v2": {
            "typography": {
                "font_regular": FONT,
                "font_scale": 1.08,
                "pixel_snap": True,
                "text_case": "lowercase",
            },
            "window_background": {"image": {"path": BACKDROP, "mode": "cover"}},
            "topbar": {"bg": BAR, "bottom_border": {"width": 1, "color": RIM}},
            "surfaces": {
                "container": {
                    "corner_style": "pixel_stepped",
                    "frame_9slice": {"path": FRAME, "insets": [7, 7, 7, 7], "scale": 2.0},
                },
            },
            "rows": {"row_style": "divided", "row_gap": 1, "padding": [0, 2]},
            "dividers": {"divider_style": "ornament"},
            "controls": {
                "switch_style": "square",
                "status_style": "text",
                "status_palette": {
                    "ready": {"fg": MINT, "bg": PANEL},
                    "neutral": {"fg": FAINT, "bg": PANEL},
                    "warning": {"fg": GOLD, "bg": PANEL},
                    "error": {"fg": ROSE, "bg": PANEL},
                },
                "index_badge": {
                    "bg": HOVER,
                    "fg": MUTED,
                    "radius": 0,
                    "border": {"width": 1, "color": RAIL},
                },
            },
            "assets": {"texture_filter": "nearest", **ART},
        },
    }


def write_file(path, data):
    if path.is_file() and path.read_bytes() == data:
        return
    path.parent.mkdir(parents=True, exist_ok=True)
    with NamedTemporaryFile(dir=path.parent, delete=False) as temp:
        staged = Path(temp.name)
    try:
        staged.write_bytes(data)
        staged.replace(path)
    finally:
        staged.unlink(missing_ok=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--themes-dir", type=Path, help="Override the install themes directory")
    args = parser.parse_args()
    themes_dir = args.themes_dir
    if themes_dir is None:
        appdata = os.environ.get("APPDATA")
        if not appdata:
            parser.error("APPDATA is not set; pass --themes-dir")
        themes_dir = Path(appdata) / "VeryGoodDownloader" / "themes"

    assets = png_assets()
    assets[FONT] = load_font()
    assets["fonts/CREDITS.txt"] = (
        "Determination: original font by theFIZZYnator; Cyrillic glyphs by Dartjuk;\n"
        f"fixed and adapted by Yurijmi.\n{FONT_SOURCE}/tree/{FONT_COMMIT}\n"
    ).encode("utf-8")
    theme_json = (json.dumps(manifest(), ensure_ascii=False, indent=2) + "\n").encode("utf-8")
    for package in (SAMPLE, themes_dir / PACK):
        for path, data in assets.items():
            write_file(package / "assets" / path, data)
        write_file(package / "theme.json", theme_json)
        print(f"pack:{PACK} -> {package}")


if __name__ == "__main__":
    main()
