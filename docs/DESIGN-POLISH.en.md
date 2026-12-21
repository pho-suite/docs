# Visual polish specification and audit (P5d)

**Tiếng Việt:** [DESIGN-POLISH.vi.md](DESIGN-POLISH.vi.md)

**Updated:** 2026-12-21. **Status:** P5d clean-room visual polish implemented for the local UI (merged `be2cd6d`; independent review 2026-12-21 corrections in §5, 1:1 Word parity program + fixed reference protocol in §7 and UI-PLAN §8)
(themes/tokens, typography, code-drawn vector icons, compact ribbon/QAT/tabs, page canvas,
Backstage/Start, Options, panes/views, dialogs and status bar); real-app screenshots are in
[`docs/images/visual-polish/`](images/visual-polish/README.md). Remaining visual/QA gaps are
listed in §5 (no Microsoft asset/icon/font copying).

## 1. Clean-room boundary (A8)

We study **visual principles and layout** (density, grouping, hierarchy, spacing, state
feedback, elevation, paper workspace) from the internal Word for Windows research pack and
public desktop UI conventions. We do **not** copy any Microsoft asset, icon, logo, screenshot,
font, template or trademark, and no Microsoft file is bundled or traced. All icons shipped in
P5d are original geometric vector drawings in [`crates/ui-egui/src/icons.rs`](../crates/ui-egui/src/icons.rs)
painted by code into the craft-ui control colour (no image/SVG asset file was added). Typography
uses the Inter faces already provided by the pinned craft-ui dependency; no font was added in
P5d. The bundled rendering fonts stay the audited A6 set in `packaging/fonts/`. Screenshots in
`docs/images/visual-polish/` are original captures of the running PHO Docs app (no research
screenshot is copied); see the screenshot README for the capture method.

## 2. Measurable visual parity checklist

