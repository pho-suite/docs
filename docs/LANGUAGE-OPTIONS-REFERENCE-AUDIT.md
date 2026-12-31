# Language Options reference polish

Reference: user's local Word Language screenshot; kept private and not
included. Actual native Word display-language inset is approximately
475 × 180 pixels at the supplied desktop scale. Word also offers installed
language ranking, download/add/reorder and authoring/proofing controls.
PHO has a single local interface-language preference, not a ranking.

Before (#120), three small horizontal pill buttons display System, English,
Tiếng Việt. After: the same three actual choices are in a measured neutral
inset (desktop native 476 × 184, row 24 logical pixels; compact native
405 × 82) with actual selected, hover, pressed and keyboard-focus states.
Actual existing Fluent Language glyph, correct White/Black tokens, and the
existing unsupported authoring checkbox remain. No Add/reorder/download,
new proofing backend, or fabricated language entries. The native inset is
34 pixels higher than the Word reference, reflecting different header and
documentation text; 4 pixels taller from frame margins. No exact parity
claim for unsupported sections. Compact 640 logical at 96/120 DPI keeps
all choices and both actual footer actions visible.

Actual headless pointer, keyboard, AT and 24 geometry profiles verify
selected state, row bounds, staged Cancel/OK, actual locale apply, source
unchanged and zero raw document input. Native initially disclosed missing
pointer-focus acquisition on a selected row, so the exact primary-pointer
row now requests focus; no global input or core change. The final actual
native script confirms pointer→Up/Down/Enter and staged Vietnamese selection,
original preference bytes until OK, actual Vietnamese ribbon repaint and
exact synthetic source bytes. Black VI at 120 DPI selects English, then
actual Cancel preserves exact original preference and source bytes. Native
`python3 -I scripts/native-language-options-check.py --app ... --bridge ...
--lo-program ... --evidence ...` PASS; uses private Xvfb only. Existing
portable gate unchanged. No user reference pixels or real user file paths
are included in the committed comparison.

![Synthetic native before and after](images/visual-polish/live/live-word-polish-language-options-comparison.png)

Exact final local unchanged gate PASS: 334 Rust tests including 289 UI,
C++ lint/sandbox/smoke, dependency advisories/bans/licenses/sources,
fidelity12/12. Equivalent Clippy let-chain correction followed by exact
rebuild and second native script PASS.
