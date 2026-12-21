# Visual polish specification and audit (P5d)

**Tiếng Việt:** [DESIGN-POLISH.vi.md](DESIGN-POLISH.vi.md)

**Updated:** 2026-12-21. **Status:** P5d clean-room visual polish implemented for the local UI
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
| Canvas / paper | Gray workspace from `surface.canvas`; centred paper page (white light / warm white dark) with 4 px radius, 1 px edge, layered soft shadow, 28 px workspace margin; tile raster painted on the page; page stays single-page (no fake page gaps); rulers are raised strips with divider/ticks/accent margin markers and centre to page width | `render_canvas`, `render_ruler`, `render_vertical_ruler`; `editor-*-*`, `panes-rulers-*` |
| Status bar | 28 px chrome strip, caption 11 text, compact icon-only zoom out/in, slider + percent field, icon presets (Page Width/Fit Page/100%) with tooltips/accessible names, Text mode, Language, AutoSave, Saved/Modified state with detail tooltip, little-page cap warning | `shell.rs` status panel; `editor-*`, `view-text-mode-*` |
| Icons / states | Original code-drawn glyphs for every registered command (`for_command` exhaustive match), Backstage pages, app mark and status actions; hover/pressed/selected/disabled from craft-ui Variant + our theme visuals; focus ring uses `line.focus`; tooltips on icon-only controls; keyboard/AccessKit names preserved | `icons.rs`, `theme::install`; icon coverage test; all screenshots |
| Light/dark tokens | All raw colours live only in `theme.rs`; semantic tokens derived from craft-theme `craft.artcraft` light/dark (frame, chrome, raised, workspace, page, page shadow, divider, border, hover/pressed/selected, accent, accent border/text, disabled); page shadow/paper are explicit theme tokens; no raw colour in shell/icons | `theme.rs`, raw-colour guard; `theme::tests::semantic_tokens_meet_wcag_aa_text_contrast` (WCAG AA ≥ 4.5 for primary/secondary/accent text pairs in both modes) |
| Elevation / motion | Cards, dialogs, alerts and menus use raised surfaces + border + shadow from craft-theme/egui; page uses explicit layered shadow; no decorative animation added; state changes use egui/craft-ui short transitions (a dedicated reduced-motion preference is not wired yet, see §5) | `page_card`, craft-ui `Dialog`/`Alert`; `dialog-*-*` |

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

Automated checks: `./scripts/security-check.sh` (fmt/clippy/57 UI tests/i18n/raw-colour/C++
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
  full automated audit of every state/OS theme; a dedicated reduced-motion preference, real
  screen-reader/manual keyboard pass and release/3-OS visual QA remain P5c/follow-up.
- No claim of Microsoft Word pixel parity or endorsement; no Microsoft assets, icons, fonts,
  screenshots or trademarks are included.
