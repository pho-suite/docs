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
(clean-room). P0 spike results, the P1 Rust scaffold and P2 slices 1–3c (protocol, supervisor, C++
profile/allowlist, LOK open/tile/input/save, Rust engine safe open/save/recovery/restart, and the
Office-style UI multi-window + tile canvas + text clipboard vertical slice) exist. P2 slice 3c
adds OS text Copy/Cut/Paste, recovery-draft restore/discard, automatic core restart with the
2-crash breaker and UTF-8 TXT save/export. P3 slice a wires the Home editing ribbon (bundled
font families, Grow/Shrink size, B/I/U/Strikeout, text colour/highlight, Left/Center/Justify,
bullet/numbering add, Normal/Title/Subtitle/Heading 1/Heading 2 via StyleApply, Single/1.5 spacing, highlight clear via -1), two-way state callbacks, Alt key
tips, right-click clipboard menu, real zoom reset/in/out and LOK word/page callbacks when emitted.
Still a prototype: LOK RightPara/SpacePara2/RemoveBullets/SpacePara115/DefaultNumbering/absolute
FontHeight crashed or were ignored in smoke so are not exposed; Shift+arrow/Home/End selection,
text fallback AccessKit, restore/second-window smoke and handoff channel are P3b; P3 slice b now
adds Key modifier flags (Shift/Ctrl/Alt mapped to VCL bits; Shift+arrows/Home/End, Ctrl+Home/End,
word movement), an AccessKit Text mode fallback (read-only line labels + Up/Down/Page/Home/End/
Escape; bounded SelectAll read ≤256 KiB), Window menu per document and multi-path CLI startup.
P3 slice c adds Find/Replace via allowlisted `.uno:ExecuteSearch` SearchItem schemas (Ctrl+F/H,
next/prev, Replace current, Replace all, Vietnamese/ASCII search; query/replacement ≤512 bytes,
no quotes/backslashes/controls; LOK gives found/no-match not match counts) and a Unix-only local
handoff channel (`<state>/pho-docs/handoff.sock`, 0700 dir, 0600 socket, owner/mode checks,
bounded 16 KiB frames, no symlinks/traversal/inside-state/unsupported extensions, stale cleanup,
300 ms timeouts; second launch sends paths and exits). Peer SO_PEERCRED needs libc/unsafe so is
not used; same-user access relies on dir/socket permissions. Remaining debt: placement restore
(Store::in_memory, upstream R3), other ribbon tabs/navigation P4, rich HTML/RTF
clipboard (R3 backend), style/list callbacks not emitted by pinned LOK, 3-OS smoke and handoff
non-Unix support.
clipboard needs an R3 backend; full other ribbon tabs and 3-OS smoke remain deferred. P0's final SBOM/legal review is deferred with its two blockers open (TDF SBOM/component
manifest + human legal sign-off; see [`docs/P0-SPIKE.en.md`](docs/P0-SPIKE.en.md) §7.1); P0 Go is
not claimed. The documentation map is [`docs/README.md`](docs/README.md); the quality and security
process is [`docs/SECURE-SDLC.vi.md`](docs/SECURE-SDLC.vi.md)
([English](docs/SECURE-SDLC.en.md)); naming/asset record is
[`docs/feature-names.md`](docs/feature-names.md).

Layout:

- `apps/pho-docs` — eframe launcher: optional first CLI argument is an absolute/relative document
  path; root window via eframe/winit and `craft-window` frame policy `policy::apply`.
