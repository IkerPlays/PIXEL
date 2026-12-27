#!/usr/bin/env python3
"""Generates the PIXEL logo and application icons (SVG, PNG, ICO) from pixel grids."""
import pathlib
import struct
import zlib

ROOT = pathlib.Path(__file__).resolve().parents[2]
BACKGROUND = (29, 29, 35)

# 8x8 glyphs: '#' is the accent color, 'o' is white.
APPS = {
    "pixel": ((232, 232, 238), ["#####...", "#....#..", "#....#..", "#####...", "#.......", "#.......", "#.......", "........"]),
    "pixel-hub": ((232, 232, 238), ["###.###.", "#o#.#o#.", "###.###.", "........", "###.###.", "#o#.#o#.", "###.###.", "........"]),
    "pixel-draw": ((255, 107, 74), [".....##.", "....###.", "...###..", "..###...", ".o##....", "ooo.....", "oo......", "........"]),
    "pixel-motion": ((180, 107, 255), ["........", "o.##....", "..###...", "o.####..", "..####..", "o.###...", "..##....", "........"]),
    "pixel-video": ((61, 139, 255), ["########", "#.o..o.#", "########", "#..oo..#", "#..ooo.#", "#..oo..#", "########", "........"]),
    "pixel-audio": ((47, 208, 138), ["...#....", "...#..#.", ".#.#..#.", ".#.##.#.", "##.##.##", ".#.#..#.", "...#....", "........"]),
    "pixel-assets": ((255, 194, 61), ["###.....", "########", "#......#", "#.oo.o.#", "#.oo...#", "#....oo#", "########", "........"]),
}


def png(width, height, rgba):
    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))

    raw = b"".join(b"\0" + bytes(rgba[y * width * 4:(y + 1) * width * 4]) for y in range(height))
    head = struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", head) + chunk(b"IDAT", zlib.compress(raw, 9)) + chunk(b"IEND", b"")


def cells(accent, grid):
    for y, row in enumerate(grid):
        for x, c in enumerate(row):
            if c != ".":
                yield x, y, accent if c == "#" else (255, 255, 255)


def raster(size, accent, grid):
    out = bytearray()
    colors = {(x, y): c for x, y, c in cells(accent, grid)}
    radius, margin = size * 0.18, size * 0.14
    cell = (size - 2 * margin) / 8
    for y in range(size):
        for x in range(size):
            dx = max(radius - x - 0.5, x + 0.5 - (size - radius), 0)
            dy = max(radius - y - 0.5, y + 0.5 - (size - radius), 0)
            if dx * dx + dy * dy > radius * radius:
                out += bytes(4)
                continue
            gx, gy = int((x - margin) // cell), int((y - margin) // cell)
            out += bytes((*colors.get((gx, gy), BACKGROUND), 255))
    return png(size, size, out)


def svg(accent, grid):
    rects = "".join(
        f'<rect x="{x + 1}" y="{y + 1}" width="1.02" height="1.02" fill="#{r:02x}{g:02x}{b:02x}"/>'
        for x, y, (r, g, b) in cells(accent, grid))
    return ('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10" shape-rendering="crispEdges">'
            f'<rect width="10" height="10" rx="1.8" fill="#1d1d23" shape-rendering="auto"/>{rects}</svg>\n')


def main():
    icons = ROOT / "shared/icons"
    web = ROOT / "web/img"
    for folder in (icons, web):
        folder.mkdir(parents=True, exist_ok=True)
    for name, (accent, grid) in APPS.items():
        (icons / f"{name}.svg").write_text(svg(accent, grid))
        (web / f"{name}.svg").write_text(svg(accent, grid))
        (icons / f"{name}.png").write_bytes(raster(256, accent, grid))
        (icons / f"{name}-1024.png").write_bytes(raster(1024, accent, grid))
        image = raster(256, accent, grid)
        ico = struct.pack("<HHHBBBBHHII", 0, 1, 1, 0, 0, 0, 0, 1, 32, len(image), 22) + image
        (icons / f"{name}.ico").write_bytes(ico)


if __name__ == "__main__":
    main()
