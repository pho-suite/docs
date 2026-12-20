# PHO Docs product

**Tiếng Việt:** [PRODUCT.vi.md](PRODUCT.vi.md)

**Updated:** 2026-12-21. **Status:** plan/prototype; P1 scaffold, P2 slices 1–3c and P3 slice a (Home editing ribbon/state sync/key tips/context menu/real zoom+word controls) and P3 slice b (keyboard selection modifiers, AccessKit Text mode fallback, Window menu, multi-path startup) and P3 slice c (Find/Replace via `.uno:ExecuteSearch`, Linux-only handoff channel) exist; P4+ UX pending. This file says what PHO Docs *is*,
*what users will be able to do* and *what it deliberately does not do*. The build plan is in
[BUILD-PLAN.en.md](BUILD-PLAN.en.md); architecture is in [ARCHITECTURE.en.md](ARCHITECTURE.en.md);
the process is in [SECURE-SDLC.en.md](SECURE-SDLC.en.md).

## 1. Positioning

A **local-first, single-user** word processor for PHO Suite:

- the processing core is **LibreOffice** running in a separate process (`pho-docs-core`), talking
  over stdio IPC; the UI makes no FFI calls;
- the UI is written in **Rust** on the storytold egui fork + `craft-ui`/`craft-theme`/`craft-i18n`,
  with layout and behaviour following **Microsoft Office** (Backstage, ribbon, Quick Access
  Toolbar, key tips, shortcuts) as a clean-room implementation — no Microsoft assets or trademarks;
- a document is a file on disk; no account, no upload; macros are always off.

## 2. Interface and experience (planned, with P2 3b/3c + P3 slices a/b/c prototype path)

**Decision (2026-12-20):** the whole UI follows Microsoft Office desktop as a clean-room
behavioural target — not Typeset. PHO Docs builds its own Backstage, Quick Access Toolbar, ribbon
tabs, status bar, tile canvas and dialogs in `crates/ui-egui` from `craft-ui`/`craft-theme`
primitives + `theme.rs` tokens, with English/Vietnamese i18n and AccessKit names. No Microsoft
assets, icons, logos, fonts or trademarks; no copied Typeset components or craft-ui fork.

Current prototype (P2 slices 3b/3c): an Office-style shell with Backstage (File) as the main
navigation (Home/New/Open/Recent/Info/Save/Save As/Print/Export PDF/Options), Quick Access
Toolbar, ribbon tabs (Home wires Bold/Italic/Underline/Cut/Copy/Select All/Undo/Redo/zoom; Insert/
Layout/References/Review/View are P3/P4 frames), one native window per document, tile canvas +
text/IME/key/mouse relay, Save/Save As/Export PDF, dirty close with Save/Discard/Cancel,
SourceChanged/recovery/core-crash notices and a status bar (status/page/word placeholder/zoom/
language/dirty). Deferred: full ribbon commands, real word/page counts and navigation panes,
rich HTML/RTF clipboard filtering and `.uno:Paste` (plain-text clipboard only; selection copy
refuses ≥ 256 KiB), async engine calls, real word/page counts and 3-OS smoke. Slice 3c has OS
text Copy/Cut/Paste through the OS clipboard, recovery draft Restore/Discard/Keep dialog,
automatic core restart with the 2-crash breaker, and UTF-8 TXT save/export.

1. **Backstage (File):** New, Open, Recent, Info, Save, Save As, Print, Export PDF, Options —
   the main File navigation layer (implemented as pages in slice 3b; Open/Save/Save As/Export PDF
   functional, others placeholders).
2. **Document window** (one window per document, Office-style): Quick Access Toolbar, ribbon tabs
   Home, Insert, Layout, References, Mailings (later), Review, View; contextual tabs (Table,
   Picture); status bar (page, word count, language, zoom, dirty); Navigation pane, Comments/Track
   changes pane; context menu; light/dark; English + Vietnamese.

## 3. Planned features (P2 slices 3b/3c show a vertical prototype path; rest planned)

| Area | Planned | Notes / limits |
|---|---|---|
| Documents | Open/create/save ODT (native); import/export DOCX, RTF, TXT; recent; multiple windows | Formats supported by LibreOffice; DOCX roundtrip checked with original sample documents |
| Editing | English/Vietnamese typing (IME), selection/caret, undo/redo, clipboard, find/replace, zoom | Canvas renders tiles from the LibreOffice core |
| Formatting (Home) | Font, size, B/I/U/strikethrough, text colour, highlight, alignment, lists, styles gallery, line spacing; two-way toggle sync | Every command goes through the command catalog → `.uno:*` |
| Insert | Table, image, link, page break, header/footer, symbols | Images are never fetched from the network |
| Layout | Margins, orientation, page size, columns | — |
| References | Table of contents (TOC), footnote/endnote | — |
| Review | Spelling, track changes, comments | As supported by LOK; confirmed in P0 |
| View | Rulers, Navigation pane, views | — |
| Print / PDF | Print, Export PDF | PDF produced by the LibreOffice core |
| Saving & data safety | Autosave (debounced, can be turned off), recovery drafts, atomic writes, refuse overwrite when the on-disk file changed (`SourceChanged`) | Never deletes data by itself |
| Settings | Theme, language, autosave, fonts… stored locally | 0600, atomic writes |
| Safety | Macros permanently off, external links not auto-fetched, no hidden network, core in its own process | Sandbox limits stated per OS |

## 4. Out of scope (decided)

- Real-time collaboration, cloud/shared history, accounts.
- Macros/VBA/extensions; running embedded scripts.
- Web/mobile builds; Mail Merge.
- AI in v1 (reopen later through `craft-ai-core` under a new scope decision).
- Telemetry, auto-update, auto-fetching external links/embedded objects on open.
- Multiple UI processes at once.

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
