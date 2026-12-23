# Visual polish screenshots (P5d)


> **Updated 2026-12-22:** these 90 `*-light.png`/`*-dark.png` captures are the **P5d baseline**
> (before the UI-first new Office look slice). The Word live-parity slice now commits exact
> 1920×1032 live captures in [`live/`](live/) (§9); a full 44×2 Office-theme recapture and
> Dark Gray/Colorful screens remain follow-up. Earlier notes about a pending White/Black
> recapture are superseded by this live evidence status.
>
> **Live UI-first captures (2026-12-22, refreshed 2026-12-23):** [`live/`](live/) contains exact
> **1920×1032** captures from the running app via `scripts/capture-live-window.py` (XComposite, no
> input automation): `live-white-editor.png`, `live-white-start.png`, `live-black-editor.png`,
> `live-black-start.png`, `live-white-options.png`, `live-white-find.png`, `live-white-replace.png`,
> `live-white-font.png`, `live-white-paragraph.png`, `live-black-options.png`,
> `live-black-replace.png`, `live-black-font.png`, `live-black-paragraph.png`, and
> `live-white-blank-autosave-off.png`. `live-white-editor-1100.png` is a separate **1100×800**
> narrow-window capture. The editor/Start/dialog captures were refreshed for Word parity slices 2–3
> (monochrome regular/filled icons, PHO Docs brand logo, single-window Start/editor, AutoSave switch,
> Font group, staged Options, local template cards, Date modified and status cleanup). The dark Font
> reference and PHO dark-theme dialogs both use light modal surfaces over dark chrome; the cached-LO
> sample open sent no FontHeight/CharHeight callback, so size shows unavailable (`—`) rather than
> fabricated Default. See DESIGN-POLISH §11 for paired metrics/remaining gaps. Evidence is not a full
> 44×2 comparison set and contains no Microsoft reference assets.


Original screenshots of the running PHO Docs desktop app for P5d visual polish. Every screen is captured in **light and dark** themes: `<screen>-light.png` and `<screen>-dark.png` (45 screens × 2 = 90 PNG files).

> Updated 2026-12-21: all 90 screenshots were recaptured after the PR #31 review fixes
> (measured page-card gutters/fit-page margins, aligned horizontal/vertical rulers, fitted glyph
> icons, measured mini-toolbar blocking, repaint-on-theme-switch) and the detail-level/flow
> parity audit in `docs/DESIGN-POLISH.en/vi.md` §6.

## Capture method

- App: working-tree `apps/pho-docs` built with the cached curated LibreOffice 26.8.3.1 bridge (`PHO_DOCS_CORE`, `PHO_DOCS_LO_PROGRAM`, `PHO_DOCS_FONT_CONFIG`, `PHO_DOCS_STATE_DIR`) on X11.
- Theme: the P5d baseline capture wrote legacy `theme=light|dark` to the private state preference file and applied it at startup; `theme=system` follows the desktop. The current UI-first slice uses persisted Office themes (Options → General, `theme=system|white|dark-gray|black|colorful`); `live/` holds exact 1920×1032 live captures from the current app.
- Screens driven by real UI clicks/keys through a local X11 XTest helper; captured with ImageMagick `import -window <client>` as 1100×684 document or 1280×684 Start window PNGs.
- Some screenshots intentionally show disabled commands with truthful blocker tooltips/reasons; Advanced and Add-ins Options pages are disabled and remain on their nav rail without a separate page.
- No research screenshot, Microsoft asset, icon, logo, font or trademark was copied; the P5d baseline used code-drawn icons in `crates/ui-egui/src/icons.rs` (the later UI-first slice replaces them with pinned MIT Fluent UI System Icons SVGs; see `docs/DESIGN-POLISH.en.md` §8), fonts come from the pinned craft-ui dependency (Inter) and the audited A6 bundled render fonts; screenshots are original captures of this app (MIT OR Apache-2.0, PHO Docs contributors).

## Screen list

