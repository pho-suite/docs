# PHO Docs UI plan — desktop word-processor parity blueprint (clean-room)

**Tiếng Việt:** [UI-PLAN.vi.md](UI-PLAN.vi.md)

**Updated:** 2026-12-21. **Status:** blueprint + P4a/P4b1/P4b2 local shell/Start/Options foundation. Code status lives in
[BUILD-PLAN.en.md](BUILD-PLAN.en.md), decisions in [ARCHITECTURE.en.md](ARCHITECTURE.en.md), and
the product boundary in [PRODUCT.en.md](PRODUCT.en.md).

## 1. Clean-room boundary and parity target

**Parity target:** match the **flows, layout structure, group/command organisation, state
behaviour and discoverability** of the reference desktop word processor (Microsoft Word for
Windows desktop) as documented in the internal behavioural research pack (2026-12-21, kept
untracked outside this repository; never committed or shipped). The product is always called
**PHO Docs**, never Word or Microsoft Office. Parity is behavioural/structural, not asset parity:

- No Microsoft screenshot, image, icon, logo, font, theme, template, string, dialog bitmap or
  other asset is copied into code, docs or the repository. The research pack is not a runtime
  input or dependency.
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
| BK-04 | Info | **P4a** name/path/Modified/Saved; **P4b2** local Inspect Document summary (name, location, page size, pages/words when LOK reports, core state); Properties (title/author/subject/tags) disabled with blocker because pinned LOK has no metadata API; Version History snapshots deferred **P4c**; Protect/encrypt **P4c**/disabled with reason |
| BK-05 | Save | **P4a** save to original path; untitled routes to Save As; SourceChanged refusal preserved |
| BK-06 | Save As | **P4a** validated absolute destination path, ODT/DOCX/RTF/TXT by extension; native picker deferred **P4c** |
| BK-07 | Print | **P4a (partial)** full Print page layout with generate PDF preview, preview path/state, Export PDF link; **P4b2** export-format note (PDF implemented); copy/range/printer/driver/thumbnail pages deferred **P4c**; OS printer dialog **P4c/deferred** (documented blocker, no fake printer) |
| BK-08 | Share | **P4a (disabled)** local-first: no cloud share/link; omitted or disabled with local-first reason; export/Save As is the local equivalent |
| BK-09 | Export | **P4a** Export PDF with validated path; **P4b2** truthful export note (PDF implemented, other formats/options deferred **P4c**); no upload |
| BK-10 | Close | **P4a** existing dirty Save/Discard/Cancel close flow; untitled Save routes to Save As |
| BK-11 | Account | Out-of-scope local-first: **disabled/omitted** with local-first reason; no sign-in, subscription or cloud account |
| BK-12 | Feedback | **P4a (disabled)** local-first: no network feedback submission; disabled with reason (opt-in diagnostics later separate decision) |
| BK-13 | Options | **P4b2** Options enabled with local first set: General, Display (ruler default), Save (truthful info), Language (live + persisted), Keyboard and QAT (add/remove persisted, max 12); Proofing, Advanced, Customize Ribbon, Add-ins, Trust Center disabled with truthful reasons (**P4c** or out-of-scope) |

**Options subpages (local settings, BK-13):** **P4b2 implemented:** General, Display (ruler
default), Save (truthful info), Language (UI language live + persisted), Keyboard and QAT
(add/remove/reset, max 12), persisted under `<state>/pho-docs/ui/` (Unix 0700/0600 bounded files).
Remaining **P4c**: Proofing (local dictionaries only, no network), Advanced
(editing/display/compatibility), Customize Ribbon (toggle/hide tabs/groups), Trust Center (local
security summary: macros always off, no active content/network; no vendor trust-center branding);
Add-ins are **out-of-scope** disabled/empty with reason. Any unavailable page is disabled with a
reason, never a fake toggle.

### 2.3 Editor anatomy — ED-01 to ED-16

