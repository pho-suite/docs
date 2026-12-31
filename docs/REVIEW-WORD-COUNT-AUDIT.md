# Review ribbon and Word Count

Reference: supplied local Word 365 desktop screenshots `word-editor-review-light.png` and `word-dialog-word-count-light.png`, 1920 × 1032 at 100% scale. Word's Review tab has large spelling/proofing, comments and tracking controls. Its Word Count modal has a compact label/value layout, a statistics heading and trailing Close. No Microsoft screenshots or artwork are shipped in this change.

## Existing command surface

- Reorder the four existing Review commands into Proofing (Spelling, Word Count), Comments and Tracking. Group captions are centered; existing Fluent-compatible glyphs use the same 32-point large role as Insert, Layout and View, with two-line labels for Word Count/Track Changes. No new engine commands or icon assets.
- Word Count is the only implemented Review command. Spelling, Comments and Track Changes remain disabled with their original availability explanations. The Comments label is generic, not a newly implemented Word Show Comments/New Comment menu.
- References and Design still have no implemented commands in their registry groups. This pass deliberately does not create pretend controls or claim full Review-tab parity.

## Measured glyph ink

Tight per-glyph crop, White theme at 100% scale; pixels with max RGB <235 or RGB spread >18 count as ink. Disabled PHO controls remain muted. Comments uses the Word Show Comments glyph as a *size* comparison, not a claimed command mapping.

| Role | Word reference | PHO #62 before | PHO after |
|---|---:|---:|---:|
| Spelling | 23 × 28 px | 17 × 15 px | 29 × 25 px |
| Word Count | 28 × 23 px | 18 × 16 px | 29 × 25 px |
| Comments | 28 × 26 px | 16 × 16 px | 28 × 26 px |
| Track Changes | 27 × 30 px | 15 × 16 px | 25 × 28 px |

These are ink bounds, not the nominal 32-point icon container or hit-size. Fluent silhouettes remain intact; visual precision does not mean copying Word's proprietary glyph art.

## Word Count modal

The old single-line privacy note stretched the window to roughly 608 px. The new compact shell uses a 244-point body, fixed 132/104-point columns and an 8-point gap, nominal 256 px outer width at 100% scale, compared with the supplied Word modal's approximately 256 × 217 px. The extra current-page row and honest limitation note take more vertical space. Column alignment is right-justified, and Close sits on a trailing bounded button slot. The standard Office dialog theme is retained in both White and Black app chrome.

The local callback model exposes *current page*, *word count* and *aggregate character count* only. It reports actual zero as zero, and unavailable values as “not reported.” Total pages, paragraph and line counts remain explicitly unreported; character breakdown and inclusion options are explained, not fabricated as zeros or interactive controls. The local/no-upload privacy explanation is preserved in the limitation-note tooltip. A native disposable sample may initially report no statistics; the regression uses known synthetic callback-state values to witness zero/nonzero/unknown rendering. Existing callback tests independently witness the actual local state reporting.

## Verification

- Two focused actual-rendering regressions cover the existing four Review leaves, disabled states and large hit role at 640/1100/1920 in EN/VI and White/Black including 1.25×. The existing entire-ribbon reachability matrix also runs across all supported window widths and themes.
- Word Count AccessKit target: Space opens; read-only columns expose known zero, nonzero and missing values with aligned right edges. Footer Close via focused Enter on wide and actual pointer on compact; reopens by AT and closes by Escape. Outside click/text and key/pointer release do not enter the underlying engine document. Source stays unchanged and not dirty.
- Native screenshots use a disposable copy of the P0 sample, isolated preferences and local LibreOfficeKit; no user document is modified.
- Full gate: `scripts/ui-check.sh`, including format, lint, audited fonts/icons and 243 tests (201 UI tests). Native build: `cargo build -p pho-docs`.

Native evidence is under [images/visual-polish/live](images/visual-polish/live/); before/after contact sheet crops the real native screenshots at original pixel scale. Remaining gaps: real spelling, comments, change tracking and additional detailed statistics depend on backend support; exact Windows dialog chrome and Word artwork are outside this scoped change.
