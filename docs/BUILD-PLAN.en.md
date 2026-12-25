# PHO Docs build plan

**Tiếng Việt:** [BUILD-PLAN.vi.md](BUILD-PLAN.vi.md)

**Current priority:** [Word-style UI/UX roadmap](WORD-UX-ROADMAP.en.md) (DUX0–DUX5) before further feature changes.

**Updated:** 2026-12-21. **Status:** plan; P1 scaffold, P2 slices 1–3c and P3 slices a/b/c (Home editing ribbon/state sync/key tips/context menu/real word+zoom; keyboard selection modifiers, AccessKit Text mode fallback, Window menu/multi-path; Find/Replace and Linux-only handoff) and P4 slice a (UI-PLAN, command registry/truthful UI, New blank document, Navigation/Styles panes, Page Break, PDF print preview) and P4 slice b1 (Insert Table/Picture, Layout Orientation/Size, Home gaps, Ruler from real page geometry), P4 slice b2 local (command search, persisted QAT/recent/pinned/language/ruler, ribbon collapse/overflow, zoom slider/presets, local sample gallery/preview, Inspect summary, Options first set) and P4 slice c1 (cached-LO capability probe evidence, local Version History snapshots, AutoSave indicator/toggle, Proofing/Customize Ribbon/Trust Center Options, Read/Focus views) and P4 slice c2 local (vertical ruler, selection mini toolbar, plain-text Paste options, Word Count dialog, basic Font/Paragraph dialog, truthful page/GoTo blockers + parity checklist) and P4 slice c3 UI closure (truthful bounded read-only Outline/Draft views; Web Layout/Side-by-Side/Split disabled blockers; R3 decision memos) exist; P2 gate accepted with documented debt; P3 gate evidence recorded; P4 gate proposed accepted with documented blockers/debt; P5a (audited font bundle, fail-closed app-font-only config, a11y/performance baseline) and P5b Linux (Landlock/seccomp core sandbox, RLIMIT_FSIZE, RSS/session-quota monitors, recovery-dialog input gating) and P5d clean-room visual polish (tokens/icons/compact ribbon/QAT/status/canvas/Backstage/Options/screenshots) done; macOS/Windows sandbox not implemented/tested here (blocker, no fake) and P5c packaging/3-OS smoke planned.
**P1 note (2026-12-20):** P1 scaffold work started while P0 is deferred with open final-review
blockers (TDF SBOM/component manifest + human legal sign-off; see P0-SPIKE §7.1). P0 Go is not
claimed. **P2 note (2026-12-20):** slices 1–2 (protocol, supervisor, bridge profile hardening,
`.uno:*` allowlist/arg schema, LOK open/tile/input/save/PDF), slice 3a (Rust engine safe
open/save/SourceChanged/recovery drafts) and slice 3b (Office-style clean-room shell built in
`crates/ui-egui`, Backstage File navigation, Quick Access Toolbar + ribbon tabs frame, one window
per document viewport via `WindowList`/`WindowMenu`, tile canvas, input/IME relay, allowlisted
commands, Save/Save As/Export PDF, dirty close flow, SourceChanged/recovery/crash notices) are
built. Decision A8 (2026-12-20): whole UI follows Microsoft Office desktop clean-room, PHO Docs
builds its own components with craft-ui/theme primitives; not Typeset, no Microsoft assets or
copied components. Slice 3b was a prototype vertical slice: capped 12-tile grid/page 1/1/word
placeholder, synchronous engine calls; full ribbon commands/real word count/navigation panes
remain P3. P2 slice 3c (2026-12-20) adds
OS text Copy/Cut/Paste (selection 256 KiB refusal cap; paste 1 MiB/NUL caps; HTML/RTF never
read/accepted), recovery Restore/Discard/Keep dialog, automatic core restart with 2-crash breaker,
UTF-8 (BOM) TXT save/export via LOK `txt`/`UTF8` filter validated in Rust, and session-source
refresh after save. Remaining P2 debt: rich HTML/RTF clipboard sanitization needs an R3 clipboard
backend; selection/paste caps; synchronous engine calls; 12-tile grid; page/words — until LOK callbacks;
overwrite rename fallback. P0 final blockers
still open (P0 Go not claimed). PHO Docs is the word processor app
for PHO Suite: **LibreOffice** is the processing core, the UI/UX is written in **Rust**, and the
layout and behaviour follow **Microsoft Office** (clean-room). The working process is in
[SECURE-SDLC.en.md](SECURE-SDLC.en.md); architecture and data flows are in
[ARCHITECTURE.en.md](ARCHITECTURE.en.md); threat model and invariants are in
[SECURITY.en.md](SECURITY.en.md). All paths and tools below are planned and are recorded when code
exists.

## 1. Goals and scope

- Local-first, single-user desktop app, Linux first then macOS/Windows; display name **PHO Docs**
  (technical id `pho-docs`).
- Open, edit and save documents on the LibreOffice core: ODT is the native format; DOCX/RTF/TXT
  import and export.
- Rust UI/UX on the storytold egui fork + `craft-ui`/`craft-theme`/`craft-i18n`: Backstage (File),
  ribbon tabs, Quick Access Toolbar, status bar, contextual tabs, key tips and shortcuts like
  Microsoft Office.
- Local data; no account, no cloud; no network until the user has seen and confirmed the request;
  **macros are always off**; never delete user data by itself (atomic writes, recovery drafts).
- Licence: PHO Docs code is `MIT OR Apache-2.0` (A5).
- **Out of scope for v1:** real-time/cloud collaboration, accounts, macros/VBA/extensions, web/
  mobile, Mail Merge, AI (reopen later through `craft-ai-core`), telemetry, auto-update, auto-
  fetching external links/embedded objects on open, multiple UI processes at once.

## 2. Architecture

Components, data flows and storage are in [ARCHITECTURE.en.md](ARCHITECTURE.en.md); invariants and
abuse cases in [SECURITY.en.md](SECURITY.en.md); risk classes and threat checks in
[SECURE-SDLC.en.md](SECURE-SDLC.en.md); libraries in [LIBRARIES.en.md](LIBRARIES.en.md).

Decisions approved (2026-12-17/18, details in [ARCHITECTURE.en.md](ARCHITECTURE.en.md) §7):

