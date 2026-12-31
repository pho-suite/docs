# Visual polish specification and audit (P5d)

**Tiếng Việt:** [DESIGN-POLISH.vi.md](DESIGN-POLISH.vi.md)

**Updated:** 2026-12-23. **Status:** P5d clean-room visual polish (merged `be2cd6d`) plus the UI-first **new Office look** slice (5 Office themes, page-color option, ribbon display options, Fluent MIT icons, redesigned titlebar/ribbon/Backstage/Options), merged as PR #33 (`d1b9ecc`), and the Word live-parity slice (1920×1032 captures, integrated titlebar, Word-style Options, reusable `office.rs` components), and the Word parity slice 2 (monochrome filled Fluent icons and the original PHO Docs brand logo, Font group, staged Options, 8 local templates, date column, status cleanup); see §8, §9, §10, §11 and UI-PLAN §9. The independent review corrections remain in §5, the 1:1 parity program/fixed reference protocol in §7 and UI-PLAN §8.
(themes/tokens, Fluent MIT icons, compact ribbon/QAT/tabs, page canvas,
Backstage/Start, Options, panes/views, dialogs and status bar; plus the new Office look slice in §8);
real-app screenshots are in
[`docs/images/visual-polish/`](images/visual-polish/README.md). Remaining visual/QA gaps are
listed in §5 (no Microsoft asset/icon/font copying).

## 1. Clean-room boundary (A8)

We study **visual principles and layout** (density, grouping, hierarchy, spacing, state
feedback, elevation, paper workspace) from the internal Word for Windows research pack, the
untracked Microsoft Support/Office reference images (viewed only as behavioural/layout references;
some are legacy/Word-web/Copilot cross-platform images, not a fixed baseline) and public desktop UI
conventions. We do **not** copy any Microsoft screenshot, logo, avatar, template, font, trademark
or code, and no Microsoft screenshot/logo/font is bundled or traced. Typography uses the Inter
faces already provided by the pinned craft-ui dependency; no Microsoft font (including Segoe
Fluent Icons/Segoe MDL2 Assets) is bundled. Screenshots in `docs/images/visual-polish/` are
original captures of the running PHO Docs app; reference images stay untracked outside the repo.

**A8 icon exception (approved 2026-12-21):** PHO Docs replaces its P5d code-drawn icons with
generic SVG icons from **Microsoft Fluent UI System Icons** under the **MIT License**, pinned to
commit `acc9fdaa5aa29883ff9acf9b5c944c18d2eb7331`, without copying any Microsoft logo/brand mark,
screenshot or font. Assets, mapping, SHA-256 hashes, `LICENSE-MIT` (Copyright (c) 2020 Microsoft
Corporation), `NOTICE.md` and `manifest.json` live in `crates/ui-egui/icons/fluent/`;
`scripts/check-icons.py` (run by `scripts/ui-check.sh`) verifies the pinned commit, full MIT
license/copyright, manifest hashes, allowed generic monochrome 24 px regular/filled SVG set and no fonts/unknown
files, with a negative self-test. `crates/ui-egui/src/icons.rs` maps every `UiIcon`/command/
Backstage/status icon to the registered craft-ui `AppIcons` set (no new dependency, no unsafe).

**2026-12-30 icon audit:** Rendering the entire catalog revealed 15 localized upstream SVGs (Ukrainian, Korean, Chinese), including the regular and filled Bold/Italic/Underline/Strikeout controls. Canonical generic assets from the same pinned commit replace those; two were superseded by original PHO pictograms. The initial `icons/pho/` catalog contained 16 original, theme-tinted geometric pictograms, including distinct indent commands, spacing increase/decrease, pilcrow, multilevel list, A–Z sort, view/page controls and format painter. After checking all 16 against the full pinned Fluent catalogue, 11 were replaced with unmodified official SVGs (see audit); five original pictograms remain only where the closest stock drawing is already assigned to another function. The original set uses the repository license and a separate hash manifest. No Word screenshot or proprietary artwork was copied. The icon gate now rejects localized Fluent paths and external/non-monochrome content in original SVGs; the Rust catalog test checks actual registered IDs and parses every SVG with the app's bounded parser. See [the audit](ICON-AUDIT.md) for coverage and remaining parity limits.

## 2. Measurable visual parity checklist

