# A3 — Read-only actual-twip ruler scale

Baseline #79 (`735bf65`). Supplied Word `word-panes-rulers-light.png` (1920 × 1032) shows a numbered ruler with eighth-/quarter-/half-inch marks and rotated numbers left of the actual page. The dark screenshot has Ruler unchecked; it is a theme reference, not an exact dark ruler state. PHO before had only one unlabeled tick per inch (native 100% zoom spacing 96pt), vertical scale painted over the entire strip, and an unverified pair of margin marker lines if a nonzero callback ever arrived.

## Correct geometry, truthful boundaries

Both original and initialized pinned LibreOfficeKit actual sample callbacks were checked directly (open, render, click, SelectAll/state). Both horizontal and vertical callbacks reported `margin1=0, margin2=0, pageWidth=0`; no margin/tab/page-boundary geometry is available. Retain raw metric handling for future evidence, but do not paint invented margin lines, content-origin zero, indent handles, shaded margin lanes, tab-selector buttons or per-page reset. The actual scale is labeled as the **rendered document extent**, not Word's true page-margin ruler. No backend, selected-word-count inference, document geometry, zoom formula, input command or lock change.

- Use exact 1440 twips/inch → 96 logical points at current 100% zoom, derive subdivision positions with current zoom. Eight divisions at ordinary 50–300%, coarsen only when a minor tick would be under six points. Major labels every whole inch and distinct half-quarter-minor reaches; 10pt bounded labels, rotated vertical numbers. Both strips use existing theme chrome/raised/border tokens.
- Clip to actual rendered extent and ScrollArea viewport; vertical scale must not extend into the horizontal scrollbar, status or offscreen page. Tick indices start at the actual original document extent and never reset to zero when scrolling. Keep exact old real Ruler and Vertical Ruler toggles and Page Width/zoom behavior.
- Read-only AccessKit Label surfaces carry truthful localized tooltip, no click/mutation role. Existing raw canvas routing remains isolated: pointer on rulers cannot select/modify document; actual canvas pointer remains functional.

## Verification

- Numeric tests verify 33 ticks for a 4-inch range at 100%, correct 96pt whole-inch labels and quarter/half/minor levels, 50/75/100/125/200/300% zoom, exact absolute origin after clipping, bounded invalid geometry, vertical visible intersection. Existing ruler alignment/zoom tests retained.
- Actual UI/AccessKit exact ruler surface IDs at 640/1100/1920 (not duplicate ribbon text), actual pointer click on both ruler strips produces zero raw key/text/mouse; genuine canvas click produces the expected engine request. Actual two-axis egui ScrollArea wheel events change the painted number labels from 0 to later absolute indices without raw document input; source bytes unchanged.
- Native actual before/after White EN 1920 and 640, Page Width 64% at 640, Black VI at 1100. The 100% compact ruler shows whole labels 0–5, 64% shows 0–8 with ~61pt spacing, and rotated vertical marks remain legible. Desktop clean recapture used a uniquely named background fixture (restored previous focus), retained screenshots only show actual sample unmodified. Every copied fixture source SHA-256 matches original sample. [Native comparison](images/visual-polish/live/live-word-polish-ruler-scale-a3-comparison.png).

The actual pinned callback has no authoritative page margins or vertical page geometry, so Word's true content-zero ruler and draggable margin controls remain backend prerequisites. Next A3 actual local Print/PDF preview workflow or supported auxiliary view chrome, with no printer/preview fabrication.

Exact local `scripts/ui-check.sh`: **282 tests (240 UI)** plus formatting/Clippy/fonts/icons/i18n PASS. `scripts/check-msrv.py`, fresh online `cargo deny --locked check` and native build PASS. Sequential full unchanged fidelity corpus against exact #79 sanitizer core **12/12 PASS**; no C++ or dependency-lock changes. Hosted CI remains authoritative (local clang-format/tidy unavailable; inherited corpus gate unchanged). No merge.