- **A1:** embedded LOK through the C++ bridge process `pho-docs-core` (MIT OR Apache-2.0, wraps
  LOK MPL-2.0), stdio IPC; Rust stays `unsafe`-free.
- **A2:** bundle the LibreOffice runtime by default; accept a system copy only when it matches the
  pinned version (with path/integrity checks on the binary).
- **A3:** pin one LibreOffice/LOK version; handshake refuses mismatch.
- **A4 (core choice approved 2026-12-20):** one native window per document, Office-style; one
  `pho-docs-core` process per open document window (revisit pooling only if measurements justify
  it; P0 tests multiple documents in one LOK process).
- **A5:** PHO Docs code `MIT OR Apache-2.0`; no GPL/LGPL/AGPL linked into project code; the
  bundled LibreOffice runtime follows the P0 audit (exclude GPL components, LGPL dynamic link +
  notice + source, MPL/CPL/CC-BY-SA/BSD/ICU/Apache/OpenLDAP notices per P0-SPIKE §7).
- **A6 (revised 2026-12-20):** use only audited bundled fonts under OFL 1.1 or Apache-2.0;
  LibreOffice runs application-font-only with `SAL_NON_APPLICATION_FONT_USE=1` +
  `FONTCONFIG_FILE=<install>/share/fonts/pho-fonts.conf` (system fonts are neither used nor
  rejected; opting into system fonts later is a separate decision). Planned bundle (P0 cached baseline): Noto Sans Symbols
  2/Symbols/Math, Noto Sans, STIXGeneral; future Office-compatible additions (Selawik, Carlito,
  Liberation 2.x, Caladea with pinned release and matching licence) need licence texts, copyright
  notices, reserved-name compliance, release + checksum; never Microsoft proprietary or
  GPL/LGPL/AGPL fonts.
- **A7:** use `craft-window` alongside eframe/winit viewports for one native window per document
  (frame policy `ui`, `WindowList`/`WindowMenu` bookkeeping, macOS native menu `appkit`, placement
  restore; it creates no windows); planned across P1–P3.

## 3. Microsoft Office-style UI/UX

- **Layout:** Backstage (File: New, Open, Info, Save, Save As, Print, Export PDF, Options, Recent),
  Quick Access Toolbar, ribbon tabs **Home, Insert, Layout, References, Mailings (later), Review,
  View**, contextual tabs (Table Design/Layout, Picture Format…), status bar (page, word count,
  language, zoom), Navigation pane, Comments/Track changes pane, context menu.
- **Behaviour:** collapsible ribbon, key tips (Alt), ScreenTips, Office-like shortcuts
  (`Ctrl+B/I/U`, `Ctrl+Z/Y`, `Ctrl+S`, `Ctrl+F/H`, `Ctrl+P`, `F7`…), two-way toggle sync with
  document state.
- **Clean-room:** same layout and functional behaviour, **no** copied Microsoft proprietary
  assets/fonts — no Microsoft icons, logos, proprietary fonts, images, colours or distinctive
  labels; A6-approved OFL 1.1/Apache-2.0 fonts (e.g. Selawik) are allowed; original SVG icons via
  `craft-ui`, colour/typography via `craft-theme` tokens; no "Office"/"Microsoft" wording in the
  product name or UI. Review names/assets in `docs/feature-names.md` (planned for P1, before UI
  strings/icons are written).
- **Languages:** English + Vietnamese through `i18n::t`, `craft-i18n` catalogs; missing strings fall
  back to English.
- **Accessibility:** every control has an AccessKit name, full keyboard navigation of Backstage/
  ribbon/dialogs, contrast passes in both themes. Document canvas: P0 checks whether LOK exposes
  an accessible tree/text; if not, settle a minimal text fallback contract (AccessKit text +
  keyboard navigation) before claiming compliance.

## 4. Security and compliance

Invariants, threat surface and abuse cases are in [SECURITY.en.md](SECURITY.en.md); risk classes
and the 4-question threat check are in [SECURE-SDLC.en.md](SECURE-SDLC.en.md).

- **R2** changes for this project: IPC/LOK bridge, supervisor/profile, user storage, packaging.
- **R3** changes: dependency/rev/LOK manifest pins, CI/release (human only, separate PR).
- P0 audits LibreOffice + bundled component licences; exclude GPL components from the bundled
  runtime; handle LGPL (dynamic link + notice + source) and the MPL/CPL/CC-BY-SA/BSD/ICU/Apache/OpenLDAP notices per P0-SPIKE §7 (A5). Font bundle A6 (revised 2026-12-20): only audited bundled OFL 1.1/Apache-2.0 fonts with licence texts, copyright notices, reserved-name compliance and pinned release + checksum; LibreOffice runs application-font-only via `SAL_NON_APPLICATION_FONT_USE=1` + `FONTCONFIG_FILE=<install>/share/fonts/pho-fonts.conf` (system fonts neither used nor rejected; opt-in later is a separate decision); never Microsoft proprietary or GPL/LGPL/AGPL fonts.