| Area | Measured P5d rule | Implementation evidence |
|---|---|---|
| Layout grid / density | 4/8 px base spacing; chrome heights aligned to Word reference: title/QAT 40, tabs 39, ribbon 98, status 22, ruler 20, nav 270; control height 28; page outer margin 28; rounded cards/ribbon (8 px), flat lighter chrome, accent strip for Colorful; integrated app-drawn window frame by default | `theme::spacing`, `theme::size`; theme unit tests |
| Typography hierarchy | Inter Regular/SemiBold (craft-ui): caption 11, label 12, body 13, title 14, heading 20, display token 26; strong labels for titles; secondary muted text; all user-facing strings through i18n + vi catalog | `theme::font`, `shell.rs`, `cargo test -p pho-docs-ui-egui` (i18n tests) |
| Ribbon | Compact Office-style groups: controls on one/two rows (2 rows max; combos + icon buttons or up to 4 stacked icon+label actions), 1 px group dividers, group label caption 11 at the bottom, padding 4/8; icons with tooltip + accessible name; active underlines/toggles; disabled controls dimmed with truthful blocker tooltip; horizontal scroll overflow | `render_ribbon`, `render_ribbon_group`, `render_compact_command`, `render_stacked_command`; `editor-*-{light,dark}.png` |
| QAT / titlebar | New-look 40 px bar: app mark, AutoSave On/Off pill, compact QAT icons (per saved QAT), document name (14 SemiBold) with Modified/Saved status (kept in compact Read/Focus/Outline/Draft chrome too), centered rounded Search box, local PHO profile pill, Help, Window menu, and caption buttons added right-to-left in Close→Maximize→Minimize order (Close rightmost); accent strip for Colorful | `shell.rs` `show_document`/`caption_buttons`; titlebar/compact tests |
| Ribbon tabs | File button with icon, tab buttons with hover/selected accent underline (no crude filled text pills), key tips still appended to labels, contextual disabled tabs with reasons | `shell.rs` tabs panel; `editor-*-*.png` |
| Start / Backstage | Chrome nav rail 232 px with icons + selected accent state; light workspace with centred raised card (max 920 px, 16 px side gutter, 24 px padding, 8 px radius, border + soft shadow); heading/body hierarchy; Start Open/Sample/Blank actions with icons; Backstage pages inside the same card | `page_card`, `nav_button`, `show_root`, `show_backstage`; `start-*`, `backstage-*-*` |
| Options | Icon page buttons (enabled/disabled truthful), card surface; General holds Office Theme (Use system setting/White/Dark Gray/Black/Colorful) and Never change the document page color; the Options dialog stages edits and persists/applies on OK (§10; the Backstage page remains immediate); Display summarizes theme/ruler/zoom; checkbox/label styling follows theme | `render_options_page`, `render_theme_controls`, `state.rs` preferences; `options-*-*` |
| Canvas / paper | Gray workspace from `surface.canvas`; centred paper page (white light / warm white dark) with 4 px radius, 1 px edge, layered soft shadow, 28 px workspace margin; tile raster painted on the page; page stays single-page (no fake page gaps); `Page Width`/`Fit Page` account for 2×`PAGE_MARGIN` so no scrollbars appear at fit; rulers are raised strips with divider/ticks/accent margin markers, vertical ruler consumes width before the horizontal ruler, zero item-spacing + `ruler_layout` align both ruler edges to the page when fit (no 8 px double spacing) | `render_canvas`, `ruler_layout`, `render_ruler`, `preset_zoom`; tests `p5d_preset_zoom_accounts_page_margins_and_rulers`, `p5d_ruler_layout_aligns_page_edges_when_fit`; `editor-*-*`, `panes-rulers-*` |
| Status bar | 22 px chrome strip, caption 11 text; left status/Page/Words/Proofing/Text Predictions/Accessibility; right local `⋯` menu holding Text mode, Language, AutoSave and Saved/Modified state with tooltips/accessible names; compact icon zoom out/in, slider + percent field, icon presets (Page Width/Fit Page/100%), little-page cap warning | `shell.rs` status panel; `editor-*`, `view-text-mode-*` |
| Icons / states | 138 `UiIcon` mappings over 130 canonical pinned Fluent MIT SVGs and 5 original PHO SVGs (separate SHA-256 manifests; generic 24 px monochrome regular/filled assets; A8 exception) registered via craft-ui `AppIcons`/`IconSpec::svg` and tinted by theme ink/state; `check-icons.py` gate + negative self-test; hover/pressed/selected/disabled/focus ring/tooltips/AccessKit preserved; no Microsoft logo/brand-mark/font (Segoe)/screenshot | `icons.rs`, `crates/ui-egui/icons/fluent/`, `scripts/check-icons.py`; icon coverage test; all screenshots |
| Office themes/tokens | All raw colours live only in `theme.rs`; explicit palettes for Use system setting (White/Black by OS), White, Dark Gray, Black, Colorful (+accent strip), pinned craft-ui `ThemeDef`s for component pixels; page/shadow/workspace/hover/pressed/selected/disabled/chip tokens; white paper default in Dark Gray/Black to match the Word reference capture; unchecking Never change enables dark tile recolor (tested); saved/apply/repaint; invalid values fall back to System | `theme.rs`, `theme::tests::tokens_resolve_for_all_office_themes_and_page_recolor_option`, `semantic_tokens_meet_wcag_aa_and_primary_aaa_contrast_for_every_theme`, state preference test |
| Elevation / motion | Cards, dialogs, alerts and menus use raised surfaces + border + shadow from craft-theme/egui; page uses explicit layered shadow; no decorative animation added; motion tokens stay in reduced-motion default (`reduced_motion: true` until an OS/preference reduction signal is wired); dialog button order Primary then Cancel/Close; long labels wrap/ellipsize inside fixed-width cards | `page_card`, craft-ui `Dialog`/`Alert`, `theme::resolve_theme`; `dialog-*-*` |

## 3. Screens and evidence

The P5d baseline screens have light + dark captures from the real app using the cached
LibreOfficeKit bridge (45 named screens × 2 themes = 90 PNGs) in
[`docs/images/visual-polish/`](images/visual-polish/README.md): Start, editor tabs (Home/Insert/
Layout/References/Review/View), Backstage (Home/New/Open/Recent/Info/Info-history/Save/Save As/
Print/Export PDF/Options), Options pages (General/Display/Save/Language/Quick Access Toolbar/
Proofing/Customize Ribbon/Trust Center; Advanced/Add-ins stay disabled truthful), Find/Replace,
Command Search, Insert Table/Picture, Word Count, Font/Paragraph, Alert, Unsaved close,
Recovery draft, Navigation + Styles panes, rulers, Read/Focus/Outline/Draft views, Text mode
fallback, selection mini toolbar and context menu. These 90 PNGs predate the UI-first new Office
look slice (§8); the Word live-parity slice added nine exact 1920×1032 live captures under
`docs/images/visual-polish/live/` (§9), while a full 44×2 Office-theme recapture remains follow-up.

Automated checks: `./scripts/security-check.sh` (fmt/clippy/85 UI tests/i18n/raw-colour/C++
sandbox + smoke/MSRV/cargo-deny); UI tests include the token contrast test, icon coverage/stable
key test, preferences roundtrip (including persisted theme) and the existing recovery/recovery
dialog/disabled-reason tests.

## 4. Capture method

The P5d baseline app was launched from the working tree on X11 with the cached curated LibreOffice 26.8.3.1
program/fontconfig (`PHO_DOCS_CORE`, `PHO_DOCS_LO_PROGRAM`, `PHO_DOCS_FONT_CONFIG`,
`PHO_DOCS_STATE_DIR`); the P5d baseline wrote the legacy `theme=light|dark` preference to the private
state file and each named screen was driven by real UI clicks/keys with a local XTest helper and
captured with `import -window <client>`. The current UI-first slice uses the persisted Office theme
(Options → General / `theme=...`) and can be captured at fixed geometry with
`scripts/capture-live-window.py` (§9). The root Start window was
captured before unmapping it; the doc viewport was captured as its own client window. No
screenshot was edited or sourced externally.

## 5. Known gaps vs Microsoft Word (truthful)

- Icons use generic monochrome Fluent UI System Icons SVGs under MIT (A8 exception); §10 adds 8
  filled variants for active formatting toggles (no color/fixed-layer icon assets) and the original
  PHO Docs brand logo; exact Office
  ribbon metrics, Mica/OS window rounding, Fluent
  motion/elevation and proprietary fonts (Segoe) are intentionally not copied. Density/palette are
  close in structure, not pixel-identical.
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
- No claim of Microsoft Word pixel parity or endorsement; no Microsoft screenshots, logos,
  avatars, proprietary fonts (including Segoe Fluent Icons/MDL2) or trademarks are included; the
  only Microsoft-origin assets are generic Fluent UI System Icons SVGs under MIT with full
  license/copyright/manifest/check (A8 exception).
- Fluent icon approximations are explicit: `SpacingIncrease` uses `text_add_space_before` and
  `SpacingDecrease` uses `text_add_space_after` (no decrease/remove glyph in the pinned manifest);
  `FirstLineIndent`/`RightIndent` share `HangingIndent`; planned Draw/Design/Mailings/Help commands
  borrow Edit/ThemeLight/File/Help. Exact glyphs require a pinned commit, notice/manifest/hash and
  `check-icons.py` update.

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
The fixed Word 365 Windows 11 reference pack (88 captures) is now supplied untracked (§8.1); matched PHO captures at 1920×1032 are available for the live states in §9, while full paired measurement remains follow-up.

## 6. Detail-level + flow parity audit (expanded P5d request)

This section records the expanded "detail-level and flow parity" audit requested after the first
P5d screenshots. It is a clean-room behavioural/layout comparison only: no Microsoft asset, icon,
logo, screenshot, font, trademark or code is copied, and PHO Docs is not called Word.

### 6.1 Detail tokens (measured/implemented)

