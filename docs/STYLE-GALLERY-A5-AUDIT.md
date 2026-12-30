# A5 — Styles gallery measured against supplied Word reference

## Observations and scoped change

At maximum desktop width the supplied Word Home gallery has one visually shared frame, approximately 675×60 logical pixels, adjacent cards and a centered group caption. PHO #88 instead used separate idle card outlines and four-point gutters across a measured 534pt gallery. A5 uses one shared frame, contiguous card hit rectangles, centered caption and a Fluent chevron for the existing real Styles-pane action. Selection/hover/focus retain a clear outline and contrast; disabled No Spacing remains disabled. No unsupported style or Word asset was added.

The compact variant keeps its prior 534pt footprint. Widths 92/82/90/90/76/82 + 22pt More; wide 108/110/110/110/110/104 + 22pt = 674pt, height 58pt. Independently measure wide Styles and select it only if all original groups already fit and all final selected group widths fit after Font/Paragraph decisions. Packing remains unchanged for compact. The gallery variant is part of page epoch so retired AccessKit nodes cannot dispatch after resize.

## Actual native evidence

- [Before/after desktop crop](images/visual-polish/live/live-word-polish-a5-styles-comparison.png), [full #88 before](images/visual-polish/live/live-word-polish-a5-styles-before1920.png), [full A5 after](images/visual-polish/live/live-word-polish-a5-styles-after1920.png).
- [Heading 1 selected by actual pointer, first paragraph changed](images/visual-polish/live/live-word-polish-a5-styles-heading1.png); [More really opens Styles pane](images/visual-polish/live/live-word-polish-a5-styles-pane.png), both in isolated disposable DOCX.
- [1100 Black/VI](images/visual-polish/live/live-word-polish-a5-styles-1100.png) and [640 White/EN](images/visual-polish/live/live-word-polish-a5-styles-640.png) actual compact ribbon pages. No fresh compact before capture of this gallery was taken; exact desktop before is included.
- All fixture input checksums unchanged; styles applied to disposable in-memory document, not the original source. Word reference images are not copied into this repository.

## Regression

Actual-render 32 profiles: EN/VI × White/Black × 100/125% × 640/900/1100/1920. Checks one shared frame, contiguous non-overlapping hit rectangles, real selected/disabled semantics, centered caption, 674pt only at 1920 and 534pt elsewhere. Actual AccessKit focus + Space dispatches one matching .uno:StyleApply without raw input at every tested width; retired gallery IDs after resize/reentry do not dispatch. Existing Styles tests retained, compact first card width assertion reflects new contiguous geometry. Full security gate passed 292 Rust/248 UI, pinned native corpus 12/12, native build passed. No core changes, fake styles, or disabled-feature enablement.