**P4 slice b1 note (2026-12-21):** Insert Table dialog (rows×columns 1..20; strict canonical
`.uno:InsertTable` Columns/Rows schema; smoke verifies ODT table) and Insert Picture (local path →
engine `Session::import_image` validates regular/no-symlink/no-FIFO/≤10 MiB PNG/JPEG/GIF/BMP, copies
to private session as `image-N.ext`; strict `.uno:InsertGraphic` FileName schema validates canonical
session image path; smoke verifies embedded ODT picture/PDF) work. Link/Hyperlink and Cover/Blank
Page remain disabled with reasons (LOK interactive dialog only / P4c). Layout Orientation
Portrait/Landscape (strict `.uno:Orientation` `isLandscape` boolean preserving paper size; UI tracks size/orientation and re-applies orientation after size changes) and Size A4/A5/Letter/Legal
(`AttributePageSize` PaperFormat 4/5/8/9 strict schema) verified by ODT styles and PDF MediaBox;
Margins/Margin commands are interactive-dialog only in pinned LOK → disabled with blocker;
Columns/Breaks/Hyphenation disabled P4c. Home gaps: RightPara, Increment/DecrementIndent,
HangingIndent, ParaspaceIncrease/Decrease, SpacePara115/2 (1.15/Double; existing Single/1.5),
SubScript/SuperScript, ResetAttributes clear formatting, ControlCodes formatting marks with state
callback; FontHeight absolute size, FirstLineIndent/RightParaMargin, separate paragraph spacing
and At least line spacing remain disabled with blockers. Ruler UI (View toggle) renders real page
geometry from `LOK_CALLBACK_DOCUMENT_SIZE_CHANGED` (updates document dimensions/tiles) and optional
margin bands only from nonzero `RULER_UPDATE`; no fake margin handles/drag. C++ bridge now protects
the shared callback event vector with a mutex (fixes callback/save data race observed under ASan).
Tests: schema/negative cases for all new commands/graphic paths, engine import_image
symlink/FIFO/oversize/bad-ext/empty/inside-state, UI action/dialog/layout/ruler/callback tests, and
cached-LO bridge smoke table/picture/A4/A5/Letter/Legal landscape/portrait roundtrips (including
Landscape→Letter/A5/Legal, Portrait→A5→Landscape→A5 preserve size, A5/Legal portrait) with ODT+PDF
MediaBox orientation/dimension checks, Home markers/Double spacing/ResetAttributes/ControlCodes,
selection-event forwarding, image destination prevalidation/failed-InsertGraphic cleanup, and
Ruler metrics clear/repaint checks. Blockers/debt: Link, Margins, absolute font size, first/right
indent, separate before/after spacing, At least line spacing, native pickers/Options/Info/Print
richer/Styles manage P4c, References/Review/views/panes/dialogs P4c, no new dependency. **P4 slice b2 local note (2026-12-21):** command palette (registry/localized labels/shortcuts/disabled reasons, separated Ctrl+F), QAT add/remove/reset persisted 0600 (max 12), ribbon collapse + horizontal scroll overflow, status zoom slider and presets from real canvas size, persisted recent/pinned (max 20), local sample gallery/preview from `sample/p0` regular files only, Inspect summary, truthful disabled Properties/Version History and Options first set (General/Display/Save/Language/Keyboard+QAT) with remaining pages disabled; `state.rs` uses Unix 0700 dir/0600 atomic temp+rename (other platforms use state ACLs; Windows ACL hardening deferred), 16 KiB cap, symlink/oversize rejection + post-open dev/inode check, absolute no-`./..` control-free paths preserving whitespace, empty-QAT sentinel, actionable-only QAT, payload budget, save-before-commit status/rollback, runtime sample-path candidates with build fallback; deferred P4c: version snapshots, metadata edit, richer print/pages, styles manage, cover/blank, format painter, dialogs, native pickers (no new dependency here), selection count/proofing, page gaps/multi-page. **P4 slice c1 note (2026-12-21):** cached-LO 26.8.3.1 capability probe recorded in UI-PLAN/ARCHITECTURE (36 candidate commands tested by saved-Odt content hash; only TrackChanges RecordChanges=true enables recording, no non-interactive disable; no effect for TOC/footnote/endnote/header/footer/page-number/bookmark/xref/symbol/equation/spell/comments/compare/restrict/GoToPage/Cover/Blank/FormatPainter/Styles; no proofing or selection-count callback). Local Version History under `<state>/pho-docs/versions/doc-<hash>/` (Unix 0700/0600, O_EXCL immutable files, 64 MiB/file, newest 10/doc and 50 total, prune app-owned oldest only, symlink/control/traversal rejection + post-open dev/inode check; restore as unique sibling create_new copy and open new window, never overwrites original after SourceChanged) plus AutoSave local recovery toggle/status preferences and Options local pages (Proofing truthful disabled/no network, Customize Ribbon show/hide non-Home tabs persisted, Trust Center local security info, Advanced/Add-ins disabled with reasons) and Read/Focus views (read-only canvas/chrome or hidden chrome editable; Outline/Draft later implemented in P4c3 as bounded read-only views; Web/Split remain disabled blockers). Tests: versions caps/prune/symlink/restore no overwrite, state autosave/hidden tabs, UI Save snapshot/autosave off-on/Read-Focus/hidden tabs/Options, cached-LO smoke green; no new dependency.

**P4 slice a note (2026-12-21):** Clean-room parity blueprint (`docs/UI-PLAN.en.md`/`.vi.md`)
covers the full reference screen/state map (Start/Home ST-01..08, Backstage BK-01..13 + Options
subpages, Editor ED-01..16, all ribbon/contextual tabs, panes PN-01..14, §9 dialogs/menus, views
VW-01..09, review/permission states, §12 state/a11y matrix), complete command-group parity matrix,
Word-like UX behaviours (Backstage full-window, ribbon groups/dialog launchers, QAT, Alt key tips,
command search, context menu/mini toolbar/Paste options, formatting marks, ruler, pane dock,
title/AutoSave/Start), truthful disabled/local-first equivalents for cloud/account/add-ins/macros/
AI/network and the re-sliced P4a/b/c + Phase A/B/C roadmap. The research pack is behavioural-only;
no screenshot/asset/label/trademark copied. `crates/ui-egui/src/commands.rs` models tab→group→command metadata,
availability + reason tooltips, shortcut metadata/dispatch and a contextual selection hook;
QAT/ribbon/Backstage nav render from it. Options and planned commands (Insert table/picture/link,
Layout margins/orientation/size, References/Review entries, Ruler, contextual tabs) are disabled
with reasons, never fake. New blank document uses a private RTF seed (`<state>/pho-docs-new/`,
0700/0600, no symlink) with untitled state, Save As required, seed cleanup. Navigation Pane reads
bounded text ≤256 KiB as a read-only outline (no LOK heading jump), Styles Pane applies allowlisted
styles, Insert Page Break sends `.uno:InsertPagebreak` (strict no-arg allowlist; smoke verifies
`fo:break-before="page"`), Print preview exports a real PDF to state and cleans it on close (OS
printer dialog deferred). Tests: registry availability/shortcut/contextual, blank seed perms/Save
As/cleanup, pane bounds/refresh, preview cleanup, page break mutation, bridge smoke blank RTF +
page break + negative args/disallowed command. Debt/blockers: OS print, Insert table/picture/link,
Layout basics, Ruler, richer panes/views P4b/c.

