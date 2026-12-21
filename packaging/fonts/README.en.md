# Bundled audited fonts (A6)

**Tiếng Việt:** [README.vi.md](README.vi.md)

**Updated:** 2026-12-21.

This directory is the canonical P5 font bundle and mirrors the installed layout:
`<install>/share/fonts/pho-fonts.conf` plus `<install>/share/fonts/truetype/pho/*`.

Only the five audited SIL Open Font License 1.1 fonts approved under A6 are included, unmodified
from their pinned upstream releases (release dates, checksums, archive paths and source URLs are in
`SOURCE.txt` and `SHA256SUMS`):

- Noto Sans Symbols 2 v2.008 — `truetype/pho/NotoSansSymbols2-Regular.ttf`
- Noto Sans Symbols v2.003 — `truetype/pho/NotoSansSymbols-Regular.ttf`
- Noto Sans Math v3.000 — `truetype/pho/NotoSansMath-Regular.ttf`
- Noto Sans v2.015 — `truetype/pho/NotoSans-Regular.ttf`
- STIXGeneral v1.1.0 — `truetype/pho/STIXGeneral-Regular.otf` (Reserved Font Name STIX Fonts)

License texts/copyright notices: `licenses/*-OFL.txt` and `licenses/STIX-Font-License-2010.pdf`.
No Microsoft proprietary fonts and no GPL/LGPL/AGPL fonts are included.

`pho-fonts.conf` is the application-font-only Fontconfig configuration used by the core:
the supervisor sets `SAL_NON_APPLICATION_FONT_USE=1` and `FONTCONFIG_FILE=<install>/share/fonts/pho-fonts.conf`,
resolves OpenSymbol/serif/sans-serif aliases to the bundled fonts, and fails closed if the config is
missing rather than falling back to system fonts.

Verify with `python3 -I scripts/check-fonts.py` (run by `scripts/ui-check.sh`).
