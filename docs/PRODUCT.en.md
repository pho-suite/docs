# PHO Docs product

**Tiếng Việt:** [PRODUCT.vi.md](PRODUCT.vi.md)

**Updated:** 2026-12-21. **Status:** plan/prototype; P1 scaffold, P2 slices 1–3c and P3 slice a (Home editing ribbon/state sync/key tips/context menu/real zoom+word controls) and P3 slice b (keyboard selection modifiers, AccessKit Text mode fallback, Window menu, multi-path startup) and P3 slice c (Find/Replace via `.uno:ExecuteSearch`, Linux-only handoff channel) and P4 slice a (clean-room UI plan, command registry/truthful disabled placeholders, New blank document, Navigation/Styles panes, Insert Page Break, PDF print preview) and P4 slice b1 (Insert Table dialog + validated local Picture import, Orientation/Size real geometry, Ruler from LOK page geometry, Home right-align/indentation/paragraph+line spacing/sub-superscript/clear formatting/formatting marks) and P4 slice b2 local (command palette, persisted QAT/recent/pinned/language/ruler default, ribbon collapse/overflow, zoom slider/presets, local sample gallery/preview, Inspect summary, Options first set) P4 slice c1 (capability probe with truthful disabled blockers, local Version History snapshots, AutoSave indicator/toggle, Proofing/Customize Ribbon/Trust Center Options, Read/Focus views) and P4 slice c2 local (vertical ruler, selection mini toolbar, plain-text Paste options, Word Count dialog, basic Font/Paragraph dialog) P4 slice c3 UI closure (truthful bounded read-only Outline/Draft views; Web Layout/Side-by-Side/Split disabled blockers) and P5a (bundled audited A6 fonts with licenses/checksums, install/dev-cache runtime path resolution with fail-closed font config, a11y and performance baseline), P5b Linux (Landlock/seccomp sandbox, RSS/quota/RLIMIT_FSIZE caps, recovery UX) and P5d clean-room visual polish (theme/tokens, compact ribbon/QAT/status, page shadow/margins; now extended with five Office themes, pinned MIT Fluent icons, page-color/ribbon-display options and new-look UI/spec in [DESIGN-POLISH.en.md](DESIGN-POLISH.en.md); nine exact 1920×1032 live captures committed, full theme recapture follow-up) exist; macOS/Windows sandbox and P5c packaging/3-OS smoke remain planned; Link/Margins/properties/page gaps/Go To and remaining parity blockers stay disabled with evidence; R3 decision memos recorded for native picker and rich clipboard. This file says what PHO Docs *is*,
*what users will be able to do* and *what it deliberately does not do*. The build plan is in
[BUILD-PLAN.en.md](BUILD-PLAN.en.md); architecture is in [ARCHITECTURE.en.md](ARCHITECTURE.en.md);
the UI parity blueprint is in [UI-PLAN.en.md](UI-PLAN.en.md), and the process is in
[SECURE-SDLC.en.md](SECURE-SDLC.en.md).

## 1. Positioning

A **local-first, single-user** word processor for PHO Suite:

- the processing core is **LibreOffice** running in a separate process (`pho-docs-core`), talking
  over stdio IPC; the UI makes no FFI calls;
- the UI is written in **Rust** on the storytold egui fork + `craft-ui`/`craft-theme`/`craft-i18n`,
  with the target of **1:1 Microsoft Word desktop parity** in layout, interaction, detail and flow
  (light + dark, fixed reference environment) as a clean-room implementation — no Microsoft assets,
  icons, fonts, screenshots, code or trademarks; the product is always called PHO Docs;
- a document is a file on disk; no account, no upload; macros are always off.