P4 roadmap follows UI-PLAN §6: P4a foundations+Phase A gaps; P4b Home/Insert/Layout/Design/Print
basics; P4c References/Review/Options/Help/contextual/panes/dialogs/views with state-matrix and
parity acceptance criteria; P5 hardening/packaging; P6 release. Cloud/collab real, add-ins, macros/
VBA, network translation and AI remain disabled/local-equivalent (separate scope decision needed).

**P3 slice c note (2026-12-21):** Find/Replace uses LOK `.uno:ExecuteSearch` with strict
SearchString/Backward/ReplaceString/Command schemas (command 2 replace current, 3 replace all;
two-way state via callback only for non-search; selected match moves caret). Ctrl+F/H opens find
bar; Enter/Shift+Enter next/prev, Escape/Close closes; Replace current selects next when needed;
replace marks document dirty. LOK search does not return a match count, so UI shows Match found /
No matches / Replaced 1 match / Replaced all matches (no fake count). Linux-only handoff channel
(`#[cfg(target_os = "linux")]`, non-Linux compiles out) in `<state>/pho-docs/handoff.sock`: 0700
dir/0600 socket owner+mode checks, fail-closed `/proc/self` uid, `handoff.lock` std file lock serializing bind/stale cleanup, nonblocking incremental poll, 16
KiB cap before allocation, malformed/oversized/wrong-protocol rejected, path must be absolute
UTF-8/regular/no symlink ancestor with allowed extension and not inside state dir, stale socket
cleaned, second launch sends and exits; non-Linux handoff and peer credential check are deferred
(no libc/unsafe).
P3 gate verification: headless UI tests, real cached-LO bridge smoke (open, Vietnamese IME,
Home formatting, find/replace with/without diacritics, save/reopen ODT/PDF/TXT), two-window +
handoff app smoke (second process exits 0, 2 sessions), non-Linux cross-check (`cargo check
--target x86_64-pc-windows-gnu`, Linux handoff compiled out). Find bar gates only focused-field
text/key events; canvas shortcuts/pointer stay active and Escape closes find without reaching the
canvas. Handoff polls nonblocking with incremental reads/deadlines, ancestor symlinks and
non-UTF-8 paths rejected. Remaining debt: placement restore stays `Store::in_memory()` (upstream
R3), rich HTML/RTF clipboard (R3 backend), style/list callbacks not emitted by pinned LOK, other
ribbon tabs/navigation P4, non-Linux handoff, 3-OS smoke.

**P3 slice b note (2026-12-21):** protocol `Key` adds validated Shift/Ctrl/Alt flags (0..=7) and
base key_code 0..=0x0FFF; bridge maps modifiers to VCL KeyCode bits, smoke verifies Shift+End
selection and rejects bad modifiers/keys. Canvas gains AccessKit Text mode fallback (read-only
line labels + Up/Down/Page/Home/End/Escape; bounded SelectAll read ≤256 KiB; headless AccessKit
tree test). Each document window has a Window menu (WindowMenu entries/focus), CLI accepts
multiple paths, Workspace test closes one window without affecting the other. Checklist: keyboard
shortcuts/key tips/context menu/Text mode; AccessKit labels on new controls/lines; contrast via
theme tokens only (raw-colour guard); no new dependency. Handoff P3c; placement restore stays
in-memory; width/page limits unchanged.

**P3 slice a note (2026-12-20):** Home ribbon editing controls are wired through strict typed
`.uno:*` schemas in the C++ bridge (no-arg commands, boolean toggles, safe font-name string,
numeric colours, Grow/Shrink), with state callback parsing for two-way toggles and word/page
counts, Alt key tips (F/H/I/L/R/E/V), right-click clipboard menu and zoom reset/in/out. Tests:
headless UI state/toggle tests + cached-LO bridge smoke covering Bold/Italic/Underline/Strikeout,
font family, text/highlight colour + clear, center alignment, 1.5 spacing, Grow, Title/Standard/
Heading 1 styles, bullet/numbered lists, save ODT/PDF and negative schema/allowlist cases. Deferred
implemented in slice b (Shift/Ctrl+Home/End/arrows selection, AccessKit Text mode fallback,
Window menu/multi-path startup). Remaining deferred: RightPara/SpacePara2/RemoveBullets/
SpacePara115/DefaultNumbering/absolute FontHeight (LOK crash/no effect in smoke), list removal,
placement restore (R3 memory store), handoff outside Linux, full other ribbon tabs/navigation P4.

## 5. Roadmap

