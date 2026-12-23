# PHO Docs UI plan — desktop word-processor parity blueprint (clean-room)

**Tiếng Việt:** [UI-PLAN.vi.md](UI-PLAN.vi.md)

**Updated:** 2026-12-21. **Status:** blueprint + P4 and P5a/P5b/P5d implementation snapshot (fonts/a11y/perf baseline in [PERF.en.md](PERF.en.md), visual polish spec/audit in [DESIGN-POLISH.en.md](DESIGN-POLISH.en.md)). Code status lives in
[BUILD-PLAN.en.md](BUILD-PLAN.en.md), decisions in [ARCHITECTURE.en.md](ARCHITECTURE.en.md), and
the product boundary in [PRODUCT.en.md](PRODUCT.en.md).

## 1. Clean-room boundary and parity target

**Parity target:** match the **flows, layout structure, group/command organisation, state
behaviour and discoverability** of the reference desktop word processor (Microsoft Word for
Windows desktop) as documented in the internal behavioural research pack (2026-12-21, kept
untracked outside this repository; never committed or shipped). The product is always called
**PHO Docs**, never Word or Microsoft Office. Parity is behavioural/structural, not asset parity:

- No Microsoft screenshot, image, logo, font, theme, template, string, dialog bitmap, trademark or
  code is copied into code, docs or the repository. **A8 exception (2026-12-21):** generic Fluent UI
  System Icons SVGs (MIT, pinned commit `acc9fdaa…`, LICENSE/NOTICE/manifest + `scripts/check-icons.py`)
  are used for UI icons; no Microsoft logo/brand-mark or font (Segoe Fluent Icons/MDL2) is included.
  The research pack/reference images are not runtime inputs or dependencies and stay untracked.
- PHO Docs builds every surface in `crates/ui-egui` from `craft-ui`/`craft-theme`/`craft-i18n`
  primitives and original text labels (English/Vietnamese catalogs). Colours come only from
  `theme.rs` tokens (decision A8).
- Reference terminology in this blueprint names behaviour/parity targets. Shipped labels are
  original PHO Docs strings with the same meaning and placement; no vendor trademarks or
  marketing names are shown in the product.
- **Local-first adaptation:** no account, cloud, sync, telemetry, external link fetch, office
  add-in store, macro execution or AI service. Surfaces that depend on them are either a local
  equivalent (Recent instead of cloud recents; local version snapshots; local properties) or
  remain visibly **disabled with a reason**. They never pretend to work.
- **Truthful UI rule:** every command in a tab/group/context menu/pane is wired to a backend and
  enabled, or rendered disabled with a reason tooltip (or omitted where the whole capability is
  absent). No fake printer, fake cloud sync, fake match count, fake macro, fake AI, or silent
  no-op controls. Planned commands carry an explicit P4c/later or blocker reason.

Status legend: **P4a/P4b1/P4b2 local** implemented in this slice history; **disabled** present as a
truthful placeholder with its reason; **P4c/later** planned; **local-equivalent**
implemented with a local-first adaptation; **out-of-scope** remains disabled/omitted unless a
separate scope decision is made.

## 2. Screen and state coverage

### 2.1 Start / Home (root window)

The root window is PHO Docs' Start/Home surface. It stays available while document windows open.

| Research ID | Surface / state | PHO Docs behaviour and slice |
|---|---|---|
| ST-01 | Splash/loading | Brief root startup; no vendor artwork/logo; **P4a** simple PHO Docs shell, no fake progress |
| ST-02 | Sign-in / first run | Not applicable local-first (no account); omitted with no cloud prompts |
| ST-03 | Start Home with recent/pinned | **P4b2** local recent and pinned lists (persisted privately (Unix 0600) in private UI state, bounded 20, Open/Pin/Unpin) plus open-document list; no cloud/shared tab |
| ST-04 | New / Blank document | **P4a** real blank untitled document in per-user state; Save As required |
| ST-05 | Template gallery | **P4b2** local sample gallery from bundled `sample/p0` regular files only; no online templates |
| ST-06 | Template preview | **P4b2** local sample preview (name, format, bytes, local path); no remote access and no copy into user documents |
| ST-07 | Open (local) | **P4a/P4b2** absolute path input; native file picker deferred **P4c** (needs a separate dependency-free path or R3 dependency decision); cloud locations omitted/disabled |
| ST-08 | Document recovery | **P4a** existing recovery draft Restore/Discard/Keep and crash-loop breaker; local only |

### 2.2 Backstage (File) — BK-01 to BK-13

Backstage is a **full-window File view** with left navigation and full-page content, replacing the
document editing surface until Back/File returns. The current implementation preserves this flow.

| Research ID | Backstage page | PHO Docs behaviour and slice |
|---|---|---|
| BK-01 | Home | **P4a** local overview, Back to document, quick Open/New; no cloud recents |
| BK-02 | New | **P4a** Blank document; **P4b2** local sample gallery/preview on Home/New and Backstage New; no online templates |
| BK-03 | Open | **P4a/P4b2** local absolute path and persisted recent/pinned list; Browse/native picker deferred **P4c**; cloud locations disabled/omitted |
| BK-04 | Info | **P4a** name/path/Modified/Saved; **P4b2** local Inspect Document summary (name, location, page size, pages/words when LOK reports, core state); Properties (title/author/subject/tags) disabled with blocker because pinned LOK has no metadata API; **P4c1** local Version History snapshots (bounded 10/doc, 50 total, 0600, restore as new copy, no overwrite); Protect/encrypt **P4c**/disabled with reason |
| BK-05 | Save | **P4a** save to original path; untitled routes to Save As; SourceChanged refusal preserved |
| BK-06 | Save As | **P4a** validated absolute destination path, ODT/DOCX/RTF/TXT by extension; native picker deferred **P4c** |
| BK-07 | Print | **P4a (partial)** full Print page layout with generate PDF preview, preview path/state, Export PDF link; **P4b2** export-format note (PDF implemented); copy/range/printer/driver/thumbnail pages deferred **P4c**; OS printer dialog **P4c/deferred** (documented blocker, no fake printer) |
| BK-08 | Share | **P4a (disabled)** local-first: no cloud share/link; omitted or disabled with local-first reason; export/Save As is the local equivalent |
| BK-09 | Export | **P4a** Export PDF with validated path; **P4b2** truthful export note (PDF implemented, other formats/options deferred **P4c**); no upload |
| BK-10 | Close | **P4a** existing dirty Save/Discard/Cancel close flow; untitled Save routes to Save As |
| BK-11 | Account | Out-of-scope local-first: **disabled/omitted** with local-first reason; no sign-in, subscription or cloud account |
| BK-12 | Feedback | **P4a (disabled)** local-first: no network feedback submission; disabled with reason (opt-in diagnostics later separate decision) |
| BK-13 | Options | **P4b2/P4c1** Options: General, Display (ruler default), Save (local recovery autosave toggle), Language, Quick Access Toolbar, Proofing (truthful no offline dictionary / no network), Customize Ribbon (local show/hide for Insert/Layout/References/Review/View; Home fixed), Trust Center (local security summary); Advanced and Add-ins disabled with truthful reasons |

**Options subpages (local settings, BK-13):** **P4b2/P4c1 implemented:** General, Display (ruler
default), Save (local recovery autosave toggle, explicit Save semantics), Language, Quick Access
Toolbar, Proofing (truthful no offline dictionary/network), Customize Ribbon (local tab visibility),
Trust Center (truthful local security info), persisted under `<state>/pho-docs/ui/` (Unix
0700/0600 bounded files). **P4c2/out-of-scope:** Advanced (disabled: no unverified options),
Add-ins (out-of-scope disabled with reason). Any unavailable page is disabled with a reason,
never a fake toggle.

### 2.3 Editor anatomy — ED-01 to ED-16

