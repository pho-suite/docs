# Word-style Insert ribbon and quick table matrix

Reference: local Word 365 desktop build 2611 / 20625.20262, 1920 × 1032, 100% Windows scaling, White. The supplied editor reference shows classic large Insert tools and Table dropdown; there is no matching open Table-menu capture in the supplied pack, so the matrix is a familiar responsive implementation, not a pixel-for-pixel reconstruction of that popup. No Word image or artwork is shipped.

## Scope and real capabilities

- All six existing registry commands remain, regrouped visually with centered captions and existing 32-point large-glyph role. Pages now follows Word's Cover Page, Blank Page, Page Break order with two-line labels. Cover Page, Blank Page and Link retain original disabled state/reason. Pictures deliberately opens the real local-image path dialog directly; no fake cloud source picker. Page Break remains the same engine action.
- Table opens a 10 columns × 8 rows quick matrix with 22-point independent hit boxes, visible dimension heading and rectangular highlight on pointer hover or keyboard focus. Space opens, arrows choose, Enter inserts; Tab jumps from matrix to Insert Table… rather than traversing 80 controls. Accessible labels explicitly name columns and rows; clicking any cell inserts the same dimensions.
- Every quick pick routes through the existing `DocumentWindow::insert_table(columns, rows)` validation (1..=20 per dimension), using the existing `.uno:InsertTable` engine command. The existing dialog remains available via Insert Table… for arbitrary 1..=20 values and command search continues to open it directly. No new backend and no live document preview is advertised; the matrix itself previews dimensions.
- Popup owns its keyboard and pointer gestures; Escape beats a concurrent stale AT cell, click-away cannot edit the canvas or activate Page Break underneath, reopened grid generations do not recycle stale IDs. A fresh Page Break still works.
- Native Black inspection found initial subtle cell boundaries too faint. Dedicated semantic edge token has at least 3:1 contrast against the raised surface in White, Black, Dark Gray and Colorful, with selected/focus edge contrast separately tested. White 3.03:1, Black 4.33:1, Dark Gray 3.83:1. No global theme change or SVG modification.

## Measured native glyph ink

White screenshots at 100% scale; tight glyph rectangles, pixels with max RGB <235 or spread >18 count as ink. Aspect and stroke differences reflect existing Fluent silhouettes, not copied Word art.

| Control | Word reference | PHO before (#61) | PHO after |
| --- | ---: | ---: | ---: |
| Cover Page | 21 × 28 | 14 × 16 | 22 × 28 |
| Blank Page | 21 × 28 | 14 × 16 | 22 × 28 |
| Page Break | 29 × 27 | 16 × 18 | 26 × 28 |
| Table | 28 × 28 | 16 × 16 | 24 × 24 |
| Picture(s) | 28 × 21 | 16 × 16 | 24 × 24 |
| Link | 28 × 20 | 16 × 8 | 28 × 14 |

Pages group's right edge: Word x157; PHO before x294; final x156. The Table glyph center is approximately x187, the same as Word. Disabled inputs in PHO are intentionally muted, unlike enabled Word reference controls.

## Verification

Implementation `f21651c`, contrast correction `8007bb6`. Full `scripts/ui-check.sh`: **241 tests (199 UI + 42 other)** pass, fmt, Clippy, translation/font/icon audits.
- Actual UI test covers six controls and their original availability, large hit geometry at 640/1100/1920, EN/VI, White/Black, 100%/125%. Existing full all-width accessibility/geometry matrix passes.
- Actual grid test covers 80 accessible cells at both 1920 × 1032 and 640 × 480, hit rects 22 × 22 with no clipping/overlap; hover 5×4, keyboard navigation 3×2 while pointer stays at old cell, direct AccessKit 2×3, exact synthetic backend arguments and one dispatch each; Tab to advanced dialog, cancel, local Picture dialog, Escape/stale, click-away body/canvas and fresh Page Break. Source bytes remain unchanged.
- Native screenshots below run real cached LibreOfficeKit on isolated copies of hello.docx. Fixed review capture opens the actual menu without selecting any cell. Interaction verification uses the real egui entry point with synthetic bridge traces, not manual OS input or an edit to a real user document. Closed captures predate the grid-only contrast correction; the final open capture displays corrected grid edges and the same closed ribbon.

| Before | White after |
| --- | --- |
| ![Before Insert](images/visual-polish/live/live-word-polish-insert-before.png) | ![After Insert](images/visual-polish/live/live-word-polish-insert-white.png) |

| Open table matrix, White | Open table matrix, Black Vietnamese |
| --- | --- |
| ![White grid](images/visual-polish/live/live-word-polish-insert-grid-white.png) | ![Black Vietnamese grid](images/visual-polish/live/live-word-polish-insert-grid-black-vi.png) |

| 1100 × 800 | 640 × 480 open matrix |
| --- | --- |
| ![Compact Insert](images/visual-polish/live/live-word-polish-insert-compact.png) | ![Narrow grid](images/visual-polish/live/live-word-polish-insert-grid-narrow.png) |

Remaining gaps: more Word Insert commands pending backend support, native picture file chooser rather than path-entry dialog, exact icon silhouette/outline weight, live table preview and related rich editing features. This is a scoped polish of the available Insert UI.
