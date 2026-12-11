#!/usr/bin/env python3
"""Build and install Dark World [FRIEND]. Requires Python 3 and Pillow."""

import argparse
import json
import os
from io import BytesIO
from pathlib import Path

from PIL import Image, ImageDraw

from build_deltarune_theme import FONT, FONT_COMMIT, FONT_SOURCE, load_font, write_file


PACK = "deltarune_friend"
SAMPLE = Path(__file__).resolve().parents[1] / "assets" / "sample-themes" / PACK
GAME_ART = Path(__file__).resolve().parents[1] / "assets" / "deltarune-sprites"
VOID = "#020308"
PANEL = "#04050C"
BLUE = "#263472"
BADGE = "#162252"
WHITE = "#FFFFFF"
READY = "#3CE662"
NEUTRAL = "#7E8CA8"
SAVE = "#FFF200"

KRIS = "art/portraits/kris.png"
RUNE = "art/delta-rune.png"
HEART = "art/heart.png"
LOGO = "art/save-point.png"
FRIEND = "art/image-friend.png"
FRAME = "frames/dark-world.png"
NAV_ICONS = {key: f"art/nav/{key}.png" for key in ("download", "settings", "subs", "log")}

# Stable Theme Engine group IDs. The same character can guide related panels.
SECTION_CAST = {
    "video_capture_options": "tenna", "video_output_options": "berdly",
    "music_file_options": "sweet", "music_output_options": "susie",
    "download_folders": "lancer", "queue": "tasque",
    "saving": "savepoint", "presets": "swatch", "system": "hathy",
    "video_quality": "jigsawry", "music_files": "kk", "source_priority": "kris_legacy",
    "accounts": "queen", "phone_bridge": "werewire", "tracklist_services": "seam",
    "language": "rouxls", "interface_scale": "noelle", "appearance": "bratty",
    "integrations": "spamton", "updates": "sans",
    "subscriptions": "asgore", "subscription_checks": "king", "log": "undyne",
}


def portrait_paths():
    return {name: KRIS if name == "kris" else f"art/portraits/{name}.png"
            for name in sorted(set(SECTION_CAST.values()))}


def game_art(relative):
    with Image.open(GAME_ART / relative) as source:
        image = source.convert("RGBA")
    box = image.getchannel("A").getbbox()
    return image.crop(box) if box else image


def party_portraits():
    return {name: game_art(f"portraits/{name}.png")
            for name in sorted(set(SECTION_CAST.values()))}


def kris():
    return game_art("portraits/kris.png")


def delta_rune():
    image = Image.new("RGBA", (23, 14))
    draw = ImageDraw.Draw(image)
    left = [(0, 1), (6, 2), (6, 4), (9, 5), (9, 8), (6, 8),
            (6, 7), (3, 7), (3, 5), (1, 5), (1, 3), (0, 3)]
    draw.polygon(left, fill=WHITE)
    draw.polygon([(22 - x, y) for x, y in left], fill=WHITE)
    draw.polygon([(10, 3), (12, 3), (12, 5), (14, 5), (14, 8), (13, 8),
                  (13, 10), (12, 10), (12, 12), (11, 13), (10, 12),
                  (10, 10), (9, 10), (9, 8), (8, 8), (8, 5), (10, 5)], fill=WHITE)
    return image


def heart():
    return game_art("special/heart.png")


def save_point():
    return game_art("special/savepoint.png")


def image_friend():
    return game_art("special/image-friend.png")


def dark_world_frame():
    image = Image.new("RGBA", (24, 24))
    draw = ImageDraw.Draw(image)
    draw.rectangle((3, 3, 20, 20), fill=PANEL)
    draw.rectangle((6, 2, 17, 3), fill=WHITE)
    draw.rectangle((6, 20, 17, 21), fill=WHITE)
    draw.rectangle((2, 6, 3, 17), fill=WHITE)
    draw.rectangle((20, 6, 21, 17), fill=WHITE)
    # Four stepped, hollow glints: keep all of the curl inside its fixed slice.
    curl = [
        "....ww..",
        "....ww..",
        "...wwwWW",
        "..ww.wWW",
        ".ww..w..",
        "www.ww..",
        ".wwwws..",
        "..wws...",
    ]
    for right in (False, True):
        for bottom in (False, True):
            for y, row in enumerate(curl):
                for x, pixel in enumerate(row):
                    if pixel != ".":
                        color = "#C4C8EB" if pixel == "s" else WHITE
                        draw.point((23 - x if right else x, 23 - y if bottom else y), fill=color)
    return image