| Area | Measured P5d rule | Implementation evidence |
|---|---|---|
| Layout grid / density | 4/8 px base spacing; chrome heights: title/QAT 40, tabs 34, ribbon 112, status 28, ruler 20, nav 232; control height 28; page outer margin 28 | `theme::spacing`, `theme::size`; screenshot set light/dark |
| Typography hierarchy | Inter Regular/SemiBold (craft-ui): caption 11, label 12, body 13, title 14, heading 20, display token 26; strong labels for titles; secondary muted text; all user-facing strings through i18n + vi catalog | `theme::font`, `shell.rs`, `cargo test -p pho-docs-ui-egui` (i18n tests) |
| Ribbon | Compact Office-style groups: controls on one/two rows (2 rows max; combos + icon buttons or up to 4 stacked icon+label actions), 1 px group dividers, group label caption 11 at the bottom, padding 4/8; icons with tooltip + accessible name; active underlines/toggles; disabled controls dimmed with truthful blocker tooltip; horizontal scroll overflow | `render_ribbon`, `render_ribbon_group`, `render_compact_command`, `render_stacked_command`; `editor-*-{light,dark}.png` |
| QAT / titlebar | Chrome-coloured 40 px bar with app mark, document name (14 SemiBold), modified caption, compact icon buttons (save/undo/redo per saved QAT), command-search icon, collapse/expand chevron, right-aligned Window menu; bottom divider | `shell.rs` document QAT panel; `editor-home-*.png` |
| Ribbon tabs | File button with icon, tab buttons with hover/selected accent underline (no crude filled text pills), key tips still appended to labels, contextual disabled tabs with reasons | `shell.rs` tabs panel; `editor-*-*.png` |
| Start / Backstage | Chrome nav rail 232 px with icons + selected accent state; light workspace with centred raised card (max 920 px, 16 px side gutter, 24 px padding, 8 px radius, border + soft shadow); heading/body hierarchy; Start Open/Sample/Blank actions with icons; Backstage pages inside the same card | `page_card`, `nav_button`, `show_root`, `show_backstage`; `start-*`, `backstage-*-*` |
| Options | Two rows of icon page buttons (enabled/disabled truthful), card surface; Display adds System/Light/Dark appearance preference persisted locally and applied immediately; checkbox/label styling follows theme | `render_options_page`, `state.rs` theme preference; `options-*-*` |
| Canvas / paper | Gray workspace from `surface.canvas`; centred paper page (white light / warm white dark) with 4 px radius, 1 px edge, layered soft shadow, 28 px workspace margin; tile raster painted on the page; page stays single-page (no fake page gaps); `Page Width`/`Fit Page` account for 2×`PAGE_MARGIN` so no scrollbars appear at fit; rulers are raised strips with divider/ticks/accent margin markers, vertical ruler consumes width before the horizontal ruler, zero item-spacing + `ruler_layout` align both ruler edges to the page when fit (no 8 px double spacing) | `render_canvas`, `ruler_layout`, `render_ruler`, `preset_zoom`; tests `p5d_preset_zoom_accounts_page_margins_and_rulers`, `p5d_ruler_layout_aligns_page_edges_when_fit`; `editor-*-*`, `panes-rulers-*` |
| Status bar | 28 px chrome strip, caption 11 text, compact icon-only zoom out/in, slider + percent field, icon presets (Page Width/Fit Page/100%) with tooltips/accessible names, Text mode, Language, AutoSave, Saved/Modified state with detail tooltip, little-page cap warning | `shell.rs` status panel; `editor-*`, `view-text-mode-*` |
| Icons / states | Original code-drawn 24-unit glyphs for every registered command (`for_command` exhaustive match), Backstage pages, app mark and status actions; text glyphs fit within 21/24 of the icon box (Spelling/WordCount/ZoomReset scaled via measured galley; Bold draws one clean B); hover/pressed/selected/disabled from craft-ui Variant + our theme visuals; focus ring uses `line.focus`; tooltips on all icon-only controls including zoom out/in; keyboard/AccessKit names preserved | `icons.rs`, `theme::install`; icon coverage test; all screenshots |
| Light/dark tokens | All raw colours live only in `theme.rs`; semantic tokens derived from craft-theme `craft.artcraft` light/dark (frame, chrome, raised, workspace, page, page shadow, divider, border, hover/pressed/selected, accent, accent border/text, disabled); page shadow/paper are explicit theme tokens; no raw colour in shell/icons; switching theme applies immediately and requests a repaint; unknown persisted values fall back to System | `theme.rs`, raw-colour guard; `theme::tests::semantic_tokens_meet_wcag_aa_text_contrast`; state preference test |
| Elevation / motion | Cards, dialogs, alerts and menus use raised surfaces + border + shadow from craft-theme/egui; page uses explicit layered shadow; no decorative animation added; motion tokens stay in reduced-motion default (`reduced_motion: true` until an OS/preference reduction signal is wired); dialog button order Primary then Cancel/Close; long labels wrap/ellipsize inside fixed-width cards | `page_card`, craft-ui `Dialog`/`Alert`, `theme::resolve_theme`; `dialog-*-*` |

## 3. Screens and evidence

All screens in the P5d checklist have light + dark captures from the real app using the cached
LibreOfficeKit bridge (45 named screens × 2 themes = 90 PNGs) in
[`docs/images/visual-polish/`](images/visual-polish/README.md): Start, editor tabs (Home/Insert/
Layout/References/Review/View), Backstage (Home/New/Open/Recent/Info/Info-history/Save/Save As/
Print/Export PDF/Options), Options pages (General/Display/Save/Language/Keyboard and QAT/
Proofing/Customize Ribbon/Trust Center; Advanced/Add-ins stay disabled truthful), Find/Replace,
Command Search, Insert Table/Picture, Word Count, Font/Paragraph, Alert, Unsaved close,
Recovery draft, Navigation + Styles panes, rulers, Read/Focus/Outline/Draft views, Text mode
fallback, selection mini toolbar and context menu.

