#!/usr/bin/env python3
"""Write tray icons with an unread count badge as SVG (1-9 and 9+, dark and
light taskbars). Render them to 16/20/24/32 px PNGs with any SVG renderer,
for example headless Chrome or rsvg-convert.

Usage: python3 scripts/render-tray-badges.py [out_dir]
"""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SRC = ROOT / "assets/brand/src"
OUT = Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "assets/brand/tray/badges"

# The count is what matters at 16 px, so the badge covers most of the icon
# (bottom-right); only the bell's dome and knob stay visible behind it.
BADGE = (
    '<circle cx="158" cy="146" r="98" fill="#E8964A" stroke="{ring}" stroke-width="14"/>'
    '<text x="158" y="150" text-anchor="middle" dominant-baseline="central" '
    'font-family="Segoe UI, Arial, sans-serif" font-weight="800" font-size="{size}" '
    'fill="#1A1208">{label}</text>'
)


def main() -> None:
    OUT.mkdir(parents=True, exist_ok=True)
    for theme, ring in (("dark", "#202020"), ("light", "#F3F3F3")):
        base = (SRC / f"tray-unread-{theme}-taskbar.svg").read_text()
        for label, name in [(str(n), str(n)) for n in range(1, 10)] + [("9+", "9plus")]:
            size = 168 if len(label) == 1 else 118
            svg = base.replace("</svg>", BADGE.format(ring=ring, size=size, label=label) + "</svg>")
            (OUT / f"tray-unread-{theme}-{name}.svg").write_text(svg)
    print(f"wrote {len(list(OUT.glob('*.svg')))} SVGs to {OUT}")


if __name__ == "__main__":
    main()