| Research ID | Element | PHO Docs behaviour and slice |
|---|---|---|
| ED-01 | Title bar / document name / save state | **P4a** per-window title `name — PHO Docs`, dirty `*`, Modified/Saved status; AutoSave state indicator deferred **P4c** |
| ED-02 | AutoSave toggle/status | Local autosave/recovery exists; visible Saved/Modified and recovery dialog; AutoSave toggle/state indicator deferred **P4c**; no cloud AutoSave claim |
| ED-03 | Quick Access Toolbar | **P4a** registry-driven Save/Undo/Redo; **P4b2** customization (add/remove actionable registry commands, reset, max 12, persisted privately (Unix 0600), applied to open windows) |
| ED-04 | Search / Tell Me (command search) | **P4b2** command-search palette (QAT button or Alt+Q) driven by command registry (labels, shortcuts, disabled reasons; actionable commands execute; unmapped list commands truthful); canvas text Find remains Ctrl+F **P4a** and closes palette |
| ED-05 | Ribbon tab strip | **P4a** File + tabs, key tips labels; contextual tabs appended when context exists; **P4b2** collapse/expand control and horizontal scroll overflow for narrow windows |
| ED-06 | Ribbon command area | **P4a** tab→group→command rendering with truthful disabled reasons; all groups catalogued below |
| ED-07 | Document canvas/pages | **P4a** tile canvas (12-tile cap); **P4b1** page geometry updates from LOK DOCUMENT_SIZE_CHANGED on size/orientation changes; **P4c** page gaps/multi-page indications and views |
| ED-08 | Caret/selection/object handles | **P4a** text caret/selection relay; object-level selection/handles **P4c** dependent on LOK state; never fake handles |
| ED-09 | Horizontal ruler | **P4b1** View > Ruler toggle draws inch ticks from real LOK page size geometry (DOCUMENT_SIZE_CHANGED) with optional margin bands only when RULER_UPDATE reports nonzero pageWidth; **P4b2** Display option sets ruler visible by default; margin/indent drag is unavailable (pinned LOK gives zero ruler metrics; disabled reason, no fake handles) |
| ED-10 | Vertical ruler | **P4c** optional toggle; disabled reason until implemented |
| ED-11 | Navigation/task pane dock | **P4a** left Navigation Pane, right Styles Pane; comments/other dock panes **P4c** |
| ED-12 | Scroll bar | **P4a** canvas scroll area; page-aware scroll/page navigation deferred **P4c** |
| ED-13 | Status bar | **P4a** local status, page/word counts (when LOK emits), language toggle, dirty; **P4b2** characters (when LOK emits), AccessKit Text mode indicator/toggle, persisted language; selection count and proofing status deferred **P4c** because pinned LOK does not emit them |
| ED-14 | View shortcuts | **P4c** view mode buttons once views exist; Print Layout is default |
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
| PN-06 Styles Pane | Apply/manage styles | **P4a** apply allowlisted built-in paragraph styles; manage/create/modify deferred **P4c** |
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
| Text/paragraph | Font, Paragraph, Tabs, Borders and Shading, Bullets and Numbering, Styles/Modify Style | **P4b1**: Font/Paragraph quick controls (size blocked, first/right indent blocked); full Font/Paragraph/Styles dialog editing deferred **P4c**; Tabs/Borders/Shading/Numbering **P4c**; launchers disabled until then |
| Page/layout | Page Setup (Margins/Paper/Layout), Columns, Breaks, Line Numbers, Hyphenation, Position, Wrap Text, Arrange/Align/Group | **P4b1**: Orientation (Portrait/Landscape) and page size (A4/A5/Letter/Legal) via strict LOK schemas; Margins blocked (interactive-dialog only) and disabled with reason; Columns/Breaks/Line Numbers/Hyphenation/Arrange **P4c** disabled |
| Insert/object | Insert Table grid/dialog, Picture picker, Link/Hyperlink, Bookmark/Cross-reference, Caption, Footnote/Endnote, Equation/Symbol, Text Box/WordArt/Object | **P4b1**: Insert Table dialog (rows×columns 1..20 strict schema) and Insert Picture local path (validated regular/no-symlink/≤10 MiB image copied into session, strict schema); Link/Hyperlink blocked by LOK interactive-only dialog and disabled with reason; Cover/Blank Page planned P4c disabled; Footnote/Endnote/Symbol **P4c**; object/Equation later/P4c |
| Review/document | Find/Replace/Go To, Word Count, Spelling/Grammar/Editor, Accessibility Checker, Compare/Combine, Restrict Editing, Manage Sources/Citation, Bibliography | Find/Replace **P4a** find bar; Go To/Word Count details **P4c**; spell/checker/compare/restrict/citations **P4c**; disabled until then |
| File/system | Open/Save/Save As picker, Printer Properties, Options/customize ribbon/QAT | Backstage paths **P4a**; native pickers **P4c** and Options first local set **P4b2**; Printer Properties **P4c/OS deferred** (disabled reason, no fake driver) |

