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

# The bell shrinks into the top-left so it stays recognisable, and the badge
# sits bottom-right in red (notification red, white count), big enough to
# read at 16 px.
BELL_SCALE = 0.72
BADGE = (
    '<circle cx="184" cy="184" r="72" fill="#E5484D" stroke="{ring}" stroke-width="12"/>'
    '<text x="184" y="184" text-anchor="middle" dominant-baseline="central" '
    'font-family="Segoe UI, Arial, sans-serif" font-weight="800" font-size="{size}" '
    'fill="#FFFFFF">{label}</text>'
)

# Taskbar overlay (drawn by Windows at 16 px over the taskbar button): like
# Teams, a red circle filling the whole square and a number about half its
# height. (`ring` is unused now; dark and light files are kept per theme.)
OVERLAY = (
    '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 256 256">'
    '<circle cx="128" cy="128" r="128" fill="#E5484D"/>'
    '<text x="128" y="{y}" text-anchor="middle" dominant-baseline="central" '
    'font-family="Segoe UI, Arial, sans-serif" font-weight="600" font-size="{size}" '
    'fill="#FFFFFF">{label}</text></svg>'
)


def main() -> None:
    OUT.mkdir(parents=True, exist_ok=True)
    for theme, ring in (("dark", "#202020"), ("light", "#F3F3F3")):
        base = (SRC / f"tray-unread-{theme}-taskbar.svg").read_text()
        for label, name in [(str(n), str(n)) for n in range(1, 10)] + [("9+", "9plus")]:
            size = 150 if len(label) == 1 else 104
            head, rest = base.split(">", 1)
            bell = rest.rsplit("</svg>", 1)[0]
            svg = (
                f'{head}><g transform="scale({BELL_SCALE})">{bell}</g>'
                + BADGE.format(ring=ring, size=size, label=label)
                + "</svg>"
            )
            (OUT / f"tray-unread-{theme}-{name}.svg").write_text(svg)
    for old in OUT.glob("overlay-*"):
        old.unlink()
    for theme, ring in (("dark", "#202020"), ("light", "#F3F3F3")):
        for label, name in [(str(n), str(n)) for n in range(1, 10)] + [("9+", "9plus")]:
            # Like Teams: the number about half the circle's height, with room around it.
            size = 170 if len(label) == 1 else 124
            (OUT / f"overlay-{theme}-{name}.svg").write_text(OVERLAY.format(ring=ring, size=size, y=128, label=label))
    print(f"wrote {len(list(OUT.glob('*.svg')))} SVGs to {OUT}")


if __name__ == "__main__":
    main()