| Phase | Work | Gate / done |
|---|---|---|
| **P0** Research & spike | On Linux with a display: pick a candidate LibreOffice/LOK version (starting point LibreOffice 26.8.3; record number + checksum) and original ODT/DOCX/RTF/TXT sample documents with checksums; prove load, `getTileMode()` + `paintTile` (correct BGRA/RGBA), `postKeyEvent` + `postWindowExtTextInputEvent` with Vietnamese IME (Telex/VNI) + caret/surrounding-text callbacks, `postUnoCommand` + `.uno:*` allowlist, state callbacks, save into the session dir + PDF export, clipboard, accessible tree (or settle the text fallback); try multiple documents in one LOK process; measure latency; audit licences/third-party components; survey 3-OS packaging, sandbox with network denial, env scrubbing, the Windows sandbox mechanism (Job Object + AppContainer/Restricted Token), Windows file identity for `SourceChanged`. | Go if: all 4 sample formats load, tiles are correct, Vietnamese typing works via IME, save–open–export PDF loses no data, kill/restart works, final SBOM/legal review clean under A6 font policy (audited open-source Office-compatible font bundle under OFL 1.1/Apache-2.0, no Microsoft proprietary or GPL/LGPL/AGPL fonts) for the provisional Linux minimal LibreOffice set (no GPL/AGPL in bundle; LGPL dynamic-link + notice + source, MariaDB Connector/C removed per 1A (no relink; P0-SPIKE §7.2); MPL/MPL-1.1/CPL/CC-BY-SA 3.0/BSD/ICU/MIT-style/OpenLDAP notices and source notices, Apache-2.0 NOTICE); a blocking gap → revisit UNO or cut scope. Spike report + record decisions in ARCHITECTURE |
| **P1** Scaffold & gates | Rust workspace following Typeset (storytold egui fork + pinned craft-libs rev, `cargo-deny`); `scripts/ui-check.sh`, `scripts/security-check.sh`; CI; `.github/pull_request_template.md`, CODEOWNERS; update `CLAUDE.md`, docs map; `docs/feature-names.md` for clean-room names/assets; launcher passes `SAL_NON_APPLICATION_FONT_USE=1` + `FONTCONFIG_FILE=<install>/share/fonts/pho-fonts.conf` (A6 application-font-only); UI shell: eframe shell with `craft-window` (A7 frame policy); placement persistence and its negative tests behind the hardened `pho_window::restore::Store` from a new craft-libs rev (R3 prerequisite; `Store::in_memory()` until then; tests: symlink/FIFO/reparse, owner/mode, read/write size cap, stale-temp cleanup, opaque keys, DACL), Backstage, ribbon frame, status bar, theme, i18n. | R2/R3 in separate PRs, gates green; app opens to the shell; hardened Store integrated and `window.json` negative tests green |
| **P2** Document core | IPC framing + protocol; supervisor/find LibreOffice (integrity-check a system copy) + per-instance profile `<state>/pho-docs/lo-profile/<id>/`; `.uno:*` allowlist + arg schema inside the bridge; spawn with the env allowlist (ARCHITECTURE §5) + `TMPDIR`/`TEMP`/`TMP`/`HOME`/`XDG_*` pinned to the session dir, passing `SAL_NON_APPLICATION_FONT_USE=1` + `FONTCONFIG_FILE=<install>/share/fonts/pho-fonts.conf` (A6 application-font-only; system fonts not used/rejected); C++ build + clang-tidy/clang-format + ASan/UBSan gate in `security-check.sh`/CI; open/save ODT/DOCX/RTF/TXT per [ARCHITECTURE.en.md](ARCHITECTURE.en.md) §3.1/§3.3 (open-first, session copy, temp `O_EXCL` 0600 + `fsync`, conditional publish, `SourceChanged`); A4 approved 2026-12-20: one core process per document; one native window per document via eframe/winit viewports, tracked in `craft-window` `WindowList` (A7); tiles from `getTileMode()`; keys/mouse + `postWindowExtTextInputEvent`; undo/redo, clipboard (per SECURITY §4), dirty; autosave + recovery per ARCHITECTURE §3.3/§4 (crash-loop breaker, total cap; autosave off only stops new drafts; drafts removed only after successful save/explicit discard; over cap refuses new draft + warning, never evicts); positive/negative tests: malformed/oversized IPC, pipe deadlock, crash mid-save, core hang, HTML/RTF clipboard, zip/XML bombs, `SourceChanged` TOCTOU, destination swapped after the check/while temp is written, pre-created/symlinked temp file, env allowlist, session/recovery quotas. | Open–edit–save roundtrip loses no data; document opens in its own native window; negative tests green; macros/Java-Python scripting/`file://`/DDE/OLE/hyperlinks never run automatically; C++ gate green |
| **P3** Office-style editing UX (slices a/b/c done; P3 gate evidence green with debt) | Working Home ribbon (font, size, B/I/U/S, colour, highlight, alignment, lists, styles gallery, line spacing, two-way toggle sync); selection/caret; Vietnamese IME; find/replace; zoom, page/word count; shortcuts + key tips; context menu; multi-window session polish (one window per document via eframe/winit viewports, `craft-window` `WindowList`/`WindowMenu`/restore (A7), hand off file paths to the running UI process) + handoff channel tests (socket/DACL permissions, oversized frames, traversal/symlink paths); text fallback for the canvas (AccessKit text + keyboard navigation). | Keyboard/AccessKit/contrast checklist passes; headless UI tests; multi-window smoke test (second window, Window menu, restore); text-writing demo |
| **P4** Full ribbon (P4a foundations + P4a + P4b1 Insert Table/Picture/Layout Orientation/Size/Home gaps/Ruler done; P4b2 local shell/Start/Options done; P4c1 probe/local snapshots/autosave/options/Read-Focus done; P4c2 local vertical ruler/mini toolbar/plain-text paste/WordCount/Font-Paragraph dialog done; P4c3 Outline/Draft read-only views done and Web/Side/Split disabled blockers; Link/Margins/properties/References-Review/Styles/Cover-Blank-FormatPainter/page-gaps-GoTo probe-blocked; R3 memos native picker/rich clipboard) | Insert (table, image, link, page break, header/footer, symbols), Layout (margins, orientation, size, columns), References (TOC, footnote/endnote), Review (spelling, track changes, comments), View (rulers, navigation, views); contextual tabs; print through PDF + OS/Rust print flow, PDF export. | Each tab has tests + behaviour check; PDF preview/export correct; OS print blocker documented |
| **P5a** Font bundle + app-font-only wiring + a11y/perf baseline (done) | Bundle audited A6 OFL fonts unmodified under `packaging/fonts/` with licence texts/copyright/reserved notices/SHA256SUMS and `scripts/check-fonts.py`; install/dev-cache launcher+core resolution, `SAL_NON_APPLICATION_FONT_USE=1` + explicit `FONTCONFIG_FILE`, fail-closed missing/symlink config; AccessKit/focus/keyboard/contrast audit + Escape exit for auxiliary views; measured cached-LO/UI headless baseline and proposed budgets in PERF. | Font hash gate + path/config negative tests + cached-LO smoke; P0/TDF legal blockers still deferred |
| **P5b** Sandbox + resource caps (Linux done; other OS blocked) | Linux fail-closed core sandbox (`core/src/sandbox.hpp`: Landlock filesystem allowlist, seccomp BPF network denial, `PR_SET_NO_NEW_PRIVS`) before `lok_init_2`; supervisor defaults 2 GiB RSS monitor (`VmRSS`, 50 ms; cgroup `memory.max` not used because unprivileged delegation is not assumed), 1 GiB per-file `RLIMIT_FSIZE` via `PHO_DOCS_MAX_FILE_BYTES`, 2 GiB session/profile-quota monitor (kill core process group, never UI; zero limits fail closed); timeout/group cleanup and recovery-modal canvas input gating; negative/positive tests. macOS seatbelt `deny network` and Windows Job Object + AppContainer/Restricted Token remain not implemented/tested here (blocker, no fake). | C++ sandbox negative/positive + RLIMIT_FSIZE test, Rust supervisor memory/quota/fsize/hang/zero-limit tests, cached-LO smoke with sandbox env, real app smoke (`NoNewPrivs: 1`/`Seccomp: 2`); release RSS/frame budget + manual 3-OS checks remain P5c |
| **P5d** Visual polish (done) | Clean-room visual spec/audit in `docs/DESIGN-POLISH.en/vi.md`; semantic light/dark tokens + WCAG AA contrast test, Inter typography/spacing, original code-drawn vector icons for all commands/Backstage/status, compact Office-style ribbon groups/QAT/titlebar/tabs, gray workspace + white page card/shadow/margins/rulers, card Start/Backstage/Options, styled panes/views/dialogs/status, persisted Office theme/page-color/ribbon-display preferences, 90 original P5d app screenshots light/dark. | 85 UI tests + raw-colour/contrast/i18n checks, `./scripts/security-check.sh`, real cached-LO app smoke; remaining gaps (Office overflow, floating search, page gaps feature, OS titlebar, reduced-motion preference, manual 3-OS/a11y) recorded DESIGN-POLISH §5 |
| **P5c** 3-OS packaging (planned) | 3-OS packaging with licence/attribution/`THIRD-PARTY-LICENSES.txt`/SHA-256 (exclude GPL components, LGPL/MPL-2.0 notices), workflow R3 separate PR, manual 3-OS smoke, contrast/manual a11y audit, release-build performance gate. | Release smoke passes on 3 OSes; human approves R3 workflow/packaging |
| **P6** Preview release | Release workflow (separate R3), tag `v0.1.0-preview.1`, release notes; advisory operations ≤ 72 hours, preview fix ≤ 30 days. | Release smoke passes; human tags/publishes |