Dropdowns/context menus follow the same rule: canvas right-click clipboard menu works **P4a**;
Paste options/mini toolbar/formatting marks menu/ruler context are **P4c** with tests (Formatting marks itself is P4b1).

### 2.7 Views — VW-01 to VW-09

| View | PHO Docs plan |
|---|---|
| VW-01 Print Layout | **P4a** default tile canvas |
| VW-02 Read Mode | **P4c** read-only layout using existing text/canvas contract; disabled before |
| VW-03 Web Layout | **P4c** if a distinct renderer can be truthful; otherwise disabled |
| VW-04 Outline | **P4c** heading/outline structure from verified LOK state; Navigation text fallback is not claimed as Outline view |
| VW-05 Draft | **P4c** simpler linear text preview; disabled before |
| VW-06 Focus | **P4c** minimal chrome; no fake focus mode |
| VW-07 Immersive Reader | Not copied as vendor mode; local read-aid/accessibility mode can be evaluated **later**, disabled reason until then |
| VW-08 Side-by-Side | **P4c/later** using multi-window or two-pane layout; disabled before |
| VW-09 Split | **P4c/later**; disabled before |

### 2.8 Review, collaboration and permission states

- **Viewing / Reviewing / Editing:** local documents are editable unless read-only/unsupported view;
  permission modes tied to cloud are **out-of-scope disabled** with local-first reason. Read mode
  is a view, not fake cloud permission.
- **Track Changes / Comments:** existing UI only as disabled placeholders until LOK schemas are
  proven in cached smoke; **P4c**. Local comments/track-changes are not faked.
- **Version History:** local snapshot equivalent deferred **P4c**; cloud version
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
| Clipboard | Paste, Cut, Copy, Format Painter, Paste options | Paste/Cut/Copy **P4a**; Paste options (plain text only; HTML/RTF sanitizer needs R3 backend) **P4c disabled**; Format Painter **P4c disabled** |
| Font | Font family, absolute font size, Grow/Shrink, Bold/Italic/Underline/Strikethrough, Subscript/Superscript, Text Effects, Highlight, Font Color, clear formatting | Family (bundled 5), Grow/Shrink, B/I/U/S, Subscript/Superscript, Highlight incl. clear, text colour, Clear formatting (`ResetAttributes`) **P4b1**; absolute font size disabled with blocker (pinned LOK `FontHeight` no-op); Text Effects **P4c** disabled |
| Paragraph | Bullets, Multilevel list, Numbering, Align Left/Center/Right/Justify, Indent first/hanging/left/right, Line spacing, Paragraph spacing before/after, Borders, Shading, Sort, Formatting marks | **P4b1**: Align Left/Center/Right/Justify, Bullets/Numbering add, Increase/Decrease left indent, Hanging Indent, Single/1.15/1.5/Double line spacing, Increase/Decrease paragraph spacing (combined before/after), Formatting marks (`ControlCodes`); first-line and right indent disabled with blocker; multilevel/borders/shading/sort **P4c** |
| Styles | Styles gallery, Styles Pane, manage/modify styles | Built-in Normal/Title/Subtitle/Heading 1/Heading 2 + Styles Pane **P4a**; manage/create/modify + larger local gallery deferred **P4c** |
| Editing | Find, Replace, Go To, Select All/Select objects | Find/Replace bar, Select All **P4a**; Go To/Select objects **P4c** |
| Undo/Redo/Zoom | Undo, Redo, zoom controls | **P4a** |

### 3.2 Insert

| Group | Parity commands | Plan / P4a status |
|---|---|---|
| Pages | Cover Page, Blank Page, Page Break | Page Break **P4a** (strict no-arg allowlist); Cover/Blank Page **P4c disabled** |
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
  Properties and Version History disabled truthfully with P4c blocker; export-format truthful
  note; Options first local set (General/Display/Save/Language/Keyboard and QAT) with disabled
  remaining pages and reasons; startup applies saved language.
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

