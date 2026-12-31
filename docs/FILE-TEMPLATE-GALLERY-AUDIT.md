# File Home local template gallery

Reference: supplied Word 365 File Home light screenshot at 1920 × 1032, 100% scale. A single row of eight portrait thumbnail slots spans most of the content pane. PHO #67 used fixed square previews, 164-point pitch, a horizontal scrollbar at smaller widths, and no explicit focus outline. The last existing local card sat substantially left of Word's last slot. The new layout improves the actual supported local gallery without copying Word template artwork or introducing online/picker/backend features.

## Measured design

| Role | Word reference | PHO #67 before | PHO after |
|---|---:|---:|---:|
| First thumbnail centre x | ~298 | ~255 | ~294 |
| Last thumbnail centre x | ~1722 | ~1403 | ~1722 |
| Slot centre pitch | ~204 px | 164 px | 204 pt capped |
| Page thumbnail | ~72 × 94 px portrait | ~98 × 96 px square | 72 × 96 pt portrait |
| First thumbnail top | ~132 px | ~116 px | ~132 pt on wide row |

- Keep all eight original local template previews, their existing keys and actual create/open actions. Desktop slots center the existing 126 × 150 full-hit cards across the available row (capped at 204 points per slot); no unsupported "More templates" cloud action.
- At a 1100 × 800 File viewport all eight cards fit in two balanced rows of four; at 640 × 480 the same cards wrap three, three, two in the existing vertical File pane rather than hiding later actions in a horizontal scroll. Recent remains below the gallery; on short windows normal vertical scrolling is needed.
- Actual template IDs are keyed by template rather than row, so focus survives resize/reflow, and a newly focused or relocated offscreen card is immediately revealed. The selected card uses a subtle neutral fill/outline; keyboard focus uses the separate 2-point focus ring. Captions paint in a bounded at-most-two-line centered area; full localized names remain in the accessible name and tooltip.
- Shared Start/Home/New gallery uses the same bounded layout. Existing Start seed creation and File actions still produce real untitled local documents requiring Save As. No change to local file path entry, native file picker or backend capability.

## Verification

- Actual File Home and New AccessKit layout at 640/1100/1920 in EN/VI and White/Black at 1×/1.25×: all eight card IDs stable across row reflow, active/available states truthful, no overlapping/out-of-width targets, all visible painted captions contained and at most two lines. Native visual inspection identified a signed galley-origin clipping bug during development; the final actual-paint test checks the correct bounded text rect.
- Actual File focus on Report survives 1920→640 and scrolls into view; keyboard Space, physical Calendar pointer, and AT Blank route to the existing three distinct creation actions, then actual workspace dispatch produces three untitled seeds. Source remains unchanged/not dirty, no engine key/text/pointer leak. Actual compact Start focus scroll and AT template open creates exactly one root-hosted untitled document; the existing seed/invalid-key test remains.
- Full gate `scripts/ui-check.sh`: 251 tests (209 UI), format, lint, translation, audited fonts/icons; native `cargo build -p pho-docs`. Before/after native screenshots at 1920/1100/640 use a disposable P0 sample and isolated local preferences. Baseline desktop is the actual integrated #67-ancestor capture; 1100/640 baseline is #67.

This is a final bounded supported visual polish. The larger remaining Word gaps are backend availability (Format Painter, page/paragraph layout, Insert/Review rich actions, metadata, print/picker integration and other unsupported services), as documented in the integrated fidelity checkpoint. Recommend cumulative CI and independent review rather than cosmetic churn.