**Word 1:1 parity target and current truth (2026-12-21):** the owner asked for parity from the
smallest detail to the flow, “beautiful like Word”. PHO Docs pursues that as a clean-room target
with a fixed reference environment (Word for Microsoft 365 desktop, Windows 11 English, 1920×1080
100% scale, Light first/Dark second, Print Layout, expanded ribbon, A4 default margins) and
measured/approved tolerances; details are in [UI-PLAN.en.md](UI-PLAN.en.md) §8 and
[DESIGN-POLISH.en.md](DESIGN-POLISH.en.md) §7. Current status is **not yet 1:1**: P5d gives a
coherent Office-inspired shell, P5d light/dark screenshot baseline and nine exact 1920×1032 live captures (full recapture follow-up), and the P0.1 fidelity baseline
(12 original fixture files / 5 groups) passes, but complex DOCX fidelity/pagination, References,
Review, contextual tabs, Styles manage, margins, print-to-printer and native pickers remain
unproven or blocked. No live fixed Word baseline has been captured yet. The owner decided
(2026-12-21) **Option A**: a bounded 2–3 working-day Linux-first backend spike for LOK/UNO capability
unlocks ([BACKEND-DECISION.en.md](BACKEND-DECISION.en.md)); no production pin/dependency change occurs
during the spike and no Word-parity completion is claimed. No fake active features, and P0 legal/TDF
blockers remain deferred (no P0/P5 completion claim).

## 2. Interface and experience (planned, with P2 3b/3c + P3 a/b/c + P4a prototype path)

**Decision (2026-12-20):** the whole UI follows Microsoft Office desktop as a clean-room
behavioural target — not Typeset. PHO Docs builds its own Backstage, Quick Access Toolbar, ribbon
tabs, status bar, tile canvas and dialogs in `crates/ui-egui` from `craft-ui`/`craft-theme`
primitives + `theme.rs` tokens, with English/Vietnamese i18n and AccessKit names. No Microsoft
assets, icons, logos, fonts or trademarks; no copied Typeset components or craft-ui fork.

The full clean-room parity blueprint (screens/states, Backstage pages, editor anatomy, all
ribbon/contextual tabs, panes, dialogs, views, command groups, UX behaviour, state matrix and
P4a/b/c roadmap) is [UI-PLAN.en.md](UI-PLAN.en.md); local-first cloud/account/add-in/macro/AI
surfaces are disabled with reasons or replaced by local equivalents, never simulated.

Current prototype (P4c1): a clean-room Word-desktop-parity shell with a command registry and
truthful disabled states, Backstage (File) as main navigation (Home/New/Open/Recent/Info/Save/
Save As/Print/Export PDF/Options), command search (Alt+Q/QAT button), Quick Access Toolbar with
persisted add/remove/reset, ribbon collapse and narrow-window scroll overflow, status zoom slider
and Page Width/Fit Page/100% presets, registry-driven ribbons (Home, Insert, Layout, References,
Review, View; Draw/Design/Mailings/Help remain planned/disabled), Navigation/Styles panes, New
blank untitled document, local sample gallery/preview (bundled `sample/p0` only), persisted
recent/pinned lists, Inspect Document summary, Find/Replace, PDF print preview, Insert Page
Break/Table/Picture, Layout Orientation/Size, Home formatting gaps, Ruler from real page-size
callbacks, local Version History snapshots of the saved file (bounded app-owned files; dirty docs must Save
before explicit snapshot; restore as new copy, never overwrite), local recovery AutoSave
indicator/toggle propagated to the engine (no cloud AutoSave claim; off suppresses new drafts),
Read/Focus views (Read keeps selection/Copy/Select All),
Options local pages (General/Display/Save/Language/Quick Access Toolbar/Proofing/Customize Ribbon/
Trust Center; Advanced and Add-ins disabled with reasons), plus vertical ruler, context selection
mini toolbar (Bold/Italic/Underline/Copy/Cut when LOK reports selection; Copy only in Read Mode),
plain-text Paste options (rich HTML/RTF R3-blocked), Word Count dialog and basic Font and Paragraph
dialog using verified controls (unsupported size/indent/spacing shown disabled with blockers). Known blockers stay disabled with
reasons from the P4c1 probe: Hyperlink, page Margins, document Properties (no pinned-LOK metadata
API), References/Review commands (TOC, footnote/endnote, comments, spell/grammar, compare/restrict,
headers/footers, page numbers, symbols, equation; TrackChanges enable-only), Styles create/modify,
Cover/Blank Page, Format Painter, absolute font size, first-line/right indent. One native window
per document, tile canvas + text/IME/key/mouse relay, Save/Save As/Export PDF, dirty close with
Save/Discard/Cancel, SourceChanged/recovery/core-crash notices, status bar, OS text Copy/Cut/Paste
(plain text only, caps), recovery Restore/Discard/Keep, automatic restart with the 2-crash breaker,
and UTF-8 TXT save/export exist. Remaining blockers/proposals: rich HTML/RTF clipboard (`.uno:Paste`
disallowed; R3-RICH-CLIPBOARD memo), async engine calls, native pickers (R3-NATIVE-PICKER memo),
editable metadata/Styles manage/richer print/page gaps-multi-page, References/Review depth,
non-Linux handoff and 3-OS smoke; P4 gate proposed as accepted with documented blockers/debt.