## 6. Tests and gates

- Tests per [ARCHITECTURE.en.md](ARCHITECTURE.en.md) §6. Planned tooling: `cargo fmt --all
  --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`,
  `cargo deny check` (licence/advisory/source); C++ build + ASan/UBSan + clang-tidy/clang-format
  for `pho-docs-core`.
- `scripts/ui-check.sh`: blocks raw colours outside `theme.rs`, UI ratchet, i18n check, fmt,
  clippy, tests. `scripts/security-check.sh` bundles the steps above + licence check + the C++
  gate; CI runs the same script.
- Original ODT/DOCX/RTF/TXT sample documents + checksums in `sample/`; negative tests mandatory for
  every R2 change; manual 3-OS release smoke per [SECURE-SDLC.en.md](SECURE-SDLC.en.md) §3.4.

## 7. Options compared

### 7.1. A1 — How to integrate LibreOffice

| Option | Pros | Cons |
|---|---|---|
| **LOK through a C++ bridge process (chosen)** | Real LibreOffice layout/editing; tile rendering lets the Rust UI draw its own chrome; core crash does not kill the UI; Rust stays `unsafe`-free; narrow stdio IPC, no open port; works offline | Must write/maintain a C++ bridge and build it per OS; LOK API surface is narrower than UNO (comments/track changes/a11y/print may need `.uno:*` commands); tile latency/memory tuning; must bridge IME/clipboard/a11y |
| **LOK embedded in the Rust process (FFI)** | Fewest IPC layers, lowest latency, simplest data path | Violates `forbid(unsafe)`; a LOK crash takes the UI down; clashes with LOK's event loop/threads/signals; harder sandbox and packaging |
| **`soffice --headless` + UNO** | Full UNO API (styles, track changes, filters, printing); already a separate process | No tile/caret rendering API → building the canvas is very hard; injecting keys/mouse into a headless editor is not equivalent; still needs a UNO client (C++/Python/FFI), so a bridge remains; localhost socket needs protection; higher latency |
| **CLI conversion only (`--convert-to`)** | Simplest; no bridge | No interactive editing, undo/caret/selection → cannot be the word-processor core; useful only as an extra for PDF export/preview |

**Chosen (2026-12-17):** LOK through the C++ bridge; P0 verifies the gaps (IME, a11y,
comments/track changes).

### 7.2. A2 — LibreOffice runtime

| Option | Pros | Cons |
|---|---|---|
| **Use the copy installed on the machine** | Small app package; security updates via the distro; no repackaging/releasing of LibreOffice | Users on Windows/macOS may not have it; distros do not always ship LOK headers/libs; version mismatch → ABI/behaviour bugs; large test matrix; no control over patches |
| **Bundle the runtime** | Fixed, tested pinned version; install and run offline; consistent behaviour on 3 OSes | Large package (hundreds of MB); MPL-2.0 + third-party licence obligations; we must ship security patches for the core; per-OS packaging/signing complexity |
| **Hybrid: prefer bundled or system + setup with pinned SHA-256** | Flexible per machine; reuse the `setup` pattern from Typeset | Two version branches to test; adds a network download requiring confirmation + SHA-256 pinning; inconsistent experience |

**Chosen (2026-12-17):** bundle the runtime by default; accept a system copy only when it matches
the pinned version and passes path/integrity checks on the binary.

### 7.3. A3 — Version policy

| Option | Pros | Cons |
|---|---|---|
| **Pin one exact LibreOffice/LOK version** | Stable ABI/behaviour, test one matrix; upgrades are a separate R3 PR | Security patches lag unless updated proactively; forces bundling or rejecting different system copies |
| **Minimum version range + runtime feature detection** | Works with many installed copies | Wide bug matrix, API drift, version-specific bugs; hard to reproduce user bugs |

**Chosen (2026-12-17):** pin one version (together with A2 bundling), check the version at
handshake and refuse clearly on mismatch.

### 7.4. A4 — Window model

