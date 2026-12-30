# A4 — Home Font actual control roles

Baseline #85. Supplied Word 365 Home White/Black reference (1920×1032 at 100%) shows a framed Font-family field about 125×24pt and Size about 43×24pt, compact tool glyphs with arrows, and a centered Font caption. PHO before had 100/58pt fields with egui triangle arrows, a left caption, and color/highlight each as a ~60pt composite: small decorative swatch outside the actual oversized blank dropdown arrow. Clicking that icon itself was not a real picker action.

## Scope and behavior

- Font family 120pt and Font size 44pt, 24pt controls with 2pt corner role, 8pt audited Fluent chevron, hover/press and focus style scoped to Font controls. Size remains truthfully disabled/read-only with its available/mixed/unavailable semantic value; no invented sizes/menu or direct size edit.
- Font color and Highlight each a single actual 42×24pt ComboBox with 18pt existing Fluent icon, current swatch strip and 8pt arrow, no idle frame. Whole glyph and arrow target opens the real existing picker. Word has a split repeat-color primary plus menu; PHO preserves existing menu-only semantics.
- Actual five supported Font families and five text/highlight values per menu have left-aligned label/check, palette swatches for real colors and crossed transparent None swatch. Truthful selected/current-value semantics; no fake recent fonts, theme-grid/More Colors palette, unsupported Font Size or Change Case/Text Effects. No dedicated open Word Font menu screenshot supplied; popup uses nearest shared Word menu role.
- Real centered Font caption and dialog launcher on wide/compact pages, same row order, measured dense/all-fit scope and existing typed ownership. 24pt icon targets retained. No core or dependency changes.

## Verification

- Actual measured full/compact group default regular 284pt, dense 280pt (old 320/304). The real 280pt top row now governs the dense width; the exact old 16pt gain expectation is replaced by measured 4pt gain, not a weakened ownership assertion. The group span remains narrower than Word ~312pt due to unavailable split/menu affordances, not smaller glyphs/hits.
- 96 actual picker cases (three pickers × 32 EN/VI White/Black 100/125% 640/900/1100/1920 profiles), unique named current semantics, five genuine checked options, actual 42pt glyph/arrow hit and 120/44pt fields, real left-glyph pointer selection on each supported width, exact one command and no raw editor events. Actual disabled size pointer clicks cannot open fake choices or dispatch. All mature Font and density/retired epoch/caption tests pass.
- Isolated actual Xvfb native before/after at 1920 White/EN, 1100 Black/VI, 640 White/EN. Native glyph-side color pointer opens and selects Red, actual swatch and checked row update and document is marked modified; source unchanged. Real localized Highlight and compact Font family menus verified, all source SHA preserved. [Native comparison](images/visual-polish/live/live-word-polish-font-controls-a4-comparison.png).
- Exact final full security gate PASS: 290 tests (246 UI), Clippy/fmt/fonts/icons/i18n, clang-format/tidy, ASan, sandbox and actual pinned LOK smoke, MSRV/deny. Actual strengthened fidelity corpus 12/12 unchanged golden/receipt checks; exact native Rust build PASS. Hosted checks separate.