### P4 slice c — References/Review/Mailings policy/Help/contextual/panes/dialogs
- References/Review depth as LOK allows (TOC, footnote/endnote, comments, track changes, local
  proofing, compare/restrict only if verified); local version snapshots/properties/inspect;
  Options remaining pages; panes Comments/Editor/Reviewing/Clipboard/Selection/Format/Accessibility/
  Help; dialogs Pages/Text/Review/Options; contextual tabs Table/Picture/Shape/Header/Equation;
  Views Read/Outline/Draft/Focus/Web/Side-by-Side/Split where truthful; Mailings local-first
  policy (out-of-scope/disabled unless separate decision); Developer hidden/out-of-scope.
- Acceptance criteria: parity checklist for each tab/pane/dialog/view with enabled/disabled matrix,
  state matrix tests (selection objects, permission/review local equivalents, print preview
  errors, language/theme/accessibility), real LO smoke for every new schema, and no network/cloud/
  add-in/macro/AI fake behavior.

### Phase mapping to research
- **Phase A (Core Editor):** P4a foundation + New/Styles/Navigation/Page Break/Print preview;
  complete in P4b2 local (Home/Insert/Layout basics, print preview, status/zoom, QAT/search).
- **Phase B (Professional Writing):** P4c (References, TOC, footnotes, captions/citations where
  local; comments/track changes/compare if verified; accessibility checker; advanced tables).
- **Phase C (Advanced Platform):** deferred/out-of-scope local-first: Mail Merge external data,
  Developer/Macros (permanently off), Add-ins, cloud collaboration/versioning, advanced protection
  and AI assistant remain disabled/omitted unless a separate scope decision changes them.

### P5/P6 boundaries
- **P5** hardening/packaging: 3-OS sandbox/packaging, printable/bundle licence assets, performance,
  a11y audit, cross-OS smoke. **P6** release: human tags/publishes.
- Local-first non-goals: real-time collaboration/cloud sync/account/telemetry, online templates/
  help/translation/image fetch, add-ins, macros/VBA, AI/Copilot. These are explicitly **disabled
  or omitted with reasons**, never emulated.

## 7. Current P4b2 limits and blockers

- Pinned LOK exposes no heading-jump/object-selection callback here: Navigation Pane is a bounded
  read-only text outline; contextual tabs stay inactive/disabled until P4c.
- OS printer dialog/dispatch is not wired (no shell/spooler call); Print generates a real PDF
  preview in the user state area and points to Export PDF/OS printing.
- P4b1 implemented Table/Picture insert, Orientation/Size, Home gaps and real page-size Ruler;
  P4b2 local added command search, persisted QAT/recent/pinned/language/ruler default, ribbon
  collapse/scroll overflow, zoom slider/presets, local sample gallery/preview, Inspect summary and
  first Options pages. Still blocked/disabled with truthful reasons: **page margins** (pinned LOK
  exposes margin controls only via interactive dialog), **Link/Hyperlink** (pinned LOK exposes
  interactive dialog only, no non-interactive insert schema after probing
  InsertHyperlink/HyperlinkDialog/SetHyperlink), **document properties** (no pinned LOK metadata
  API), **absolute font size** (FontHeight no-op/crash history), **first-line/right indent**
  (commands no-op in pinned LOK), **separate paragraph before/after spacing** and **At least line
  spacing** (only combined ParaspaceIncrease/Decrease and Single/1.15/1.5/Double are exposed),
  selection count/proofing (not emitted by pinned LOK). Cover/Blank Page, Format Painter, Version
  History snapshots, Styles manage, richer Print preview, Go To, page gaps/multi-page views,
  Design/References/Review/View depth and extra panes/dialogs/views are deferred to P4c.
- Placement restore (`Store::in_memory()`), rich HTML/RTF clipboard, non-Linux handoff remain
  deferred as recorded in ARCHITECTURE §8; P0 blockers stay deferred (no P0 Go).
- User open/Save As/Export and handoff paths reject the app state directories (`<state>/pho-docs`
  and `<state>/pho-docs-new`), so a seed can never be overwritten/deleted through Save As; the
  shared state root keeps its existing mode and relative config roots resolve to absolute paths.