| Option | Pros | Cons |
|---|---|---|
| **One window with tabs** | Compact, fast switching; simple single UI process; suits small screens | Unlike desktop Office (Word opens separate windows); hard to place two documents side by side/on two monitors; tab-close semantics |
| **One window per document (Office-style)** | Closest to Office; side-by-side/two monitors; alt-tab per document | Complex multi-window/document-session management; recent/settings sync; more resources |
| **Multiple native windows, one per document; one `pho-docs-core` process per document (chosen, approved 2026-12-20)** | Office-like; simple for users; crash isolation per document; tidy per-document core supervisor | More memory/startup than a shared process; windows must own document lifetime on close; a few state-sync points across windows |

**Chosen (2026-12-17; core choice approved 2026-12-20):** multiple native windows, one per
document (Office-style), with one `pho-docs-core` process per document; revisit pooling only if P2
measurements justify it. P0 tests multiple documents in one LOK process.

### 7.5. A5 — Source licence

| Option | Pros | Cons |
|---|---|---|
| **MIT OR Apache-2.0 (chosen)** | Rust ecosystem standard, matches PHO Typeset/craft-libs/egui fork; Apache-2.0 has a patent grant; combines with the MPL-2.0 LibreOffice runtime and LGPL libraries; keeps licence flexibility | Does not prevent fully closed forks |
| **MPL-2.0** | File-level copyleft like LibreOffice, blocks closed forks; compatible with MIT/Apache dependencies | Not consistent with PHO Typeset; more complex for users reusing the code than MIT/Apache |
| **GPL-3.0** | Can link GPL components; forces every distribution open | Whole app becomes strong copyleft, limits reuse; unlike the rest of the suite |
| **LGPL / AGPL** | LGPL suits libraries; AGPL adds network obligations | Not a fit for a local-first desktop app |

**Chosen (2026-12-17):** MIT OR Apache-2.0; the bundled LibreOffice runtime follows the P0 audit
(exclude GPL components, LGPL dynamic link + notice + source, MPL/CPL/CC-BY-SA/BSD/ICU/Apache/OpenLDAP notices per P0-SPIKE §7).

### 7.6. A6 — Fonts

| Option | Pros | Cons |
|---|---|---|
| **System fonts only** | No bundled font files, licence or size burden | Typography differs per OS; Microsoft fonts absent on Linux/macOS; poor Office fidelity |
| **Bundle Microsoft proprietary fonts** | Exact Office typography | Not redistributable; licence prohibits bundling; excluded |
| **Bundle audited fonts under OFL 1.1/Apache-2.0, application-font-only (chosen 2026-12-18; revised 2026-12-20)** | Deterministic typography on every OS without system-font dependence; legally redistributable; licence texts/notices/reserved names manageable | Extra size and licence/notice/source obligations; pin a release + checksum per font; system fonts neither used nor rejected (opt-in later is a separate decision); excludes Microsoft proprietary and GPL/LGPL/AGPL fonts |
| **Bundle fonts with system fonts as fallback (2026-12-18, superseded)** | Could reuse system fonts | LibreOffice 26.8.3.1 fallback with competing system fonts dropped/reordered glyphs (P0-SPIKE §7.2); non-deterministic across OSes |

**Chosen (2026-12-18; revised 2026-12-20):** PHO Docs uses only audited bundled fonts under OFL
1.1 or Apache-2.0 (Noto Sans Symbols 2/Symbols/Math, Noto Sans, STIXGeneral now; future
Office-compatible additions Selawik, Carlito, Liberation 2.x, Caladea with pinned release and
matching licence). `SAL_NON_APPLICATION_FONT_USE=1` + `FONTCONFIG_FILE=<install>/share/fonts/pho-fonts.conf`
make LibreOffice application-font-only: system fonts are neither used nor rejected; opting into
system fonts later is a separate decision. Never Microsoft proprietary or GPL/LGPL/AGPL fonts.

### 7.7. A7 — Multi-window bookkeeping and frame policy

| Option | Pros | Cons |
|---|---|---|
| **eframe/winit viewports only, hand-written roster/menu/restore** | No extra crate; full control; native windows via eframe | Reimplements per-window bookkeeping, Window/View menu, placement restore and per-OS titlebar/native-menu policy; easy to drift from other PHO apps |
| **`craft-window` alongside eframe/winit viewports (chosen)** | Same frame/titlebar policy as PHO Typeset; `WindowList`/`WindowMenu` bookkeeping, placement restore and native macOS menu in one audited crate; no `unsafe`; no window-creation API needed | Adds craft-libs deps (`craft-atomic`, `craft-settings`, `craft-win32` on Windows, `craft-appkit` on macOS) and third-party crates (`wayland-client`/`x11rb` on Linux/BSD, `winsafe`/`raw-window-handle` on Windows, `muda`/`objc2*` with `appkit`); needs `ui` and on macOS `appkit` for AppKit services (system pointer/buttons/modifiers, discard marked text, traffic-light measure, movable flag, native menu; no-op elsewhere); its `Store` persistence (and `window.json` negative tests) waits for upstream hardening in a new craft-libs rev (R3 prerequisite); until then `Store::in_memory()` writes nothing |
| **A separate native multi-window toolkit** | Could own window creation | Duplicates eframe/winit; new dependency and licence review; not justified for v1 |

**Chosen (2026-12-18):** eframe/winit viewports create one native window per document;
`craft-window` supplies titlebar/frame policy (`ui`), `WindowList`/`WindowMenu` bookkeeping,
placement restore and macOS native menu (`appkit`). It is not a window-creation API and does not
replace eframe viewports.

## 8. Risks

- **LOK API coverage:** IME, accessible tree, track changes/comments, clipboard and printing may be
  missing or vary by version; P0 has go/no-go criteria; if missing, revisit UNO or cut scope.
- **Word 1:1 parity target:** clean-room layout/interaction/detail/flow parity only; never copy Microsoft
  assets/icons/logos/screenshots/fonts/trademarks/code, never call the product Word. P5d shell is not
  yet 1:1; fixed reference environment + approvals required for pixel/flow claims (DESIGN-POLISH §7,
  UI-PLAN §8). Backend capability choice remains an owner decision (BACKEND-DECISION).
- **Bundled LibreOffice (A2):** size (hundreds of MB), MPL-2.0/third-party licences, pinned
  version and updates — still need a survey/licence audit in P0.
- **Security surface:** LibreOffice is a large parser; macros/links/`file://`/DDE/OLE/network off
  by default; sandboxing the core is best-effort per OS (Landlock alone does not block network) —
  state the limits in `SECURITY.*` and `PRODUCT.*`.
