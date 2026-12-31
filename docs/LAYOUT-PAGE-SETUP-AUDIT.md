# Word-style Layout / Page Setup polish

Reference: the fixed local Word Layout screenshots in the PHO suite review pack. No Microsoft screenshot, proprietary icon, font or asset is copied into this repository.

- Baseline (#57): the Page Setup group exposes seven small, unlabeled glyphs, four of which share the exact same paper-size icon and cannot be visually distinguished.
- Candidate: four labelled stacked drop-down affordances for Margins, Orientation, Size and Breaks, with theme-tinted existing Fluent/original PHO glyphs. Margins is disabled with the existing backend reason. Orientation has Portrait/Landscape, Size has Letter/Legal/A4/A5, and Breaks offers the already-supported Page Break action. No fake section-break, column, arrangement or paragraph controls were added.
- Orientation selection reflects the tracked orientation (initially inferred from page extent); paper size selection reflects the last successfully applied command and is unknown initially. The backend does not yet supply a complete live page-style-state callback, so no default size is fabricated.
- Both normal and compact layouts route menu opening, dismissal and actions through existing registry availability and dispatch. Popup-owned clicks, click-away releases, and keyboard input cannot enter the document canvas.
- Implementation commit: `e3e5803`.
- Verification: `./scripts/ui-check.sh` passes **233 tests (191 UI)**, including actual simulated UI/AccessKit selection at 1920 and 640 px, physical pointer selection at 640, keyboard Breaks activation, disabled Margins, Escape and click-away raw-input isolation. The synthetic fixture logs the backend commands and does not touch user data. This is not a new engine capability probe.
- Native screenshots: Pop!_OS/X11, real cached LibreOfficeKit bridge, 100% zoom, isolated copy of sample hello.docx, independent state. White and Black at 1920 × 1032, compact at 1100 × 800. Before uses the #57 layout plus the fixed-state capture hook; after uses the implementation above. No input automation or real user file changes.

| Before (#57) | White after |
| --- | --- |
| ![Before](images/visual-polish/live/live-word-polish-layout-before.png) | ![White](images/visual-polish/live/live-word-polish-layout-white.png) |

| Black after | Compact after |
| --- | --- |
| ![Black](images/visual-polish/live/live-word-polish-layout-black.png) | ![Compact](images/visual-polish/live/live-word-polish-layout-compact.png) |

**Remaining gaps:** Word's additional Page Setup, Paragraph and Arrange controls, numeric settings, exact glyph size and caption position, richer preview and page-layout-state callbacks. This is scoped Page Setup improvement, not a claim that the full Layout tab or Docs matches Word.