| Research ID | Element | PHO Docs behaviour and slice |
|---|---|---|
| ED-01 | Title bar / document name / save state | **P4a** per-window title `name — PHO Docs`, dirty `*`, Modified/Saved status; **P4c1** Saved/Modified/AutoSave-on/off/recovery-draft-saved status from local engine state |
| ED-02 | AutoSave toggle/status | Local autosave/recovery exists; visible Saved/Modified and recovery dialog; **P4c1** local recovery-autosave toggle in Save Options and status bar, persisted with rollback; Saved/Modified/recovery-draft state shown; no cloud AutoSave claim |
| ED-03 | Quick Access Toolbar | **P4a** registry-driven Save/Undo/Redo; **P4b2** customization (add/remove actionable registry commands, reset, max 12, persisted privately (Unix 0600), applied to open windows) |
| ED-04 | Search / Tell Me (command search) | **P4b2** command-search palette (QAT button or Alt+Q) driven by command registry (labels, shortcuts, disabled reasons; actionable commands execute; unmapped list commands truthful); canvas text Find remains Ctrl+F **P4a** and closes palette |
| ED-05 | Ribbon tab strip | **P4a** File + tabs, key tips labels; contextual tabs appended when context exists; **P4b2** collapse/expand control and horizontal scroll overflow for narrow windows |
| ED-06 | Ribbon command area | **P4a** tab→group→command rendering with truthful disabled reasons; all groups catalogued below |
| ED-07 | Document canvas/pages | **P4a** tile canvas (12-tile cap); **P4b1** page geometry updates from LOK DOCUMENT_SIZE_CHANGED on size/orientation changes; **P4c2** Page Gaps command disabled with blocker (pinned LOK reports current page/paper size, not total page count or per-page geometry); multi-page views remain deferred |
| ED-08 | Caret/selection/object handles | **P4a** text caret/selection relay; **P4c2** selection mini toolbar (Bold/Italic/Underline/Copy/Cut, Copy only in Read Mode) only when LOK emits nonempty TEXT_SELECTION plus caret; Paste options plain-text only (rich HTML/RTF R3-blocked); object-level handles remain disabled blockers, never fake |
| ED-09 | Horizontal ruler | **P4b1** View > Ruler toggle draws inch ticks from real LOK page size geometry (DOCUMENT_SIZE_CHANGED) with optional margin bands only when RULER_UPDATE reports nonzero pageWidth; **P4b2** Display option sets ruler visible by default; margin/indent drag is unavailable (pinned LOK gives zero ruler metrics; disabled reason, no fake handles) |
| ED-10 | Vertical ruler | **P4c2** View toggle draws inch ticks from real page height geometry (`document_height_px × zoom`); no margin handles (LOK provides horizontal ruler margins only), disabled/absent when geometry unavailable |
| ED-11 | Navigation/task pane dock | **P4a** left Navigation Pane, right Styles Pane; comments/other dock panes **P4c** |
| ED-12 | Scroll bar | **P4a** canvas scroll area; page-aware scroll/page navigation disabled blocker **P4c2** (GoToPage probe had no non-interactive effect) |
| ED-13 | Status bar | **P4a** local status, page/word counts (when LOK emits), language toggle, dirty; **P4b2** characters (when LOK emits), AccessKit Text mode indicator/toggle, persisted language; selection count and proofing status disabled blocker **P4c3** because pinned LOK exposes no proofing/selection-count callback |
| ED-14 | View shortcuts | **P4c1** Read Mode (read-only canvas/chrome) and Focus (hide ribbon/panes, editable) in View > Views; Outline/Draft implemented **P4c3** as bounded read-only text views; Web/Side-by-Side/Split disabled with P5/P6 blockers |
| ED-15 | Zoom slider / fit controls | **P4a** zoom in/out/reset via Home/View/status; **P4b2** status zoom slider (50–300%, logarithmic) and Page Width/Fit Page/100% presets computed from real canvas size |
| ED-16 | Collaboration presence | Out-of-scope real-time collab; local multi-window/window menu only; cloud presence **disabled/omitted** with reason |

### 2.4 Ribbon tabs and contextual tabs

Tabs in parity order: **File, Home, Insert, Draw, Design, Layout, References, Mailings, Review,
View, Help, Developer (hidden by default)**. Contextual tabs are added by the selection context
hook and stay disabled until both subscription and command backend exist.

- **P4b1:** File, Home (Clipboard/Font/Paragraph working subset with truthful blocked
  FontSize/first-line/right-indent placeholders; Styles/Editing/Zoom), Insert (Page Break, Insert
  Table dialog, Insert Picture local path; Cover/Blank Page and Link disabled with reasons),
  Layout (Orientation Portrait/Landscape and page size A4/A5/Letter/Legal work; Margins blocked
  dialog-only), References/Review/View shells with truthful disabled commands/hook and working
  Ruler page geometry; Draw, Design, Mailings, Help and Developer remain hidden/disabled with
  reasons until P4c. Contextual tabs (Table Design/Layout, Picture Format) are modeled but
  stay inactive until LOK exposes object-selection callbacks; Shape/Chart/Header/Equation are
  planned with the same hook.
- Tabs support collapse/expand and group overflow **P4b2** (horizontal scroll on narrow windows), while preserving keyboard access.

### 2.5 Panes — PN-01 to PN-14

| Pane | Purpose / parity | PHO Docs plan |
|---|---|---|
| PN-01 Navigation Pane | Search/headings/pages/results | **P4a** bounded read-only text outline (SelectAll+State ≤256 KiB, collapse/caret restore, Refresh, no fake heading jump); pages/keyword search **P4c** when LOK state allows |
| PN-02 Editor Pane | Proofing/style suggestions | **P4c** local proofing only if backend exists; otherwise disabled reason; no cloud AI |
| PN-03 Comments Pane | Review comments | **P4c** local comments only if LOK APIs verified; Share/mention cloud out-of-scope |
| PN-04 Reviewing Pane | Tracked changes list | **P4c** if LOK change list/schema verified; otherwise disabled placeholder |
| PN-05 Clipboard Pane | Clipboard history | **P4c** local in-memory/session clipboard history (opt-in, bounded, no OS snooping) |
| PN-06 Styles Pane | Apply/manage styles | **P4a** apply allowlisted built-in paragraph styles; manage/create/modify disabled blocker **P4c3** (probe showed InsertStyle/StyleNewByExample/StyleUpdateByExample/EditStyle no non-interactive effect) |
| PN-07 Selection Pane | Objects list/show-hide/order | **P4c** when object model exists; disabled before |
| PN-08 Format Picture Pane | Picture format | **P4c** after Picture backend; contextual Picture Format disabled until then |
| PN-09 Format Shape Pane | Shape/text box format | **P4c** after shape backend; disabled |
| PN-10 Help Pane | Local help/search | **P4c** local docs/keyboard help; no network help |
| PN-11 Accessibility Pane/Checker | Findings/guidance | **P4c** local checks (AccessKit names/contrast/missing alt) where data exists; no fake findings |
| PN-12 AI/Copilot Pane | AI assistance | Out-of-scope local-first; omitted/disabled with reason, no network |
| PN-13 Add-ins Pane | Office add-ins | Out-of-scope; omitted/disabled with local-first reason |
| PN-14 Dictation/Transcription | Voice input | Out-of-scope in P4; existing OS IME/Vietnamese typing remains; disabled reason if surfaced |

Pane manager (minimal **P4a**): dock left/right per document, fixed token width, per-window IDs,
scroll area, refresh state, reset/cleanup on close. Float/order/width persistence/restore and
additional panes are **P4c**.

### 2.6 Dialogs, dropdowns and context menus (research §9)

All dialogs use craft-ui `Dialog`/`Alert` with validation and keyboard focus; every unavailable
one is disabled at its launcher with a reason, never a stub that silently applies nothing.

| Area | Reference dialogs / menus | PHO Docs plan |
|---|---|---|
| Text/paragraph | Font, Paragraph, Tabs, Borders and Shading, Bullets and Numbering, Styles/Modify Style | **P4b1**: Font/Paragraph quick controls (size blocked, first/right indent blocked); **P4c2** basic Font and Paragraph dialog uses verified LOK controls with blockers shown for FontHeight/first-right indent/separate spacing/At least; full Styles dialog/manage not offered (P4c1 style-create probe no effect); Tabs/Borders/Shading/Numbering **P4c3/blockers** |
| Page/layout | Page Setup (Margins/Paper/Layout), Columns, Breaks, Line Numbers, Hyphenation, Position, Wrap Text, Arrange/Align/Group | **P4b1**: Orientation (Portrait/Landscape) and page size (A4/A5/Letter/Legal) via strict LOK schemas; Margins blocked (interactive-dialog only) and disabled with reason; Columns/Breaks/Line Numbers/Hyphenation/Arrange **P4c** disabled |
| Insert/object | Insert Table grid/dialog, Picture picker, Link/Hyperlink, Bookmark/Cross-reference, Caption, Footnote/Endnote, Equation/Symbol, Text Box/WordArt/Object | **P4b1**: Insert Table dialog (rows×columns 1..20 strict schema) and Insert Picture local path (validated regular/no-symlink/≤10 MiB image copied into session, strict schema); Link/Hyperlink blocked by LOK interactive-only dialog and disabled with reason; Cover/Blank Page disabled blocker (P4c1 probe no effect); Footnote/Endnote/Symbol disabled blockers (P4c1 probe interactive/no effect); object/Equation later |
| Review/document | Find/Replace/Go To, Word Count, Spelling/Grammar/Editor, Accessibility Checker, Compare/Combine, Restrict Editing, Manage Sources/Citation, Bibliography | Find/Replace **P4a** find bar; **P4c2** Word Count dialog uses real local LOK word/character/current-page stats; Go To Page disabled blocker (GoToPage probe no effect); spell/checker/compare/restrict/citations disabled blockers/P4c3 |
| File/system | Open/Save/Save As picker, Printer Properties, Options/customize ribbon/QAT | Backstage paths **P4a**; native pickers **P4c** and Options first local set **P4b2**; Printer Properties **P4c/OS deferred** (disabled reason, no fake driver) |