Automated checks: `./scripts/security-check.sh` (fmt/clippy/61 UI tests/i18n/raw-colour/C++
sandbox + smoke/MSRV/cargo-deny); UI tests include the token contrast test, icon coverage/stable
key test, preferences roundtrip (including persisted theme) and the existing recovery/recovery
dialog/disabled-reason tests.

## 4. Capture method

The app was launched from the working tree on X11 with the cached curated LibreOffice 26.8.3.1
program/fontconfig (`PHO_DOCS_CORE`, `PHO_DOCS_LO_PROGRAM`, `PHO_DOCS_FONT_CONFIG`,
`PHO_DOCS_STATE_DIR`); `theme=light|dark` was written to the private state preference file (or
selected in Options → Display) and each named screen was driven by real UI clicks/keys with a
local XTest helper and captured with `import -window <client>`. The root Start window was
captured before unmapping it; the doc viewport was captured as its own client window. No
screenshot was edited or sourced externally.

## 5. Known gaps vs Microsoft Word (truthful)

- Icons are original code-drawn geometric glyphs, not Microsoft's icon set; exact glyph art,
  Office ribbon metrics, Fluent motion/elevation and proprietary fonts are intentionally not
  copied (A8). Density/palette are close in structure, not pixel-identical.
- Ribbon overflow is horizontal scroll rather than a Word-style collapsed overflow menu;
  contextual tabs remain disabled with reasons; no Touch/keytip overlay for every command.
- Page gaps/multi-page paper rendering, true continuous page layout and total-page navigation
  remain feature blockers from P4 (disabled with truthful reasons); P5d styles the existing
  single page and workspace only.
- Command Search is a top panel rather than a floating palette with keyboard row selection;
  context menu/mini-toolbar use craft-ui/egui menus with our theme surfaces, not custom Office
  elevation.
- Windows/macOS native titlebar/caption buttons still use OS decorations
  (`PHO_DOCS_TITLEBAR` app frame is follow-up); contrast is unit-tested for text tokens, not a
  full automated audit of every state/OS theme; a dedicated reduced-motion preference (currently
  motion tokens stay in reduced-motion default) , real screen-reader/manual keyboard pass and
  release/3-OS visual QA remain P5c/follow-up.
- No claim of Microsoft Word pixel parity or endorsement; no Microsoft assets, icons, fonts,
  screenshots or trademarks are included.

**Independent review corrections (2026-12-21):** the handoff screenshot pack used by the
independent review came from `5c38f69` (first P5d capture), while the merged P5d source is
`be2cd6d` with the 90 recaptured screenshots and review fixes; any finding based on stale images
must be re-checked against a fresh capture. The independent review's six Word reference PNGs are
mixed language/resolution (not a fixed baseline), its 89-item inventory is a behavioural taxonomy
(not 89 matched Word screenshots), and the prior claim that Recent/Pinned lists were missing was
stale (source implements persisted local lists). Basic 4-format DOCX/ODT/RTF/TXT smoke is proven,
but complex DOCX fidelity/pagination is still unproven (P0.1 corpus now covers basic text/styles/
lists/tables/sections only; unsupported constructs remain explicitly listed). Draw/Mailings/Help/
Developer/cloud omissions are scope decisions where recorded, not all accidental defects; missing
References/Review/contextual workflows are pinned-LOK backend blockers (see BACKEND-DECISION).
No live Word 365 Windows 11 fixed baseline exists yet (§7).

## 6. Detail-level + flow parity audit (expanded P5d request)

This section records the expanded "detail-level and flow parity" audit requested after the first
P5d screenshots. It is a clean-room behavioural/layout comparison only: no Microsoft asset, icon,
logo, screenshot, font, trademark or code is copied, and PHO Docs is not called Word.

### 6.1 Detail tokens (measured/implemented)

