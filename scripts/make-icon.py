#!/usr/bin/env python3
"""Render packaging/hush-pmanager.svg to a multi-size Windows .ico.

Requires: pip install resvg-py Pillow
Usage:    python scripts/make-icon.py
Output:   packaging/hush-pmanager.ico  (256/128/64/48/32/24/16)
"""
import io
import pathlib
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
SVG = ROOT / "packaging" / "hush-pmanager.svg"
ICO = ROOT / "packaging" / "hush-pmanager.ico"
SIZES = [(256, 256), (128, 128), (64, 64), (48, 48), (32, 32), (24, 24), (16, 16)]


def render_png(svg_text: str, size: int = 1024) -> bytes:
    import resvg_py

    for kwargs in (
        dict(svg_string=svg_text, width=size, height=size),
        dict(svg_string=svg_text),
    ):
        try:
            out = resvg_py.svg_to_bytes(**kwargs)
            if out:
                return bytes(out)
        except TypeError:
            continue
    raise RuntimeError("resvg_py.svg_to_bytes API mismatch; check resvg-py version")


def main() -> int:
    if not SVG.exists():
        print(f"missing {SVG}", file=sys.stderr)
        return 1
    from PIL import Image

    png = render_png(SVG.read_text(encoding="utf-8"))
    img = Image.open(io.BytesIO(png)).convert("RGBA")
    ICO.parent.mkdir(parents=True, exist_ok=True)
    img.save(ICO, format="ICO", sizes=SIZES)
    print(f"wrote {ICO} ({ICO.stat().st_size} bytes) sizes={[s[0] for s in SIZES]}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
