# Ribbon icon hierarchy calibration

Scope: the measured Home Clipboard and Layout Page Setup controls in Word 365 desktop, build 2611 (20625.20262), from the local review pack at 1920 × 1032, Windows 100% display scaling (Word White). Compared against native PHO Docs Pop!_OS X11 at 1920 × 1032, fixed capture state, the same isolated seed document, 100% document zoom and 1 px/pt screenshot scale. Word images stay in the local review pack; no Microsoft artwork was imported.

## Measured ink bounds

The table reports visible glyph ink, not hit targets, using tight per-glyph regions in the white ribbon; pixels with maximum RGB channel below 235 or channel spread over 18 count as ink. Slight antialiasing differences are expected. The disabled PHO Margins glyph is intentionally muted, unlike Word's enabled Margins.

| Control | Word reference (px) | PHO before (#58) | PHO after |
| --- | ---: | ---: | ---: |
| Home Paste | 27 × 30 | 16 × 18 | 24 × 28 |
| Home Cut | 10 × 16 | 12 × 14 | 12 × 14 |
| Home Copy | 16 × 16 | 14 × 14 | 14 × 14 |
| Layout Margins | 23 × 28 | 14 × 16 | 22 × 28 |
| Layout Orientation | 28 × 28 | 14 × 18 | 22 × 28 |
| Layout Size | 22 × 28 | 18 × 18 | 30 × 28 |
| Layout Breaks | 15 × 15 | 16 × 18 | 14 × 16 |

The large icons now have a 32-point slot and the inline Breaks icon an 18-point slot, with an 8-point dropdown arrow. Existing Fluent SVG silhouettes differ from Word, so ink widths and strokes are not exact; e.g. Orientation is narrower and Size wider. We retain Fluent regular strokes rather than stretching or copying proprietary artwork. Cut/Copy and the other already compact Home controls are not globally scaled. The three Layout large controls remain stacked; Breaks is an inline menu in the top lane, as in Word. Margins is disabled exactly once to avoid double-faded paint but still gives its real unsupported reason.

The Layout large control centers move from roughly 60/168/265 to 46/126/195 px. The Word reference is 42/101/155 px; the remaining gap includes differing label/arrow placement and padding. Home Clipboard is narrower, and a measured Vietnamese 1920px case now fits the wide ribbon (original measured width 1870.53, room 1872). The original adaptive/full-fit route logic is untouched; threshold matrix assertions still check the actual measured threshold and both sides at all sizes rather than hard-coding the old Vietnamese width result.

## Verification

- Full `scripts/ui-check.sh`: 234 passing tests (192 UI; 42 other), fmt, Clippy, fonts, translations and icon provenance audit. Test directly verifies actual AccessKit hit bounds for Home Paste/Cut/Copy and Layout large/inline buttons, 640 and 1920 widths, 1× and 1.25× display scale; large controls are at least 40×58 points, Breaks at least 40×24, no overlaps. Existing menu tests still exercise real pointer and keyboard/AccessKit activation, Escape and click-away isolation; all clipboard routing and adaptive geometry matrix tests pass.
- Native captures below use the actual cached LibreOfficeKit bridge, isolated sample copy and state; no user documents changed.
- No new commands or SVG assets. No unsupported Layout actions added.

| Home before | Home after |
| --- | --- |
| ![Before Home](images/visual-polish/live/live-word-polish-ribbon-metrics-home-before.png) | ![After Home](images/visual-polish/live/live-word-polish-ribbon-metrics-home-white.png) |

| Layout before | Layout after |
| --- | --- |
| ![Before Layout](images/visual-polish/live/live-word-polish-ribbon-metrics-layout-before.png) | ![After Layout](images/visual-polish/live/live-word-polish-ribbon-metrics-layout-white.png) |

| Layout Black | Layout 1100 × 800 |
| --- | --- |
| ![Black Layout](images/visual-polish/live/live-word-polish-ribbon-metrics-layout-black.png) | ![Compact Layout](images/visual-polish/live/live-word-polish-ribbon-metrics-layout-compact.png) |

Remaining: exact outline weight, label below arrow/stack alignment, other ribbon tabs' per-function roles, unsupported Page Setup controls, and group-caption position. This is a calibrated hierarchy pass, not pixel-identical overall parity.