- **Chrome heights**: title/QAT 40, tabs 34, ribbon 112 (controls 1–2 rows, group caption bottom),
  status 28, ruler 20, nav 232; control height 28; page workspace margin 28; page card side gutter
  16 each; card max width 920, inner padding 24, radius 8, border 1, shadow offset [0,4] blur 14;
  page radius 4; status card shadow none.
- **Spacing**: 4/8 scale (`XS=4, SM=8, MD=12, XL=24, XXL=32`), 2 px micro gap inside ribbon rows,
  `item_spacing = 0` around page-card gutters, ruler offsets and mini-toolbar frames to avoid
  accidental 8 px drift (tests cover card metrics/ruler layout).
- **Typography**: Inter Regular/SemiBold from craft-ui; caption 11, label 12, body 13, title 14,
  heading 20, display token 26; strong title spans; secondary muted; wrapping/ellipsis for card
  copy and command labels.
- **Icons**: original 24-unit grid lambdas; stroke 1.1–2 px scaled, align/line/rect/circle caps;
  text glyphs measured and fit to 21/24; consistent optical weight across command, Backstage and
  status icons; tooltips + AccessKit labels on icon-only controls (including zoom out/in).
- **States**: craft-ui Variant hover/pressed/selected/disabled, theme widget states for
  noninteractive/inactive/hovered/active/open, focus ring `line.focus`, disabled reasons remain
  visible in tooltips; theme switch calls repaint.
- **Borders/radii/elevation/shadow**: card/popup/dialog 8 px, page 4 px, controls 4 px; soft layered
  page shadow; raised card/dialog/menu surfaces; no raw colour outside `theme.rs`.
- **States/data**: light/dark tokens verified AA ≥4.5 by unit test; invalid `theme` preference falls
  back System; status zoom presets/autosave/text-mode/language are icon-only with labels/tooltips.

### 6.2 Flow parity (implemented / existing / blockers)

| Word-style flow | PHO Docs state | Evidence / blockers |
|---|---|---|
| Start → Backstage full-window → editor | Start/Home root window with File nav rail; doc Backstage replaces chrome with Back; editor returns via Back/Back to document | `start-*`, `backstage-*`, `editor-*` |
| Ribbon tabs/groups/command order | Home (Clipboard/Font/Paragraph/Styles/Editing/History/Zoom), Insert (Pages/Tables/Illustrations/Links), Layout, References, Review, View per registry order; compact icon groups with truthful disabled placeholders | `editor-*`; registry tests |
| Ribbon collapse/expand, QAT/contextual | Collapse/expand chevron + icon QAT persisted; contextual tabs disabled until pinned LOK exposes object selection | `editor-*`, options keyboard, registry tests |
| Backstage File nav order | Home, New, Open, Recent, Info, Save, Save As, Print, Export PDF, Options; Print preview PDF + Save As/Export path panels | `backstage-*`, `backstage-info-history-*` |
| Options pages | General, Display (System/Light/Dark, ruler default), Save, Language, Keyboard and QAT, Proofing, Customize Ribbon, Trust Center; Advanced/Add-ins disabled truthful | `options-*-*` |
| Selection mini toolbar/context menu/Paste options | Shown on LOK nonempty selection + caret; icon+label actions; pointer blocking uses measured actual Area rect (Vietnamese labels included); plain-text Paste options, rich HTML/RTF blocked R3 | `selection-mini-toolbar-*`, `context-menu-*`; p5d mini-toolbar test |
| Find/Replace, Command Search | Ctrl+F/H bars, Ctrl/Alt+Q search panel with icons, disabled reasons and shortcut metadata | `dialog-find-*`, `dialog-replace-*`, `command-search-*`; tests |
| Font/Paragraph, Word Count, Insert Table/Picture | Craft-ui dialogs with verified controls, compact icon rows, truthful blockers; Insert Table rows/cols 1..20; picture 10 MiB local path | `dialog-*`; UI/engine tests |
| Save / Save As / Print preview / Export PDF | Save/Save As/explicit local save, SourceChanged refusal, PDF preview/export in state area, OS print dialog remains blocker | `backstage-save*`, `backstage-print-*`, `backstage-export-pdf-*`; engine/UI tests |
| Read/Focus/Outline/Draft/Text mode exits + Escape ordering | Escape exits auxiliary view only when no Find/palette/modal/action panel blocks; Text mode line navigation; compact chrome | `view-*-*`; `p4c2`/`p4c3` tests |
| Shortcuts/key tips/Alt navigation | Registry shortcuts (Ctrl+S/Shift+S, Z/Y, F/H, B/I/U, N/P etc), Alt key tips F/H/I/L/R/E/V, key-tip Escape cancellation | `commands`/`shell` tests |
| Close/unsaved/recovery/SourceChanged | Dirty close Save/Discard/Cancel dialog, recovery Restore/Discard/Keep, 2-crash breaker, SourceChanged refusal warning | `dialog-unsaved-*`, `dialog-recovery-*`, `dialog-alert-*`; UI/engine tests |
| Multi-window / Window menu / empty-dirty-error | One viewport/window per document, Window menu focus, Start recent/pinned, empty/gallery states, alerts | `start-*`, tests; handoff Linux only |
| Not faked / blockers | Page gaps/multi-page paper layout, true Go To page, contextual selection, OS print dialog, system font opt-in, rich clipboard, titlebar caption drawing, reduced-motion preference | Disabled with reasons or documented DESIGN-POLISH §5/P4/P5c; no fake features |

