# A1 — Insert Table: compact numeric form and actual step controls

Baseline #72 patched tip `6ef4feb`; supplied native Word 365 `word-dialog-insert-table-light.png` and `word-dialog-insert-table-dark.png` both show a light approximately **232×268** legacy modal at 100%. PHO's prior actual 640×480 modal is **392×206**, with rows above columns, labels above fields, a blue Insert and ghost Cancel and dark scrim. The new native modal is approximately **236×254** with no visual scrim but the same modal input gate. Native reference and PHO are not claimed pixel-identical.

| Role | Word / baseline gap | PHO after |
|---|---|---|
| Table size | Word columns then rows; aligned label/number fields | Two columns-first/rows-second aligned controls, preserve actual PHO defaults 3 columns × 2 rows and the 1–20 bound |
| Numeric control | Word ~76×20 field with two small spinner halves | 58×24 text field + adjoining 18×12 click targets, audited Fluent Up/Down glyphs, neutral border, hover/pressed/focus/disabled; associated field labels and distinct accessible button names |
| Footer | Word ~74×22 neutral bordered OK/Cancel vs PHO blue Insert + ghost Cancel | shared 74×24 neutral rectangular dialog action buttons, actual focused field; plain Enter from a number field submits, Cancel/title close win competing confirmation |
| AutoFit | Word three radio choices and remember defaults supported there | PHO core has no corresponding real feature; a truthful concise explanation in this section, no fake radio/checkbox. The shorter overall dialog is intentional |

Spinner pointer, AccessKit and focused Up/Down change only the local draft; invalid typed values are not silently clamped. Boundary or invalid-state arrows are disabled; OK still uses current validated table insert, retaining the form and displaying an actual Notice on invalid submission. No change to core commands, Insert Picture or saved input defaults. Native Windows picker remains a distinct B1 milestone.

## Verification

- Actual 40-way geometry matrix: five viewport sizes × EN/VI × White/Black × 1×/1.25×. Associated field labels and nonoverlapping spin controls, ordered footer and fully painted borders within viewport/modal clip; direct helper boundary tests.
- Actual compact synthetic-bridge pointer/keyboard/AccessKit test: spinner 3→4, rows 2→1, focused Up 4→5 then Enter submits exactly one existing InsertTable command with 5×1 argument. Boundary, invalid typed 21, notice dismissal + correction, competing AT Cancel/OK in both orders tested; no source writes. A regression initially found a stray Enter key-up sent after the confirmed modal closed. Dialog-origin raw press ownership now retains only its matching release, does not adopt repeating canvas-origin keys, and traced raw document key/text/mouse count remains unchanged.
- Actual native baseline and candidate 640×480, 1100×800 and 1920×1032, candidate Black/EN and compact Black/VI. [Matched before/after](images/visual-polish/live/live-word-polish-table-dialog-comparison.png). No Word assets copied. Native screenshot build is the same visual candidate; the subsequent source-only event-ownership fix has no drawing changes and is covered by the actual trace regression.

Full local `scripts/ui-check.sh`: 264 tests (222 UI), formatting/lint and font/icon/i18n gates passed. Native build passed, `scripts/check-msrv.py` and fresh online `cargo deny --locked check` passed with patched lock unchanged. C++ tools unavailable locally (no C++ changes), remote CI authoritative and pending. No merge.