- **Chrome heights**: title/QAT 40, tabs 39, ribbon 98 (controls 1–2 rows, group caption bottom),
  status 22, ruler 20, nav 270; control height 28; page workspace margin 28; page card side gutter
  16 each; card max width 920, inner padding 24, radius 8, border 1, shadow offset [0,4] blur 14;
  page radius 4; status card shadow none.
- **Spacing**: 4/8 scale (`XS=4, SM=8, MD=12, XL=24, XXL=32`), 2 px micro gap inside ribbon rows,
  `item_spacing = 0` around page-card gutters, ruler offsets and mini-toolbar frames to avoid
  accidental 8 px drift (tests cover card metrics/ruler layout).
- **Typography**: Inter Regular/SemiBold from craft-ui; caption 11, label 12, body 13, title 14,
  heading 20, display token 26; strong title spans; secondary muted; wrapping/ellipsis for card
  copy and command labels.
- **Icons**: pinned Fluent UI System Icons MIT generic 24 px SVGs (single-ink tint via theme ink/state,
  A8 exception) with the documented spacing/indent/planned-command approximations above;
  tooltips + AccessKit labels on icon-only controls (including zoom out/in).
- **States**: craft-ui Variant hover/pressed/selected/disabled, theme widget states for
  noninteractive/inactive/hovered/active/open, focus ring `line.focus`, disabled reasons remain
  visible in tooltips (disabled Styles gallery cards use frame fill + secondary text + truthful
  reason); theme switch calls repaint.
- **Borders/radii/elevation/shadow**: card/popup/dialog 8 px, page 4 px, controls 4 px; soft layered
  page shadow; raised card/dialog/menu surfaces; no raw colour outside `theme.rs`.
- **States/data**: Office theme tokens verified AA ≥4.5 and primary-text AAA ≥7 by unit test;
  invalid `theme` preference falls back System; old preference files missing
  `never_change_page_color` default to checked (white paper); theme `ThemeDef`s are cached as
  `LazyLock<Arc<_>>` per theme (no per-frame clone); status zoom presets/autosave/text-mode/language
  are icon-only with labels/tooltips.

### 6.2 Flow parity (implemented / existing / blockers)

| Word-style flow | PHO Docs state | Evidence / blockers |
|---|---|---|
| Start → Backstage full-window → editor | Start/Home root window with File nav rail; doc Backstage replaces chrome with Back; editor returns via Back/Back to document | `start-*`, `backstage-*`, `editor-*` |
| Ribbon tabs/groups/command order | Home (Clipboard/Font/Paragraph/Styles/Editing/History/Zoom), Insert (Pages/Tables/Illustrations/Links), Layout, References, Review, View per registry order; compact icon groups with truthful disabled placeholders | `editor-*`; registry tests |
| Ribbon Display Options, QAT/contextual | Fluent ChevronDown menu with persisted Always/Show tabs only/Auto-hide; Show tabs only reveals the ribbon on tab click until a canvas press, Auto-hide follows the pointer over the top/ribbon region; icon QAT persisted; contextual tabs disabled until pinned LOK exposes object selection | `editor-*`, options keyboard, registry tests |
| Backstage File nav order | Home, New, Open, Recent, Info, Save, Save As, Print, Export PDF, Options; Print preview PDF + Save As/Export path panels | `backstage-*`, `backstage-info-history-*` |
| Options pages | General (Office Theme 5 choices, Never change document page color), Display (theme/ruler/zoom summary), Save, Language, Quick Access Toolbar, Proofing, Customize Ribbon, Trust Center; Advanced/Add-ins disabled truthful | `options-*-*` |
| Selection mini toolbar/context menu/Paste options | Shown on LOK nonempty selection + caret; icon+label actions; pointer blocking uses measured actual Area rect (Vietnamese labels included); plain-text Paste options, rich HTML/RTF blocked R3 | `selection-mini-toolbar-*`, `context-menu-*`; p5d mini-toolbar test |
| Find/Replace, Command Search | Ctrl+F/H bars, Ctrl/Alt+Q search panel with icons, disabled reasons and shortcut metadata | `dialog-find-*`, `dialog-replace-*`, `command-search-*`; tests |
| Font/Paragraph, Word Count, Insert Table/Picture | Craft-ui dialogs with verified controls, compact icon rows, truthful blockers; Insert Table rows/cols 1..20; picture 10 MiB local path | `dialog-*`; UI/engine tests |
| Save / Save As / Print preview / Export PDF | Save/Save As/explicit local save, SourceChanged refusal, PDF preview/export in state area, OS print dialog remains blocker | `backstage-save*`, `backstage-print-*`, `backstage-export-pdf-*`; engine/UI tests |
| Read/Focus/Outline/Draft/Text mode exits + Escape ordering | Escape exits auxiliary view only when no Find/palette/modal/action panel blocks; Text mode line navigation; compact chrome | `view-*-*`; `p4c2`/`p4c3` tests |
| Shortcuts/key tips/Alt navigation | Registry shortcuts (Ctrl+S/Shift+S, Z/Y, F/H, B/I/U, N/P etc), Alt key tips F/H/I/L/R/E/V, key-tip Escape cancellation | `commands`/`shell` tests |
| Close/unsaved/recovery/SourceChanged | Dirty close Save/Discard/Cancel dialog, recovery Restore/Discard/Keep, 2-crash breaker, SourceChanged refusal warning | `dialog-unsaved-*`, `dialog-recovery-*`, `dialog-alert-*`; UI/engine tests |
| Multi-window / Window menu / empty-dirty-error | One viewport/window per document, Window menu focus, Start recent/pinned, empty/gallery states, alerts | `start-*`, tests; handoff Linux only |
| Not faked / blockers | Page gaps/multi-page paper layout, true Go To page, contextual selection, OS print dialog, system font opt-in, rich clipboard, reduced-motion preference | Disabled with reasons or documented DESIGN-POLISH §5/P4/P5c; no fake features |

The `docs/images/visual-polish/` baseline remains the P5d light/dark 90 screenshots; the
Word live-parity slice adds nine exact 1920×1032 live captures under `live/` (§9), and a full
Office-theme 44×2 recapture remains follow-up. Code review fixes
also added tests for fit-page margins, page-card gutters/narrow widths, ruler edge alignment and
measured mini-toolbar pointer edges (including Vietnamese labels).

## 7. Fixed reference environment protocol (Word 1:1 parity target, clean-room)

This protocol governs any claim that PHO Docs matches Microsoft Word's desktop shell layout,
interaction, detail or flow. It is a **measurement protocol**; it does not copy Word assets or
fonts into the product. The independent review on 2026-12-21 found no live fixed Word baseline
available in this Linux workspace; the fixed reference pack and live 1920×1032 PHO captures
now exist (§8.1, §9), but full matched pixel/overlay comparisons remain pending. The handoff screenshot pack was from `5c38f69` (before the P5d review fixes);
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
   screenshots or stale commits. The fixed 88-capture Word 365 / Windows 11 reference pack is now
   supplied untracked (§8.1), and live PHO captures at 1920×1032 exist for the states in §9, but
   full matched pair comparisons remain qualitative only.

## 8. UI-first new Office look slice (2026-12-21)

This slice targets **1:1 Microsoft Word UI/UX** (every screen, small detail and flow) in the
clean-room A8 boundary above; it does not claim pixel/1:1 completion without a fixed reference
capture.