Dropdowns/context menus follow the same rule: canvas right-click clipboard menu works **P4a**;
Paste options/mini toolbar/formatting marks menu/ruler context are **P4c** with tests (Formatting marks itself is P4b1).

### 2.7 Views — VW-01 to VW-09

| View | PHO Docs plan |
|---|---|
| VW-01 Print Layout | **P4a** default tile canvas |
| VW-02 Read Mode | **P4c1** read-only tile canvas view with chrome hidden, input/context-menu/palette blocked, explicit Exit Read Mode |
| VW-03 Web Layout | **Disabled truthful blocker (P4c3 closure):** no distinct web-layout renderer in this prototype/pinned LOK; Web Layout command disabled, no fake web view |
| VW-04 Outline | **P4c3 implemented (truthful minimal):** View > Outline View shows bounded read-only text outline from SelectAll+State ≤256 KiB with Refresh and explicit Exit; no heading levels or click navigation (pinned LOK lacks heading state) |
| VW-05 Draft | **P4c3 implemented (truthful minimal):** View > Draft View shows bounded read-only text preview; pinned LOK exposes no non-interactive draft layout mode; explicit Exit |
| VW-06 Focus | **P4c1** hides ribbon/QAT/panes while keeping canvas editable and explicit Exit Focus |
| VW-07 Immersive Reader | Not copied as vendor mode; local read-aid/accessibility mode can be evaluated **later**, disabled reason until then |
| VW-08 Side-by-Side | **Disabled blocker deferred P5/P6:** synchronized independent views of one document not implemented; command disabled, no half-baked split |
| VW-09 Split | **Disabled blocker deferred P5/P6:** independent synchronized panes for one document not implemented; command disabled |

### 2.8 Review, collaboration and permission states

- **Viewing / Reviewing / Editing:** local documents are editable unless read-only/unsupported view;
  permission modes tied to cloud are **out-of-scope disabled** with local-first reason. Read mode
  is a view, not fake cloud permission.
- **Track Changes / Comments:** disabled with truthful P4c1 probe blockers (no non-interactive
  comments; TrackChanges enables tracking only and cannot disable non-interactively). Local
  comments/track-changes are not faked.
- **Version History:** **P4c1** local snapshot equivalent (user Save or explicit request, bounded app-owned files, restore as new sibling copy, no overwrite); cloud version
  history out-of-scope/disabled.
- **Share:** cloud sharing out-of-scope; Export/Save As local equivalent **P4a**.
- **Offline/conflict:** local `SourceChanged` refusal, recovery drafts and error notices are the
  conflict model **P4a**; no cloud offline sync claim.

## 3. Command parity matrix

Groups are registry-driven. Commands not implemented are rendered disabled with a reason (or
absent from the visible ribbon when the whole group is deferred), matching the reference grouping.
Shipped labels are original PHO Docs labels; parity names below identify behaviour.

### 3.1 Home

| Group | Parity commands | Plan / P4a status |
|---|---|---|
| Clipboard | Paste, Cut, Copy, Format Painter, Paste options | Paste/Cut/Copy **P4a**; **P4c2** Paste options plain-text Keep Text Only implemented, Keep Source Formatting disabled (rich HTML/RTF R3 backend blocked); Format Painter **P4c1 probe no effect, disabled blocker** |
| Font | Font family, absolute font size, Grow/Shrink, Bold/Italic/Underline/Strikethrough, Subscript/Superscript, Text Effects, Highlight, Font Color, clear formatting | Family (bundled 5), Grow/Shrink, B/I/U/S, Subscript/Superscript, Highlight incl. clear, text colour, Clear formatting (`ResetAttributes`) **P4b1**; absolute font size disabled with blocker (pinned LOK `FontHeight` no-op); Text Effects **P4c** disabled |
| Paragraph | Bullets, Multilevel list, Numbering, Align Left/Center/Right/Justify, Indent first/hanging/left/right, Line spacing, Paragraph spacing before/after, Borders, Shading, Sort, Formatting marks | **P4b1**: Align Left/Center/Right/Justify, Bullets/Numbering add, Increase/Decrease left indent, Hanging Indent, Single/1.15/1.5/Double line spacing, Increase/Decrease paragraph spacing (combined before/after), Formatting marks (`ControlCodes`); first-line and right indent disabled with blocker; multilevel/borders/shading/sort **P4c** |
| Styles | Styles gallery, Styles Pane, manage/modify styles | Built-in Normal/Title/Subtitle/Heading 1/Heading 2 + Styles Pane **P4a**; manage/create/modify + larger local gallery deferred **P4c** |
| Editing | Find, Replace, Go To, Select All/Select objects | Find/Replace bar, Select All **P4a**; Go To disabled blocker **P4c2** (probe no effect); Select objects **P4c3**/blocker |
| Undo/Redo/Zoom | Undo, Redo, zoom controls | **P4a** |

### 3.2 Insert

| Group | Parity commands | Plan / P4a status |
|---|---|---|
| Pages | Cover Page, Blank Page, Page Break | Page Break **P4a** (strict no-arg allowlist); Cover/Blank Page **P4c1 probe no effect, disabled blocker** |
| Tables | Insert Table, Draw Table, Quick Tables | Insert Table dialog rows×columns 1..20 strict schema **P4b1** (ODT verified); Draw/Quick Tables **P4c** disabled |
| Illustrations | Pictures, Shapes, Icons, SmartArt, Charts, Screenshot | Picture local path validated/copied into session ≤10 MiB strict schema **P4b1** (ODT embedded verified); Shapes/Icons/Charts/Screenshot **P4c/later** disabled |
| Links | Link/Hyperlink, Bookmark, Cross-reference | Link/Hyperlink blocked by pinned LOK interactive-only dialog and disabled with reason (probed InsertHyperlink/HyperlinkDialog/SetHyperlink no non-interactive schema); Bookmark/Cross-reference **P4c** disabled |
| Comments | New Comment | **P4c** (local only; cloud mentions out-of-scope) |
| Header & Footer | Header, Footer, Page Number | **P4c** after verified schemas; disabled P4a |
| Text | Text Box, WordArt, Drop Cap, Signature Line, Date & Time, Object | **P4c/later**, disabled P4a; no embedded active content |
| Symbols | Equation, Symbol | **P4c**; disabled P4a |

### 3.3 Draw, Design, Layout

- **Draw:** pens/highlighter/eraser/lasso are out-of-scope until touch/ink infrastructure is
  approved; tab omitted or disabled with reason, no fake ink.
- **Design:** Themes, Document Formatting, Colors, Fonts, Paragraph Spacing, Watermark, Page
  Color, Page Borders — **P4c** after verified LOK schemas; local presets only; disabled before.
- **Layout:** **P4b1** Orientation Portrait/Landscape (`.uno:Orientation` strict `isLandscape`
  boolean, preserving current paper size) and Size A4/A5/Letter/Legal (`AttributePageSize`
  authoritative PaperFormat allowlist 4/5/8/9) with strict schemas, tracked size/orientation
  re-applied across changes, and real ODT/PDF geometry smoke; Margins blocked (pinned LOK exposes only
  an interactive dialog) and disabled with reason; Columns/Breaks/Line Numbers/Hyphenation **P4c**
  disabled. Paragraph Indent/Spacing quick commands are **P4b1** (above); Arrange Position/Wrap/
  Bring Forward/Send Backward/Align/Group/Rotate **P4c** after object model; disabled before.

### 3.4 References, Mailings, Review, View, Help, Developer

- **References:** Table of Contents, Footnotes, Endnotes, Citations & Bibliography, Captions,
  Table of Figures, Index, Table of Authorities — **P4c/later** only when verified LOK schemas
  exist; disabled P4a with reasons; no fake generated fields.
- **Mailings:** Envelopes, Labels, Start Mail Merge, recipients, address block, greeting line,
  merge fields, preview/finish — **out-of-scope local-first** (would need external data sources);
  tab hidden/disabled with reason unless a separate decision opens local mail merge later.
- **Review:** Spelling/Grammar/Editor, Language/Translate (translate network out-of-scope),
  Comments, Track Changes/Display for Review/Reviewing Pane, Accept/Reject, Previous/Next,
  Compare/Combine, Restrict Editing, Accessibility — all **P4c** or disabled with reason except
  existing language toggle; local dictionaries/checks only, no network translation.