1. **Backstage (File):** New, Open, Recent, Info, Save, Save As, Print, Export PDF, Options —
   the main File navigation layer. New opens a blank untitled document (Save As required), Open/
   Save/Save As/Export PDF work, Print generates a real PDF preview (OS printer dialog deferred),
   and Options is enabled for the local first set; unsupported pages are disabled with reasons.
2. **Document window** (one window per document, Office-style): Quick Access Toolbar, ribbon tabs
   Home, Insert, Layout, References, Mailings (later), Review, View; contextual tabs (Table,
   Picture); status bar (page, word count, language, zoom, dirty); Navigation pane, Comments/Track
   changes pane; context menu; light/dark; English + Vietnamese.

## 3. Planned features (P2 slices 3b/3c show a vertical prototype path; rest planned)

| Area | Planned | Notes / limits |
|---|---|---|
| Documents | Open/create/save ODT (native); import/export DOCX, RTF, TXT; recent; multiple windows | Formats supported by LibreOffice; DOCX roundtrip checked with original sample documents |
| Editing | English/Vietnamese typing (IME), selection/caret, undo/redo, clipboard, find/replace, zoom | Canvas renders tiles from the LibreOffice core |
| Formatting (Home) | Font, size, B/I/U/strikethrough, text colour, highlight, alignment, lists, styles gallery, line spacing; two-way toggle sync | P4b1: right align, increase/decrease indent, hanging indent, paragraph spacing increase/decrease, Single/1.15/1.5/Double line spacing, Subscript/Superscript, Clear formatting, Formatting marks; absolute size/first-line/right indent disabled with blockers; every command goes through the command catalog → `.uno:*` |
| Insert | Table, image, link, page break, header/footer, symbols | P4b1: Table dialog (rows×columns 1..20) and validated local Picture import (regular/no-symlink/no-FIFO/≤10 MiB copied into session) work; Page Break works; Cover/Blank Page disabled blocker (P4c1 probe no effect); Link/Hyperlink blocked by LOK interactive-only dialog (disabled reason); images are never fetched from the network |
| Layout | Margins, orientation, page size, columns | P4b1: Orientation Portrait/Landscape and page size A4/A5/Letter/Legal change real ODT/PDF geometry; page Margins blocked (LOK dialog-only) and disabled with reason; columns/breaks/hyphenation disabled P4c |
| References | Table of contents (TOC), footnote/endnote | — |
| Review | Spelling, track changes, comments | As supported by LOK; confirmed in P0 |
| View | Rulers, Navigation pane, Styles pane, views | Navigation (bounded text outline) and Styles panes work; P4b1 Ruler toggle uses real page-size geometry (margin editing unavailable); P4c1 Read Mode, Focus, Outline (bounded read-only text outline) and Draft (bounded read-only text preview) views work; P4c2 Vertical Ruler toggle uses real page-height geometry (no margin handles); Web Layout/Side-by-Side/Split disabled with truthful blockers (split views P5/P6) |
| Print / PDF | Print preview, Export PDF | PDF produced by the LibreOffice core into the per-user state area; OS printer dialog deferred |
| Saving & data safety | Autosave (debounced, can be turned off), recovery drafts, atomic writes, refuse overwrite when the on-disk file changed (`SourceChanged`) | Never deletes data by itself; P4c1 local recovery-autosave toggle/status only (no cloud AutoSave); local snapshots are bounded app-owned copies and restore as new files |
| Settings | Theme, language, autosave, fonts… stored locally | Atomic bounded writes; Unix 0600 files/0700 state dir, other-platform ACL hardening deferred |
| Safety | Macros permanently off, external links not auto-fetched, no hidden network, core in its own process | Sandbox limits stated per OS |

