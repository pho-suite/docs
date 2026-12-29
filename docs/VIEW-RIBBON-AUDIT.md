# View ribbon Word-style hierarchy

Reference: local Word 365 Desktop build 2611 / 20625.20262 captures at 1920 × 1032, Windows 100% display scale (White and Black). Word screenshots stay in the review pack; no Microsoft asset or pixel is shipped in the repository. PHO captures use native Pop!_OS X11, the local LibreOfficeKit engine, the same isolated seed document, 100% zoom, and the review-only View capture state.

## Visual and functional scope

- Before (#59): seven Views and five Zoom tools are icon-only, six other existing controls have labels. After: all 18 real commands are labelled, in six distinct, centered-caption groups: Views, Immersive, Show, Zoom, Window, Page Navigation. No new engine command, no feature claiming backend support where absent.
- Read Mode and disabled Web Layout use a 32-point large glyph slot; Outline and Draft are smaller inline tools; Focus is in a separate Immersive group. Reset zoom displays 100% (its existing action), page presets and +/- are labelled smaller tools.
- Show uses four real, state-bound accessible checkboxes: Ruler, Vertical Ruler, Navigation Pane, and Styles Pane. Three controls fit at a 24 px row pitch, with the PHO-specific Styles Pane in a second column. Captions stay clear.
- Side-by-Side/Split refer to PHO's independent synchronized window/pane views, not Word's unrelated horizontal page movement. They stay disabled in Window. Web Layout, Go To Page and Page Gaps also retain original disabled reasons. No fake Print Layout, macros, gridlines, immersive reader, multiple pages or editing capabilities were added.
- Focus/keyboard ownership on a full-fit View ribbon follows the existing compact route, preventing navigation keys from becoming raw document editing input. Existing wide Home ownership logic stays unchanged.

## Measured glyph ink bounds

White 100%-scale screenshots, tight per-glyph regions, pixels with max RGB <235 or channel spread >18 count as ink. Antialiasing and Fluent silhouettes differ from Word.

| Control | Word reference | PHO before | PHO after |
| --- | ---: | ---: | ---: |
| Read Mode | 29 × 25 | 14 × 12 | 28 × 22 |
| Focus | 28 × 28 | 14 × 14 | 28 × 28 |
| Outline | 16 × 14 | 12 × 14 | 12 × 16 |
| Draft | 16 × 14 | 14 × 14 | 16 × 16 |
| 100% | 27 × 30 | 14 × 14 | 27 × 28 |
| Ruler | 13 × 13 checkbox | 10 × 18 icon | 12 × 12 checkbox |

Word Show center pitch is about 25 px; final PHO row centers are y94/118/142, 24 px pitch. Exact silhouette, stroke, spacing, missing Word controls and narrow top tab overflow remain distinct gaps; this is not a pixel-identical full product claim.

## Verification

- Implementation `d1ddac6`: full `scripts/ui-check.sh` passes 236 tests (194 UI, 42 other); fmt, Clippy, i18n, font and pinned Fluent icon audits. No icon asset changes.
- New actual View UI regression at 1920 and 640 verifies checkbox AccessKit role/state, AT toggle, keyboard Space and physical pointer activation; 100% reset, Fit Page and Page Width execute existing routes; five unavailable controls remain disabled; no raw canvas input, no source changes. It asserts Navigation Pane hit target clears the Show caption. Registry preserves all 18 commands exactly once.
- Existing full ribbon accessibility/geometry matrix now includes checkbox names resolved through their AccessKit label relations, verifies non-clipped leaves and all groups across 640/900/1100/1366/1920 and 3200, English/Vietnamese, White/Black, 100%/125%. Actual-group count is updated to 26 after two new group containers, not new commands.
- Native screen evidence below, not a mockup. 1100px still fits all controls; 640px uses the real pager. The existing narrow title/tabs overflow remains outside this scope.

| Before | White after |
| --- | --- |
| ![Before View](images/visual-polish/live/live-word-polish-view-before.png) | ![White View](images/visual-polish/live/live-word-polish-view-white.png) |

| Black after | 1100 × 800 |
| --- | --- |
| ![Black View](images/visual-polish/live/live-word-polish-view-black.png) | ![1100 View](images/visual-polish/live/live-word-polish-view-compact.png) |

![640 × 480 narrow View](images/visual-polish/live/live-word-polish-view-narrow.png)