- **View:** Read Mode/Print Layout/Web/Outline/Draft/Focus, Navigation Pane, Styles Pane, Ruler,
  Gridlines, Zoom, Page Width/100%/Multiple Pages, New Window, Arrange All, Split, Side-by-Side,
  Switch Windows. **P4a** Navigation/Styles panes + zoom; **P4b1** Ruler toggle with real
  page-size geometry (margin editing blocked/unavailable); New Window/multi-window already
  supported; Gridlines/views/arrange **P4c**, disabled placeholders where shown; Page Width zoom works **P4b2**.
- **Help:** local keyboard shortcuts/about/diagnostics **P4c**; no network help/support/training
  links; disabled/omitted with reason until local content exists.
- **Developer (hidden by default):** Macros/VBA/XML mapping/controls — **out-of-scope**
  (macros are permanently off by architecture); hidden by default, no visible fake controls.

### 3.5 Contextual tabs

All contextual tabs use the selection-context hook and show only when the object is actually
selected and the backend exists:

- **Table Design / Table Layout:** planned **P4c** after table insert/selection state; table style
  whitelist, borders/shading, insert/delete/merge/split rows/columns, alignment, AutoFit.
- **Picture Format:** planned **P4c** after picture backend (corrections/colour/crop/size/position/
  wrap/alt text; no network/stock images).
- **Shape Format:** planned **P4c/later** (fill/outline/effects/position/size).
- **Chart Design / Format:** planned **later/P4c** (chart type/data/elements/styles; local only).
- **Header & Footer:** planned **P4c** with header/footer insertion, different first/odd-even,
  link to previous, page number, close.
- **Equation tools:** planned **later/P4c** if equation insertion is implemented locally.

Until both context detection and backend exist, the hook is tested but the tabs stay inactive and
any surfaced placeholder command is disabled with a P4c/out-of-scope reason.

## 4. UX behaviour and interaction rules

1. **Backstage full-window:** File/Backstage replaces the document surface with left nav + full
   page; Back/Escape/File returns to the previous tab; document window stays open.
2. **Ribbon structure:** tabs at top, groups with captions, command buttons/combos; a small dialog
   launcher on groups that open detailed dialogs. Keyboard focus and AccessKit names are present.
   Ribbon collapse/expand and narrow-window overflow are **P4b2** (implemented, horizontal scroll
   for narrow windows, state tests).
3. **Quick Access Toolbar:** Save/Undo/Redo registry commands near the title; customization
   (add/remove/reset, persisted locally privately (Unix 0600), max 12) **P4b2** (implemented); no fake customization button.
4. **Key tips:** Alt toggles tab/command key tips; Escape cancels; **P4a** tab key tips work,
   command-level key tips **P4c**.
5. **Command search / Tell Me:** **P4b2** palette (QAT button/Alt+Q) searches registry labels,
   localized labels, shortcuts and shows disabled reasons; no web search/help calls.
6. **Context menus and mini toolbar:** canvas right-click clipboard actions **P4a**; Paste options
   and selection mini toolbar **P4c** with truthful backend checks.
7. **Formatting marks and ruler:** **P4b1** Formatting marks toggle via verified `.uno:ControlCodes`
   with state callback; **P4b1** horizontal ruler renders real page width/geometry from LOK
   DOCUMENT_SIZE_CHANGED (margin bands only if RULER_UPDATE is nonzero); ruler margin/indent drag
   and vertical ruler remain disabled/unavailable (pinned LOK blocker).
8. **Panes:** docked side panels with title/close/refresh; float/order/restore **P4c**; pane state
   resets on close; no blocking reads (Navigation Pane uses bounded SelectAll+State only on open
   or explicit Refresh, never per frame).
9. **Dialogs/dropdowns:** modal craft-ui dialogs for destructive/complex choices; validation
   before action; Escape/Cancel leaves data untouched; errors reported with a clear notice and
   no partial publish.
10. **Title bar/AutoSave/Start:** per-window title with dirty marker, local autosave status
    deferred **P4c**; root start window remains for New/Open/Recent/Pinned/local sample.
11. **Truthful state:** disabled commands expose reason tooltips; unsupported cloud/account/
    add-in/macro/AI features are not simulated; print preview reports a real PDF path or error.

## 5. State and accessibility matrix (research §12)

| Group | State | Expected PHO Docs behaviour |
|---|---|---|
| Window | Maximized/restored/narrow | Panels stay accessible; ribbon groups wrap; collapse/overflow **P4b2**; side panes reserve width without overlap |
| Document | Blank/short/very long | Blank seed opens clean; navigation outline bounded ≤256 KiB/100 lines/80 chars; canvas tile cap surfaced honestly |
| Selection | Text / table / picture / shape | Text editing **P4a**; contextual tabs only when context true and commands implemented; disabled reason otherwise |
| Save | Saved/Modified/Saving/offline/conflict | Modified/Saved **P4a**; local autosave/recovery status deferred **P4c**; SourceChanged conflict blocks overwrite with notice and draft kept |
| Permission | Viewing/Reviewing/Editing/protected | Local editing/view modes only; cloud permission/protected states disabled with reason; protect local **P4c** if verified |
| Review | Track changes on/off, markup filter | Disabled placeholders until LOK review schemas verified (**P4c**); no fake markup |
| Theme | Light/dark/system | Theme tokens only; contrast checks both modes; raw-colour guard stays green |
| Language | English/Vietnamese UI and authoring | Every new string in vi catalog; fallback English; IME/typing remains P2/P3 contracts |
| Accessibility | Findings/no findings | AccessKit names on controls; text mode fallback works; checker pane **P4c** only with real checks |
| Print | Printer available/absent, varied paper | No OS printer assumption; PDF preview works everywhere; printer controls disabled with reason; error reported if preview export fails |
| Cloud | Online/offline/account | Local-first: no account/cloud UI, disabled/omitted with reason; no network requests |
| Core | Running/stopped/repeated crashes | Core-dependent commands disabled with core-stopped reason; recovery/restart breaker notices; New blank/UI-only controls remain usable |
| New document | Untitled clean/modified/closed | Save routes to Save As; Save As clears untitled and deletes seed; close-save opens Save As without closing; discard/close removes owned seed/preview |
| Find/Navigation/Styles | Focus/refresh/truncation | Find focus gating preserved; Navigation refresh invalidates on edit and surfaces truncation; Styles only allowlisted styles; panes reset on close |
| Insert/Layout | Table/Picture/Orientation/Size/Margins/Link | Table rows×columns 1..20 and Picture paths validated via strict schemas; image copy bounded 10 MiB/no-symlink/no-FIFO; Orientation/Size update real ODT/PDF geometry and page geometry callback; Margins/Link disabled with explicit LOK blockers; no fake insertion |
| Ruler | Off/on/geometry update/no margins | View > Ruler draws page-size ticks from real DOCUMENT_SIZE_CHANGED; margin bands appear only with nonzero LOK ruler metrics; unavailable margin drag has no fake handles |

## 6. Roadmap, acceptance criteria and local-first boundaries

### P4 slice a — foundations and Phase A gaps (this branch)
- UI-PLAN parity blueprint (this document); command registry with all existing commands mapped,
  truthful disabled reasons/tooltips, shortcut metadata/dispatch, contextual hook; Backstage
  navigation and QAT/ribbon rendered from registry; Options disabled with reason.
- New blank local document (private RTF seed, untitled state, Save As required, cleanup),
  Navigation Pane bounded text outline, Styles Pane, Insert Page Break, PDF print preview with OS
  print blocker; tests + cached-LO bridge smoke (open/edit/format/pagebreak/blank seed/save/reopen
  ODT/PDF) and negative tests.
- Acceptance: gate green; no data loss on blank/Save As/SourceChanged; truthful registry tests;
  smoke page-break XML and blank roundtrip; docs updated bilingual; A8 clean-room audit clean.

### P4 slice b1 — Insert/Layout/Home parity gaps + Ruler (implemented in this slice)
- **Insert:** Table dialog (rows/columns 1..20, strict `.uno:InsertTable` schema); Picture local
  path (engine imports validated regular/no-symlink/no-FIFO/≤10 MiB image into the private session;
  strict `.uno:InsertGraphic` schema); Cover/Blank Page and Link/Hyperlink remain disabled with
  reasons (LOK blockers).
- **Layout:** Orientation Portrait/Landscape via strict `.uno:Orientation` `isLandscape` schema
  (preserves paper size; tracked size/orientation re-applied after size changes so LOK never
  leaves mismatched dimensions/orientation); Size A4/A5/Letter/Legal via strict
  `AttributePageSize PaperFormat` schema; real ODT/PDF geometry verified in cached-LO smoke; Margins disabled with blocker (interactive dialog only); Columns/
  Breaks/Line Numbers/Hyphenation disabled P4c.