## 4. Out of scope (decided / default unless owner reopens)

- Real-time collaboration, cloud/shared history, accounts, OneDrive/SharePoint sync, Copilot and
  other cloud AI, Add-ins store — **definitively out of v1 (owner decision 2026-12-21)**. Local
  equivalents or truthful disabled reasons only; no fake active controls.
- Macros/VBA/extensions; running embedded scripts — **out of v1 (2026-12-21)**.
- Web/mobile builds; Mail Merge — **out of v1 (2026-12-21)**.
- AI in v1 (reopen later through `craft-ai-core` under a new scope decision).
- Telemetry, auto-update, auto-fetching external links/embedded objects on open.
- Multiple UI processes at once.
- Copying Microsoft assets, icons, logos, screenshots, templates, fonts, trademarks or code.

## 5. Quality criteria

- No data loss: every write is atomic; refuse overwrite when the file on disk changed; no UI action
  deletes user files without confirmation.
- Every control is keyboard usable and has an AccessKit name; the canvas exposes an accessible
  tree from the core or a minimal text fallback mode (AccessKit text + keyboard navigation); both
  themes meet contrast (tested).
- Nothing is sent over the network unless the user reviews it and confirms.
- Macros never run.
- Performance follows budgets measured in P0/P2 and recorded in
  [BUILD-PLAN.en.md](BUILD-PLAN.en.md).
- Visual/interaction parity claims require fixed-reference Word captures at the recorded
  environment and approved tolerances; no pixel-identity claim from mixed/qualitative images or
  stale commits. Fidelity claims require the P0.1 corpus/harness (12/12 pass baseline currently;
  unsupported constructs explicitly listed) and no silent loss on save/reopen.
- Disabled/out-of-scope features remain truthful; advanced References/Review/contextual/margins/
  print workflows stay disabled until the backend decision/spike gates pass.

## 6. New Office look slices (2026-12-21)

The UI-first slice implements five Office themes (Use system setting/White/Dark Gray/Black/Colorful) with persisted private preferences, the Word-style *Never change the document page color* option (dark-page tile recolor for Dark Gray/Black), Ribbon Display Options (Always show ribbon/Show tabs only/Auto-hide ribbon), pinned Fluent UI System Icons under MIT (generic UI icons only; no Microsoft logo/avatar/font/screenshot/trademark; manifest/license/check-icons gate), and the new-look title/QAT/search/ribbon/Backstage/Options/dialog/panes/views/status treatment. Local-first and truthful states remain: Share/Catch up/Comments cloud features are disabled with reasons, Editing toggles local Read/Edit mode, backend worker prototype is paused, cloud/account/Copilot/Mail Merge/Macros/Add-ins remain out of v1, P0 legal/TDF remains deferred. Nine exact 1920×1032 live captures are committed (full 44×2 matched recapture remains follow-up); no 1:1/pixel-perfect completion is claimed.