- **Performance:** typing/IME/tile latency and large-image memory — measure in P0/P2 before
  choosing numeric budgets.

## 9. MVP definition of done (through P4)

- **Documents:** open/edit/save ODT, import/export DOCX/RTF/TXT without losing basic formatting; atomic
  writes, crash recovery, on-disk change detection.
- **UI:** Backstage + Home/Insert/Layout/References/Review/View ribbons + contextual tabs match
  Office layout and behaviour, shortcuts + key tips, vi/en i18n, light/dark, AccessKit (or text
  fallback for the canvas), print via PDF + Export PDF; no Microsoft assets.
- **Safety:** macros never run, no hidden network; core is a separate process, timeout/kill group,
  IPC/document caps; negative tests green.
- **Gates green:** fmt, clippy, tests, ui-check, security-check; docs updated with behaviour.

## 10. Word 1:1 parity program and P0.1 fidelity baseline (2026-12-21)

The owner target is clean-room **1:1 Microsoft Word parity** across layout, interaction, detail and
flow (light + dark, fixed reference environment), not just an Office-inspired shell. The full plan
and acceptance criteria are in [UI-PLAN.en.md](UI-PLAN.en.md) §8; clean-room boundary/A8 and the
fixed reference capture protocol are in [DESIGN-POLISH.en.md](DESIGN-POLISH.en.md) §7; the
independent-review corrections and backend options are in
[BACKEND-DECISION.en.md](BACKEND-DECISION.en.md). Cloud/account/OneDrive/Copilot/Mail Merge/Macros/
Add-ins remain out of scope by default; no Microsoft asset/icon/logo/screenshot/font/trademark/code
is copied; no fake active feature; product is called PHO Docs.

**P0.1 implemented in this branch (R2 scripts/fixtures; docs R0):**

- `fixtures/doc-fidelity/` — 12 original fixture files in 5 groups: `basic-text` (DOCX/ODT/RTF/TXT),
  `styles` (DOCX/ODT), `lists` (DOCX/ODT), `tables` (DOCX/ODT), `sections-layout` (DOCX/ODT), with
  `manifest.json` (fixture_id/format/path/constructs/license/sha256/expected + golden hashes) and
  `README.md`; license MIT OR Apache-2.0; ODT/RTF conversions and 16 golden page PNGs generated
  locally with cached LibreOffice 26.8.3.1 (`861effc5289d539f15c4c18d1ba8579ffd78728b`). No
  Microsoft template/asset/font.
- `scripts/fidelity-check.py` — local cached-LOK harness: manifest validation + negative tests
  (traversal/symlink/hash/duplicate/malformed DOCX/ODT rejected), open → non-empty tile → baseline
  PDF/header/page render → structural XML/text markers → end edit → save → Undo → Redo → checks on
  each save → fresh-process reopen → PDF page count/size check → golden page pixel diff
  (mean abs ≤ 2.0/255, differing ≤ 2.0%). Artifacts under `target/fidelity/` + `report.json`.
  Status labels: `pass`, `known-loss`, `unsupported`, `corrupt`/`fail`; unsupported constructs
  are listed explicitly (headers/footers, fields/TOC, links/bookmarks, notes/comments/revisions,
  equations/charts/shapes, floating images, long pagination/hyphenation, encrypted/macro files).
- **Verified result 2026-12-21:** negative PASS; **12/12 entries pass**; 16 golden pages (sections
  3 pages each: portrait then landscape); baseline vs golden mean abs diff 0.0 / differing 0.0%;
  reopen retains marker/page count/page dimensions; workspace tests 127 total (85 UI tests).
- **Gates/scope:** no new dependency, no pin/workflow/CI change (wiring fidelity harness into CI is
  R3 deferred); `./scripts/security-check.sh` still required and run; P0 legal/TDF blockers remain
  deferred with P0 Go not claimed. **Owner decided 2026-12-21: Option A** — bounded 2–3 day Linux-first
  LOK/UNO spike in separate `spike/uno-backend` branch (no production pin/dependency/workflow change;
  adopt only after security/license/fixture/negative gates; B fallback, C not selected) per
  BACKEND-DECISION. Cloud/account/OneDrive/SharePoint/Copilot, Mail Merge, Macros/VBA and Add-ins are
  definitively out of v1; native picker/rich clipboard/CI wiring remain separate unapproved R3.

**Acceptance roadmap:** P0.1 corpus + harness (baseline done; complex constructs/other OS/CI gate
pending); P0.2 paged canvas/pagination; P0.3 legal/SBOM; P0.4 3-OS sandbox/packaging; P0.5 save
safety; P1.1 Review; P1.2 References; P1.3 contextual tabs; P1.4 Layout/Paragraph/Link; P1.5
Navigation/Outline/Styles manage; P1.6 native picker (R3 memo, not approved); P1.7 rich clipboard
(R3 memo, not approved); P1.8 print; P1.9 visual detail round 2 at fixed reference; P1.10
a11y/reduced motion; P2.1–P2.8 shell/dialogs/status/platform/perf/handoff polish (details table in
UI-PLAN §8.3). P0/P1/P2 are **not complete**; P0 Go/P5 completion not claimed.

## 11. UI-first new Office look slice (2026-12-21)

- **Risk class R2** (new MIT SVG icon assets + check script; UI code/preferences; no new dependency, no pin/workflow change). Implements five Office themes + page-color option + ribbon display modes + Fluent UI System Icons (pinned commit `acc9fdaa…`, MIT `LICENSE-MIT`/copyright, manifest hashes, `scripts/check-icons.py` in `ui-check`), and new-look title/QAT/search/tab/ribbon/Backstage/Options chrome. Scope exclusions stay: cloud/Share/account/Copilot/Mail Merge/Macros/Add-ins disabled/omitted truthfully; backend worker prototype paused; P0 legal/TDF deferred. Evidence: UI tests (75), `scripts/ui-check.sh` including check-icons; nine exact 1920×1032 live captures committed, full theme recapture and matched Word 1:1 claim remain follow-up (see DESIGN-POLISH §8.1/§9, UI-PLAN §9).
