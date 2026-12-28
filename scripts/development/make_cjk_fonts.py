#!/usr/bin/env python3
"""Cuts Noto Sans CJK down to the characters the interface uses.

Run it after changing zh.json, ja.json or ko.json. Needs fontTools and
Noto Sans CJK (Debian: fonts-noto-cjk).
"""
import json
import pathlib
import sys

from fontTools import subset
from fontTools.ttLib import TTCollection

ROOT = pathlib.Path(__file__).resolve().parents[2]
SOURCE = sys.argv[1] if len(sys.argv) > 1 else "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc"
FACES = {"zh": "Noto Sans CJK SC", "ja": "Noto Sans CJK JP", "ko": "Noto Sans CJK KR"}
# The names shown in the language menu, and punctuation shared by the three.
ALWAYS = "简体中文日本語한국어。、：；？！（）「」／・"

for code, family in FACES.items():
    text = ALWAYS + "".join(
        json.loads((ROOT / f"shared/localization/{code}.json").read_text()).values()
    )
    font = next(
        f for f in TTCollection(SOURCE).fonts if f["name"].getDebugName(1) == family
    )
    options = subset.Options()
    options.layout_features = []
    cutter = subset.Subsetter(options)
    cutter.populate(text=text)
    cutter.subset(font)
    out = ROOT / f"shared/fonts/NotoSansCJK-{code}.otf"
    font.save(out)
    print(out.name, out.stat().st_size)