- **State event handling:** State-reply bridge events (STATE_CHANGED/geometry/RULER_UPDATE) are
  applied instead of discarded during selection reads (Copy/Cut/Find/Navigation/orientation).
- **Home gaps:** Right align, Increase/Decrease indent, Hanging indent, Increase/Decrease paragraph
  spacing (combined before/after), Single/1.15/1.5/Double line spacing, Subscript/Superscript,
  Clear formatting (`ResetAttributes`), Formatting marks (`ControlCodes` + callback); absolute font
  size, first-line/right indent disabled with blockers.
- **Ruler:** horizontal toggle renders page-size geometry from LOK DOCUMENT_SIZE_CHANGED; margin
  bands only when LOK RULER_UPDATE is nonzero (no fake margin handles/drag).
- **Acceptance:** bridge allowlist/schema strict + negative tests for every new command/path;
  cached-LO smoke verifies table ODT, embedded picture ODT/PDF, A4/Letter/landscape/portrait ODT+PDF
  MediaBox, Home markers vs baseline, line-height 200%, clear-formatting removal, ControlCodes
  callback; engine image tests cover symlink/FIFO/oversize/ext/empty/inside-state; UI tests cover
  dialogs/actions/layout/ruler state; no dependency added.

### P4 slice b2 — local shell/Start/Options (implemented, timeboxed local subset)
- **Shell:** command-search palette (Alt+Q/QAT button; registry labels/localized labels/shortcuts/
  disabled reasons; actionable execution; Ctrl+F text find stays separate); QAT add/remove/reset
  persisted privately (Unix 0600) with max 12 actionable commands; ribbon collapse/expand + horizontal scroll overflow; status zoom
  slider 50–300% (craft-ui SliderField) and Page Width/Fit Page/100% presets that remain selected
  and refit from real canvas space after ruler/scrollbar layout; characters and
  AccessKit Text mode status when available.
- **Start/Backstage:** persisted recent and pinned lists (max 20, Open/Pin/Unpin, Unix 0600); local
  sample gallery/preview from bundled `sample/p0` regular files only; Inspect Document summary;
  Properties disabled truthfully with blocker (Version History snapshots, AutoSave toggle/status,
  remaining local Options and Read/Focus views arrive in P4c1 below); export-format truthful
  note; Options first local set (General/Display/Save/Language/Quick Access Toolbar); startup applies
  saved language.
- **Local persistence (`crates/ui-egui/src/state.rs`):** `<state>/pho-docs/ui/` on Unix 0700,
  files 0600 via atomic temp+rename (other platforms use the per-user state directory ACLs;
  Windows ACL hardening is deferred and no 0600 claim is made there), 16 KiB cap, symlink/oversize
  rejection and post-open device/inode verification, absolute no-`./..` paths without control/newline
  characters (path whitespace preserved), bounded lists/QAT that fit the file budget; QAT accepts
  actionable commands only and an explicit empty marker survives restart; state paths excluded from
  recent lists.
- **Deferred to P4c (split documented):** Version History snapshots, editable document properties,
  richer Print preview/page thumbnails, Styles manage/create/modify, Cover/Blank Page, Format
  Painter, Go To/selection count/proofing, AutoSave indicator, native pickers (no new dependency in
  this slice), full Font/Paragraph/Styles dialogs, page gaps/multi-page views, Columns/Breaks/
  Design presets, vertical ruler, Paste options/mini toolbar.
- **Acceptance:** UI-crate tests for preferences/lists bounds/symlink/oversize/Unix 0600, empty-QAT
  sentinel, actionable-only QAT, path whitespace/control rejection and payload budget, save-error
  rollback/status, recent-save status preservation, QAT/search/collapse/zoom state (Zoom In/Out
  adjust without reset), options truthful enabled/disabled, local sample gallery (runtime/install
  path candidates with build-tree fallback), headless Options render, no snapshot creation;
  cached-LO smoke remains green; no dependency added; R2 threat check recorded in SECURITY.

### P4 slice c1 — capability probe + local snapshots/autosave/options/views (implemented)
- **Capability probe (2026-12-21, cached LibreOffice 26.8.3.1 curated minimal root, temporary
  C++ postUnoCommand harness; saved ODTs compared by content.xml/styles.xml hash):** all candidate
  commands were sent non-interactively on a fresh `sample/p0/hello.odt` copy. No output differed
  from the no-command baseline except `.uno:TrackChanges` with argument
  `{"RecordChanges":{"type":"boolean","value":"true"}}`, which enables recording
  (`<text:tracked-changes text:track-changes="true"/>` and later `<text:insertion>`/`<text:deletion>`
  edits); its `false` argument does not disable an already-enabled session, so it is not exposed
  as a toggle. No document effect was observed for InsertTableOfContents, InsertMultiIndex,
  InsertFootnote, InsertEndnote, InsertHeader, InsertFooter, InsertPageNumberField,
  InsertPageCountField, InsertBookmark, InsertCrossReference, InsertSymbol, InsertMath,
  InsertObjectStarMath, InsertFormula, SpellCheck, SpellOnline, SpellingAndGrammarDialog,
  InsertAnnotation, PostIt, InsertComment, RecordChanges, CompareDocuments, Protect, EditDoc,
  GoToPage, InsertBlankPage, InsertCoverPage, FormatPaintbrush, FormatPainter, CopyFormat,
  InsertStyle, StyleNewByExample, StyleUpdateByExample, EditStyle, ReadOnly, SetDocumentReadOnly.
  The pinned header/callback run exposes no proofing callback and SelectAll emits only selection/
  state/word-count events (no selection-count/proofing payload). These commands stay disabled with
  truthful probe blocker reasons; no fake UI or schema is added.
- **Version History:** local snapshots under `<state>/pho-docs/versions/doc-<hash>/` created only on
  a user Save/Save As or explicit Info request of the saved file (dirty documents must Save first;
  explicit button is disabled with a clear note while dirty); `<hash>` is a stable FNV-1a 64-bit
  hash over OS path bytes (works for non-UTF-8 filenames; extensions matched case-insensitively),
  Unix 0700 dir/0600 files, O_EXCL immutable files, 64 MiB per-file cap (zero-byte files allowed;
  larger files skip snapshot with a non-error status note), newest 10 per document and 50 total
  ordered by mtime with the just-created file excluded from pruning (unrelated files untouched;
  cleanup failure is a status warning while the snapshot remains). Symlink/control/traversal paths
  rejected and post-open dev/inode checked. Info lists snapshots by mtime and creates explicit
  snapshots; Restore as copy verifies the canonical parent against canonical protected state dirs,
  truncates long UTF-8 stems to a 255-byte filename, writes a unique sibling file with create_new
  (never overwrites the original even after SourceChanged) and opens it in a new document window.
  No automatic snapshot on autosave/discard.
- **AutoSave indicator/toggle:** persisted local recovery-autosave preference (default on) with
  Save Options checkbox and status-bar toggle, propagated to the engine session and also gating
  SourceChanged safety drafts; disabling stops all new recovery drafts and status shows Saved /
  Modified — AutoSave on/off / recovery draft saved. No cloud AutoSave claim.
- **Options local-only:** Proofing page truthful disabled control (no offline dictionary engine,
  no network proofing); Customize Ribbon hides/shows Insert/Layout/References/Review/View tabs
  (Home fixed, persisted, applied to open windows, hidden active tab falls back); Trust Center
  local security summary (macros off, no network, local core, no cloud/active content/add-ins);
  Advanced/Add-ins remain disabled with reasons; Save page autosave toggle. Persistence is saved
  atomically and rolls back on error as in P4b2.
- **Views:** Read Mode (read-only tile view, chrome hidden; drag-selection, Ctrl+C, Ctrl+A and
  context-menu Copy/Select All stay available; typing/IME/paste/key editing, formatting, palette
  and find are blocked; explicit Exit Read Mode) and Focus (ribbon/QAT/panes hidden, canvas remains
  editable, explicit Exit Focus) in View > Views; Outline/Draft were later implemented in P4c3 as bounded read-only views;
  Web/Side-by-Side/Split remain disabled P5/P6 blockers. No fake layout modes.
- **Acceptance:** versions tests cover permissions, cap per doc/total, mtime prune with kept new
  snapshot and unrelated files, prune error surface, mixed-case extensions, stable FNV key vector,
  zero-byte/large skip, non-UTF-8/long names, symlink/traversal/protected-parent rejection,
  SourceChanged restore-as-copy no overwrite and unique copies; state tests cover autosave/hidden-
  tab persistence; UI/i18n tests cover Save snapshot, dirty snapshot guard, autosave off/on and
  SourceChanged off, Read/Focus exclusivity and Read copy/select-all rules, hidden tabs, Options
  truthful pages and Vietnamese view/command labels; cached-LO smoke remains green; no new
  dependency.