| Screen | Light | Dark | Description |
|---|---|---|---|
| `backstage-export-pdf` | [`backstage-export-pdf-light.png`](backstage-export-pdf-light.png) | [`backstage-export-pdf-dark.png`](backstage-export-pdf-dark.png) | Backstage Export PDF page (destination path panel) |
| `backstage-home` | [`backstage-home-light.png`](backstage-home-light.png) | [`backstage-home-dark.png`](backstage-home-dark.png) | Backstage/File Home page in card surface |
| `backstage-info` | [`backstage-info-light.png`](backstage-info-light.png) | [`backstage-info-dark.png`](backstage-info-dark.png) | Backstage Info page (Inspect Document, Properties blocker, Version History) |
| `backstage-info-history` | [`backstage-info-history-light.png`](backstage-info-history-light.png) | [`backstage-info-history-dark.png`](backstage-info-history-dark.png) | Backstage Info scrolled to Version History and sample snapshot action |
| `backstage-new` | [`backstage-new-light.png`](backstage-new-light.png) | [`backstage-new-dark.png`](backstage-new-dark.png) | Backstage New page (blank document and local sample gallery/preview) |
| `backstage-open` | [`backstage-open-light.png`](backstage-open-light.png) | [`backstage-open-dark.png`](backstage-open-dark.png) | Backstage Open page (absolute path field and open action) |
| `backstage-options` | [`backstage-options-light.png`](backstage-options-light.png) | [`backstage-options-dark.png`](backstage-options-dark.png) | Backstage Options page selected from File rail |
| `backstage-print` | [`backstage-print-light.png`](backstage-print-light.png) | [`backstage-print-dark.png`](backstage-print-dark.png) | Backstage Print page (local PDF preview and export action) |
| `backstage-recent` | [`backstage-recent-light.png`](backstage-recent-light.png) | [`backstage-recent-dark.png`](backstage-recent-dark.png) | Backstage Recent page (open documents, pinned/recent lists) |
| `backstage-save` | [`backstage-save-light.png`](backstage-save-light.png) | [`backstage-save-dark.png`](backstage-save-dark.png) | Backstage Save page (save existing or Save As for new document) |
| `backstage-saveas` | [`backstage-saveas-light.png`](backstage-saveas-light.png) | [`backstage-saveas-dark.png`](backstage-saveas-dark.png) | Backstage Save As page (destination path panel) |
| `command-search` | [`command-search-light.png`](command-search-light.png) | [`command-search-dark.png`](command-search-dark.png) | Command Search palette (registry search, icons, disabled reasons) |
| `context-menu` | [`context-menu-light.png`](context-menu-light.png) | [`context-menu-dark.png`](context-menu-dark.png) | Canvas context menu with Clipboard/Paste options/Select All |
| `dialog-alert` | [`dialog-alert-light.png`](dialog-alert-light.png) | [`dialog-alert-dark.png`](dialog-alert-dark.png) | Alert dialog example (No document path from empty Open) |
| `dialog-find` | [`dialog-find-light.png`](dialog-find-light.png) | [`dialog-find-dark.png`](dialog-find-dark.png) | Find bar with search field and Previous/Next/Close actions |
| `dialog-font-paragraph` | [`dialog-font-paragraph-light.png`](dialog-font-paragraph-light.png) | [`dialog-font-paragraph-dark.png`](dialog-font-paragraph-dark.png) | Font and Paragraph dialog (verified formatting controls + blockers) |
| `dialog-insert-picture` | [`dialog-insert-picture-light.png`](dialog-insert-picture-light.png) | [`dialog-insert-picture-dark.png`](dialog-insert-picture-dark.png) | Insert Picture dialog (bounded local image path) |
| `dialog-insert-table` | [`dialog-insert-table-light.png`](dialog-insert-table-light.png) | [`dialog-insert-table-dark.png`](dialog-insert-table-dark.png) | Insert Table dialog (rows/columns 1–20) |
| `dialog-recovery` | [`dialog-recovery-light.png`](dialog-recovery-light.png) | [`dialog-recovery-dark.png`](dialog-recovery-dark.png) | Recovery draft dialog (Restore/Discard/Keep draft) |
| `dialog-replace` | [`dialog-replace-light.png`](dialog-replace-light.png) | [`dialog-replace-dark.png`](dialog-replace-dark.png) | Find and Replace bar with replace/replace all |
| `dialog-unsaved` | [`dialog-unsaved-light.png`](dialog-unsaved-light.png) | [`dialog-unsaved-dark.png`](dialog-unsaved-dark.png) | Unsaved changes close confirmation (Save/Discard/Cancel) |
| `dialog-word-count` | [`dialog-word-count-light.png`](dialog-word-count-light.png) | [`dialog-word-count-dark.png`](dialog-word-count-dark.png) | Word Count dialog (local statistics from LOK callbacks) |
| `editor-home` | [`editor-home-light.png`](editor-home-light.png) | [`editor-home-dark.png`](editor-home-dark.png) | Editor chrome: QAT/titlebar, tabs, Home ribbon groups, page canvas and status bar |
| `editor-insert` | [`editor-insert-light.png`](editor-insert-light.png) | [`editor-insert-dark.png`](editor-insert-dark.png) | Insert ribbon tab with page/table/picture/link commands and disabled reasons |
| `editor-layout` | [`editor-layout-light.png`](editor-layout-light.png) | [`editor-layout-dark.png`](editor-layout-dark.png) | Layout ribbon tab (Page Setup controls; margins and orientation actions) |
| `editor-references` | [`editor-references-light.png`](editor-references-light.png) | [`editor-references-dark.png`](editor-references-dark.png) | References ribbon tab (TOC/footnote disabled placeholders) |
| `editor-review` | [`editor-review-light.png`](editor-review-light.png) | [`editor-review-dark.png`](editor-review-dark.png) | Review ribbon tab (comments/track/spelling disabled; Word Count enabled) |
| `editor-view` | [`editor-view-light.png`](editor-view-light.png) | [`editor-view-dark.png`](editor-view-dark.png) | View ribbon tab (Read/Focus/Outline/Draft, panes/rulers, Page Navigation, Zoom) |
| `options-customize-ribbon` | [`options-customize-ribbon-light.png`](options-customize-ribbon-light.png) | [`options-customize-ribbon-dark.png`](options-customize-ribbon-dark.png) | Options Customize Ribbon page (show/hide non-Home tabs) |
| `options-display` | [`options-display-light.png`](options-display-light.png) | [`options-display-dark.png`](options-display-dark.png) | P5d baseline Options Display page (Theme System/Light/Dark, ruler default, zoom notes); current UI uses Office Theme in Options > General |
| `options-general` | [`options-general-light.png`](options-general-light.png) | [`options-general-dark.png`](options-general-dark.png) | Options General page (local-first and state permissions notes) |
| `options-keyboard` | [`options-keyboard-light.png`](options-keyboard-light.png) | [`options-keyboard-dark.png`](options-keyboard-dark.png) | Options Quick Access Toolbar page (QAT commands, add/reset, cap 12) |
| `options-language` | [`options-language-light.png`](options-language-light.png) | [`options-language-dark.png`](options-language-dark.png) | Options Language page (System/English/Tiếng Việt) |
| `options-proofing` | [`options-proofing-light.png`](options-proofing-light.png) | [`options-proofing-dark.png`](options-proofing-dark.png) | Options Proofing page (truthful disabled offline proofing) |
| `options-save` | [`options-save-light.png`](options-save-light.png) | [`options-save-dark.png`](options-save-dark.png) | Options Save page (local recovery autosave) |
| `options-trust-center` | [`options-trust-center-light.png`](options-trust-center-light.png) | [`options-trust-center-dark.png`](options-trust-center-dark.png) | Options Trust Center page (local security model) |
| `panes-navigation-styles` | [`panes-navigation-styles-light.png`](panes-navigation-styles-light.png) | [`panes-navigation-styles-dark.png`](panes-navigation-styles-dark.png) | Navigation and Styles panes open beside page canvas |
| `panes-rulers` | [`panes-rulers-light.png`](panes-rulers-light.png) | [`panes-rulers-dark.png`](panes-rulers-dark.png) | Horizontal and vertical ruler strips visible on page canvas |
| `selection-mini-toolbar` | [`selection-mini-toolbar-light.png`](selection-mini-toolbar-light.png) | [`selection-mini-toolbar-dark.png`](selection-mini-toolbar-dark.png) | Selection mini toolbar (Bold/Italic/Underline/Copy/Cut) after Ctrl+A selection |
| `start` | [`start-light.png`](start-light.png) | [`start-dark.png`](start-dark.png) | Start/Home root window (launcher, nav rail, actions, recent list) |
| `view-draft` | [`view-draft-light.png`](view-draft-light.png) | [`view-draft-dark.png`](view-draft-dark.png) | Draft View (bounded read-only draft card) |
| `view-focus` | [`view-focus-light.png`](view-focus-light.png) | [`view-focus-dark.png`](view-focus-dark.png) | Focus Mode (hidden chrome, editable canvas) |
| `view-outline` | [`view-outline-light.png`](view-outline-light.png) | [`view-outline-dark.png`](view-outline-dark.png) | Outline View (bounded read-only outline card) |
| `view-read` | [`view-read-light.png`](view-read-light.png) | [`view-read-dark.png`](view-read-dark.png) | Read Mode (read-only compact chrome) |
| `view-text-mode` | [`view-text-mode-light.png`](view-text-mode-light.png) | [`view-text-mode-dark.png`](view-text-mode-dark.png) | AccessKit text mode fallback card (read-only line navigation) |

## Known screenshot notes

- `view-text-mode-*` shows the AccessKit text-mode fallback card (line navigation, Escape/Leave text mode).
- `panes-navigation-styles-*` shows the page narrowed by both opaque nav/style panes (horizontal scroll handles overflow at 100% zoom); `panes-rulers-*` shows both rulers enabled.
- `dialog-recovery-*` is captured after a real edit + local recovery-draft autosave and relaunch of the same document; `dialog-unsaved-*` uses the real close request.
- Word/page counters may read `—` in captures taken before the first local LOK state callback arrives; this is a real app state, not edited artwork.
- `backstage-options-*` and `options-general-*` intentionally show the same Options landing page (General) reached from the File rail versus options navigation; their PNGs are identical because the state is identical.
- `panes-rulers-*` shows the fixed ruler alignment: the horizontal ruler starts at the paper's left edge with the vertical ruler consuming its own 20 px strip and no double item spacing (pixel-verified during recapture).
