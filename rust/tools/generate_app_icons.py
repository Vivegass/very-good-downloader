#!/usr/bin/env python3
"""Генерирует системные иконки Very Good Downloader той же SDF-геометрией, что и ui_kit.

Каждый размер растрируется независимо с 8×8 SSAA. Запуск из любого каталога:
    python rust/tools/generate_app_icons.py
    python rust/tools/generate_app_icons.py --check

Требования: Pillow. Флаг --check ничего не записывает, а сравнивает файлы на диске
с новым детерминированным результатом.
"""

from __future__ import annotations

import argparse
import hashlib
import io
import math
from pathlib import Path
import struct

from PIL import Image

SAMPLES = 8
SIZES = (16, 24, 32, 48, 64, 128, 256)
ACCENT = (242, 242, 242)  # #F2F2F2
ON_ACCENT = (0, 0, 0)  # #000000
RADIUS = 9.4
ROOT = Path(__file__).resolve().parents[1]


def capsule_sdf(
    point: tuple[float, float],
    a: tuple[float, float],
    b: tuple[float, float],
    thickness: float,
) -> float:
    ab = (b[0] - a[0], b[1] - a[1])
    ap = (point[0] - a[0], point[1] - a[1])
    t = max(
        0.0,
        min(
            1.0,
            (ap[0] * ab[0] + ap[1] * ab[1]) / (ab[0] * ab[0] + ab[1] * ab[1]),
        ),
    )
    dx = point[0] - (a[0] + ab[0] * t)
    dy = point[1] - (a[1] + ab[1] * t)
    return math.sqrt(dx * dx + dy * dy) - thickness * 0.5


def round_box_sdf(point: tuple[float, float], radius: float) -> float:
    q = (
        abs(point[0] - 18.0) - (18.0 - radius),
        abs(point[1] - 18.0) - (18.0 - radius),
    )
    outside = math.sqrt(max(q[0], 0.0) ** 2 + max(q[1], 0.0) ** 2)
    return outside + min(max(q[0], q[1]), 0.0) - radius


def sdf_coverage(distance: float, width: float) -> float:
    t = max(0.0, min(1.0, 0.5 - distance / max(width, 1e-37)))
    return t * t * (3.0 - 2.0 * t)


def rust_round_nonnegative(value: float) -> int:
    """Эквивалент f32::round для неотрицательных цветовых каналов."""
    return math.floor(value + 0.5)


def render_logo(size: int) -> Image.Image:
    if size <= 0:
        raise ValueError("Размер иконки должен быть положительным")

    rgba = bytearray(size * size * 4)
    aa_width = 1.1 * 36.0 / size
    samples_per_pixel = SAMPLES * SAMPLES

    for y in range(size):
        for x in range(size):
            channel_sums = [0, 0, 0, 0]
            for sy in range(SAMPLES):
                for sx in range(SAMPLES):
                    point = (
                        36.0 * (x + (sx + 0.5) / SAMPLES) / size,
                        36.0 * (y + (sy + 0.5) / SAMPLES) / size,
                    )
                    background = sdf_coverage(round_box_sdf(point, RADIUS), aa_width)
                    v1 = capsule_sdf(point, (12.0, 9.5), (18.0, 21.5), 3.30)
                    v2 = capsule_sdf(point, (18.0, 21.5), (24.0, 9.5), 3.30)
                    line = capsule_sdf(point, (11.5, 26.5), (24.5, 26.5), 3.04)
                    foreground = sdf_coverage(min(v1, v2, line), aa_width)
                    for channel in range(3):
                        value = ACCENT[channel] + (
                            ON_ACCENT[channel] - ACCENT[channel]
                        ) * foreground
                        channel_sums[channel] += rust_round_nonnegative(value)
                    channel_sums[3] += rust_round_nonnegative(255.0 * background)

            offset = (y * size + x) * 4
            for channel in range(4):
                rgba[offset + channel] = channel_sums[channel] // samples_per_pixel

    return Image.frombytes("RGBA", (size, size), bytes(rgba))


def png_bytes(image: Image.Image) -> bytes:
    output = io.BytesIO()
    image.save(output, format="PNG", optimize=True)
    return output.getvalue()


def bmp_icon_bytes(image: Image.Image) -> bytes:
    """32-битный BGRA-кадр ICO с bottom-up пикселями и пустой AND-маской."""
    size = image.width
    header = struct.pack(
        "<IIIHHIIIIII",
        40,  # BITMAPINFOHEADER
        size,
        size * 2,  # XOR- и AND-растры
        1,
        32,
        0,  # BI_RGB
        size * size * 4,
        0,
        0,
        0,
        0,
    )
    rgba = image.tobytes()
    bgra_rows = []
    for y in range(size - 1, -1, -1):
        row = bytearray(rgba[y * size * 4 : (y + 1) * size * 4])
        for offset in range(0, len(row), 4):
            row[offset], row[offset + 2] = row[offset + 2], row[offset]
        bgra_rows.append(bytes(row))
    and_row_size = ((size + 31) // 32) * 4
    and_mask = bytes(and_row_size * size)
    return header + b"".join(bgra_rows) + and_mask


def make_ico(images: dict[int, Image.Image]) -> bytes:
    # PNG для 256×256, классические 32-битные BMP-кадры для остальных размеров.
    frames = {
        size: png_bytes(image) if size == 256 else bmp_icon_bytes(image)
        for size, image in images.items()
    }
    header_size = 6 + 16 * len(SIZES)
    directory = [struct.pack("<HHH", 0, 1, len(SIZES))]
    offset = header_size
    for size in SIZES:
        payload = frames[size]
        directory.append(
            struct.pack(
                "<BBBBHHII",
                0 if size == 256 else size,
                0 if size == 256 else size,
                0,
                0,
                1,
                32,
                len(payload),
                offset,
            )
        )
        offset += len(payload)
    return b"".join(directory) + b"".join(frames[size] for size in SIZES)


def generate() -> tuple[bytes, bytes]:
    images = {size: render_logo(size) for size in SIZES}
    for size, image in images.items():
        assert image.size == (size, size) and image.mode == "RGBA"
        assert image.getpixel((0, 0))[3] == 0
        assert image.getpixel((size // 2, size // 2))[3] == 255
    return png_bytes(images[256]), make_ico(images)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--check",
        action="store_true",
        help="проверить существующие app.png и app.ico без записи",
    )
    args = parser.parse_args()

    png, ico = generate()
    destinations = ((ROOT / "app.png", png), (ROOT / "app.ico", ico))
    for path, expected in destinations:
        if args.check:
            if not path.is_file() or path.read_bytes() != expected:
                raise SystemExit(f"Устарел или отсутствует: {path}")
            print(f"актуально: {path.name} ({len(expected)} байт)")
        else:
            path.write_bytes(expected)
            print(f"создано: {path.name} ({len(expected)} байт)")
        print(f"sha256: {hashlib.sha256(expected).hexdigest()}")

    if not args.check:
        # Проверяем именно записанный контейнер, а не только промежуточные изображения.
        with Image.open(ROOT / "app.ico") as icon:
            actual_sizes = sorted(icon.ico.sizes())
            expected_sizes = sorted((size, size) for size in SIZES)
            if actual_sizes != expected_sizes:
                raise SystemExit(f"Неверные кадры ICO: {actual_sizes}")
        print("кадры ICO:", ", ".join(f"{size}×{size}" for size in SIZES))


if __name__ == "__main__":
    main()