- **Office themes (5 choices):** Use system setting (default; follows OS light/dark → White or
  Black), White, Dark Gray, Black, Colorful (White + primary accent strip on titlebar/ribbon).
  Semantic palettes, page/workspace/shadow/accent/chip tokens and rounded chrome live only
  in `theme.rs`; craft-ui component pixels receive matching pinned `ThemeDef`s. Theme choice and
  keycap/pill states are persisted in private `preferences.txt` (0600), applied immediately with
  repaint; Options > General now holds the Word-style Office Theme picker, while Backstage Info has
  an Office Theme/local-profile summary (no account/cloud).
- **Never change the document page color:** white paper is kept by default in Dark Gray/Black to
  match the Word reference capture (checkbox checked); unchecking Options > General *Never change
  the document page color* enables the deterministic dark-paper/light-text tile transform (pure
  `recolor_page_bytes` with test). White/Colorful are unaffected. AA contrast and primary-text AAA
  are unit-tested for every theme and both page-color modes.
- **Ribbon Display Options:** persisted local modes **Always show ribbon**, **Show tabs only** and
  **Auto-hide ribbon** with Fluent ChevronDown icon/accessible label/tooltip in the ribbon and
  fallback tab row. Show tabs only reveals the ribbon on tab click and clears the reveal on a canvas
  pointer press; Auto-hide shows while the pointer is over the top bar/tabs/ribbon and hides over
  the canvas; no fake pin/collapse state; narrow windows keep tab/chip horizontal scroll and
  tooltips.
- **Fluent UI System Icons (MIT, A8 exception):** 136 `UiIcon` mappings over 132 monochrome generic 24 px
  regular/filled SVG files (pinned commit `acc9fdaa…`, MIT copyright notice + full `LICENSE-MIT`), loaded
  through craft-ui `register_app_icons`/`IconSpec::svg` and tinted by theme ink/state tokens. No
  Microsoft logo/brand icon, Segoe font or screenshot is included; `scripts/check-icons.py` gate +
  negative self-test and `ATTRIBUTION.md`/`NOTICE` record provenance. Approximations are documented
  in `icons.rs` (§5): spacing increase/decrease borrow before/after-spacing glyphs because the pinned
  manifest has no remove-space glyph.
- **New Office look chrome:** 40 px title/QAT row (white/gray titles, accent strip for Colorful) with
  app mark, green AutoSave On/Off pill, QAT actions, document name + Modified/Saved status (kept in
  compact Read/Focus/Outline/Draft chrome), centered rounded Search box, local PHO profile pill,
  Help, Window menu, and caption buttons added right-to-left as Close→Maximize→Minimize (Close
  rightmost); 39 px tab row in order `File, Home, Insert, Draw, Design, Layout, References,
  Mailings, Review, View, Help` with `Comments`, `Editing` (local Read/Edit toggle), `Catch up` and
  primary `Share` chips at the reference position with truthful disabled reasons (cloud/Share out of
  scope v1); 98 px rounded ribbon card with thin border, group captions/dividers, Paste-large
  clipboard group, horizontal Styles cards (Normal/Title/Subtitle/Heading 1/2; disabled cards use
  frame fill/secondary text + truthful reason), Voice/Add-ins/Editor disabled placeholders, compact
  tabs at narrow width. Backstage/Options/Dialogs/Panes/Views/Status inherit the same
  token/radius/typography/Fluent-icon language. Built-in craft-ui `ThemeDef`s are cached
  `LazyLock<Arc<_>>` and borrowed per frame.
- **Known gaps vs references (honest):** OS window rounding/Mica transparency are not implemented; the integrated app titlebar and
  caption plan are implemented for captured frames (§9), while macOS inset/tiling-native frames stay
  platform-provided; all Fluent icons remain monochrome (tinted by ink/state; no color/fixed-layer
  icon assets), the original PHO Docs brand logo is colour artwork, Word account/avatar/Copilot,
  cloud Share/Comments/Catch up, Mail Merge, Macros, Add-ins and cloud dictionaries remain
  omitted/disabled truthfully; Backstage/Options/dialogs implement only the local subset; the
  fixed 88-capture Word 365/Windows 11 reference baseline is supplied untracked (§8.1); live
  PHO captures at 1920×1032 are committed for the §9 states, while full matched recapture remains
  follow-up. No pixel-perfect or 1:1 completion claim is made.
- **Evidence status:** theme/page-color/icon/ribbon/titlebar changes are covered by 81 headless UI
  tests (including old preference-file page-color default, caption order, Show tabs only reveal/
  canvas clear, titlebar regions, modal overlay captions and resize blockers); nine exact 1920×1032
  live captures cover White/Black editor/Start and White Options/Find/Replace/Font/Paragraph (§9);
  recapturing all 44 states in White/Black remains follow-up. Existing
  `docs/images/visual-polish/*-light.png`/`*-dark.png` are the P5d baseline and do not show the new
  themes; no reference image is committed or edited into screenshots.

### 8.1 Fixed Word baseline now supplied (2026-12-22)

The untracked Windows reference pack `ChatGPTReview/word-reference/` + `MANIFEST.md` now supplies
**88 Word screenshots** (44 mapped PHO states × White/Black; Word 365 build 2611/20625.20262,
Windows 11 26H2, 1920×1032 client, 100% scale, English, maximized, A4/1in margins; `view-text-mode`
has no Word equivalent). Reference images remain untracked review-only evidence; none is copied.
Direct measurement from `word-editor-home-{light,dark}.png`: Light/White chrome+workspace `#F0F0F0`,
ribbon `#FFFFFF` y≈79–176 (~98 px), search `#FAFAFA`, status `#F5F5F5` ~22 px, white page
x≈556–1346 (~792 px) starting y≈196, accent `#185ABD`; Dark/Black chrome+workspace `#0A0A0A`,
ribbon `#292929`, search `#1F1F1F`, status `#141414`, page **still white**, accent `#598FEC` (PHO
uses `#2F6FD6` for AA contrast with white primary-button text; recorded deviation). PHO was updated
to `TOP_BAR=40`, `TAB_BAR=39`, `RIBBON=98`, `STATUS_BAR=22`, measured White/Black colors and
white paper default in Black (the *Never change document page color* checkbox can be unchecked for
dark-page recolor; default keeps white paper to match the reference capture). MANIFEST mapping
deviations/equivalents are recorded: `backstage-open`≈`backstage-recent`, `backstage-save`=post-save
editor, Options is now a modal dialog over the editor close to the Word capture, Options Keyboard ≈
Word QAT page, `dialog-font-paragraph` maps to separate local Font and Paragraph dialogs (Font matches
the capture's dialog; Paragraph is the separate Word flow), Find = docked Navigation pane, Replace =
modal Find and Replace dialog, native picture picker/recovery banner/unsaved prompt/mini toolbar have
local equivalents.

**Remaining gaps vs the 88-capture baseline (not claimed as identical, updated 2026-12-22):**
Options applies preferences immediately and its OK/Cancel both close without staged rollback; Find
Navigation pane shows local Results/Headings/Pages guidance (no per-match result list and no page
geometry); Replace dialog's More >> and Go To tabs are disabled truthfully (advanced options/GoTo
blocker); Font dialog's Advanced tab and unsupported effects/styles are disabled, absolute size is
blocked; Paragraph dialog's first-line/right indent, exact before/after spacing and At least line
spacing are disabled with supported local actions instead; Start/Backstage uses local template cards,
sample files, Recent/Favorites chips, local search and a local table (no online templates, cloud
Shared, file picker or account); status bar shows `Page X` (no total page count callback), proofing/
Accessibility/Text Predictions are truthful unavailable/off placeholders, and shows Focus/Read
Mode/Print Layout/Web Layout (disabled) and zoom controls; the default frame is now an integrated app
titlebar with drag/double-click/edge-resize zones (macOS Inset/tiling-native policy preserved; only
OS-specific drag/resize live smoke remains), and 1920×1032 live captures are committed in
`docs/images/visual-polish/live/` via `scripts/capture-live-window.py` XComposite; Home ribbon uses
pinned single-ink Fluent SVGs and horizontal scroll instead of Word's overflow dock; native Windows
picker/printer/cloud Share/Account/Copilot/Mailings/sensitivity are disabled/omitted truthfully. Full
44×2 recapture and Windows/macOS smoke remain follow-up; no pixel-perfect/1:1 claim is made.

