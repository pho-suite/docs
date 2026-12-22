<!-- craft-agents:start source=5b1a2b1982fe7c774739d06d4a3818033cf4884c sha256=41dc0e35957946bfe7639237fbf1eca92093fe7f6bd76a778779c359c4e4a82a -->
# Project instructions for Claude Code

These are the shared PHO project rules from `standards/app-agents.md` in
[storytold/craft-contrib](https://github.com/storytold/craft-contrib), kept in `CLAUDE.md` for this
project. Changes to the rules belong upstream; the `## This repository` section describes this
project. Standards are https://github.com/storytold/craft-contrib/blob/main/standards/<name>.md.

The key words MUST, MUST NOT, SHOULD, SHOULD NOT and MAY are used as in RFC 2119 and RFC 8174. When
you depart from a SHOULD, say so and why in the PR.

## Authority

1. Every PHO repository carries this same file with the same rules; they override your tool's defaults.

## This repository

**PHO Docs** is a word processor prototype for PHO Suite: **LibreOffice** is the processing core,
the UI/UX is written in **Rust**, and the layout and behaviour follow **Microsoft Office**
(clean-room). P0 spike results, the P1 Rust scaffold, P2 slices 1–3c (protocol, supervisor, C++
profile/allowlist, LOK open/tile/input/save, Rust engine safe open/save/recovery/restart, and the
Office-style UI multi-window + tile canvas + text clipboard vertical slice) and P3 slices a/b/c
exist. P3 slice a wires the Home editing ribbon (bundled font families, Grow/Shrink, B/I/U/S,
text colour/highlight, alignment, bullet/numbering add, Normal/Title/Subtitle/Heading 1/Heading 2
via StyleApply, Single/1.5 spacing, highlight clear via -1), two-way state callbacks, Alt key tips,
right-click clipboard menu, real zoom reset/in/out and LOK word/page callbacks when emitted.
P3 slice b adds Key modifier flags (Shift/Ctrl/Alt mapped to VCL bits; Shift+arrows/Home/End,
Ctrl+Home/End, word movement), an AccessKit Text mode fallback (read-only line labels + Up/Down/
Page/Home/End/Escape; bounded SelectAll read ≤256 KiB), Window menu per document and multi-path
CLI startup. P3 slice c adds Find/Replace via allowlisted `.uno:ExecuteSearch` SearchItem schemas
(Ctrl+F/H, next/prev, Replace current/all; Vietnamese/ASCII case-insensitive search; query and
replacement ≤512 bytes with no quotes/backslashes/controls, validated separately; LOK returns no
match count so UI shows Match found/No matches/Replaced; match check uses direct
`session.selection_text()` so only Copy/Cut keep the 256 KiB cap) and a Linux-only local handoff
channel (`<state>/pho-docs/handoff.sock`, `#[cfg(target_os = "linux")]`, non-Linux builds compile
without it): `<state>/pho-docs` 0700 dir, socket 0600, owner+mode checks, fail-closed
`/proc/self` uid, `handoff.lock` std advisory file lock serializing bind/stale cleanup, nonblocking incremental accept/read poll with 16 KiB frames, 8 pending
connections and 300 ms deadline, stale cleanup, absolute UTF-8 regular paths with no symlink
ancestor/inside-state paths/unsupported extensions, second launch sends paths and exits.
`SO_PEERCRED` needs libc/unsafe so is not used; same-user access relies on dir/socket permissions.
P4 slice a adds the clean-room UI plan (`docs/UI-PLAN.*`), a tab→group→command registry with
truthful disabled placeholders/tooltips and contextual selection hook, New blank local document
(private RTF seed in `<state>/pho-docs-new/`, untitled until Save As, seed cleaned), Navigation
Pane bounded text outline (≤256 KiB, refresh-only, no fake heading jump), Styles Pane, Insert Page
Break (`.uno:InsertPagebreak` no-arg allowlist) and PDF print preview in the per-user state area
(OS printer dialog deferred). P4 slice b1 adds strict Insert Table (dialog rows×columns 1..20)
and Insert Picture (engine `import_image` validates regular/no-symlink/no-FIFO/≤10 MiB image and
copies to session; bridge validates canonical session path), Layout Orientation
(Portrait/Landscape via strict `.uno:Orientation` `isLandscape` preserving paper size, re-applied
with tracked size) and Size (A4/A5/Letter/Legal via `AttributePageSize` PaperFormat), Home gaps (RightPara, increment/decrement/hanging indent,
paragraph spacing increase/decrease, 1.15/Double line spacing, SubScript/SuperScript,
ResetAttributes clear formatting, ControlCodes formatting marks), Ruler from real LOK
DOCUMENT_SIZE_CHANGED geometry (margin bands only from nonzero RULER_UPDATE; no fake handles),
a C++ callback event mutex fixing an ASan callback/save race (bridge shutdown destroys doc/office, sends flushed bye then `std::_Exit`); RightPara/SpacePara2/SubScript/
SuperScript/SpacePara115 now work reliably. P4 slice b2 local adds command search/Tell Me
(Alt+Q/QAT button; registry/localized labels, shortcuts, disabled reasons; separated from Ctrl+F),
QAT add/remove/reset persisted under private `<state>/pho-docs/ui/` state (on Unix 0700 dir/0600 atomic files; other platforms use state-directory ACLs with Windows
ACL hardening deferred; 16 KiB cap, symlink/oversize rejection + post-open dev/inode check,
bounded lists/QAT 12, actionable-only QAT, empty sentinel, absolute no-`./..` control-free paths),
ribbon collapse/expand + narrow-window horizontal overflow, status zoom slider 50–300% and
Page Width/Fit Page/100% presets from real canvas size, persisted recent/pinned lists (max 20)
and language/ruler-default preferences, local sample gallery/preview from bundled `sample/p0`
regular files only, Inspect Document summary, truthful disabled Properties/Version History, and
Options first local set (General/Display/Save/Language/Keyboard+QAT) and P4 slice c1 local adds the
cached-LO 26.8.3.1 capability probe evidence (UI-PLAN §P4c1: only TrackChanges RecordChanges=true
enables recording without non-interactive disable; no effect for TOC/footnote/endnote/header-footer/
page-number/bookmark/xref/symbol/equation/spell/comments/compare/restrict/GoToPage/Cover/Blank/
FormatPainter/Styles; no proofing/selection-count callback), local Version History snapshots under
`<state>/pho-docs/versions/doc-<hash>/` (Unix 0700/0600, O_EXCL immutable files, 64 MiB/file,
newest 10/doc and 50 total ordered by mtime pruning app-owned oldest only with just-created kept,
mixed-case/non-UTF-8/long names, stable FNV key over OS path bytes, zero-byte allowed/large skipped
non-error with cleanup warning, symlink/control/traversal + post-open dev/inode checks; restore
checks canonical parent and writes unique sibling create_new copy with <=255-byte truncated name,
never overwrites original after SourceChanged; dirty explicit snapshot disabled), local recovery
AutoSave indicator/toggle propagated to session engine and gating SourceChanged drafts (no cloud
AutoSave claim),
Options Proofing (truthful disabled/no network)/Customize Ribbon (hide non-Home tabs, persisted)/
Trust Center (local security info), Advanced/Add-ins disabled with reasons, and Read Mode/Focus
views (read-only canvas/chrome or hidden chrome editable; Outline/Draft were later implemented in P4c3 as bounded read-only views; Web/Split remain disabled P5/P6 blockers).
P4 slice c2 local adds the vertical ruler from page-height geometry, selection mini toolbar
(Bold/Italic/Underline/Copy/Cut when LOK emits nonempty TEXT_SELECTION + caret; Copy only in Read
Mode), plain-text Paste options (rich HTML/RTF still R3-blocked), Word Count dialog from real
local stats, and a basic Font/Paragraph dialog with verified controls and disabled blockers for
FontHeight/first-right indent/separate spacing/At least; Page Gaps and Go To Page stay disabled
with blockers (no total page count/per-page geometry; GoToPage probe no effect); final P4c2 parity checklist recorded in UI-PLAN. P4 slice c3 closes UI parity with truthful
bounded read-only Outline View and Draft View (existing SelectAll+State ≤256 KiB extraction,
explicit Refresh/Exit, no fake heading/click navigation or draft layout; mutually exclusive with
Read/Focus; ribbon edit chrome hidden), while Web Layout/Side-by-Side/Split stay disabled with
truthful blockers (split views P5/P6). Final parity matrix in UI-PLAN is the P4c3 closure snapshot;
docs-only R3 decision memos `docs/R3-NATIVE-PICKER.*` and `docs/R3-RICH-CLIPBOARD.*` record
native-picker and sanitized rich-clipboard proposals without adding any dependency; P4 gate is
proposed accepted with documented blockers/debt and probe evidence (human decides P5). P5 slice a bundles
the five audited OFL fonts unmodified under `packaging/fonts/` with license/copyright/reserved
notice files, `SOURCE.txt`, pinned `SHA256SUMS` and `scripts/check-fonts.py` (run by
`scripts/ui-check.sh`); launcher/core resolve install-relative program/fontconfig with a debug-only
`minimal-root-curated` cache fallback and fail closed on missing/symlink config, passing
`SAL_NON_APPLICATION_FONT_USE=1` + explicit `FONTCONFIG_FILE`; `docs/PERF.en/vi.md` records the
measured cached-LO/UI-headless baseline, proposed budgets and accessibility audit (Escape exits
Read/Focus/Outline/Draft). P5b Linux is implemented: `core/src/sandbox.hpp` applies a fail-closed
Landlock filesystem allowlist, seccomp BPF network-deny filter and `PR_SET_NO_NEW_PRIVS` before
`lok_init_2`; `crates/core` defaults to a 2 GiB Linux RSS monitor (`VmRSS`, 50 ms; cgroup
`memory.max` not assumed), 1 GiB `RLIMIT_FSIZE` via `PHO_DOCS_MAX_FILE_BYTES` and a 2 GiB
session/profile-quota monitor (kill only the core process group; scan errors fail closed; overrun
cleans non-source private files while preserving source copies; zero limits fail closed);
timeout/group cleanup and quota cleanup before restart are preserved, and the recovery dialog now
blocks canvas input (`canvas_input_blocked`).
macOS/Windows sandbox is not implemented/tested here (blocker, no fake). P5d clean-room visual
polish was merged (`be2cd6d`) and has since been extended by the UI-first new Office look slice:
semantic Office theme palettes and 4/8 typography/spacing in `crates/ui-egui/src/theme.rs`, and
`crates/ui-egui/src/icons.rs` now maps every command/Backstage/status action to pinned generic
MIT Fluent UI System Icons SVG assets (with license/manifest/check-icons gate; replacing the
original P5d code-drawn glyphs), compact icon ribbon groups/dividers/bottom labels,
QAT/titlebar, paper card shadow on gray workspace, card Start/Backstage/Options, icon panes/
views/dialogs/status, persisted Office theme (Use system setting/White/Dark Gray/Black/Colorful),
page-color and ribbon-display preferences in the existing private state file, WCAG AA/AAA contrast
tests across the Office themes; document-independent reusable Office chrome lives in
`crates/ui-egui/src/office.rs` (titlebar/ribbon/Backstage/Options modal/Navigation pane/status
components for later Sheets/Presentations), with modal Options, docked 270 px Navigation-pane Find,
separate Replace/Font/Paragraph dialogs; the shell now defaults to an integrated single app
titlebar (`TitleBarPref::Integrated`) with drag/double-click/edge-resize zones while keeping
macOS Inset/tiling-native policy; `scripts/capture-live-window.py` (XComposite) plus
`PHO_DOCS_WINDOW_SIZE`/`PHO_DOCS_CAPTURE_STATE` produce exact 1920×1032 live captures in
`docs/images/visual-polish/live/` (white/black editor/start plus Options/Find/Replace/Font/
Paragraph); the P5d light/dark screenshots remain under `docs/images/visual-polish/` with spec in
`docs/DESIGN-POLISH.en/vi.md` §8/§9; no Microsoft asset/icon/
font/screenshot copied and no new dependency; merged as PR #31 (`be2cd6d`). The independent
review (2026-12-21) corrections are integrated: handoff screenshots were from `5c38f69` (stale vs
`be2cd6d` recapture), workspace tests 103 (61 UI), Recent/Pinned exist, basic 4-format smoke is
proven but complex DOCX fidelity/pagination is unproven, and 89 research items are a taxonomy not
89 matched Word screenshots. The owner target is now clean-room 1:1 Word parity (layout/interaction/
detail/flow, light+dark, fixed reference environment; no Microsoft assets/code, product always
PHO Docs); cloud/account/OneDrive/Copilot/Mail Merge/Macros/Add-ins stay out of scope by default.
Plan/acceptance: docs/UI-PLAN.en/vi.md §8; fixed reference protocol + 45-state mapping:
docs/DESIGN-POLISH.en/vi.md §7; backend decision memo: docs/BACKEND-DECISION.en/vi.md (owner
decided Option A on 2026-12-21: bounded 2–3 working-day Linux-first LOK/UNO spike in separate
`spike/uno-backend` branch, no production pin/dependency/workflow change; B fallback, C not
selected; cloud/account/OneDrive/SharePoint/Copilot/Mail Merge/Macros/VBA/Add-ins definitively out
of v1; native picker/rich clipboard/CI remain separate unapproved R3). P0.1 fidelity baseline is implemented: fixtures/doc-fidelity/ has
12 original files in 5 groups (basic-text DOCX/ODT/RTF/TXT, styles/lists/tables/sections-layout
DOCX/ODT) + manifest + 16 golden PNGs, and scripts/fidelity-check.py runs manifest/negative checks,
open→tile→PDF render→edit→undo/redo→save→reopen with structural/XML/text/PDF page-size/golden pixel
checks; 12/12 pass, negative PASS, 0.0 pixel diff; unsupported constructs listed in the manifest.
CI workflow wiring for the harness is R3 deferred; no pin/dependency/workflow change. P5c
(3-OS packaging/licence bundles/workflows, manual a11y/contrast, release perf) remains planned.
Remaining debt/blockers: 1:1 Word parity not yet achieved (complex DOCX fidelity/pagination, no
fixed Word baseline capture, titlebar/overflow/command palette/dialog breadth); backend Option A spike for
References/Review/contextual/Styles manage/margins/print is pending (owner decision recorded in
BACKEND-DECISION; branch `spike/uno-backend` separate, not merged); placement restore
(`Store::in_memory`, upstream R3), blocked LOK dialog-only page Margins, Link/Hyperlink and
document metadata Properties, absolute FontHeight, first-line/right indent, separate paragraph
before/after spacing and At least line spacing, Design/References/Review/View depth, P4c
Version History snapshots/Styles manage/richer Print preview/Cover/Blank/Format Painter/native
pickers/Font-Paragraph-Styles dialogs/page gaps-multi-page views, richer panes/views, rich
HTML/RTF clipboard (R3 backend), style/list callbacks not emitted by pinned LOK, selection
count/proofing status not emitted, list removal, non-Linux handoff, and 3-OS smoke. P0's final SBOM/legal review is deferred with its two
blockers open (TDF SBOM/component manifest + human legal sign-off; see
[`docs/P0-SPIKE.en.md`](docs/P0-SPIKE.en.md) §7.1); P0 Go is not claimed. The documentation map is
[`docs/README.md`](docs/README.md); the quality and security process is
[`docs/SECURE-SDLC.vi.md`](docs/SECURE-SDLC.vi.md) ([English](docs/SECURE-SDLC.en.md));
naming/asset record is [`docs/feature-names.md`](docs/feature-names.md).

Layout:

- `fixtures/doc-fidelity/` — P0.1 original DOCX/ODT/RTF/TXT fidelity fixtures + manifest.json +
  README + 16 golden page PNGs (generated with cached LibreOffice 26.8.3.1; no Microsoft assets).
- `scripts/fidelity-check.py` — P0.1 cached-LOK fidelity harness (negative manifest/path/symlink/
  hash/malformed tests, open/edit/undo/redo/save/reopen, XML/text/PDF/page/pixel checks, local
  artifacts under `target/fidelity/`); `scripts/capture-word-reference.ps1` (reference Windows box
  only) and `scripts/compare-word-screenshots.py` (matched screenshot measurement; Pillow).
- `apps/pho-docs` — eframe launcher: CLI accepts multiple document paths (handed to the running
  UI via the Linux handoff channel or opened together); root window via eframe/winit and
  `craft-window` frame policy `policy::apply`.
- `crates/ui-egui` — P2 slices 3b/3c prototype UI built clean-room Office-style in `crates/ui-egui`
  (P5d/UI-first visual polish: `theme.rs` 5 Office theme palettes/contrast/page recolor,
  `icons.rs` maps every `UiIcon` to pinned MIT Fluent SVG assets in `crates/ui-egui/icons/fluent/`
  registered through craft-ui AppIcons, compact ribbon/QAT/status, page card/shadow,
  Start/Backstage/Options cards, persisted theme/page-color/ribbon-display preferences; screenshots
  in `docs/images/visual-polish/`)
  (not Typeset layout/components): `document.rs` owns one engine `Session` per document window
  (A4) with tile grid/BGRA→RGBA conversion, text/IME/key/mouse relay and allowlisted commands;
  `shell.rs` provides the Office-style shell — Backstage (File) as main navigation (Home/New/Open/
  Recent/Info/Save/Save As/Print/Export PDF/Options), command registry in `commands.rs` for
  QAT/ribbon/Backstage metadata, search, shortcuts, availability/reasons and contextual hook,
  QAT customization/search, ribbon collapse/overflow, persisted recent/pinned and local sample
  gallery, Options first local set, ribbon tabs (Home/Insert/Layout/References/Review/View; Home
  formatting plus Insert Page Break/Table/Picture, Layout Orientation/Size, Home gaps, View
  panes/zoom/Ruler, blocked/planned commands disabled with reasons), Navigation Pane bounded
  outline, Styles Pane, `state.rs` private local UI persistence (Unix 0700 dir/0600 files, caps,
  symlink rejection, post-open dev/inode check, validated absolute paths; Windows ACL hardening
  deferred), `versions.rs` bounded local snapshots/restore-copy, Read/Focus views,
  Insert Table/Picture dialogs, Find bar (Ctrl+F/H, focus-aware canvas gating, Escape
  closes/consumes), command search palette (Alt+Q), zoom slider/presets, AccessKit Text mode fallback,
  one eframe viewport per document tracked in `pho_window::WindowList`/`WindowMenu` (A7), tile
  canvas, status bar (status/page/words/characters/zoom slider+presets/language/dirty), dirty close confirmation, craft-ui
  `Alert`/`Dialog` notices; `craft-theme` tokens and `craft-i18n` en/vi; `Store::in_memory()`
  only (hardened placement `Store` is upstream craft-libs R3 prerequisite; never call `Store::at`
  until then). Copy/Cut use engine selection + craft-ui OS clipboard offer, Paste uses
  RequestPaste/plain-text Event::Paste with 1 MiB cap/NUL rejection, recovery draft
  Restore/Discard/Keep dialog, automatic core restart (2-consecutive-crash breaker) and TXT UTF-8
  export/save, New blank document (untitled seed + Save As), print preview PDF and Page Break
  exist. No Microsoft assets/fonts/trademarks and no copied Typeset components; the internal Word
  for Windows research pack is behavioural-only and its screenshots/assets are never copied. Known
  limitations: capped tile grid (12 tiles), synchronous engine calls, rich HTML/RTF clipboard is
  not read/accepted (plain text only; `.uno:Paste` remains disallowed, so no HTML/RTF enters the
  document; a sanitized rich path needs an R3 clipboard backend and negative tests); selection copy
  refuses ≥256 KiB selections rather than truncating; RemoveBullets/DefaultNumbering and
  absolute FontHeight are not exposed (LOK crash/no effect); page Margins, Link/Hyperlink and
  document metadata Properties are blocked (pinned LOK interactive-dialog only/no metadata API),
  first-line/right indent and separate before/after paragraph spacing/At least line spacing remain
  disabled blockers; Core wheel callback race fixed with mutex; P4c deferred items include local
  Version History snapshots, richer Print preview, Styles manage, Cover/Blank Page, Format Painter,
  native pickers, full Font/Paragraph/Styles dialogs, selection count/proofing, Design/References/
  Review depth, OS printer dialog, richer panes/views and non-Linux handoff (see `docs/UI-PLAN.en.md`).
- `crates/protocol` — R2 length-prefixed IPC framing (`json`/`state`/`bytes`), caps and bounded
  queues, tile/msg validation; `crates/core` — R2 supervisor for the C++ bridge (argv no shell,
  env allowlist, per-session dirs/profile URL, per-instance `registrymodifications.xcu` profile
  hardening, handshake, process-group kill/timeout/restart, Linux RSS/session-quota monitors and
  forwarded `PHO_DOCS_MAX_FILE_BYTES`/`PHO_DOCS_SANDBOX=required` with zero-limit fail-closed).
- `crates/engine` — R2 document engine: no-follow open-first session copy, baseline identity+hash,
  `SourceChanged` refusal, temp-file publish, bounded recovery drafts/crash-loop breaker, bridge
  relay, bounded `import_image`, private New blank seed helper (`<state>/pho-docs-new/`) and the
  Linux-only handoff socket server/client (`handoff.rs`); called by `crates/ui-egui` (internal
  workspace edge only, no new external deps).
- `core/` — C++20 `pho-docs-core` LibreOfficeKit bridge (`core/src/main.cpp`) and Linux sandbox
  (`core/src/sandbox.hpp`: Landlock filesystem allowlist + seccomp network deny +
  `PR_SET_NO_NEW_PRIVS` + `RLIMIT_FSIZE` before `lok_init_2`, fail closed): opens only session
  files, forwards bounded tiles/state/callbacks, input and `postWindowExtTextInputEvent`,
  validates the `.uno:*` allowlist + arg schema (InsertTable, InsertGraphic, AttributePageSize,
  no-arg formatting/indent commands), protects callback buffering with a mutex, and
  saves/exports under the session dir; `core/tests/sandbox_test.cpp` is the C++ negative/positive
  sandbox and `RLIMIT_FSIZE` test; built
  against cached LOK headers via `PHO_DOCS_LOK_HEADERS`/`PHO_DOCS_LO_PROGRAM` and CMake
  `-DLOK_HEADERS=...`.
- `scripts/` — `ui-check.sh` (raw-colour guard, i18n catalog checks, fonts/icons manifest gates
  incl. `check-icons.py` + self-test, fmt, clippy, tests),
  `cpp-check.sh` (C++ ASan/UBSan build, clang-format, clang-tidy, sandbox negative/positive test,
  LOK open/tile/input/save/PDF smoke with negative cases and sandbox env), `security-check.sh`
  (`ui-check.sh` + `cpp-check.sh` + MSRV check + `cargo deny check`), `check-i18n.py`,
  `check-msrv.py`, `check-bridge-handshake.py`.
- `spike/p0-lok/` and `sample/p0/` — P0 LOK probes, glyph fixtures and original sample documents.
- `docs/` — product, UI plan (incl. §8 1:1 parity program/acceptance), visual polish spec/fixed
  reference protocol/screenshots (`docs/DESIGN-POLISH.*`, `docs/images/visual-polish/`), backend
  decision memo (`docs/BACKEND-DECISION.*`), architecture, security, libraries, build plan, Secure
  SDLC, P0 spike, SBOM request and feature names.

Decisions A1–A8 (approved 2026-12-17/18/20; A6 revised 2026-12-20: PHO Docs uses only audited bundled fonts under OFL 1.1/Apache-2.0, never Microsoft proprietary or GPL/LGPL/AGPL fonts; LibreOffice runs application-font-only via `SAL_NON_APPLICATION_FONT_USE=1` + `FONTCONFIG_FILE=<install>/share/fonts/pho-fonts.conf`, no system-font use or reject, and opting into system fonts is a separate decision; A7 uses `craft-window` (frame policy, window bookkeeping/menu, placement restore) alongside eframe/winit viewports for one window per document) are in [`docs/ARCHITECTURE.vi.md`](docs/ARCHITECTURE.vi.md)
([English](docs/ARCHITECTURE.en.md)) §7: LibreOfficeKit through a C++ bridge process, bundled pinned
LibreOffice, Office-style native windows, Rust workspace without `unsafe`, `MIT OR Apache-2.0`.

Conventions:

- Topic docs come in Vietnamese and English pairs (`.vi.md` / `.en.md`), record the "Updated"
  date, describe what exists today and mark planned work as planned. Put both language links at
  the top. Exceptions: `SECURITY.md` is English only; `docs/feature-names.md` is the naming record;
  root `README.md` and `docs/README.md` are English-only index files (both carry an "Updated" date).
- Every change states its risk class (R0–R3) and follows `docs/SECURE-SDLC.vi.md`.
- Triage review findings before fixing them. Fix only a finding that is inside the PR's stated
  scope and either contradicts an approved decision or existing code/docs, is factually wrong, or
  is a broken link/date/count. A finding that asks for implementation or API detail of code not
  yet written MUST be deferred (open question / P1–P2 note); prefer deleting the vague claim or
  marking it planned over adding more spec. Re-review after real fixes, but stop once the
  remaining findings are all out of scope or deferred; if findings still do not shrink after two
  review rounds, stop and ask the user (split or narrow the PR) instead of continuing the loop.
- Agents are untrusted contributors: never merge, tag or publish, move a pinned revision, or weaken
  trust, sandbox or size limits without human approval.
- License: PHO Docs code is `MIT OR Apache-2.0` (`LICENSE-MIT`, `LICENSE-APACHE`, `NOTICE`). Do
  not link GPL/LGPL/AGPL into project code; the bundled LibreOffice runtime follows the P0 licence
  audit (exclude GPL components, LGPL dynamic link + notice + source, MPL/CPL/CC-BY-SA/BSD/ICU/Apache/OpenLDAP notices per P0-SPIKE §7). Bundled fonts follow A6 (revised 2026-12-20): only audited OFL 1.1/Apache-2.0 bundled fonts, with licence texts, copyright notices, reserved names and pinned release + checksum; LibreOffice runs application-font-only with `SAL_NON_APPLICATION_FONT_USE=1` + `FONTCONFIG_FILE=<install>/share/fonts/pho-fonts.conf` (no system fonts used or rejected; opting into system fonts later is a separate decision); never Microsoft proprietary or GPL/LGPL/AGPL fonts.

Code rules and checks for the scaffold:

- `#![forbid(unsafe_code)]` at every crate root and `unsafe_code = "forbid"` in workspace lints;
  clippy `unwrap_used`/`expect_used` are denied (`clippy.toml` allows them in tests only).
- Run `./scripts/security-check.sh` for every code change; paste real output in the PR/evidence.
  The gate runs `scripts/ui-check.sh`, `scripts/cpp-check.sh` (needs `clang-format`, `clang-tidy`,
  LOK headers and a cached LibreOffice program dir), `scripts/check-msrv.py` (declared MSRV 1.98)
  and `cargo deny check` (licences, advisories, bans, sources). CI workflow updates are R3
  (separate); locally set `PHO_DOCS_LOK_HEADERS`/`PHO_DOCS_LO_PROGRAM` if the cache defaults are
  not present.
- Raw `Color32::from_*` colours are allowed only in `crates/ui-egui/src/theme.rs`; screens use
  `theme::tokens`. User-facing strings go through `i18n::t`/`i18n::tf` with a Vietnamese row in
  `crates/ui-egui/i18n/vi/pho-docs.tsv`; missing rows fall back to English.
- Assets and dependency provenance are recorded in `ATTRIBUTION.md`, `NOTICE`, `docs/LIBRARIES.*`
  and `Cargo.lock`; never add a dependency or change a pin in an ordinary code PR (R3, human only).
- The slice 3b/3c Office-style UI calls only `pho-docs-engine` (`Session::forward`; it builds
  `pho-docs-protocol` request values directly as an internal workspace edge, never talks to the
  bridge directly, and sends no raw OS clipboard into `.uno:Paste`). The P2 supervisor (slices 1–2) passes `SAL_NON_APPLICATION_FONT_USE=1` and
  `FONTCONFIG_FILE=<install>/share/fonts/pho-fonts.conf` (A6), pins `HOME`/`TMP*`/`XDG_*` to the
  session dir, passes the explicit `-env:UserInstallation=file://…` profile URL, writes the
  hardened profile config and keeps placement in memory until the hardened `Store` rev lands;
  follow the file/process invariants in `docs/SECURITY.*`. The C++ bridge validates the `.uno:*`
  allowlist and arg schema before any command reaches LOK and writes only under the session dir.
