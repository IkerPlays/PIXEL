#!/usr/bin/env python3
"""Generates the free starter assets offered by the web asset store (all CC0)."""
import json
import math
import pathlib
import random
import struct
import wave
import zipfile

from make_icons import ROOT, png

OUT = ROOT / "web/store/files"
catalog = []


def add(file, name, category, apps, es, en):
    catalog.append({"file": f"store/files/{file}", "name": name, "category": category,
                    "apps": apps, "license": "CC0-1.0", "es": es, "en": en,
                    "bytes": (OUT / file).stat().st_size})


def palette(slug, name, colors, es, en):
    body = "".join(f"{int(c[0:2], 16)} {int(c[2:4], 16)} {int(c[4:6], 16)}\t#{c}\n" for c in colors)
    (OUT / f"{slug}.gpl").write_text(f"GIMP Palette\nName: {name}\n#\n{body}")
    add(f"{slug}.gpl", name, "palette", ["Draw", "Motion"], es, en)
    catalog[-1]["colors"] = [f"#{c}" for c in colors]


def texture(slug, name, size, shade, es, en):
    random.seed(slug)
    pixels = bytearray()
    for y in range(size):
        for x in range(size):
            v = max(0, min(255, int(shade(x, y))))
            pixels += bytes((v, v, v, 255))
    (OUT / f"{slug}.png").write_bytes(png(size, size, pixels))
    add(f"{slug}.png", name, "texture", ["Draw", "Video"], es, en)


def sound(slug, name, seconds, sample, es, en):
    random.seed(slug)
    rate = 22050
    with wave.open(str(OUT / f"{slug}.wav"), "wb") as w:
        w.setnchannels(1)
        w.setsampwidth(2)
        w.setframerate(rate)
        data = (max(-1.0, min(1.0, sample(i / rate))) for i in range(int(rate * seconds)))
        w.writeframes(b"".join(struct.pack("<h", int(v * 32000)) for v in data))
    add(f"{slug}.wav", name, "audio", ["Audio", "Video"], es, en)


def plugin(folder, name, es, en):
    source = ROOT / "plugins/examples" / folder
    with zipfile.ZipFile(OUT / f"plugin-{folder}.zip", "w", zipfile.ZIP_DEFLATED) as z:
        for f in ("plugin.toml", "filter.wat"):
            info = zipfile.ZipInfo(f"{folder}/{f}", (2026, 1, 1, 0, 0, 0))
            z.writestr(info, (source / f).read_bytes())
    add(f"plugin-{folder}.zip", name, "plugin", ["Draw"], es, en)


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    palette("palette-sunset", "Sunset", ["2b1b3d", "6b2d5c", "b83b5e", "f08a5d", "f9ed69"],
            "Cinco tonos cálidos de atardecer.", "Five warm evening tones.")
    palette("palette-forest", "Forest", ["0b2b26", "235347", "3b7a57", "8eb69b", "daf1de"],
            "Verdes de bosque para fondos.", "Forest greens for backgrounds.")
    palette("palette-arcade", "Arcade 8", ["14141c", "e8e8ee", "ff4d5a", "ffc23d", "2fd08a", "3d8bff", "b46bff", "ff8ac4"],
            "Ocho colores vivos para pixel art.", "Eight vivid colors for pixel art.")
    texture("texture-paper", "Paper grain", 256, lambda x, y: 236 + random.gauss(0, 7),
            "Grano de papel suave.", "Soft paper grain.")
    texture("texture-halftone", "Halftone", 256,
            lambda x, y: 30 if math.hypot(x % 16 - 8, y % 16 - 8) < 2 + 5 * x / 256 else 245,
            "Trama de puntos degradada.", "Graded dot screen.")
    texture("texture-scanlines", "Scanlines", 256, lambda x, y: 40 if y % 4 < 2 else 90,
            "Líneas de barrido retro.", "Retro scanlines.")
    sound("sfx-blip", "UI blip", 0.15, lambda t: math.sin(2 * math.pi * 880 * t) * math.exp(-t * 28),
          "Pitido corto de interfaz.", "Short interface beep.")
    sound("sfx-coin", "Coin", 0.4,
          lambda t: (1 if math.sin(2 * math.pi * (988 if t < 0.08 else 1319) * t) > 0 else -1) * 0.35 * math.exp(-t * 7),
          "Moneda de videojuego.", "Video game coin.")
    sound("sfx-whoosh", "Whoosh", 0.7,
          lambda t: random.uniform(-1, 1) * math.sin(math.pi * t / 0.7) ** 3 * 0.5,
          "Transición de aire.", "Air transition.")
    plugin("invert", "Invert colors plugin", "Filtro de PIXEL Draw que invierte los colores.", "PIXEL Draw filter that inverts colors.")
    plugin("grayscale", "Grayscale plugin", "Filtro de PIXEL Draw para escala de grises.", "PIXEL Draw grayscale filter.")
    (ROOT / "web/data/assets.json").write_text(json.dumps(catalog, indent=1, ensure_ascii=False) + "\n")


if __name__ == "__main__":
    main()