### 8.2 Reusable Office components and live-verified parity slice (2026-12-22)

- **Shared components:** `crates/ui-egui/src/office.rs` is document-independent UI (tokens, icons,
  i18n only): caption buttons, AutoSave pill, titlebar search box, local account placeholder,
  ribbon surface/group/launcher/tab, Start/Backstage search/chip/template-card/rail/table helpers,
  reusable modal `dialog_shell`/`options_dialog`, and status labels. Sheets/Presentations can reuse
  the same crate module or move it to a shared craft crate later.
- **Closed live gaps:** Options is a centered modal over the editor with category rail, content
  scroll, title-bar close and OK/Cancel; Find (Ctrl+F) is a docked Navigation pane with search field,
  Headings/Pages/Results tabs, hints and Previous/Next; Replace (Ctrl+H) is a separate modal with
  Find/Replace/Go To tabs, Find what/Replace with fields and Replace/Replace All/Find Next/Cancel;
  Font and Paragraph are separate dialogs (Font: local fonts, style, color/underline, supported
  effects, preview; Paragraph: alignment, indentation actions, line/paragraph spacing, truthful
  blockers); Home ribbon renders Clipboard/Font/Paragraph/Styles/Editing plus Voice/Sensitivity/
  Editor/Add-ins groups with launchers, six Styles cards (including truthful disabled No Spacing),
  more-styles arrow and full command groups; status bar re-orders Page/Words/proofing/Text
  Predictions/Accessibility left and Focus/Read Mode/Print Layout/Web Layout/zoom right; Start/
  Backstage use the narrower Start/Backstage rails, template-card rows, Recent/Favorites/Shared
  chips, working local file search and an Open table; the ribbon no longer paints a black gap or
  scrollbar strip, and launcher arrows are painter-drawn (no missing glyph).
- **Live verification (controlled single launches, XComposite exact-size captures, process closed after):** app
  launched with `DISPLAY=:1`, `env -u WAYLAND_DISPLAY`, private state dirs and cached LibreOffice;
  exact 1920×1032 White/Black editor/Start and Options/Find/Replace/Font/Paragraph live captures are
  committed under `docs/images/visual-polish/live/` (see §9); no Microsoft reference image was copied into the repo.
- **Review follow-up (2026-12-22):** titlebar command search is disabled with a truthful tooltip
  when `document_shortcuts_blocked` (read-only/Outline/Draft/modal) and palette actions are guarded;
  Find/Replace shortcuts and palette entries are unavailable in Focus, entering Focus/compact closes
  any open Find pane, and Find Headings early-return updates `find_text_focused`; Backstage Home/New
  template blank cards open a real NewBlank action; template-card page ink uses AA contrast on both
  paper modes and fallback text uses `accent_text` (theme contrast test covers page ink); Options
  disabled categories are non-clickable with reasons and Display's ruler default applies to the open
  document; Customize Ribbon lists every hideable tab; root Recent has one table (with Pin/Unpin)
  instead of a duplicate list; Focus/compact and ribbon display changes reset transient Find/reveal
  state (key-tip tab switches set reveal); Font dialog spacing is compacted to fit 684 px live
  windows; legacy persisted `FontParagraphDialog` QAT maps to `FontDialog`; `check-icons.py` now
  checks positional `UiIcon`/`GLYPHS`/`FLUENT_ICON_FILES`/manifest order (with self-test) and
  missing vi effect/Sensitivity strings are present. Live captures of the final Options, Find and
  Replace views are under `docs/images/visual-polish/live/`; the app was closed after capture.
- **Still open:** listed in §8.1; full 44×2 live recapture and OS-specific titlebar/Mica smoke remain
  follow-up/out of this slice.

**Review fixes (2026-12-22):** old preference files lacking `never_change_page_color` now default to
checked (white paper), matching `UiPreferences::default()`/`theme::stored_state`; caption buttons are
ordered Close rightmost; Show tabs only reveal is set on tab click and cleared on canvas press;
compact topbar keeps document name and Modified/Saved; disabled Styles gallery cards use disabled
fill/text + truthful reason; the ribbon display menu uses the Fluent ChevronDown SVG; Options helper
text and missing vi rows (Ink/Designer/Start Mail Merge/Drawing) are fixed; `theme::root_env` borrows
cached `Arc<ThemeDef>`s; `PERF`/`DESIGN-POLISH` text and screenshot claims match the committed P5d
baseline plus the §9 live captures and documented follow-up gaps.

## 9. Word live-parity slice: 1920×1032 evidence, integrated titlebar and Word-style Options (2026-12-22)

**Risk class R2** (UI code, viewport/frame policy, capture tooling only; no dependency, pin, workflow, backend
or asset provenance change; no Microsoft asset copied).

- **Integrated titlebar (single titlebar):** `decide_frame()` now defaults to `TitleBarPref::Integrated`
  (`PHO_DOCS_TITLEBAR=system` remains an explicit override; platform policy keeps macOS `Frame::Inset`
  traffic lights and tiling-compositor native frames). The document viewports apply the same frame policy.
  App caption buttons are shown only for integrated frames and mac inset leading space is reserved. The
  app titlebar is a drag region (`ViewportCommand::StartDrag`) with double-click maximize/restore; presses on
  interactive controls are excluded via the previous-pass interactive rects so caption/QAT/search/profile
  clicks never drag the window. Decoration-less windows get invisible 5 px edge/corner hit zones sending
  `ViewportCommand::BeginResize`; closing still goes through the existing dirty-document confirmation.
  Covered for the document titlebar, document Backstage, text-fallback titlebar and root Start window;
  unit tests cover titlebar drag, double-click, control exclusion, resize edge mapping, BeginResize
  and blocker-cut strips for scrollbar/status controls. The responsive header ellipsizes the document
  name, hides/shrinks centered search below 1600 px and reserves right-side/caption room; macOS
  lights follow `lights_room` side/full-screen. While a craft-ui modal is open, an above-foreground
  `Order::Tooltip` titlebar overlay keeps drag and caption Close/Minimize/Maximize usable (tested).
  Disabled controls use `on_disabled_hover_text` + AccessKit descriptions; the capture-state hook is
  consumed only after a document window exists; `PHO_DOCS_WINDOW_SIZE` is validated per window
  minimum. OS-specific macOS/Windows live drag/resize remain environment-untested here (blocker note).