### P4 slice c2 — local UI parity (implemented subset) + P4c3 split
- **Vertical ruler (P4c2):** View > Show > Vertical Ruler toggle; side ruler draws inch ticks from
  real page-height geometry (`document_height_px × zoom`), anchored to the canvas content rect
  after the horizontal-ruler offset and canvas scroll offset; zoom presets subtract ruler thickness
  before rendering; no margin bands/handles because pinned LOK exposes horizontal ruler margins
  only; AccessKit label/hover states the limitation.
- **Context selection tools (P4c2):** selection mini toolbar appears only when LOK emits a
  nonempty TEXT_SELECTION callback plus caret position (and no modal/dialog blocks the canvas),
  offering verified Bold/Italic/Underline/Copy/Cut (only Copy in Read Mode), with command
  tooltips including disabled reasons; canvas pointer events inside the toolbar rect are ignored so
  clicking the toolbar never moves/collapses the document selection; canvas context menu adds Paste options with plain-text
  "Keep Text Only" (Paste request path, 1 MiB/NUL caps) and truthful disabled "Keep Source
  Formatting" (rich HTML/RTF remains R3-blocked; no HTML/RTF enters the document).
- **Word Count dialog (P4c2):** Review > Word Count modal shows Words, Characters and Current
  page from local LOK state callbacks, with "not reported" when LOK has not emitted a stat and a
  local-only note; no network/upload.
- **Font and Paragraph dialog (P4c2):** Home > Font and Paragraph… modal exposes only verified
  controls (font family, Grow/Shrink, B/I/U/S, sub/superscript, text colour, highlight, alignment,
  bullets/numbering, indent increase/decrease/hanging, line spacing Single/1.15/1.5/Double,
  paragraph spacing increase/decrease, built-in paragraph styles, clear formatting); FontHeight,
  first-line/right indent, separate before/after spacing and At least line spacing are shown as
  disabled blockers; Styles create/modify is not offered (P4c1 probe no effect).
- **Truthful blockers/P4c3 split (P4c2):** Page Gaps/multi-page indicators disabled because pinned
  LOK reports current page/paper size but not total page count/per-page geometry; Go To Page
  disabled because GoToPage probe had no non-interactive effect; Outline View and Draft View were
  later implemented in P4c3 as bounded read-only text views with explicit truncation notices;
  Web Layout/Side-by-Side/Split disabled with truthful blockers (split views P5/P6); remaining
  blockers/out-of-scope (References/Review depth, editable Properties, Styles manage, richer Print
  preview, native pickers, extra panes/dialogs/contextual tabs, Mailings) are documented, never fake.
- **Final parity checklist (P4c3 closure snapshot, per UI-PLAN research groups):**
  - Tabs: Home (font/paragraph/combo/verified dialog, styles gallery, editing/clipboard plain text,
    undo/redo, quick zoom) implemented subset; Insert (Page Break, Table, Picture) implemented,
    Cover/Blank/Link blocked; Layout (Orientation, Size) implemented, Margins blocked, Columns/
    Breaks/Hyphenation P5/P6/blockers; References all probe-disabled; Review Word Count implemented,
    spelling/comments/track changes probe-disabled; View (panes, Ruler, Vertical Ruler, Zoom,
    Read/Focus/Outline/Draft) implemented in P4c2/P4c3, Page Gaps/Go To Page blocked, Web/Side-by-
    Side/Split disabled P5/P6 blockers; contextual tabs modeled but disabled (no object-selection
    callback).
  - Panes: Navigation Pane (bounded outline) and Styles Pane (built-in apply) implemented; manage
    styles blocked; other research panes P4c3.
  - Dialogs: Insert Table/Picture, recovery, unsaved close, Word Count, basic Font and Paragraph
    implemented; full Styles dialog/P4c3, Tabs/Borders/Shading/Paper-margins blocked.
  - Views: Print Layout default, Read Mode, Focus, Outline (bounded read-only text outline) and
    Draft (bounded read-only text preview) implemented; Web Layout, Side-by-Side and Split disabled
    with truthful blockers (P5/P6 for split views), no fake modes.
  - Backstage/Options: New/Open/Recent/Info/Save/Save As/Print/Export PDF/Options implemented as
    documented; Version History local snapshots implemented; Properties/metadata blocked; Options
    General/Display/Save/Language/Quick Access Toolbar/Proofing/Customize Ribbon/Trust Center implemented,
    Advanced/Add-ins disabled with reasons.
  - Out-of-scope: cloud accounts/sharing/sync, online templates/help/translation/image fetch,
    add-ins, macros/VBA, AI/Copilot remain disabled or omitted with reasons; P0 deferred/no Go.
- Acceptance criteria: parity checklist for each tab/pane/dialog/view with enabled/disabled matrix,
  state matrix tests (selection objects, permission/review local equivalents, print preview
  errors, language/theme/accessibility), real LO smoke for every new schema, and no network/cloud/
  add-in/macro/AI fake behavior.

### P4 slice c3 — UI parity closure (implemented views + blockers; P4 gate proposal)
- **Outline View & Draft View (P4c3 implemented):** View > Views > Outline View and Draft View are
  bounded read-only text views: Outline uses the same limited SelectAll+State ≤256 KiB extraction
  as the Navigation Pane with Refresh and explicit Exit, surfacing byte-cap, 100-line and 80-char-
  shortening truncation notices (no heading levels/click navigation from pinned LOK); Draft shows a
  bounded read-only text preview with explicit Exit and a 256 KiB truncation notice (no fake draft
  layout engine). Both hide ribbon/QAT edit controls while active; Read Mode/Focus clear them.
- **Web Layout / Side-by-Side / Split (disabled truthful blockers):** Web Layout disabled because
  no distinct web-layout renderer exists; Side-by-Side and Split disabled and deferred to P5/P6
  because synchronized independent views/panes are not implemented (no half-baked split).
- **Final parity matrix above is the P4c3 closure snapshot:** implemented / disabled truthful +
  blocker / out-of-scope local-first / planned P5-P6 statuses are recorded per research group.
  Remaining R3-dependent unlocks: native file picker (`R3-NATIVE-PICKER.*` memo), sanitized rich
  HTML/RTF clipboard (`R3-RICH-CLIPBOARD.*` memo), OS printer dialog; remaining pinned-LOK blockers:
  References/Review commands, editable properties, Styles manage, page margins/link, FontHeight/
  first-right indent/separate spacing, page gaps/Go To/selection count/proofing, Cover/Blank/
  Format Painter. P4 gate proposal: **accepted with documented blockers/debt and probe evidence**
  (human decision; P5 not opened by this slice).

### P5 roadmap split (font/a11y/perf)
- **P5a (done):** five audited A6 OFL fonts bundled unmodified under `packaging/fonts/` with
  licenses/notices/`SHA256SUMS` and `scripts/check-fonts.py`; install/dev-cache runtime path
  resolution with `pho-fonts.conf` fail-closed (no system-font fallback), `SAL_NON_APPLICATION_FONT_USE=1`
  + explicit `FONTCONFIG_FILE`; measured cached-LO/UI-headless baseline + proposed budgets and a11y
  audit in [PERF.en.md](PERF.en.md) (Escape exits Read/Focus/Outline/Draft).
- **P5b Linux (done):** Linux fail-closed core Landlock/seccomp sandbox + `RLIMIT_FSIZE` +
  supervisor RSS/session+profile quota monitors and crash-recovery UX fixes in PR #30; macOS
  seatbelt and Windows Job Object/AppContainer remain not implemented/tested here (blocker, no
  fake); release-build RSS/frame and 3-OS checks remain P5c.
- **P5d visual polish (done):** clean-room design system in [DESIGN-POLISH.en.md](DESIGN-POLISH.en.md)
  and P5d light/dark baseline screenshots in [docs/images/visual-polish](images/visual-polish/README.md) (nine exact 1920×1032 live captures under live/ plus P5d light/dark baseline):
  semantic light/dark tokens + WCAG AA text-contrast unit test, 4/8 spacing/typography scale,
  original code-drawn vector icons for all commands/Backstage/status (UI-first slice later
  replaces them with pinned MIT Fluent SVGs), compact Office-style
  ribbon groups/dividers/bottom labels, QAT/titlebar, page card/shadow/workspace/rulers, card
  Start/Backstage/Options, icon panes/views/dialogs/status, persisted Office theme/page-color/
  ribbon-display choice (expanded by the UI-first slice in §9).
  No Microsoft asset/icon/font/screenshot copied; remaining visual gaps (Office overflow,
  floating command search, page gaps feature, OS titlebar, reduced-motion preference, manual
  a11y/3-OS QA) are recorded in DESIGN-POLISH §5 and remain P5c/follow-up.
