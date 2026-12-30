# A4 — Home Paragraph two-row command order

Baseline #84 (line spacing actual 38pt Fluent glyph dropdown). Supplied Word 365 Home reference (1920×1032, 100%, White) shows seven visible roles in each row: bullets, numbering, multilevel, decrease/increase indent, sort, marks; then left/center/right/justify, line spacing, shading, borders, with one bottom-right dialog launcher and centered caption. Word has real split/menu arrows on several controls; PHO does not currently implement all these variants.

## What changed

- Same reference reading order on full and adaptive pager groups, with two logical rows, 6pt extra inter-cluster spacing and existing real 24pt icon hit roles/38pt line-spacing ComboBox. Existing Fluent SVG choices and command/state handling retained.
- One actual dialog launcher replaces the redundant second ribbon dialog icon. CommandId::ParagraphDialog remains implemented and available to QAT/command search; the existing actual modal is unchanged. Existing unavailable multilevel list, sort, shading and borders remain honestly disabled, with original reasons; no fake option arrows or invented backend.
- Same centered real caption + launcher on wide and compact pages; measured actual group 218pt, with all-fit distinct observed epoch and same actual measured baseline pager group. Existing whole-group packing, stale focus/ID fences and popup ownership retained. Unlike Word's ~251pt group, PHO stays narrower because several genuine split controls are missing, not because glyphs or hits were shrunk or fake space added.
- Real reading order means five enabled top-row tools and four alignment tools now precede the Line Spacing combo. Updated the old fixed traversal-count assertion by exactly those nine stops; actual key ownership/leak/dispatch assertions remain intact.
- Inherits #83 portable C++ include guard repair only (hosted newer clang-tidy portability lint); no core behavior modification in this UI pass.

## Verification

- Independent 32-case actual geometry/AT matrix (EN/VI × White/Black × 100/125% × 640/900/1100/1920) verifies explicit reference order, individual bounded/unclipped hits, disabled state, line-spacing selection, actual centered caption, one real launcher, absent redundant icon, four real spacing choices, actual launcher open and Escape close at all four widths, no raw editor event leakage and source unchanged.
- Existing 64-profile measured actual all-fit threshold geometry matrix now checks equal measured scope widths, same genuine row order, actual caption/launcher, distinct hits, physical page and unchanged zoom; exact real wide retired popup, AT caption, keyboard/held/canvas/shortcut tests retained. Unrelated Font/Clipboard paths continue to use measured real group widths and unchanged handlers.
- Native evidence and exact final full gate recorded below.
- Isolated Xvfb actual native before/after 1920 White/EN, 1100 Black/VI and 640 White/EN through the actual pager. Real pointer opens the lower-row dropdown in each case (current 1.0, four actual choices); screenshots verified, no source SHA changed. [Native comparison](images/visual-polish/live/live-word-polish-paragraph-rows-a4-comparison.png).
- Exact full security gate PASS: 289 tests (245 UI), Clippy/fmt/fonts/icons/i18n, C++ clang-format/tidy, ASan, sandbox/actual pinned LOK smoke incl pointer selection and Find/Replace, MSRV/deny. Strengthened actual fidelity 12/12 with unchanged golden/receipt assertions; exact native Rust build PASS. Hosted checks remain separate.
