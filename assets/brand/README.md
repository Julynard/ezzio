# Bellhop brand kit

The mark is a desk bell. Its round button is the "ding": orange when a
session is done and unread.

## Colours

| Name | HEX | Use |
|---|---|---|
| Ink | `#16181D` | bell on light backgrounds, app-icon tile |
| Light | `#E6E8EC` | bell on dark backgrounds |
| Ding orange | `#E8964A` | the button only (unread / brand accent) |

Keep orange on the button. Do not colour the whole bell orange except in the
one-colour orange variant.

## Files

| Folder | What |
|---|---|
| `src/` | Masters (SVG, no live text): symbol, small-size cut, colour versions, lockups, tray states, app icon |
| `variants/` | Black, white, orange one-colour, square, favicon and app-icon SVGs, plus PNGs at 64/256/1024 |
| `app/` | `app-icon-1024.png` (source for `tauri icon`) and `icon.ico` (16–256 px, small-size cut) |
| `tray/` | Tray icons for dark and light Windows taskbars, idle and unread, at 16/20/24/32 px |
| `web/` | favicon set, web app icons, `site.webmanifest`, `head-snippet.html` |
| `banner/` | GitHub social preview, 1280×640 |

## Rules

- **Small sizes (32 px and below):** use the `-small` cut. It has a wider gap
  between dome and base, a thicker stem and a bigger button.
- **Clear space:** at least the button's diameter on every side.
- **Minimum size:** 16 px for the symbol, 96 px wide for the lockup.
- **Tray:** the idle icon has a grey button; the unread icon has an orange
  button. The app draws the unread count badge itself.
- **Don't:** stretch, rotate, add shadows or gradients, outline the bell, or
  put the colour bell on a busy photo.

## Fonts

The wordmark is Space Grotesk SemiBold (600), converted to outlines. Space
Grotesk is licensed under the SIL Open Font License 1.1; see
`src/SpaceGrotesk-OFL.txt`. UI text uses Inter.

## Status

The name and mark have only had a preliminary web check, not a professional
trademark search.