Evidence set after the review fixes is regenerated light/dark in `docs/images/visual-polish/`
(45 screens × 2); README records capture method and per-screen descriptions. Code review fixes
also added tests for fit-page margins, page-card gutters/narrow widths, ruler edge alignment and
measured mini-toolbar pointer edges (including Vietnamese labels).

## 7. Fixed reference environment protocol (Word 1:1 parity target, clean-room)

This protocol governs any claim that PHO Docs matches Microsoft Word's desktop shell layout,
interaction, detail or flow. It is a **measurement protocol**; it does not copy Word assets or
fonts into the product. The independent review on 2026-12-21 found no live fixed Word baseline
available in this Linux workspace, so all pixel/overlay claims remain pending until matched
captures exist. The handoff screenshot pack was from `5c38f69` (before the P5d review fixes);
the merged P5d source is `be2cd6d` (recaptured 90 screenshots) and must be the comparison source.

### 7.1 Required reference environment

| Parameter | Required value |
|---|---|
| Product | Microsoft Word for Microsoft 365, Windows desktop (reference only, never shipped) |
| OS / scale | Windows 11; display 1920×1080 at 100% scale (record actual if different) |
| UI language/locale | English (United States) |
| Theme | Light first, then Dark (Office theme setting), both recorded |
| Window | Maximized; record client size; capture client area only |
| View | Print Layout; A4 default margins; same fixture/seed text as PHO; document fonts recorded (fallback documented) |
| Ribbon | Expanded, Home tab active by default; note ribbon display options |
| Account/privacy | Hide personal info/account names; notifications/other windows closed |
| Record per capture run | Word channel/version/build from File → Account → About Word; `winver` OS build; display scale/resolution; theme; locale; date/time; capture tool |
| PHO side record | Frozen commit SHA, cached LO build (`861effc5289d539f15c4c18d1ba8579ffd78728b`), bundled font config hash, OS/locale, display scale, viewport size, screenshots manifest SHA-256 |

### 7.2 45-state capture mapping (PHO Docs ↔ Word reference state)

Capture exactly these 45 logical states (same names as `docs/images/visual-polish/README.md`) in
Light and Dark, using matched viewport/window dimensions and the same document text:

