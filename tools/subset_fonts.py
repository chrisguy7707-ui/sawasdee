#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""Make small Korean fonts for the app: keep only the letters it can show.

The full Noto Sans KR fonts (about 4.7MB each) live in tools/fonts-full/ and are not built into
the app. This writes assets/fonts/NotoSansKR-{Regular,Bold}.otf with:
  - every character that appears in src/*.rs (all app text lives there),
  - the 2,350 common Hangul syllables (KS X 1001) and Hangul compatibility jamo, so pasted or
    future text still shows,
  - ASCII, Latin-1, general punctuation, arrows, shapes, CJK symbols, fullwidth forms.
Run it again whenever app text changes (new words, new screens):  python3 tools/subset_fonts.py
Needs fonttools (pip install fonttools).
"""
import pathlib
import sys

from fontTools import subset

ROOT = pathlib.Path(__file__).resolve().parent.parent
FULL = ROOT / "tools" / "fonts-full"
OUT = ROOT / "assets" / "fonts"


def wanted() -> set:
    chars = set()
    for f in sorted((ROOT / "src").glob("*.rs")):
        chars.update(f.read_text(encoding="utf-8"))
    # the 2,350 Hangul syllables of KS X 1001 (EUC-KR rows 0xB0..0xC8)
    for hi in range(0xB0, 0xC9):
        for lo in range(0xA1, 0xFF):
            try:
                chars.update(bytes([hi, lo]).decode("euc-kr"))
            except UnicodeDecodeError:
                pass
    blocks = [
        (0x20, 0x7E), (0xA0, 0xFF), (0x2000, 0x206F), (0x2190, 0x21FF), (0x2460, 0x24FF),
        (0x25A0, 0x25FF), (0x2600, 0x26FF), (0x3000, 0x303F), (0x3131, 0x318E), (0xFF01, 0xFF5E),
    ]
    for a, b in blocks:
        chars.update(chr(c) for c in range(a, b + 1))
    return {c for c in chars if ord(c) >= 0x20}


def main() -> int:
    chars = wanted()
    unicodes = sorted(ord(c) for c in chars)
    for name in ["NotoSansKR-Regular.otf", "NotoSansKR-Bold.otf"]:
        src, dst = FULL / name, OUT / name
        opts = subset.Options()
        opts.layout_features = ["*"]
        opts.name_IDs = ["*"]
        opts.name_languages = ["*"]
        opts.notdef_outline = True
        opts.glyph_names = False
        opts.hinting = False
        font = subset.load_font(str(src), opts)
        sub = subset.Subsetter(opts)
        sub.populate(unicodes=unicodes)
        sub.subset(font)
        subset.save_font(font, str(dst), opts)
        print(f"{name}: {src.stat().st_size:,} -> {dst.stat().st_size:,} bytes")
    print(f"characters kept: {len(unicodes):,}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
