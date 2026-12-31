# Word-style File navigation rail

Reference: supplied Word 365 File/Info Light and Dark captures at 1920 × 1032, 100% scale. The reference has an approximately 160 px rail, 40 px row pitch, full-width selected outline with a narrow blue leading stripe, Back above the pages, a separator before Info, and Account/Options at the bottom. No Word screenshot or proprietary artwork is shipped.

## Changes and measurements

| Role | Word reference | PHO #64 before | PHO after |
|---|---:|---:|---:|
| Rail width | 160 px | 168 px | 160 pt |
| Page row pitch | 40 px | about 22 px | 40 pt |
| Selected outline | x1–159, y269–309 (Info) | label-sized filled pill | x1–158, y271–309 (Info) |
| Back arrow centre | x25, y69 | text button in title bar | x25, y64 |

- Actual row allocation is also the hit/accessibility region: 159-point desktop row or a slightly narrower compact row reserving the scrollbar. Selected outline and leading accent are separate from keyboard focus ink. Hover/pressed states use the existing Office tokens. Existing Fluent-compatible icon mappings remain untouched; the Back arrow uses the existing glyph inside an unfilled circle.
- Back moves from the document File titlebar into the top of the rail (same leave-Backstage action, full 48-point hit row, accessible Back name and tooltip). PHO's own app mark appears in the titlebar. The inner content gutter compensates for the 8-point rail-width reduction, preserving the #64 content's measured position.
- Preserve the complete existing Backstage registry and availability rules, with the existing local Recent destination rather than inventing Word Share/Close/cloud entries. Account remains genuinely disabled with an explanation. Options continues to open the existing staged preferences modal; Save, Save As, Print and Export PDF retain their actual route and crash-disabled rule.
- A compact rail keeps Back and the bottom Account/Options footer fixed, scrolls just the main destinations, and uses a persistent narrow scrollbar when overflowing, without dimming enabled commands at the clip edge. The selected or newly keyboard-focused offscreen row is revealed immediately, not by a distracting scroll jump for already-visible rows.
- Plain Escape in File returns to the editor, respecting active document modals; Craft's retained window intent and raw egui path are handled. Backstage-origin navigation key/pointer release is isolated from the document canvas.

## Verification

- Actual full-row AccessKit tree and hit geometry at 640/1100/1920 in EN/VI and White/Black (1×/1.25×). Four engine-dependent rows remain disabled when the core is stopped. Back and Options stay visibly actionable even when the destination list overflows.
- Actual pointer click in the row's trailing empty space navigates Info; Tab advances from Home to New; Space activates it. Physical wheel scroll exposes Export PDF, and AT focus brings that offscreen row into view without moving the pinned footer; Enter opens the actual Export PDF panel. Disabled Account cannot dispatch, AT Options opens its modal and Escape cancels it, keyboard Back and File Escape return to editor without raw key/text/mouse leakage or source modification. Existing Info snapshot, responsive status and modal tests remain intact.
- Full gate `scripts/ui-check.sh`: 247 tests (205 UI), format, lint, translation, audited font/icon checks. Native `cargo build -p pho-docs` passed. Native screenshots use a disposable local P0 sample and isolated preferences; #64's same native Info captures are our before baseline.

See [native evidence](images/visual-polish/live/). The scope is the real document File navigation, not the separate Start window nor unsupported Word services.