- **P5c (planned):** 3-OS packaging with `THIRD-PARTY-LICENSES.txt`/SHA-256, workflow R3 separate
  PR, manual 3-OS/accessibility/contrast smoke, release perf. P0 legal/TDF SBOM blockers remain
  deferred and P0/P5 completion is not claimed.

### Phase mapping to research
- **Phase A (Core Editor):** P4a foundation + New/Styles/Navigation/Page Break/Print preview;
  complete in P4b2 local (Home/Insert/Layout basics, print preview, status/zoom, QAT/search).
- **Phase B (Professional Writing):** P4c1 local snapshots/autosave/options/Read/Focus; P4c2
  local parity (vertical ruler, selection mini toolbar/Paste options plain text, Word Count dialog,
  basic Font/Paragraph dialog, truthful page/GoTo blockers); P4c3 remaining References/TOC/
  footnotes/comments/track changes/compare where verified and advanced tables.
- **Phase C (Advanced Platform):** deferred/out-of-scope local-first: Mail Merge external data,
  Developer/Macros (permanently off), Add-ins, cloud collaboration/versioning, advanced protection
  and AI assistant remain disabled/omitted unless a separate scope decision changes them.

### P5/P6 boundaries
- **P5** hardening/packaging: 3-OS sandbox/packaging, printable/bundle licence assets, performance,
  a11y audit, cross-OS smoke. **P6** release: human tags/publishes.
- Local-first non-goals: real-time collaboration/cloud sync/account/telemetry, online templates/
  help/translation/image fetch, add-ins, macros/VBA, AI/Copilot. These are explicitly **disabled
  or omitted with reasons**, never emulated.

## 7. Current P4c2 limits and blockers

- Pinned LOK exposes no heading-jump/object-selection callback here: Navigation Pane is a bounded
  read-only text outline; contextual tabs stay inactive/disabled until P4c.
- OS printer dialog/dispatch is not wired (no shell/spooler call); Print generates a real PDF
  preview in the user state area and points to Export PDF/OS printing.
- P4b1 implemented Table/Picture insert, Orientation/Size, Home gaps and real page-size Ruler;
  P4b2 local added command search, persisted QAT/recent/pinned/language/ruler default, ribbon
  collapse/scroll overflow, zoom slider/presets, local sample gallery/preview, Inspect summary and
  first Options pages; P4c1 added the capability probe evidence, local Version History snapshots,
  AutoSave indicator/toggle, Options Proofing/Customize Ribbon/Trust Center, and Read/Focus views.
  Still blocked/disabled with truthful reasons: **page margins** (pinned LOK exposes margin controls
  only via interactive dialog), **Link/Hyperlink** (pinned LOK exposes interactive dialog only, no
  non-interactive insert schema after probing), **document properties** (no pinned LOK metadata
  API), **References/Review commands** (P4c1 probe: TOC/footnote/comment/spell/compare/restrict/
  header-footer/page-number/symbol/equation no non-interactive effect; TrackChanges enables only and
  has no non-interactive disable), **Styles create/modify** (probe no effect), **Cover/Blank Page
  and Format Painter** (probe no effect), **absolute font size** (FontHeight no-op/crash history),
  **first-line/right indent** (commands no-op in pinned LOK), **separate paragraph before/after
  spacing** and **At least line spacing** (only combined ParaspaceIncrease/Decrease and
  Single/1.15/1.5/Double are exposed), selection count/proofing (no pinned LOK callback).
  P4c2 adds vertical ruler, selection mini toolbar, plain-text Paste options (rich HTML/RTF still
  R3-blocked), Word Count dialog and basic Font/Paragraph dialog; page gaps/multi-page indicators
  and Go To Page stay disabled blockers (no total page count/per-page geometry; GoToPage probe no
  effect). Editable properties, richer Print preview, Styles manage, Outline/Draft/Web/Split views,
  Design/References/Review depth and extra panes/dialogs are deferred to P4c3.
- Placement restore (`Store::in_memory()`), rich HTML/RTF clipboard, non-Linux handoff remain
  deferred as recorded in ARCHITECTURE §8; P0 blockers stay deferred (no P0 Go).
- User open/Save As/Export and handoff paths reject the app state directories (`<state>/pho-docs`
  and `<state>/pho-docs-new`), so a seed can never be overwritten/deleted through Save As; the
  shared state root keeps its existing mode and relative config roots resolve to absolute paths.

## 8. Word 1:1 parity program (integrated independent review, 2026-12-21)

**Goal:** achieve clean-room **1:1 Microsoft Word desktop parity** across layout, interaction, detail and
flow (light + dark, fixed reference environment) while preserving the PHO Docs identity and local-first
security. The product is always called PHO Docs, never Word or Microsoft Office. **A8 clean-room:** no
Microsoft asset, icon, logo, screenshot, template, font, trademark or code is copied; Word is a
behavioural/visual reference only. Cloud/account/OneDrive/SharePoint/Copilot/Mail Merge/Macros/VBA/
Add-ins remain **out of scope by default** unless the owner records a separate scope decision; local
equivalents or truthful disabled reasons only (no fake active control).

### 8.1 Independent review integration and corrections

The independent review (2026-12-21) reviewed source at `811c2e1` with handoff screenshots from
`5c38f69`. The merged P5d source is currently `be2cd6d`; any screenshot-based finding in that review
must be re-checked against fresh captures from `be2cd6d`/the final commit. Substantive corrections:

- Source is available and verified: `cargo test --workspace --offline` → 103 passed (61 UI tests at review baseline; current UI tests 65);
  cached-LO `cpp-check.sh` → `SANDBOX_TEST=PASS`, `BRIDGE LOK SMOKE PASS` for 4 formats + edit/save/
  reopen + PDF + find/replace + table/picture/layout/home gaps + negative paths.
- Start Recent/Pinned lists are implemented in source (bounded/private local files); the handoff
  screenshot only showed a fresh-state one-item list.
- Basic DOCX/ODT/RTF/TXT edit/save/reopen is proven, but complex DOCX fidelity/pagination was
  unproven — this is the largest P0 product risk (P0.1 corpus now starts closing the baseline).
- Draw/Mailings/Developer/cloud omissions are scope decisions where recorded, not all defects;
  References/Review/contextual/Styles/margins/print gaps are pinned-LOK backend blockers.
- The 89 reference items are a behavioural taxonomy, not 89 matched Word screenshots; the six
  local Word references are mixed language/resolution. There is no live fixed Word baseline yet.
- Print is PDF preview only; Navigation/Outline are bounded read-only; Styles manage/create is
  blocked; native picker and rich clipboard remain separate R3 memos (no approval, no new dependency).

### 8.2 Fixed reference environment protocol

The detailed protocol and the exact 45-state mapping (`start`, six editor tabs, 11 Backstage pages,
8 Options pages, 3 overlays, 9 dialogs, 2 panes, 5 views) are in
[DESIGN-POLISH.en.md](DESIGN-POLISH.en.md) §7 (Vietnamese: [DESIGN-POLISH.vi.md](DESIGN-POLISH.vi.md) §7).
Reference environment: Microsoft Word for Microsoft 365 desktop on Windows 11, English (US), 1920×1080
at 100% scale, maximized, Light first/Dark second, Print Layout, expanded ribbon, Home active, A4
default margins; record Word build, Windows build, display scale, theme, locale and capture tool; PHO
records commit, cached LO build (`861effc5289d539f15c4c18d1ba8579ffd78728b`), font-config hash, OS/
locale/scale and viewport. Capture script: `scripts/capture-word-reference.ps1` (reference box only);
comparison: `scripts/compare-word-screenshots.py` (measurement aid, not pixel-identity claim).

### 8.3 Roadmap acceptance criteria (P0/P1/P2)