- **1920×1032 live capture:** `scripts/capture-live-window.py` resizes a live X11 client to the requested
  exact size and reads the full window through XComposite (works even when the WM pins the window partly
  offscreen; no screenshot editing, no input automation, Pillow only). `PHO_DOCS_WINDOW_SIZE` selects the
  initial size and `PHO_DOCS_CAPTURE_STATE` (`options|find|replace|font|paragraph|home|new|open|recent|info`)
  is a review-only startup hook that opens an existing UI state. All live captures below are 1920×1032
  from the running app, with each process closed after capture; untracked Word references never enter
  commits or product assets.
- **Live captures (White/Black unless noted):** `docs/images/visual-polish/live/live-white-editor.png`,
  `live-white-start.png`, `live-black-editor.png`, `live-black-start.png`, plus White dialog states
  `live-white-options.png`, `live-white-find.png`, `live-white-replace.png`, `live-white-font.png`,
  `live-white-paragraph.png`.
- **Per-group comparison against `ChatGPTReview/word-reference/` (matched / still different):**
  1. **Options modal:** matched centered modal over dimmed editor, category rail (including disabled
     Advanced/Add-ins), General sections, Office Background + Office Theme dropdowns, User name/Initials
     fields, disabled checkboxes, Privacy Settings button, OK/Cancel order and tall responsive body.
     Still different: category order/content (no Accessibility page), several Word option rows are
     disabled local placeholders, preferences apply immediately (no staged Cancel rollback), and dialog
     chrome/typography are craft-ui/Inter rather than Word's exact metrics.
  2. **Home ribbon:** matched full-width 98 px white strip, Clipboard/Font/Paragraph/Styles/Editing/Voice/
     Sensitivity/Editor/Add-ins group order at 1920, six Styles gallery cards + more-styles arrow, group
     launchers, and all groups fitting without clipping. Still different: single-ink Fluent SVGs instead of
     Word multi-colour icons, Font group puts color/highlight as combos and disables Font size rather than
     Word's size combo, Styles card widths/group spacing are narrower, no Word overflow menu, and exact
     group x-positions differ.
  3. **Titlebar/tab row:** matched centered Search box, neutral AutoSave toggle pill, QAT, document
     name/status, tab order and spacing, Comments/Editing/Catch up/Share chips, local PHO profile, Help,
     Window menu, caption buttons and single integrated titlebar. Still different: Word icon/account
     styling and spacing, and macOS/Windows native drag/resize behaviour is not live-tested here.
  4. **Start/Backstage:** matched narrow stacked-icon rail, New heading, template-card row, Recent/Favorites/
     Shared chips, local file search, recent table with Pin/Open, and no duplicate lists. Still different:
     Word's eight template thumbnails/online template search/date-modified column, bottom Account/Options
     rail entries, and local sample cards are plain paper previews.
  5. **Status bar:** matched 22 px bar, left Page/Words/proofing/Text Predictions/Accessibility and right
     Focus/Read Mode/Print Layout/Web Layout disabled/zoom/100% ordering, with `N words` once callbacks
     arrive. Still different: no total page count (`Page X` only), initial callbacks can show dashes,
     proofing/Accessibility/Text Predictions are truthful placeholders, and local Text mode/Language/
     AutoSave icons remain on the left.
  6. **Navigation/Replace/Font/Paragraph:** matched 270 px docked Navigation pane with search field,
     Headings/Pages/Results tabs, hints and Previous/Next; separate 560 px Replace dialog with fields and
     Replace/Replace All/Find Next/Cancel; separate Font and Paragraph dialogs with footers (Font now fits
     its 684 px live height) and truthful disabled blockers. Still different: Word's exact text/list
     rows, Font effects/Advanced/More>>/Go To unavailable locally, and dialog sizing differs from Word.
  7. **Reusable `office.rs` components:** titlebar/caption/AutoSave/search/account helpers, ribbon surface/
     group/launcher/tab, Start/Backstage rail/chips/template-card/table/search, modal dialog shell and
     Options dialog layout, titlebar drag/resize hit helpers and status labels are document-independent.
     Still local to `crates/ui-egui` (not yet a separately versioned shared crate) and tests cover core
     interactions rather than every visual pixel.
- **Evidence:** `./scripts/ui-check.sh` exit 0 with **85 UI tests** and **127 total workspace tests** (including
  integrated titlebar/resize tests and positional icon-order self-test); `python3 scripts/fidelity-check.py`
  exit 0 (12/12 fixtures, `NEGATIVE PASS`). Live runs used `DISPLAY=:1` with `env -u WAYLAND_DISPLAY`,
  private state dirs and the cached LibreOffice core; no app process was left running. Full 44×2 live
  recapture and Windows/macOS smoke remain follow-up.


> **Update 2026-12-23:** §10 records the follow-on Word parity slice 2, superseding several gaps listed above: monochrome filled Fluent icon subset and the original PHO Docs brand logo, widened Font/Styles group fitting all Home groups at 1920, staged Options with Word category order, eight original local templates with Date modified and bottom rail entries, status-left cleanup, refreshed White live captures and same-size comparison metrics; full 44×2 recapture and OS smoke remain follow-up.

## 10. Word parity slice 2: monochrome filled icons, PHO Docs brand logo, Font group, staged Options, local templates and status cleanup (2026-12-23; review updated)

**Risk class R2** (UI code, pinned MIT SVG assets, original PHO Suite logo copy and original local
seeds; no dependency, pin, workflow, backend or Microsoft asset change).

- **Fluent icons (pinned commit `acc9fdaa…`, MIT):** 136 `UiIcon` mappings over 132 monochrome
  24 px SVG files — regular plus 8 filled toggle variants (Bold/Italic/Underline/Strikeout/
  alignment when active). **No color or fixed-layer Fluent SVGs are bundled**; every Fluent icon is
  tinted by the active theme/state. Color mappings and the unused indent/Bullet/Numbering filled
  variants (no real toggle/removal state) were removed, with `manifest.json`/`NOTICE.md`/`ATTRIBUTION.md`/
  `check-icons.py` and its negative self-test updated. Bullet/Numbering are add-only actions in
  pinned LOK (no removal schema), so `command_active` reports them false and they never show a
  stuck pressed/filled state (tested); filled icons are only claimed for real active states. Closer Word glyph mappings at the pinned set: Replace `text_replace`, Spelling/Proofing
  `text_grammar_checkmark`, Editor `pen_sparkle`, Sensitivity `shield`; Borders/Shading are
  truthful disabled placeholders mapped to `border_all`/`paint_bucket`. Remaining documented
  approximations: spacing uses `text_add_space_before/after` (no direct remove-spacing glyph),
  FirstLineIndent/RightIndent share `HangingIndent`, FormattingMarks uses `text_paragraph`, and
  planned Design/Mailings/Help surfaces borrow `ThemeLight`/`File`/`Help`; Borders/Shading have no
  backend command (truthfully disabled with a reason). No Microsoft logo/brand/font/screenshot is
  used.