| Group | PHO state names (45 total) | Word reference target / note |
|---|---|---|
| Start (1) | `start` | Word Start/Home backstage with local recent blank/seed; account/cloud omitted or scoped out |
| Editor ribbon (6) | `editor-home`, `editor-insert`, `editor-layout`, `editor-references`, `editor-review`, `editor-view` | Editor with expanded ribbon on each tab; tabs/features out of scope stay disabled/omitted honestly; no fake active control |
| Backstage (11) | `backstage-home`, `backstage-new`, `backstage-open`, `backstage-recent`, `backstage-info`, `backstage-info-history`, `backstage-save`, `backstage-saveas`, `backstage-print`, `backstage-export-pdf`, `backstage-options` | File/Backstage full-window pages; cloud/account entries out of scope; Print reference shows PDF preview-only until native print exists |
| Options (8) | `options-general`, `options-display`, `options-save`, `options-language`, `options-keyboard`, `options-proofing`, `options-customize-ribbon`, `options-trust-center` | Word Options pages for implemented local subset; disabled/omitted pages recorded as scope/backend blockers |
| Overlays/search (3) | `command-search`, `context-menu`, `selection-mini-toolbar` | Search/Tell Me, right-click context menu, selection mini toolbar; local-first substitution documented |
| Dialogs (9) | `dialog-alert`, `dialog-find`, `dialog-font-paragraph`, `dialog-insert-picture`, `dialog-insert-table`, `dialog-recovery`, `dialog-replace`, `dialog-unsaved`, `dialog-word-count` | Matching dialogs/bars; fields that are backend/scope-blocked remain disabled with reasons |
| Panes (2) | `panes-navigation-styles`, `panes-rulers` | Navigation/Styles panes and both rulers visible |
| Views (5) | `view-read`, `view-focus`, `view-outline`, `view-draft`, `view-text-mode` | Word Read Mode, Focus, Outline, Draft, and PHO's local AccessKit text fallback (Word has no identical text-mode; record as PHO-specific) |

Reference images stay in the untracked review/evidence area, never in product assets. Missing Word
equivalents (References/Review advanced panes, contextual object tabs, native print) are recorded
as blockers/scope, not simulated.

### 7.3 Capture and comparison procedure

1. Freeze the PHO commit and regenerate all 45×2 PHO screenshots from that build; record commit,
   LO build, font config hash, OS/locale/scale and per-file SHA-256 in a manifest.
2. On the Windows reference box, apply §7.1; record version/build/scale/theme/locale; close
   notifications; drive Word manually (or reviewed UI automation) to each mapped state.
3. Capture only the Word client area with `scripts/capture-word-reference.ps1 -OutDir <dir> -Name <state>-<theme>`
   (use only on the reference machine; do not ship Word captures). The script resolves the client
   origin via `GetClientRect` + `ClientToScreen` and requires Word to be the verified foreground window
   (`SetForegroundWindow`/`GetForegroundWindow`), refusing to capture another window or frame bounds.
4. Store `word-<state>-<theme>.png` alongside PHO captures in a review-only directory; verify
   dimensions and hashes; no resizing unless explicitly marked qualitative.
5. Run `python3 scripts/compare-word-screenshots.py --pho docs/images/visual-polish --word <word-dir> --out-dir <diffs> --metrics <jsonl>`.
   For matched comparisons, recapture PHO at the Word client size (e.g. 1920×1080 client) so
   image sizes match. Existing PHO captures are 1100×684 (document) / 1280×684 (Start): comparing
   those directly with 1920×1080 Word captures requires explicit `--allow-resize` and is
   **qualitative only**; without it the script reports `size_mismatch` and exits non-zero (missing
   or Pillow-skipped pairs also exit non-zero). Report measurements (chrome heights, spacing,
   colours, icon bounds, text metrics, diff/overlay) as evidence; define and approve tolerances
   before calling any pair a pass.
6. Never claim pixel identity or final 1:1 parity from qualitative pairs, mixed-language
   screenshots or stale commits. Current blocker: no fixed Word 365 / Windows 11 baseline captured
   yet; independent review's 6 Word references are mixed resolution/language and are qualitative only.