- `crates/ui-egui` — P2 slices 3b/3c prototype UI built clean-room Office-style in `crates/ui-egui`
  (not Typeset layout/components): `document.rs` owns one engine `Session` per document window
  (A4) with tile grid/BGRA→RGBA conversion, text/IME/key/mouse relay and allowlisted commands;
  `shell.rs` provides the Office-style shell — Backstage (File) as main navigation (Home/New/Open/
  Recent/Info/Save/Save As/Print/Export PDF/Options), Quick Access Toolbar, ribbon tabs
  (Home/Insert/Layout/References/Review/View) with Home wired to Bold/Italic/Underline/Cut/Copy/
  Select All/Undo/Redo/zoom and other tabs as P3/P4 frames, one eframe viewport per document
  tracked in `pho_window::WindowList`/`WindowMenu` (A7), tile canvas, status bar (status/page/
  words/zoom/language/dirty), dirty close confirmation, craft-ui `Alert`/`Dialog` notices;
  `craft-theme` tokens and `craft-i18n` en/vi; `Store::in_memory()` only (hardened placement
  `Store` is upstream craft-libs R3 prerequisite; never call `Store::at` until then). Slice 3c
  wires Copy/Cut through engine selection + craft-ui OS clipboard offer, Paste through
  RequestPaste/plain-text Event::Paste with 1 MiB cap/NUL rejection, recovery Restore/Discard/Keep
  dialog, automatic core restart (2-consecutive-crash breaker) and TXT UTF-8 export/save. No
  Microsoft assets/fonts/trademarks and no copied Typeset components. Known limitations: capped
  tile grid (12 tiles; word/page counts show — until LOK state callbacks), synchronous engine calls, rich
  HTML/RTF clipboard is not read/accepted (plain text only; `.uno:Paste` remains disallowed, so no
  HTML/RTF enters the document; a sanitized rich path needs an R3 clipboard backend and negative
  tests), selection copy refuses ≥ 256 KiB selections rather than truncating; page/words show —
  until LOK state callbacks; P3 slice a Home ribbon/toggles/key tips/context menu/zoom real
  controls, while RightPara/SpacePara2/RemoveBullets/SpacePara115/DefaultNumbering/absolute
  FontHeight are not exposed (LOK crash/no effect in smoke); Shift+arrow/Home/End selection, text fallback
  AccessKit, restore/second-window smoke and handoff are P3b; other ribbon tabs/navigation panes
  and 3-OS smoke are P3b/P5.
- `crates/protocol` — R2 length-prefixed IPC framing (`json`/`state`/`bytes`), caps and bounded
  queues, tile/msg validation; `crates/core` — R2 supervisor for the C++ bridge (argv no shell,
  env allowlist, per-session dirs/profile URL, per-instance `registrymodifications.xcu` profile
  hardening, handshake, process-group kill/timeout/restart).
- `crates/engine` — R2 document engine: no-follow open-first session copy, baseline identity+hash,
  `SourceChanged` refusal, temp-file publish, bounded recovery drafts/crash-loop breaker and
  bridge relay; called by `crates/ui-egui` (internal workspace edge only, no new external deps).
- `core/` — C++20 `pho-docs-core` LibreOfficeKit bridge (`core/src/main.cpp`): opens only session
  files, forwards bounded tiles/state/callbacks, input and `postWindowExtTextInputEvent`,
  validates the `.uno:*` allowlist + arg schema, and saves/exports under the session dir; built
  against cached LOK headers via `PHO_DOCS_LOK_HEADERS`/`PHO_DOCS_LO_PROGRAM` and CMake
  `-DLOK_HEADERS=...`.
- `scripts/` — `ui-check.sh` (raw-colour guard, i18n catalog checks, fmt, clippy, tests),
  `cpp-check.sh` (C++ ASan/UBSan build, clang-format, clang-tidy, LOK open/tile/input/save/PDF
  smoke with negative cases), `security-check.sh` (`ui-check.sh` + `cpp-check.sh` + MSRV check +
  `cargo deny check`), `check-i18n.py`, `check-msrv.py`, `check-bridge-handshake.py`.
- `spike/p0-lok/` and `sample/p0/` — P0 LOK probes, glyph fixtures and original sample documents.
- `docs/` — product, architecture, security, libraries, build plan, Secure SDLC, P0 spike, SBOM
  request and feature names.

Decisions A1–A7 (approved 2026-12-17/18; A6 revised 2026-12-20: PHO Docs uses only audited bundled fonts under OFL 1.1/Apache-2.0, never Microsoft proprietary or GPL/LGPL/AGPL fonts; LibreOffice runs application-font-only via `SAL_NON_APPLICATION_FONT_USE=1` + `FONTCONFIG_FILE=<install>/share/fonts/pho-fonts.conf`, no system-font use or reject, and opting into system fonts is a separate decision; A7 uses `craft-window` (frame policy, window bookkeeping/menu, placement restore) alongside eframe/winit viewports for one window per document) are in [`docs/ARCHITECTURE.vi.md`](docs/ARCHITECTURE.vi.md)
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