| ID | Workstream | Acceptance criteria (from independent roadmap) |
|---|---|---|
| P0.1 | Fidelity corpus + harness **(baseline done 2026-12-21)** | `fixtures/doc-fidelity/` 12 original files (5 fixture groups: basic-text DOCX/ODT/RTF/TXT, styles DOCX/ODT, lists DOCX/ODT, tables DOCX/ODT, sections-layout DOCX/ODT) + manifest + `scripts/fidelity-check.py`; open→tile→PDF/page render→edit→undo/redo→save→reopen; structural XML/text, PDF header/page count/size, golden pixel diff; negative tests; **12/12 pass**, 16 golden PNGs, 0.0 diff, negative PASS. Unsupported constructs listed (headers/footers, fields/TOC, links/bookmarks, notes/comments/revisions, equations/shapes, floating images, long pagination/hyphenation, encrypted/macro files). CI wiring is R3 deferred. |
| P0.2 | Pagination / paged canvas | Multi-page Print Layout, real page count/geometry, page gaps/thumbnails, 20+ page fixture matching approved tolerance; requires backend page API or model. |
| P0.3 | Legal/SBOM (P0 deferred) | TDF SBOM/component manifest + human legal sign-off; P0 Go not claimed. |
| P0.4 | 3-OS sandbox + packaging | Linux done; macOS/Windows per-OS sandbox, resource caps, packages with licences/SHA-256, manual smoke; workflow changes R3 separate. |
| P0.5 | Save safety | Evaluate atomic exchange/displaced backup (renameat2/renamex_np/ReplaceFileW) with crash/TOCTOU tests on 3 OS, no unsafe/deps without R3. |
| P1.1 | Review workflows | Comments, track changes accept/reject, reviewing pane, compare/restrict, spelling backed by real API; fixture roundtrip + UI/negative tests, else explicit scope-out. |
| P1.2 | References | TOC, footnotes/endnotes, headers/footers/page numbers, citations/captions/cross-refs, symbols/equations; fixture roundtrip + rendered PDF; truthful enablement. |
| P1.3 | Contextual tabs | Selection-context model/callback; Table/Picture/Shape/Chart formatting; context tab appears only on real selection and actions roundtrip. |
| P1.4 | Layout/Paragraph/Link completeness | Margins, Link, absolute FontHeight, first-line/right indent, separate before/after spacing, At least line spacing via backend probe + dialogs/negative tests. |
| P1.5 | Navigation/Outline/Styles manage | Heading/style/object metadata; heading jump/search; 1000-line outline test; style create/modify roundtrip. |
| P1.6 | Native file picker (R3 memo; not approved) | Keep path validation/caps; picker acceptance/rejection tests; OS smoke. |
| P1.7 | Rich clipboard (R3 memo; not approved) | Sanitized HTML/RTF, strip external refs/file://, caps, negative/corpus clipboard tests; no active content enters doc. |
| P1.8 | Print workflow | Printer/copies/range/duplex/collation/preview thumbnails/driver properties via OS integration; no fake print; 3-OS smoke. |
| P1.9 | Visual detail parity round 2 | Split shell into modules; fixed-reference Word captures for 45 states; measured chrome/spacing/type/icons/colours/states; titlebar/caption, overflow menu, command palette, dialog breadth; approved tolerances; a11y/contrast pass. |
| P1.10 | Accessibility & reduced motion | Wire OS reduced-motion preference; keyboard-first state matrix; screen-reader/high-contrast manual audit + automated names/contrast. |
| P2.1–P2.8 | Shell/backstage/options/dialogs/status/platform/perf/handoff | Ribbon overflow/collapse/full customize; richer local templates/recent; Options depth; dialog order/errors; loading status before callbacks; 100/125/150% DPI/native titlebar/placement (R3 Store); release perf budgets; non-Linux handoff/Window polish. |

### 8.4 Backend decision and blockers

**Owner decision recorded 2026-12-21** ([BACKEND-DECISION.en.md](BACKEND-DECISION.en.md),
[vi](BACKEND-DECISION.vi.md)): **Option A selected** — bounded **2–3 working-day, Linux-first** spike
evaluating a LOK upgrade/patch or allowlisted local UNO worker for References/Review/contextual/
Styles/margins/link/print/pagination; adopt only if security/license/negative-test/fixture gates pass,
otherwise keep unsupported/disabled (Option B fallback; Option C own model not selected). No production
pin/dependency/workflow change during the spike; it runs in separate branch/worktree `spike/uno-backend`
(never merged, deliverable `docs/BACKEND-SPIKE.en/vi.md` + evidence), and any later pin/UNO/R3 change is
a separate approved PR. **Out of v1 definitively:** cloud/account/OneDrive/SharePoint/Copilot, Mail
Merge, Macros/VBA, Add-ins (local equivalents or truthful disabled reasons, no fake). Native picker,
rich clipboard and CI workflow remain separate unapproved R3 items. Until the spike concludes, pinned
LOK 26.8.3.1 remains, advanced workflows stay disabled with reasons, and P0 legal/TDF blockers remain
deferred (no P0/P5 completion claim). Execution order: freeze reference protocol + fresh evidence →
P0.1 corpus (baseline done) → bounded backend spike A → paged canvas → approved R3 decisions → visual
round 2 → 3-OS/legal → P2.

## 9. UI-first new Office look slice (2026-12-21)

**Target:** 1:1 Microsoft Word **UI/UX** (visual + interaction + detail + flow) across every screen,
smallest detail and flow, clean-room A8 with the approved Fluent UI System Icons MIT exception.
Reference inputs (untracked only, never committed/copied): user screenshot
`docs/ChatGPTReview/reference/office-new-look-2026-12-21.png`, 37 official Microsoft Support reference
images + manifest (M01-M12/B01-B06/R01-R02/P01-P04/N01-N03/V01-V03/C01/L01-L06; mixed legacy/web/
Copilot images are behavioural/layout references, not a fixed pixel baseline), and the independent
review pack (`PHO_Docs_Independent_Review`). No Microsoft screenshot/logo/avatar/font/trademark/code
is copied or shipped.

- **Implemented in this slice:** five Office themes (Use system setting/White/Dark Gray/Black/
  Colorful) persisted/applied immediately with repaint; Never change the document page color option
  with deterministic dark-page tile recolor for Dark Gray/Black; Ribbon Display Options (Always show
  ribbon/Show tabs only/Auto-hide ribbon) persisted; Fluent MIT icons (136 mappings/132 monochrome regular/filled SVGs; 8 filled active toggles only, plus original PHO Docs brand logo;
  pinned manifest, full license/copyright, check-icons gate + self-test, via craft-ui AppIcons);
  new-look title/QAT (AutoSave pill, QAT, title/status, centered Search box, local PHO profile, Help,
  caption controls), reference tab order including Draw/Design/Mailings/Help with truthful disabled
  groups, Comments/Editing/Catch up/Share chips (local Read/Edit toggle; cloud features disabled
  truthfully), rounded ribbon card with Clipboard/Styles card gallery/Voice/Add-ins/Editor
  placeholders, and theme-consistent Backstage/Options/Dialogs/Panes/Views/Status. Vietnamese i18n,
  AccessKit names, keyboard/tooltips, truthful disabled reasons and contrast tests preserved.
- **Scope exclusions:** cloud/Share/account/OneDrive/SharePoint/Copilot, Mail Merge, Macros/VBA and
  Add-ins remain disabled/omitted truthfully (v1 decision); backend worker prototype is paused; no
  native picker/rich clipboard/CI workflow change; P0 legal/TDF blockers remain deferred.
- **Remaining gaps (truthful):** the fixed 88-capture Word 365/Windows 11 reference pack is
  supplied untracked (§9/§8.1 DESIGN-POLISH); nine exact 1920×1032 live PHO captures are committed
  for editor/Start White/Black and White Options/Find/Replace/Font/Paragraph, while full matched
  recapture remains follow-up; OS window rounding/Mica and OS-specific titlebar smoke remain out of
  this slice; Fluent icons are monochrome regular/filled (8 filled active toggles only; no color assets); original PHO Docs brand logo replaces the generic app mark; command search stays a top panel; Backstage/Options/dialogs
  cover the local subset only. §10 of DESIGN-POLISH records the Word parity slice 2 (staged Options,
  eight local templates, Date modified, status cleanup, Font group); no pixel-perfect/1:1 claim.
- **Evidence/tests:** UI unit tests (theme palettes/page recolor/contrast AA+AAA/preferences/ribbon
  display/reveal/icon coverage) 84 tests; `scripts/ui-check.sh` runs `check-icons.py` + negative
  self-test; live 1920×1032 captures are committed (see DESIGN-POLISH §9); full 44×2 recapture is follow-up;
  existing P5d light/dark screenshots remain the baseline under `docs/images/visual-polish/`.


**Update 2026-12-22:** fixed Windows Word reference now provides 88 captures (44 states × White/Black, MANIFEST in untracked `ChatGPTReview/word-reference/`); measured White/Black chrome/ribbon/status colors and 40/39/98/22 px heights were applied to PHO. PR #33 merged the first UI-first slice into `main` (`d1b9ecc`). The Word live-parity slice adds exact 1920×1032 live capture via `scripts/capture-live-window.py` (XComposite), an integrated single titlebar with drag/double-click/edge-resize zones and `PHO_DOCS_WINDOW_SIZE`/`PHO_DOCS_CAPTURE_STATE` review hooks, Word-style Options dropdowns/sections, centered Search, 270 px Navigation pane, full ribbon fit and Start/Backstage cleanup; nine live captures are in `docs/images/visual-polish/live/`. `DESIGN-POLISH` §8.1/§8.2/§9/§10 record matched/remaining gaps per group (monochrome regular/filled icons + original PHO Docs brand logo, local disabled placeholders, `Page X` no total count, staged Options dialog, eight original local templates/online gap) and OS-specific smoke/44×2 follow-up; no pixel/1:1 claim.
