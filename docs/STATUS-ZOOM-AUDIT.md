# Word-style status view and zoom controls

Reference: supplied local Word 365 editor Home Light/Black screenshots, 1920 × 1032 at 100% scale. Word has the labeled Focus control, Read/Print/Web views, then minus / track / plus / percentage. The existing PHO 22-point status bar and its responsive/ownership mechanisms are retained.

## Scope

- The real zoom number field and short slider now stand separately so the **physical order** is minus, slider, plus, editable percentage. Both use the existing 50–300% range and 1%-step editing semantics; the existing ±10%-step toolbar actions and three local presets still work. The track no longer fills its leading part. The two literal +/- stroke glyphs are simple original control geometry, not replacement ribbon magnifier art.
- The existing Focus operation gets a 72-point full-width accessible icon+localized-text hit; Read, Print and Web roles render their original catalog Fluent assets in a 16-point glyph slot and use a neutral selected surface instead of accent-blue pills. Web Layout is still disabled with its original explanation, and no Click action. Focus and Read/Print dispatch only the existing working view operations. All other direct preset actions and local More remain reachable.
- The measured right reservation changes from 440 to 459 points with the new label and tighter 3-point right spacing. The compact metadata/More plan still fits both counts, retains notices and omitted detail, and keeps actual controls bounded. Word's reference has fewer direct status presets; PHO intentionally keeps its existing extra controls, so the total cluster starts farther left than Word. Moving those into a proper menu would require a separate supported-route decision rather than silently removing existing actions.

## Native ink comparison

White, 100% scale. Tight per-role crop, dark ink threshold max RGB <175; values are pixel ink bounds, not the 20-point full height of the hit targets. Existing Fluent silhouettes differ slightly from the reference.

| Role | Word reference | PHO #65 before | PHO after |
|---|---:|---:|---:|
| Focus glyph | 14 × 14 | 8 × 8 | 14 × 14 |
| Read Mode | 13 × 13 | 8 × 6 | 14 × 10 |
| Print Layout | 11 × 14 | 8 × 9 | 12 × 14 |
| Minus | 8 × 1 | 8 × 8 magnifier | 8 × 1 |
| Plus | 8 × 8 | 8 × 8 magnifier | 8 × 9 |

The existing slider thumb remains round, and percentage stays editable in the existing number-field chrome, not a fabricated Word dialog.

## Verification

- Full actual status geometry matrix strengthened to assert the physical ordering and Focus hit width for **56 width/theme/locale/DPI combinations** (640/900/1100/1366/1920, EN/VI, White/Black/Colorful/Dark Gray, 1×/1.25×), preserving the 22-point strip, 20-point hit heights, 13 actual controls and stable/retired route IDs.
- The 18 status tests cover actual pointer ±, keyboard focused minus Space, AccessKit +, slider pointer drag and late release, numeric typing/commit/paste/IME, active presets, Focus text hit, Read/Print/Focus and disabled Web, compact More details, resize/transition/modal/focus-loss fences, and canvas ownership. Disabled transition and Web controls expose no Click action. Actual canvas clicks, resize grips, and source/dirty state remain correct.
- Full `scripts/ui-check.sh`: 247 tests (205 UI), audited fonts/icons, translation, format, lint. Native `cargo build -p pho-docs` passed. Native 640/1100/1920 captures use isolated disposable P0 sample and real local LibreOfficeKit, no user document edits. See [native evidence](images/visual-polish/live/).

No additional backend, online feature, fake Web Layout, or Word artwork is introduced.