def manifest():
    paths = portrait_paths()
    return {
        "name": "Dark World [FRIEND]", "radius": 0, "font": "mono", "icons": "symbols",
        "bg": VOID, "sidebar": PANEL, "sidebar_line": BLUE, "surface": PANEL,
        "surface_hi": "#101735", "pill": "#0E152D", "border": BLUE, "divider": BLUE,
        "outline": BLUE, "window": PANEL, "field": PANEL, "selection": BLUE,
        "text": WHITE, "text_hover": WHITE, "muted": "#AAAEC8", "faint": NEUTRAL,
        "accent": WHITE, "accent_hover": "#E2E7FF", "on_accent": PANEL,
        "toggle_off": "#2B304C", "knob_off": "#858BA8", "knob_on": "#060710",
        "track": "#162252", "ok": READY, "ok_bg": PANEL,
        "err": "#FF6F9C", "warn": "#FFE600", "warn_bg": PANEL,
        "layout": {
            "nav": "top", "header": "logo", "column": 930, "cards": "fill", "shadow": "none",
            "buttons": "rect", "button_radius": 0, "field_radius": 0, "bold_headings": True,
            "caps": "lower", "density": 1.08,
        },
        "desktop_v2": {
            "typography": {"font_regular": FONT, "font_scale": 1.14, "pixel_snap": True, "text_case": "preserve"},
            "window_background": {"solid": VOID},
            "topbar": {"bg": PANEL, "bottom_border": {"width": 2, "color": BLUE}},
            "surfaces": {"container": {"corner_style": "pixel_stepped",
                         "frame_9slice": {"path": FRAME, "insets": [8, 8, 8, 8], "scale": 1.5}}},
            "rows": {"row_style": "divided", "row_gap": 1, "padding": [0, 5]},
            "dividers": {"divider_style": "ornament"},
            "controls": {
                "status_style": "text", "switch_style": "pixel_capsule",
                "status_palette": {"ready": {"fg": READY}, "neutral": {"fg": NEUTRAL}},
                "index_badge": {"bg": BADGE, "fg": WHITE, "radius": 2, "size": 37,
                                "border": {"width": 0, "color": BADGE}},
            },
            "assets": {
                "texture_filter": "nearest", "app_logo_override": LOGO,
                "header_mascot": KRIS, "mascot_anchor": "perched_top_left",
                "corner_ornament": RUNE, "divider_center_icon": HEART,
                "home_corner_sprite": {"path": FRIEND, "anchor": "bottom_right", "scale": 2.0},
                "section_mascots": {section: paths[character]
                                    for section, character in SECTION_CAST.items()},
                "nav_icons": NAV_ICONS,
            },
        },
    }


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

    images = {KRIS: kris(), RUNE: delta_rune(), HEART: heart(), LOGO: save_point(),
              FRIEND: image_friend(), FRAME: dark_world_frame()}
    images.update((path, game_art(f"nav/{key}.png")) for key, path in NAV_ICONS.items())
    paths = portrait_paths()
    images.update((paths[name], image) for name, image in party_portraits().items())
    font = load_font()
    text = json.dumps(manifest(), ensure_ascii=False, indent=2) + "\n"
    credits = ("Determination: by theFIZZYnator; Cyrillic glyphs by Dartjuk; adapted by Yurijmi.\n"
               f"{FONT_SOURCE}/tree/{FONT_COMMIT}\n")
    for package in (SAMPLE, themes_dir / PACK):
        for name, image in images.items():
            buffer = BytesIO()
            image.save(buffer, format="PNG", compress_level=9)
            write_file(package / "assets" / name, buffer.getvalue())
        write_file(package / "assets" / FONT, font)
        write_file(package / "assets" / "fonts/CREDITS.txt", credits.encode("utf-8"))
        write_file(package / "theme.json", text.encode("utf-8"))
        print(f"pack:{PACK} -> {package}")


if __name__ == "__main__":
    main()