- **PHO Docs brand logo:** original PHO Suite logo artwork (2026-12-21) copied as
  `assets/brand/pho-docs.svg` (static) and `assets/brand/pho-docs-animated.svg` (README header),
  with `assets/brand/pho-docs-256.png` rasterised from the static SVG for the eframe window/taskbar
  icon (`ViewportBuilder::with_icon`). The titlebar/Start/Backstage app mark renders the original
  static SVG through a runtime craft-ui fixed-layer copy (only a CSS class is added; colours
  #1D4ED8/#93C5FD unchanged). README, NOTICE and ATTRIBUTION record the original brand asset;
  Windows/macOS packaging icon wiring remains follow-up (no packaging assets exist yet).
- **Font group:** Word-like two-row layout driven by the registry (`font_group_rows` partitions
  `group.commands`, test checks every command except the launcher is rendered): family combo,
  truthful disabled size combo (`—`, FontHeight remains a pinned-LOK no-op) with AccessKit
  "Font size" label/description, Grow/Shrink; second row toggle icons plus Highlight then Font
  Color. Styles cards widened and group gaps tightened so all Home groups including Add-ins fit at
  1920 (live capture). Active toggles use filled icons; horizontal scroll/ribbon display menu
  remain for narrower widths (no dedicated overflow dock yet). Absolute size and font effects/
  Advanced stay truthful blockers.
- **Options dialog:** edits are staged in `DocumentWindow.options_draft` and rendered without
  persistence; **OK** saves the full draft privately, applies theme/language/ruler/autosave/QAT/tab
  changes and closes; **Cancel**/Escape discard (tests cover cancel/commit). OK merges only fields
  changed from the open-time baseline into the current preferences, so concurrent AutoSave/theme/
  QAT edits from another window are preserved; save errors stay in dialog error state and clear on
  successful retry or Cancel without erasing the prior document status.
  Category order follows Word: General, Display, Proofing, Save, Language, Accessibility (disabled
  truthful), Advanced (disabled), Customize Ribbon, Quick Access Toolbar, Add-ins (disabled), Trust
  Center. Added truthful rows for multiple-display optimization, Collapse Search box, Display
  white-space/highlighter/tooltips and authoring-language/proofing. The Backstage Options page
  stays immediate and now uses immediate-action wording; the dialog uses accepted-action wording.
  Staged-draft/preference helpers live in `shell.rs`; reusable document-independent pieces live in
  `office.rs`. Not every Word option/page is implemented.
- **Start/Backstage:** eight original local template cards (Blank document, Welcome guide, Single
  spaced, Calendar snapshot, Table of contents, Chronicle resume, Chronicle cover letter, Project
  report) drawn by reusable `office::template_card_preview` with no external art; the blank key is
  normalized to the blank seed and each non-blank opens an original RTF seed via
  `pho_docs_engine::create_template_document` as an untitled local document. Recent table has a
  right-aligned **Date modified** column with relative local times (`just now`, `Nm/Nh/Nd ago`)
  cached per path for 30 s to avoid filesystem calls every frame. Start rail is Home/New/Open with
  bottom Account (disabled local placeholder) and Options; document Backstage keeps its page rail
  and adds the same bottom entries. Online/remote templates, account identity and Word template
  art are not used.
- **Status bar:** left matches Word's order (status notice if any, Page, Words, Proofing, Text
  Predictions, Accessibility); local Text mode, Language, AutoSave and Saved/Modified moved into a
  right-side `⋯` menu with an AccessKit "Local status and controls" label/tooltip. Total page count
  is not exposed by pinned LOK, so `Page X` remains truthful (no fake `of Y`). Web/Side-by-Side/
  Split stay disabled blockers.
- **Reusable `office.rs`:** `TemplatePreview`/`template_card_preview`, `OptionsDialogOutcome`,
  date-aware `table_row`, caption/inset/resize helpers and modal titlebar overlay are
  document-independent; staged preference/commit helpers stay in `shell.rs` beside DocumentWindow
  state. Still inside `crates/ui-egui` for later Sheets/Presentations reuse.
- **Evidence (2026-12-23):** `./scripts/ui-check.sh` (**85 UI tests / 127 total workspace tests**, i18n
  vi, icon/font gates) and `python3 scripts/fidelity-check.py` (12/12 fixtures, `NEGATIVE PASS`)
  pass. Controlled single-launch live captures at exact 1920×1032 refreshed
  `docs/images/visual-polish/live/live-white-start.png`, `live-white-editor.png` and
  `live-white-options.png` (monochrome icons + PHO Docs brand logo visible; no input automation;
  processes closed). Same-size `compare-word-screenshots.py` measurements (measurements only, not
  identity and diffs not committed): Home editor mean abs diff 4.045/255, differing 11.4312%;
  Start 7.626/255, 92.3157%; Options General 41.443/255, 56.4663% (modal geometry/content and a
  tooltip artifact differ). Full 44×2 White/Black recapture, matched per-state comparisons and
  Windows/macOS smoke remain follow-up; no pixel-perfect/1:1 claim is made.
- **Still open vs Word:** remaining monochrome-only icons by design (no Microsoft/color Fluent
  assets), documented glyph approximations, exact Font/ribbon metrics and dedicated overflow dock,
  full Options pages/controls and live previews, Word's exact template thumbnails/online templates/
  account, total page count, OS-specific smoke and full recapture.


## 11. Word parity slice 3: single-window Start/editor, Word AutoSave and icon/detail audit (2026-12-23)

**Risk class R2** (UI/window-host behaviour, monochrome MIT icon assets and local drawing; no dependency, pin, workflow, backend or Microsoft asset change).

