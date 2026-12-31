# Word-style Backstage Info

Reference: the supplied local Word 365 `word-backstage-info-light.png` and `word-backstage-info-history-light.png`, 1920 × 1032 at 100% scale. The reference places document identity and management/history actions on the left and a compact Properties column on the right. No Word screenshot or proprietary artwork is published here.

## Changes

- File > Info keeps the existing File rail and Back navigation. The document's name and destination are shown once; identity uses the existing Office blue text accent. Wide Info now separates real local management/Version History actions and Properties, with a bounded left-column width and aligned compact value rows. At a narrow File pane the same controls stack in a scrollable order: manage/history, properties, ancillary Office Theme summary.
- The existing create-snapshot and restore-as-copy handlers, private local state and guards remain unchanged. Snapshot filenames wrap and each restore action stays reachable. The previous Options-only staged status was incorrectly reapplied to *all* Backstage pages; it now applies only to Options. Info shows the real resulting document status, including snapshot success/failure feedback.
- The previous Info label “Pages” used the *current page* callback as if it were a total. The new properties separate Total pages (not reported) and Current page, report Words and Characters only from actual callbacks, and label the core's document extent “Canvas size” in px rather than implying a per-page paper size. Zero remains distinct from missing.
- Title, Author, Subject and Tags remain unavailable with the existing explicit metadata limitation. No upload, accounts, cloud storage, document protection/inspection, new printer flow, or simulated editing functionality is added.

## Native comparison

On a real 1100 × 800 desktop capture in White at 100% scale, the snapshot action moves from y≈740 in the old flat single column to y≈323 in the new Manage/History layout; the old 640 × 480 Black/VI viewport did not expose the action until scrolling, while the new layout exposes it at y≈340. The 1920 layout uses the same broadly 200 px left content start and ~836 px Properties start as the Word screenshot. Properties deliberately contains only the local supported subset.

## Verification

- Actual AccessKit geometry/labels at 640, 1100 and 1920 widths, EN/VI, White at 1× and Black at 1.25×. Real rows show actual fixture canvas extent, zero words, 114 aggregate characters, current page 2 and unreported total pages, with aligned value column and metadata placeholders. Compact properties are reachable by actual wheel scrolling.
- Actual UI keyboard Space and pointer activate the real saved-file snapshot twice, exactly once per action, with visible status. AccessKit restore returns a separate existing copy with identical content. Marking the document dirty disables create-snapshot; a disabled AT request creates none. Underlying engine key/text/mouse trace and source bytes stay unchanged.
- Previous local snapshot, dirty/source-change, autosave, permissions, restore-copy, and other UI regression coverage remains intact. Full gate: `scripts/ui-check.sh` (245 tests; 203 UI tests), format, lint, translation, audited icons and fonts. Native `cargo build -p pho-docs`.
- Native before/after screenshots in [images/visual-polish/live](images/visual-polish/live/) are disposable copies of P0 hello.docx, with isolated state and preferences, not user documents.

Remaining gaps include true document metadata and total page counts, full Word protection/inspection and cloud/share features, and exact platform-native File chrome. This is a limited local Info polish, not a full Word Backstage clone.