- **Single-window Start → document:** the root Start viewport is now the main Word-style window and hosts an open document in the same viewport (`Workspace.root_document`; `DocumentWindow.viewport_id = ViewportId::ROOT`). Start/Blank, all eight local templates, Open/Recent/sample, first CLI initial path and handoff when Start is visible open in the root viewport (no second window); subsequent windows/handoff while a document is active keep the existing separate-window path. Root title switches to the document title and returns to "PHO Docs" on closing the root document; closing it returns to Start rather than closing the app. Tests cover Blank, Open path and startup path; review hook `PHO_DOCS_CAPTURE_STATE=start-blank` opens Blank from Start for exact live capture.
- **Word AutoSave:** removed the green combined pill. `office::auto_save_pill` now draws the "AutoSave" label outside and a Word-like outlined switch pill with a knob and translated `On`/`Off` text inside (blue accent knob when On, neutral knob when Off; no green AutoSave state token is used), truthful local recovery-draft tooltip and AccessKit label. New vi rows for AutoSave/On/Off.
- **Icon/detail audit (monochrome only, no Microsoft assets):** 136 `UiIcon` mappings over 132 monochrome regular/filled Fluent SVGs (pinned MIT commit; 8 filled active formatting toggles only; no color/fixed-layer assets). Added closer Word glyphs/commands: Change Case (`text_change_case`), Text Effects (`text_effects`), Multilevel List (`text_bullet_list_ltr`, shared with Outline), Sort (`arrow_sort`), Next (`arrow_right`), Select All (`cursor`); Borders/Shading (`border_all`/`paint_bucket`) remain truthful disabled placeholders. Font group now follows the Word two-row model (family/size/grow/shrink/Change Case/Clear Formatting row 1; Bold/Italic/Underline/Strikeout/Sub/Super/Text Effects/Highlight/Font Color row 2), with Highlight/Font Color rendered as icon + theme-colored underline swatch from `theme::palette_color` and an AccessKit combo label; size combo parses point values from `FontHeight` unit strings (e.g. `.uno:FontHeight=12 pt`) and `CharHeight` callbacks, preserves fractional points, shows `Default` only for explicit `Default`/`unset`, and shows `—` for mixed/unknown/invalid; a unit fixture covers `.uno:FontHeight=12 pt`, `10.5 pt`, `CharHeight=11.25`, default/mixed/invalid. The current cached-LO open did not provide a size callback, so live shows `—`, not fabricated Default; FontHeight command remains disabled as a no-op. Paragraph group trims non-Word ribbon entries (kept in registry/search/dialog) and adds Multilevel/Sort/Borders/Shading. Ribbon compact/horizontal commands use the larger `Md` control size; selected `Select All` uses the cursor glyph. Generic Backstage/dialog buttons now map icons by localized action label (Close/Cancel/OK/Save/Save As/Open/Cut/Copy/Paste/Select All/Refresh/Add/Remove/Previous/Next/Find Next/Replace/Restore/Discard/Text mode), Find/Replace dialog controls have icons, Options dialog category/footer buttons have icons, status local menu uses the More icon, and new test asserts every ribbon/group command and status icon maps to a non-empty monochrome asset.
- **Per-group matched / remaining audit (1920×1032 Word reference):**
  1. **Titlebar/QAT/AutoSave/search/account/captions:** matched PHO Docs brand logo mark, Word AutoSave label + Off/On switch styling (neutral/blue, no green), QAT save/undo/redo, centered Search, document title + Saved/Modified, local profile pill, Help, Window menu, Help, caption buttons; remaining: exact Word font/metric spacing, version-control/account identity, Word's title-bar command box styling, and exact QAT icon-order differences.
  2. **Tabs/chips/ribbon:** matched File tab + tab order, comments/editing/catch-up/share chips (cloud disabled truthfully), all Home groups including Add-ins fitting at 1920, Clipboard Paste/Cut/Copy/Format Painter, Font two-row layout with Change Case/Clear Formatting/Text Effects/Highlight/Font Color swatches/truthful size combo, Paragraph align/bullets/numbering/multilevel/indent/line spacing/sort/show-hide/borders/shading, Styles gallery cards widths/spacing, Editing Find/Replace/Select All, Voice/Dictate microphone, Sensitivity shield, Editor pen, Add-ins, group launchers, ribbon display chevron; remaining: exact Word group widths/positions and typography, disabled local placeholders (Format Painter, Change Case, Text Effects, Multilevel List, Sort, Borders, Shading), monochrome glyphs instead of Word multi-tone icons (owner constraint), no dedicated Word-style overflow dock (horizontal scroll remains), and exact Word Help/Design/Mailings placeholders.
  3. **Page/ruler/status:** matched gray workspace + page card/shadow/25–28 px margins, single-page canvas, horizontal/vertical ruler bands and fit-page math, 22 px status bar left Page/Words/Proofing/Text Predictions/Accessibility and right Focus/Read/Print/Web/zoom/100%, local controls in right More menu; remaining: no total page count (`Page X` only, truthful), proofing/accessibility placeholders, no multi-page/page-gap view, and exact Word status icon glyphs.
  4. **Start/Backstage/Options/dialogs/Find/Replace/Font/Paragraph:** matched Start→document in one root viewport, eight original local template cards with Blank selection tracking, Recent/Favorites/Shared chips, search field, recent table with Date modified, Account/Options bottom rail, local-only Backstage info/save/print/export, staged Options with Word category order and OK/Cancel icon buttons, Find/Replace dialog icons/buttons, Font/Paragraph basic dialogs with close icons and truthful blockers; remaining: Word exact thumbnail artwork/online templates, Microsoft account/sign-in, fuller Options pages/rows and exact dialog sizing, and a few residual text-only secondary links/status labels.
  5. **Dark theme:** token-driven neutral AutoSave switch and monochrome icon tinting apply to all themes; Black editor, Options, Replace, Font and Paragraph live captures are refreshed. Font/Paragraph/Options/Replace use light dialog surfaces over Black chrome (matching Word's dark Font reference's light modal treatment); remaining differences include dialog size/placement/content and Word's complete font list/size controls. The fixed reference pack includes a Font dialog image but no standalone Paragraph dialog image, so Paragraph has no direct paired metric here.
  6. **Reusable `office.rs`:** `auto_save_pill`, dialog/card/table/template/caption helpers remain document-independent; remaining: still local to `crates/ui-egui` rather than a versioned shared crate.
  7. **Secondary benchmark — WordCraft (not the product target):** the clean-room PHO Start→document single-root flow, eight local templates, Home group structure, monochrome icon constraint, status `Page X` truthfulness and local-only rail broadly align with WordCraft's public editor/backstage patterns. Remaining differences include WordCraft's optional/default Navigation tree, always-visible rulers, real multi-page/sample content and page/word/language counts; PHO must not invent counts or LOK callbacks. WordCraft's stronger Backstage rail/header/thumbnail treatment is a secondary pattern reference only; the acceptance target remains actual Microsoft Word's fixed 88-capture pack in `ChatGPTReview/word-reference/`, not WordCraft. Source: <https://github.com/storytold/wordcraft>. No WordCraft screenshots/assets were copied.
- **Evidence (2026-12-23):** `./scripts/ui-check.sh` (**85 UI tests / 127 total workspace tests**, icon/font/i18n gates) and `python3 scripts/fidelity-check.py` (12/12 fixtures, `NEGATIVE PASS`) pass. Controlled single-launch captures at 1920×1032 and 1100×800 (`live-white-blank-autosave-off.png` verifies Start→Blank in one root viewport and AutoSave Off; `live-white-editor.png`, `live-white-editor-1100.png`, `live-black-editor.png` verify narrow/wide/dark Home; `live-black-options.png`, `live-black-replace.png`, `live-black-font.png`, `live-black-paragraph.png` verify light modal surfaces over Black chrome). Cached-LO sample open did not send a FontHeight/CharHeight callback; callback-shaped fixture `.uno:FontHeight=12 pt` parses, preserves 10.5 pt and clears mixed/default/invalid. Same-size Word comparisons: White editor mean abs diff 4.078/255, differing 11.3666%; Black Font dialog 36.682/255, differing 69.4518% (modal surface treatment now matches light-on-dark; geometry/content and Word's full font list/size controls still differ). The fixed reference pack has no standalone Paragraph dialog image, so no paired Paragraph metric. Measurements only; diff/overlay not committed. No input automation; full 44×2/OS smoke remains follow-up and no pixel-perfect/1:1 claim is made.
