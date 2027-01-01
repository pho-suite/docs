# Threat model and security invariants

**Tiếng Việt:** [SECURITY.vi.md](SECURITY.vi.md)

**Updated:** 2026-12-21. **Status:** model with P3 slices a/b/c, P4 slice b1, P4 slice b2 local, P4 slice c1 local, P4 slice c2 local, P4 slice c3 closure and P5 slices a/b (Linux) and P5d visual polish prototype; P1 UI scaffold, P2 slices 1–3c, P3 slice a (Home ribbon/strict schemas/state sync/key tips/context menu/word+zoom), P3 slice b (keyboard modifiers, AccessKit Text mode, Window menu/multi-path), P3 slice c (Find/Replace, Linux-only handoff), P4b1 (Insert Table/Picture, Layout Orientation/Size, Home gaps, Ruler geometry, callback mutex) P4b2 local (private UI state, command search, persisted QAT/recent/pinned/language/ruler, local sample gallery/preview, Options first set), P4c1 local (capability probe evidence, Version History snapshots, AutoSave toggle/status, Proofing/Customize Ribbon/Trust Center Options, Read/Focus views) and P4c2 local (vertical ruler, selection mini toolbar, plain-text Paste options, Word Count dialog, Font/Paragraph dialog) plus P4c3 closure (bounded read-only Outline/Draft views, Web/Side/Split disabled blockers, R3 decision memos) and P5a (bundled audited A6 fonts, fail-closed app-font-only config resolution, a11y/perf baseline) exist. PHO Docs' threat model,
the invariants that must hold and the abuse-case groups to test. The working process is in
[SECURE-SDLC.en.md](SECURE-SDLC.en.md); report bugs per [`SECURITY.md`](../SECURITY.md);
architecture is in [ARCHITECTURE.en.md](ARCHITECTURE.en.md).

## 1. Assumptions

- The user runs the app on their own machine; local-first data, no account, no server.
- Documents opened from disk (ODT/DOCX/RTF/TXT), embedded objects/images, external links/`file://`/
  DDE/OLE, file names, IPC messages from the core process, `recent.json`/`settings.json`/
  `window.json` and recovery drafts are all **untrusted data**.
- The LibreOffice core is a large parser running in a separate process (`pho-docs-core`) that
  loads only the **session copy** of the user's document through an explicitly passed profile
  (`-env:UserInstallation=<file URL>`, a properly percent-encoded file URL built from
  `<state>/pho-docs/lo-profile/<id>/`, never derived from HOME/XDG/APPDATA); its profile config
  disables macros, Java/Python scripting, external/remote
  link auto-updates, DDE/OLE and file locking (`UseLocking=false`) — the session copy itself is
  still loaded/exported via `file://` URLs. Macros never run in PHO Docs.
- Code-writing agents (AI) are untrusted contributors: least privilege, every change through
  mechanical gates and human review.

## 2. Threat surface

| Surface | Main threats | Required controls |
|---|---|---|
| Documents and files (`pho-docs-core`, `crates/core`, `engine`) | path traversal, symlink, FIFO, reparse point, TOCTOU, overwriting outside the chosen file, data loss, embedded macros/scripts, `file://`/DDE/OLE/external links, hostile hyperlinks, archive/XML bombs | one containment helper (lexical check: absolute/no `..`/`.`; open `O_NOFOLLOW` first, no `canonicalize()` before open); open-first copy, session-only load/export, conditional publish and `SourceChanged` per [ARCHITECTURE.en.md](ARCHITECTURE.en.md) §3.1, §3.3; file locking off (`UseLocking=false`); macros/scripts off, no auto-fetch, hyperlinks `http`/`https` only after confirmation; size caps; recovery drafts per §2/§3 and [ARCHITECTURE.en.md](ARCHITECTURE.en.md) §4 |
| IPC and LOK bridge (`crates/protocol`, `pho-docs-core`) | malformed/oversized frames, integer overflow, oversized tiles, version mismatch, core crash/hang, `.uno:*` command outside the allowlist, abnormal args, pipe deadlock | version handshake, caps on size/tile count/command count + bounded queues, `.uno:*` allowlist + arg schema inside the bridge, timeout, process group + kill tree, core restart + recovery, paths restricted to user-chosen file/session/state |
| External process (`crates/core`, `pho-docs-core`) | running unintended commands, failing to kill the tree, inheriting the user's profile/env, network access, trojaned system binary, memory/disk exhaustion | own process group, separate argv (no shell), per-instance profile `<state>/pho-docs/lo-profile/<id>/` passed explicitly via `-env:UserInstallation=file://...` (never derived from HOME/XDG/APPDATA), env allowlist on spawn + `TMPDIR`/`TEMP`/`TMP`/`HOME`/`XDG_*` pinned to the session dir, Linux P5b fail-closed sandbox before `lok_init_2` (Landlock filesystem allowlist + seccomp BPF network deny + `PR_SET_NO_NEW_PRIVS`), per-file write cap (`RLIMIT_FSIZE` 1 GiB via `PHO_DOCS_MAX_FILE_BYTES` (margin over the 512 MiB document ceiling), default `SIGXFSZ`), supervisor RSS monitor (2 GiB initial via `/proc/<pid>/status` `VmRSS`, 50 ms; cgroup `memory.max` not used because unprivileged delegation is not assumed), session/profile-quota monitor (2 GiB regular files across session+profile; scan errors fail closed; kills core process group and cleans non-source private files while preserving source copies on overrun), zero limits fail closed; macOS seatbelt `deny network` and Windows Job Object + AppContainer/Restricted Token remain planned/blocked (no fake), path/integrity check for a system LibreOffice fallback, cancel/timeout kills the whole group |
| User storage (`recent.json`, `settings.json`, `window.json`, recovery) | symlink/FIFO/overwrite, file-permission leaks, size growth, crash loop from a draft or placement store | 0600/0700, atomic writes, caps (`window.json` ≤ 64 KiB; recovery ≤ 64 MiB per draft, ≤ 256 MiB total), hardened `pho_window::restore::Store` for `window.json` (R3 craft-libs rev prerequisite; opaque keys, geometry only; Unix read `O_RDONLY\|O_NOFOLLOW\|O_NONBLOCK\|O_CLOEXEC`, `fstat` `S_ISREG`, `st_uid == geteuid()`, mode 0600 wider/wrong owner → refuse and ignore, bounded read ≤ 64 KiB on handle; Windows `FILE_FLAG_OPEN_REPARSE_POINT`, refuse reparse/non-regular, DACL only current user+SYSTEM, bounded ≤ 64 KiB; write serialized ≤ 64 KiB (over cap → refuse + warn), unique same-dir temp `O_WRONLY\|O_CREAT\|O_EXCL\|O_NOFOLLOW\|O_CLOEXEC` 0600 + fsync file + rename + fsync dir, unlink on failure, startup temp cleanup, Windows current-user+SYSTEM temp DACL verified before publish and result after replace (failure → remove/report file); interim `Store::in_memory()` writes nothing; no `Store::at`), autosave off only stops new drafts, drafts removed only after successful save or explicit user discard, never evict silently (over cap → refuse new draft + warning), breaker after 2 consecutive crashes stops auto-reopen and asks the user, never read symlinks/FIFOs |
| Network/AI | sending document content out, leaking keys | no hidden network; request must be previewed + confirmed; hyperlinks `http`/`https` only after confirmation; AI outside v1; when added, keys only from env and never stored/logged |
| Single-instance handoff (`apps/pho-docs`) | another user/spoofed sender passing paths, malformed/oversized frames, traversal/symlink/FIFO paths | per-user-only channel (macOS open-file event; Unix domain socket in a user-owned 0700 directory under `<state>/pho-docs/` or `$XDG_RUNTIME_DIR`, `chmod 0600` after bind, reject pre-existing paths/sockets not owned by the user, verify peer credentials (`SO_PEERCRED`/`getpeereid`); Windows named pipe per-user DACL + `PIPE_REJECT_REMOTE_CLIENTS`), length framing + size cap, received paths must be absolute, without `..`/`.`, with an allowed document extension (ODT/DOCX/RTF/TXT), not inside `<state>/pho-docs/` (lexical check with OS separator/case normalisation, reject non-canonical Windows `\\?\`/`\\.\`/UNC/drive-relative forms), then opened directly with `O_NOFOLLOW \| O_NONBLOCK \| O_CLOEXEC` + `S_ISREG` + size cap (Windows: refuse reparse points), no `canonicalize()` before open; after open, verify from the checked handle/parent directory that the file is not under `<state>/pho-docs/` |
| UI/a11y | stuck focus, untranslated strings, core crash losing drafts | AccessKit tests, ui-check + i18n check, core in its own process, recovery |
| Supply chain | banned licences (GPL/LGPL/AGPL) in project code, drifting LibreOffice version, CVEs | A2/A3/A5: pin and bundle; P0 licence audit of LibreOffice + third-party components (exclude GPL, LGPL dynamic link + notice + source, MPL/CPL/CC-BY-SA/BSD/ICU/Apache/OpenLDAP notices per P0-SPIKE §7); dependency check in CI at scaffold; pin changes are separate R3 PRs |

## 3. Invariants

1. No `unsafe` in Rust (`unsafe_code = "forbid"`); all FFI lives in the C++ bridge `pho-docs-core`.
2. No secrets stored or logged.
3. Never delete user data by itself: every file write is atomic; the core reads only the session
   copy and exports only into the session dir, Rust writes the destination file; if the on-disk
   file changed externally, refuse overwrite; closing/overwriting needs confirmation; recovery
   drafts have a crash-loop breaker (2 consecutive crashes → ask the user) and a total cap;
   autosave off only stops new drafts; drafts are removed only after a successful save or
   explicit user discard, never silently evicted; over-cap documents get no new draft + a
   warning. Open/copy, conditional publish and `SourceChanged` procedure:
   [ARCHITECTURE.en.md](ARCHITECTURE.en.md) §3.1, §3.3.
4. Every read/write path comes from a file the user chose or the state folder
   (session/recovery/window placement);
   check lexical containment (absolute/no `..`/`.`); open with `O_NOFOLLOW` first then verify (no
   `canonicalize()` before open); never treat a symlink/FIFO/reparse point as a valid file. The
   core never opens the user's file directly and never creates `.~lock.*` in the user's folder.
5. Macros and Java/Python scripting never run; external links, `file://`, DDE/OLE and remote link
   updates are not auto-fetched; hyperlinks open `http`/`https` only after user confirmation.
6. Network only when the user asks and has seen the request; IPC only over stdio, no network port;
   the single-instance file channel is per-user only (macOS open-file event; Unix domain socket in
   a user-owned 0700 directory under `<state>/pho-docs/` or `$XDG_RUNTIME_DIR`, `chmod 0600` after
   bind, existing path/socket owner checked, peer credentials verified; Windows named pipe
   per-user DACL + `PIPE_REJECT_REMOTE_CLIENTS`), length-framed with a
   size cap; received paths must be absolute, without `..`/`.`, with an allowed document
   extension (ODT/DOCX/RTF/TXT), not inside `<state>/pho-docs/` (lexical check with OS
   separator/case normalisation, reject non-canonical Windows `\\?\`/`\\.\`/UNC/drive-relative forms),
   then opened directly with `O_NOFOLLOW | O_NONBLOCK | O_CLOEXEC` + `S_ISREG` + size cap
   (Windows: refuse reparse points), no `canonicalize()` before open; after open, verify from the
   checked handle/parent directory that the file is not under `<state>/pho-docs/`.
7. Every child process runs in its own process group, spawned with the env **allowlist** in
   [ARCHITECTURE.en.md](ARCHITECTURE.en.md) §5 (only the named variables pass; everything else is
   dropped; `HOME`/`TMPDIR`/`TEMP`/`TMP`/`XDG_*` are pinned to the session dir); cancel/timeout
   kills the whole group; Linux P5b installs fail-closed Landlock filesystem allowlist (session +
   profile writable; LO install root/fontconfig/runtime allowlisted read-only; outside denied)
   plus seccomp BPF network denial (socket family/connect/bind/listen/send/recv/io_uring →
   `EPERM`) and `PR_SET_NO_NEW_PRIVS` before `lok_init_2`; env allowlist adds
   `PHO_DOCS_MAX_FILE_BYTES` and Linux `PHO_DOCS_SANDBOX=required` (non-Linux requested sandbox
   fails closed; macOS seatbelt `deny network` and Windows Job Object + AppContainer/Restricted
   Token remain planned/blocked; no fake sandbox).
8. Every input has a cap. Binding now: recovery ≤ 64 MiB per draft and ≤ 256 MiB total (never
   evict existing drafts; over cap refuses the new draft with a warning), recent ≤ 2 MiB,
   settings ≤ 1 MiB, session/profile quota ≤ 2 GiB default, core memory ≤ 2 GiB
   initial on actual RSS (Linux P5b supervisor RSS monitor, 50 ms poll, kills core process group
   and never UI; Windows Job Object remains planned; `RLIMIT_AS` only as a generous fallback),
   per-file write cap (`RLIMIT_FSIZE` 1 GiB, default `SIGXFSZ` termination), and runtime
   session/profile-quota monitoring (2 GiB across session/profile; scan errors fail closed; kills core process group and cleans non-source private files while preserving source copies on overrun); zero
   limits fail closed. P2 slices 1–2 implement IPC frame/queue caps, tile/arg caps,
   session-directory-only files and the hardened bridge profile; cgroup `memory.max` and
   macOS/Windows caps remain planned/blocked P5c. Planned with the hardened placement store
   (P1): `window.json` ≤ 64 KiB.
9. Licence: PHO Docs code (Rust, C++, docs) is `MIT OR Apache-2.0` with no GPL/LGPL/AGPL linked;
   P0 audits LibreOffice + bundled component licences — exclude GPL components from the bundled
   runtime, handle LGPL (dynamic link + notice + source), provide the MPL/CPL/CC-BY-SA/BSD/ICU/Apache/OpenLDAP notices per P0-SPIKE §7 for
   distributed binaries and publish modified MPL files.
10. No Microsoft assets or trademarks; original icons via `craft-ui`.
11. UI behaviour changes pass the `scripts/ui-check.sh` ratchet and have i18n strings.

## 4. Abuse cases by surface (negative tests required when touched)

- **Documents/IO:** names with `..`/absolute paths; symlink/FIFO files; file replaced by a symlink
  between metadata check and read; file growing between check and read; FIFO must not hang
  (`O_NONBLOCK` + `S_ISREG`); on-disk file changed between open and save, replaced by atomic
  rename, or **swapped after the pre-save check while the temp file is written** (save must
  re-validate at the rename point and conditionally replace — never unconditional rename; see
  [ARCHITECTURE.en.md](ARCHITECTURE.en.md) §3.3); temp-file name pre-created/symlinked in the
  destination folder (exclusive 0600 create must refuse); LibreOffice attempting to create
  `.~lock.*` in the user's folder (must not happen — session copy only, `UseLocking=false`);
  macro or Java/Python script documents (must not run); `file://`/DDE/OLE/external link/remote
  link update (not auto-fetched); hyperlink click `file://`/`smb://`/unknown scheme (blocked;
  `http`/`https` must ask); documents over the size cap; case-variant duplicate names; zip/XML
  bomb filling `TMPDIR`/RAM/disk beyond the memory cap or session quota (runtime monitor kills
  the core + cleans; session/profile quota 2 GiB default, recovery caps + cleanup).
- **IPC/bridge:** missing/wrong-length/oversized frames; version mismatch; `.uno:*` command not in
  the allowlist or args failing the schema; oversized tile/too many tiles; core crash mid-load/save;
  core hang with no reply (timeout + kill); core flooding callbacks causing pipe deadlock (bounded
  queues, reader thread); core sending a path outside the user-chosen file/session dir.
- **Process/cancel:** cancel/timeout while the core runs; missing kill; core spawning children (no
  orphan processes left); profile not writable; env outside the allowlist inherited (e.g.
  `LD_PRELOAD`, `LD_AUDIT`, `GCONV_PATH`, `LOCPATH`, `UNO_PATH`, `URE_BOOTSTRAP`, `HTTP_PROXY`,
  `JAVA_HOME`, `PYTHONPATH`, `USERPROFILE`, `APPDATA`) — must be dropped, not just filtered;
  `TMPDIR`/`TEMP`/`TMP`/`HOME`/`XDG_*` not pointing into the session dir; core attempting to load
  its profile from HOME/XDG/APPDATA instead of the explicit `-env:UserInstallation` path (test
  must confirm the intended profile is used); core exceeding Linux memory (RSS > cap), per-file
  (`RLIMIT_FSIZE` / `SIGXFSZ`) or session-quota limits (monitor kills whole group; no orphan
  child); core attempting network (Linux seccomp denies socket family/connect/bind/io_uring with
  `EPERM`) or reading/writing outside the Landlock allowlist (`EACCES`); sandbox setup/missing
  required path/unsupported mode fails closed; macOS seatbelt and Windows Job Object +
  AppContainer/Restricted Token remain planned/blocked; system LibreOffice at a wrong path/bad
  checksum (refused).
- **Single-instance handoff:** another user/spoofed sender passing paths (bad DACL/socket
  `0600`); missing/oversized frames; relative/`..`/`.` paths, odd extensions, or paths inside
  `<state>/pho-docs/`; non-canonical Windows forms (`\\?\`, `\\.\`, UNC, drive-relative); symlinked parent
  directory pointing into `<state>/pho-docs/` (post-open check must refuse); symlink/FIFO/reparse
  points; size over cap; FIFO does not hang (`O_NONBLOCK` + `S_ISREG`); no `canonicalize()` before
  open; socket path pre-created/replaced by another user, socket/dir wrong mode, unverified peer
  credentials (must refuse/not hand off).
- **Stores:** `recent.json`/`settings.json`/`window.json`/recovery as symlink/FIFO/corrupt/
  oversized (`window.json` over 64 KiB on read, or serialization over cap → write refused with
  warning and old file kept; pre-existing mode wider than 0600 or wrong owner → refused on read
  and replaced as an entry by a 0600 temp on the next save, write failure during placement
  save); symlink/FIFO/reparse point swapped before `window.json` open (same-handle read, no path
  re-open), Windows DACL broader than current user+SYSTEM refused, temp DACL verified before
  publish and result after replace (failure removes/reports the file), or link swap at save time
  (rename replaces the entry, never its target); write failure mid-rename (temp unlinked, parent
  dir fsync); stale orphan temp file cleaned at startup; keys opaque (no path/document name in
  `window.json`); recovery causing a crash loop (after 2 crashes stop
  auto-reopen, ask the user); total recovery cap reached (refuse new draft + warning, never evict
  existing drafts); autosave off must not delete existing drafts; drafts removed only after
  successful save or explicit user discard; session temp quota exceeded (cleanup/refuse).
- **Clipboard:** pasting HTML/RTF with tracking pixels/large images/over cap (filter/limit before
  it enters the document).
- **UI:** missing i18n strings; control with no AccessKit name; focus trapped in a dialog; closing
  an unsaved window without asking; raw colour outside `theme.rs`; path text containing `..`/
  relative/inside state rejected by the engine; dirty close must Save/Discard/Cancel (Discard is
  explicit); SourceChanged must refuse overwrite and keep a draft; repeated core crashes trip the
  breaker after 2 and show a warning; plain-text paste only (no `.uno:Paste`, no HTML/RTF or OS
  clipboard path), tile mode/dimension/length validated, tile grid capped. Negative/state tests:
  `crates/ui-egui` `document`/`shell` tests (open window/list/menu, tile conversion 0/1/7 modes,
  malformed sizes, dirty title, SourceChanged notice + preserved draft, crash breaker warning and
  recovery warning on reopen) plus the existing protocol/engine/C++ negative tests.

## 5. Known improvements

P1 UI scaffold, P2 slices 1–3c, P3 slices a/b/c and P4 slice a (registry/truthful disabled UI, New blank seed, bounded Navigation/Styles panes, Page Break, PDF print preview) exist. P3c Find/Replace uses the allowlisted `.uno:ExecuteSearch` strict SearchString/Backward/ReplaceString/Command schema (≤512 bytes, no quotes/backslashes/controls; command 2/3 only). Handoff is Linux-only (`#[cfg(target_os = "linux")]`; other platforms compile without it) at `<state>/pho-docs/handoff.sock`: 0700 state dir, mode 0600 socket, owner+mode checked on bind/send, fail-closed UID from `/proc/self`, `handoff.lock` std advisory file lock serializing bind/stale cleanup, nonblocking incremental accept/read poll (bounded 8 pending connections, header-length cap before allocation, 16 KiB frame cap, 300ms deadline), rejects malformed/wrong protocol, symlink/non-socket/wrong-owner/wrong-mode sockets, and paths that are relative/with ./.., non-UTF-8, any symlink ancestor, non-regular/missing, unsupported extensions or inside `<state>/pho-docs`; stale socket cleanup only after owner/mode/socket checks; find query and replacement are validated separately and use direct selection reads (only Copy/Cut keep the 256 KiB cap); SO_PEERCRED needs libc/unsafe and is deferred, and non-Linux handoff is deferred. P3b Key modifiers are a 3-bit mask 0..=7 with base key_code 0..=0x0FFF; invalid values return bad_key_event; AccessKit Text mode reads text only via bounded SelectAll+State (256 KiB cap) into a read-only line view with keyboard navigation, no new file/network path. P3 slice a keeps the `.uno:*` allowlist tight: no-arg commands reject any args; booleans require exact true/false; CharFontName.FamilyName allows only [A-Za-z0-9 ._-]{1,128}; colours are decimal 0..=16777215 (CharBackColor also -1 to clear); StyleApply is an exact whitelist of ParagraphStyles/NumberingStyles pairs; commands that crashed or ignored args in pinned-LOK smoke (RightPara, SpacePara2, RemoveBullets, SpacePara115, DefaultNumbering, absolute FontHeight) are excluded. UI parses LOK state callbacks for two-way toggles and word/page counts; unknown payloads are ignored. Negative tests cover wrong types, bad font chars, color overflow, args on no-arg commands and disallowed crash-prone commands; bridge smoke compares baseline vs formatted ODT/PDF: Bold/Italic/Underline/Strikeout, STIXGeneral font-name, red/yellow colours, highlight clear via -1, center, 150% spacing, Grow, Title/Standard style, bullet/numbered list (Numbering 123). P3b adds Key modifier flags, AccessKit Text mode fallback (read-only, bounded SelectAll read ≤256 KiB, caret restore attempt via cursor callback, always-collapsed selection), Window menu and multi-path startup; handoff is P3c, placement restore remains in-memory (upstream R3), Text mode is read-only and list removal remains deferred. P4a adds only the no-arg `.uno:InsertPagebreak` allowlist command (args rejected; smoke verifies page-break XML), private untitled RTF seeds under `<state>/pho-docs-new/` (state root resolved absolute/no `./..`, existing state-root mode preserved, 0700 dir, 0600 create-new, symlink state rejected; user open/Save As/export and handoff reject both `<state>/pho-docs` and `<state>/pho-docs-new` so seeds cannot be overwritten/deleted; Save refused until Save As; seed cleaned and partial/error seeds removed), bounded Navigation Pane text read (SelectAll + ≤256 KiB State, always collapsed/caret restore; refresh-only, no heading jump), allowlisted Styles Pane, and a real PDF preview under private `<state>/pho-docs/` with an engine-chosen no-clobber path, conditional cleanup only for the verified published unchanged file; at P4a table/picture/link/layout/references/review/ruler/contextual were disabled placeholders, and OS printing is not called. P4b1 adds strict InsertTable (Columns/Rows 1..20), InsertGraphic (validated canonical session `image-N.ext` regular/no-symlink/≤10 MiB; destination validated before import and failed insert removes the copied image), AttributePageSize (PaperFormat 4/5/8/9), Orientation (`isLandscape` strict boolean preserving paper size, re-applied with tracked size), no-arg RightPara/indent/paragraph-space/line-space/sub-super/ResetAttributes/ControlCodes commands; selection State replies forward callbacks/geometry events to the UI instead of dropping them; engine `Session::import_image` validates source via user path + no-follow/nonblocking open and copies bounded image into session (partial cleanup). C++ callback event buffering is mutex-protected. Link/Hyperlink and page Margins are not allowlisted (pinned LOK only interactive dialog; probes for InsertHyperlink/HyperlinkDialog/SetHyperlink/PageDialog/PageMargin had no non-interactive effect), FontHeight/first-line/right-indent/separate spacing remain disabled blockers; no fake insertion or fake margin handles. The internal Word research pack is behavioural-only; no screenshots/assets enter the repo or product. The bridge profile config disables macros, Python
runtime, active content (OLE/DDE), OLE automation and file locking; `.uno:*` commands require the
allowlist and arg schema; files are restricted to the session directory and tile/arg/frame caps
are enforced. `crates/engine` implements no-follow open-first copy, baseline identity+hash,
`SourceChanged` refusal, temp-file publish, bounded recovery drafts with crash-loop breaker,
draft restore (ODT package validated, bounded, no-follow read), session-source refresh after save,
automatic core restart and UTF-8 TXT export validation. Slice 3c UI adds OS text Copy/Cut/Paste
(selection cap 256 KiB refuses possible truncation; plain-text paste cap 1 MiB/NUL rejection,
HTML/RTF never read or accepted; `.uno:Paste` disallowed), recovery Restore/Discard/Keep dialog,
automatic core restart with the breaker stopping auto-reopen after 2 consecutive crashes, and
UTF-8 (BOM) TXT save/export through the LOK `txt`/`UTF8` filter revalidated in Rust. Remaining
limits: rich HTML/RTF clipboard is not read/accepted (a sanitized rich path needs an R3 clipboard
backend dependency and negative tests); selection copy refuses ≥ 256 KiB and paste > 1 MiB;
engine calls are synchronous, tiles are capped at 12 per document and page status is 1/1/words
placeholder; OS exchange/displaced-backup publish (current overwrite verify+rename fallback);
full ribbon/navigation panes P3/P4; full sandbox and 3-OS smoke remain P5; P0 blockers deferred.

Slice 3c R2 threat check (2026-12-20): (1) untrusted input is document path/content, bridge
tile/callback/selection replies and OS clipboard plain text; (2) clipboard text goes only through
`ExtTextInput` chunks to LOK (never to `.uno:Paste`), HTML/RTF formats are not read, recovery ODT
draft is read no-follow with cap and magic check, TXT output is validated UTF-8, and session
source writes stay under the private session dir; (3) data loss is prevented by refusing
truncated selections, 1 MiB/NUL paste caps, keeping drafts until explicit save/discard, restoring
drafts on explicit action, and auto-restarting a crashed core from the latest draft or saved
source while the breaker stops after 2 crashes; (4) tests in `crates/ui-egui` (selection/copy/cut,
oversized/NUL paste rejection, actual fake-core crash restart + breaker + draft restore/discard)
and `crates/engine` (TXT UTF-8 rejection, draft restore/keep-until-save, invalid draft refusal,


P4a R2 threat check (2026-12-21): (1) untrusted input is the UI command/shortcut state,
`state_root` for blank seeds, destination path for print preview, bridge command args and LOK
text replies; the internal Word research pack is untrusted external reference material and not a
runtime input; (2) blank seeds are written only by the engine helper under
`<state>/pho-docs-new/` with an absolute no-`./..` state root, 0700 dir/0600 create-new, and
symlink state rejection; Save refuses the seed and Save As uses normal engine path validation;
`.uno:InsertPagebreak` is no-arg strict and rejects any args; Navigation Pane reuses bounded
SelectAll+State ≤256 KiB with collapse/caret restore and no new file or network path; preview PDF
goes through existing engine export validation under the per-user state area and only the owned
preview is removed; planned commands (table/picture/link/layout/references/review/ruler/
contextual) are disabled and not allowlisted; the research pack's screenshots/assets/strings are
not copied into the repo or product; no new dependency, unsafe, network or shell call; (3) data
loss is prevented by keeping untitled seeds until explicit Save As, routing close-Save to Save As
without closing, preserving SourceChanged refusal and cleanup boundaries, and only deleting the
owned seed/preview; (4) tests cover registry availability/reasons/shortcuts/contextual hook,
engine blank seed perms/absolute path/symlink rejection/AlreadyExists, UI blank untitled Save
refusal/Save As seed cleanup, Navigation outline trim/line caps/truncation/caret restore, Styles
Pane allowlist, preview PDF cleanup, Page Break dirty state, and cached-LO bridge smoke for the
blank RTF seed edit/save ODT/PDF/reopen, page-break XML delta and invalid-arg/disallowed-command
negatives; Save As onto own/other seed rejected, seed scan past pre-existing files, relative
state-root resolution, state-root mode unchanged and failed-open seed cleanup; cached draft state
in command availability; vi contextual labels. P4b1 R2 threat check (2026-12-21): (1) untrusted input is UI table rows/columns strings,
local picture path, layout option selection, bridge command args, LOK callbacks and imported
image bytes; (2) table/layout schemas are canonical/digit-bounded allowlists; picture source is
validated by `validate_user_path` + no-follow/nonblocking open (regular, non-empty, ≤10 MiB,
png/jpg/jpeg/gif/bmp, rejects symlink/FIFO/directory/protected state dirs), copied to a generated
session filename and revalidated in C++ (canonical parent == private session dir, exact
`image-<digits>.<ext>`, regular file size/extension, no quote/backslash/control/C1 path chars)
before postUnoCommand; LOK callback vector is mutex-protected; Ruler uses real DOCUMENT_SIZE_CHANGED
geometry and ignores zero/absent margin metrics; Link/Margins remain unallowlisted; no network/
shell/unsafe/new dependency; (3) data safety: failed imports delete partial session files, field
bounds/caps prevent malformed tables/pages, orientation/size/Home commands mark dirty and
SourceChanged still protects save, unsupported commands remain disabled with reasons; (4) tests:
C++ bridge smoke negative schemas/noarg args/disallowed commands/graphic path escapes/symlink/
oversize/empty and positive Table/Picture ODT+PDF, A4/Letter/landscape/portrait ODT+PDF MediaBox,
Home marker deltas, Double line height, ResetAttributes and ControlCodes callback; engine
import_image positive and symlink/FIFO/directory/oversize/bad-ext/empty/relative/inside-state
negatives; UI document/workspace tests for dialogs/insert/layout/home/ruler callbacks; gate green.
P4b2 local R2 threat check (2026-12-21): (1) untrusted input is local UI preference/list
text, recent/pinned and sample paths, the command search query and registry/localized labels,
persisted state files and bundled sample directory entries; the reference research pack remains
external behavioural context, never runtime input; (2) `crates/ui-egui/src/state.rs` stores only
under `<state>/pho-docs/ui/` with 0700 directory (rejecting non-directory/symlink), 0600 files
created via create_new temp+`fsync`+atomic rename, 16 KiB content cap, symlink/non-regular/oversize
read rejection, bounded recent/pinned 20 and QAT 12, validated absolute UTF-8 no-`./..` paths,
and state-path exclusion from recent; on Unix the 0700/0600 modes are enforced, while other platforms rely on the per-user state directory ACLs (Windows ACL hardening is deferred; no 0600 claim there); path records preserve whitespace, reject control/newline/NUL characters, and save payloads stay inside the 16 KiB budget by dropping only trailing entries that do not fit; read opens verify the post-open device/inode against the pre-open regular-file check and reads never chmod the directory; QAT accepts actionable commands only and an explicit empty `qat=` marker distinguishes empty QAT from an old file; Options dialog stages edits in `options_draft` and persists/applies only on OK (Cancel/Escape discard; test covers cancel/commit), with dynamic immediate wording on the Backstage Options page; enabled local pages are General/Display/Proofing/Save/Language/Customize Ribbon/Quick Access Toolbar/Trust Center while Accessibility/Advanced/Add-ins are disabled with reasons; save errors roll back with visible status; local sample gallery/preview only reads regular files (no symlink, ≤10 MiB) with
odt/docx/rtf/txt extensions under bundled `sample/p0` and never copies them; command search reads
only static registry labels/shortcuts/reasons; no network, shell, unsafe, new dependency, remote
picker or fake snapshot is added; (3) data safety: parse failures/oversize/symlink state fall back
to defaults without following targets or overwriting the symlink target, recent-save failures are
preserved after a successful open, preferences save atomically and bounded with rollback on error,
language/ruler/QAT apply only to open windows without touching documents,
Properties/Version History remain disabled and create no files; (4) tests cover state roundtrip,
0600/0700 permissions, invalid/duplicate/overflow values, oversize and symlink target preservation,
recent/pinned filtering/bounds/whitespace/control/payload budget, options truthful enabled/disabled, empty-QAT sentinel/actionable QAT/rollback, UI state persistence/QAT/
recent/pinned/search/collapse/zoom/language/ruler, headless Options render, local sample gallery,
no snapshot creation, and cached-LO smoke remains green (`BRIDGE LOK SMOKE PASS`); full
`security-check.sh` passes (fmt/clippy/tests/MSRV/cargo-deny/C++ smoke); the bridge shutdown explicitly destroys doc/office, sends a flushed bye, then calls `std::_Exit` (avoiding third-party atexit teardown hangs under ASan). P4c1 local R2 threat check (2026-12-21): (1) untrusted input is local document paths/content for
snapshot copying, existing snapshot files/names, state directories, local Preferences/Options
values (autosave, hidden ribbon tabs) and probe commands; the research pack remains external
behavioural context only; (2) `crates/ui-egui/src/versions.rs` validates the absolute document path
(OS bytes, no `./..`/control, case-insensitive ODT/DOCX/RTF/TXT extension), hashes document keys with
stable FNV-1a over OS path bytes (non-UTF-8 names supported), creates only app-owned snapshot files under
`<state>/pho-docs/versions/doc-<hash>/` (Unix 0700 dir/0600 files, create_new/O_EXCL, 64 MiB/file,
regular no-symlink + post-open device/inode check, immutable names), rejects symlink/traversal/
control snapshot selections, never follows state/versions symlinks, and keeps restore-as-copy
inside the source document's canonical parent (canonical state/protected dirs rechecked; relative
or symlinked parents resolved) with a generated unique UTF-8-boundary-truncated <=255-byte name via
create_new (no overwrite of existing user files even after SourceChanged; never writes into
`<state>/pho-docs` or `<state>/pho-docs-new`). Zero-byte sources are allowed; sources above 64 MiB
are skipped with a non-error status note; explicit snapshot is disabled while the document is dirty
so only the saved file is captured; prune orders by mtime and excludes the just-created snapshot
(cleanup failure is a status warning while the snapshot remains). Pruning removes only oldest files matching the app-owned snapshot naming
pattern inside the versions directory (per-document 10, total 50); unrelated files are untouched.
Options persist autosave/hidden non-Home tabs through the same private 0600 state file with
save-before-commit rollback; Customize Ribbon can never hide Home. No new dependency, network,
shell, unsafe, or fake remote feature; C++ bridge allowlist is unchanged (probe harness was a
temporary local tool, not shipped); (3) data safety: snapshots are created only on user Save/Save
As or explicit Info request, never on autosave/discard; restore never modifies the original and
opens a sibling copy; autosave preference is propagated to the engine session and gates all new
recovery drafts including the SourceChanged path; disabled references/review/styles/cover/blank/format-painter commands remain
disabled with probe blocker reasons; (4) tests cover versions permissions/caps/per-doc/total prune/
unrelated file preservation/symlink/traversal/restore-copy after SourceChanged/unique copies, state
autosave/hidden-tab roundtrip, UI Save snapshot/dirty guard/autosave off-on and SourceChanged off/Read-Focus exclusivity and
Read copy/select-all rules/hidden tabs/Options truthful pages/vi view labels, command search/registry
reasons and cached-LO smoke remains green; full
`security-check.sh` passes. P4c2 local R2 threat check (2026-12-21): (1) untrusted input is LOK callback payloads (TEXT_SELECTION/caret), existing document selection/format state, plain-text paste content, and command/dialog UI actions; no new filesystem/state paths or network surfaces are introduced; research pack remains external behavioural context only; (2) selection mini toolbar appears only when LOK emits a nonempty TEXT_SELECTION plus a valid caret position and no modal blocks the canvas; it invokes only existing allowlisted formatting/Copy/Cut commands with command tooltips, ignores canvas pointer events inside its rect so selection/caret cannot be altered by clicking toolbar buttons (Read Mode limits it and canvas menu to Copy/Select All); Paste options route only through the existing plain-text RequestPaste/Event::Paste path with 1 MiB/NUL caps and rich HTML/RTF remains blocked (no `.uno:Paste`); vertical ruler reads only existing page-height geometry, anchors to canvas content rect with horizontal-ruler/scroll offsets, and zoom presets subtract ruler thickness before layout (no fake margin handles); Word Count and Font/Paragraph dialogs read existing local stats/verified controls and show disabled blockers for unsupported commands; no new dependency/network/shell/unsafe/schema; (3) data safety: modal dialogs block canvas input until closed; Read Mode blocks editing/formatting input while preserving selection/Copy/Select All; unsupported page gaps/GoTo remained disabled with truthful reasons (Outline/Draft were later implemented in P4c3 as bounded read-only views); no files created or overwritten; (4) tests cover selection payload activity parsing, vertical ruler headless render, dialog open/headless render, blocked command reasons (PageGaps/GoTo/P4c3 views), Vietnamese view/command labels, plus all existing path/state/versions negatives and cached-LO smoke green. P4c3 closure R2 threat check (2026-12-21): (1) untrusted input is the existing bounded document text read via SelectAll+State (≤256 KiB, collapsed/restored caret) and UI view toggles; no new filesystem/state/network paths or schema; research pack remains external behavioural context only; (2) Outline View and Draft View reuse the existing bounded text extraction and render only read-only labels (Outline has explicit Refresh/Exit and surfaces byte/line/char truncation flags; Draft has Exit and surfaces the 256 KiB truncation flag), hide ribbon edit chrome while active, are mutually exclusive with Read/Focus, and cannot edit document content or claim heading levels/click navigation or draft layout from pinned LOK; Web Layout/Side-by-Side/Split commands are disabled with truthful blockers and all play/pause state remains local; no new dependency/network/shell/unsafe; R3 decision memos are docs-only and approve nothing; (3) data safety: read-only views never mutate document bytes or state files; switching views restores/retains existing document selection/caret contract; no files created/overwritten; (4) tests cover Outline/Draft toggle/render/exit, shortcut blocking, mutual exclusion with Read Mode, blocked Web/Side/Split reasons, vi labels, plus all existing path/state/versions negatives and cached-LO smoke green. P5a R2 threat check (2026-12-21): (1) untrusted inputs are the bundled font/config files under
`packaging/fonts/`, launcher environment overrides (`PHO_DOCS_CORE`, `PHO_DOCS_LO_PROGRAM`,
`PHO_DOCS_FONT_CONFIG`), executable/install layout paths and font-config presence; research pack
and external caches are not runtime inputs; (2) `scripts/check-fonts.py` pins the exact five
audited SIL OFL 1.1 fonts (unmodified hashes from the audited cache), licence texts/copyright/
reserved-name PDF, `pho-fonts.conf` hash and `SHA256SUMS`; rejects missing/extra files/dirs or symlink components, bad/mismatched hashes, forbidden font
names and GPL/LGPL/AGPL license texts; `pho-fonts.conf` is parsed as XML with an exact allowlist
(relative `truetype` dir, known `/etc/fonts/fonts.conf` include only, audited strong aliases) and a
self-test covers extra files, symlinked parents, absolute dirs and extra includes; launcher
`resolve_runtime_paths` prefers exe-relative install layout (`lib/libreoffice/program`,
`share/fonts/pho-fonts.conf`), allows a debug-only `minimal-root-curated` dev-cache fallback,
rejects symlink components in every path segment under the trusted root, derives the config from a
`PHO_DOCS_LO_PROGRAM` override's own install root (never mixing another install's config), and
fails closed when no application-font-only config exists; `EngineConfig`/`CoreConfig` carry explicit `fontconfig` and the
supervisor validates non-empty regular non-symlink config before spawn, always passing
`SAL_NON_APPLICATION_FONT_USE=1` and explicit `FONTCONFIG_FILE`; no new dependency/network/shell/
unsafe; (3) data safety: bundling copies the exact audited release binaries plus licenses with no
modification; missing config cannot silently fall back to system fonts (A6); no user data files
written by font/config wiring; (4) tests cover font hash/set/licence gate, runtime path precedence
(install, explicit env, debug cache, missing/symlink fail-closed), supervisor explicit fontconfig
forwarding and missing/symlink rejection, existing engine/UI negative tests, and cached-LO smoke
still passes. P5b R2 threat check (2026-12-21): (1) untrusted inputs are document content/paths and LOK
callbacks passed to the core, environment overrides (`PHO_DOCS_SANDBOX`, `PHO_DOCS_MAX_FILE_BYTES`),
fontconfig/install paths, session-directory files written during open/save, and core runaway
behavior; the research pack remains external behavioural context only; (2) Linux sandbox
(`core/src/sandbox.hpp`, applied before `lok_init_2`) fails closed on setup/path errors: Landlock
allows writes only in the private session/profile dirs and read-only LO install root, bundled
fontconfig parent/file, system runtime libs/locale and specific `/etc`/device files; seccomp BPF
checks native arch/x32 and denies socket/socketpair/connect/bind/listen/accept*/send*/recv*/
`io_uring_*` with `EPERM`; `PR_SET_NO_NEW_PRIVS` is set; `PHO_DOCS_SANDBOX` accepts only
`required`/absent on Linux and fails closed on non-Linux; supervisor validates non-zero limits,
passes `PHO_DOCS_MAX_FILE_BYTES` (1 GiB default, margin over the 512 MiB document ceiling) and
Linux `SAL_NON_APPLICATION_FONT_USE=1`/fontconfig, monitors Linux `VmRSS` every 50 ms for 2 GiB
and session+profile regular-file bytes for a 2 GiB quota (scan errors fail closed; quota cleanup
preserves source copies; RSS/quota overrun kills only the core process group), zero limits fail
closed, and resource monitoring is Linux-only (no fake enforcement readings elsewhere);
`terminate`/exit detection signals remaining group members, preserving timeout/restart/2-crash
breaker behavior; no new dependency/network/shell/unsafe, no GPL/LO binary committed; macOS/
Windows sandbox not implemented/tested here (blocker, no fake); (3) data safety: sandbox has no
writable path outside session/profile, RLIMIT_FSIZE makes oversized writes terminate the core
(SIGXFSZ), quota/RSS only kill the core and supervisor reaps the group; recovery Restore/Keep/
Discard and 2-crash breaker stay intact, and recovery-dialog canvas input is now blocked
(`canvas_input_blocked`) so typing cannot mutate the document behind the modal; source/dest
data paths, symlink/FIFO checks and recovery caps are unchanged; (4) tests cover C++ sandbox
negative/positive (`socket`/`socketpair`/`connect`/`bind` denied, outside read/write denied,
inside allowed, `/dev/null` write + zoneinfo read in default allowlist, invalid/overflow/signed
limit strings rejected, missing Landlock path fail-closed, RLIMIT_FSIZE exact cap allowed and
over-cap SIGXFSZ), Rust supervisor env allowlist/new keys, memory/session+profile quota/fsize/
hang/crash/zero-limit group cleanup with child no-orphan checks, unreadable quota scan fail-closed,
quota cleanup/restart without immediate loop, violation mapped through `recv_timeout`,
idempotent repeated `is_running`, recovery tests, cached-LO smoke with sandbox env, and real app
smoke showing core `NoNewPrivs: 1`/`Seccomp: 2`. P5d R2 threat check (2026-12-21): (1) untrusted input is the persisted `theme` preference value in
the existing private `<state>/pho-docs/ui/preferences.txt` plus local UI labels/data (the
external research pack remains behavioural context only); no document parser, IPC schema or
network surface changed; (2) P5d is UI-only: the `theme` line is allowlisted to `light`/`dark`
(unknown values stay System), written through the existing 0700/0600 bounded atomic state writer,
and applied via `ctx.set_theme`; raw colours remain only in `theme.rs`, with semantic light/dark
tokens derived from pinned craft-theme; `crates/ui-egui/src/icons.rs` contains original
code-drawn vector glyphs (no image/SVG asset, no Microsoft icon/font/logo/screenshot/trademark,
no new dependency, font, shell, unsafe or network call); disabled controls keep truthful
blocker reasons; WCAG AA contrast is unit-tested in both modes; screenshots in
`docs/images/visual-polish/` are original captures of this app; (3) data safety: changing theme
only updates UI appearance (existing preferences file only), never document bytes/source/session
or recovery data; invalid values fall back to System; no feature is faked (page gaps/margins/
Go To/disabled commands stay disabled); (4) tests cover persisted theme roundtrip, i18n/vi row,
raw-colour guard, theme contrast test in light/dark, exhaustive icon mapping/stable memo keys,
85 UI unit tests, P5d light/dark screenshot baseline plus exact 1920×1032 live captures (full 44×2 recapture pending), and cached-LO smoke + `./scripts/security-check.sh`
remain green.

**P0.1 R2 threat check (2026-12-21, scripts/fixtures/docs; no product runtime/dependency/workflow change):**
(1) untrusted inputs are local fixture files referenced by `fixtures/doc-fidelity/manifest.json`
and local images to `scripts/compare-word-screenshots.py`; no network call, download, shell
execution of fixture content, macro enablement or new IPC request type is added. (2) The inline
harness (`scripts/fidelity-check.py`) validates manifest schema, fixture_id regex, path equals
`<id>.<format>` (no separators/`..`), allowed format, regular non-symlink file, 16 MiB/empty cap,
SHA-256 match and duplicate rejection before copying to a private session; it runs the existing
bridge with the same Linux sandbox/env/font-config fail-closed contract and passes only
allowlisted `open/paint_tile/key/ext_text_input/command`/`save` messages; malformed DOCX/ODT,
path traversal, symlink, hash-mismatch and duplicate negative tests run every invocation. (3)
Fixtures are original project content under MIT OR Apache-2.0 with no Microsoft template/asset/
font/screenshot; golden PNG/PDF artifacts stay under `fixtures/` (committed baseline) or
`target/fidelity/` (local); the reference capture PowerShell script is a manual Windows reference
tool with slug validation and no execution of document content; screenshot comparison only reads
local PNGs. (4) Data safety: fixture source files are copied and asserted unchanged; source
document files are never overwritten; no new dependency/pin/workflow/CI change (CI wiring later
is R3); no P0 legal/TDF claim. Tests: harness negative PASS + 12/12 fixture round-trips, existing
103 workspace tests and `./scripts/security-check.sh` remain green.


**Backend decision A security note (2026-12-21):** the owner selected a bounded 2–3 day Linux-first
spike (separate `spike/uno-backend` branch, never merged, no production pin/dependency/workflow
change) for a LOK upgrade/patch or allowlisted local UNO worker. Any spike prototype must stay
local/headless, use no network sockets (local pipe only if later approved), keep Landlock/seccomp/
profile hardening/allowlist/size caps/negative tests, and record license/SBOM deltas; production
adoption requires a separate approved R3 PR and still-open P0 legal/TDF disposition. Cloud/account/
OneDrive/SharePoint/Copilot, Mail Merge, Macros/VBA and Add-ins are out of v1; native picker/rich
clipboard/CI wiring remain separate unapproved R3 items.


**UI-first new Office look R2 threat check (2026-12-21):** (1) new untrusted inputs are the pinned MIT Fluent UI System Icons SVG files (132 monochrome regular/filled files + original PHO Docs brand logo assets under `assets/brand/`) parsed only by the existing bounded craft-ui `craft-svg` parser (no network, no external image/DTS loader) and local preference values `theme`, `never_change_page_color`, `ribbon_display` in the existing private 0600 state file; (2) icon assets are loaded from the repo through compile-time `include_bytes!`, checked by `scripts/check-icons.py` in `ui-check.sh` (pinned commit/source, SHA-256 manifest, full MIT license + Microsoft copyright, monochrome 24 px regular/filled files only; brand logo is original project artwork (not a Microsoft/third-party asset), no fonts/logos/brand marks, no unlisted files, with negative self-test), registered via craft-ui `AppIcons` and tinted by theme ink (no SVG from disk/network at runtime, no new dependency/unsafe); (3) theme/ribbon/recolor values are allowlisted (`system`/`white`/`dark-gray`/`black`/`colorful`, `always`/`tabs`/`auto-hide`, boolean), persisted atomically by the existing bounded private writer; page recolor is a pure pixel transform on existing tile data (no engine/document writes), invalid values fall back to defaults; cloud/Share/Catch up/Comments remain disabled with truthful reasons, Editing only toggles local Read Mode; (4) tests cover all themes AA/AAA contrast, preference validation/roundtrip, theme apply/repaint state, page recolor transform, ribbon display modes, icon coverage + manifest/license gate; `./scripts/security-check.sh` remains required. No backend worker/R3 scope opened; P0 legal/TDF still deferred.

Update this section after every review and at the quarterly review.

**Word live-parity slice R2 threat check (2026-12-22):** (1) new inputs are only local review environment values (`PHO_DOCS_WINDOW_SIZE`, `PHO_DOCS_CAPTURE_STATE`) and X11 window events/geometry handled by winit/egui; no document parser, IPC schema, network or new dependency; (2) the integrated frame is policy-driven (`TitleBarPref::Integrated`, `PHO_DOCS_TITLEBAR` override still wins), sends only own-viewport `StartDrag`/`Maximized`/`BeginResize` commands, excludes controls from the drag region and confines resize hit zones to 5 px edges; the default Windows/macOS/Linux policy keeps macOS Inset/tiling-native where applicable; `scripts/capture-live-window.py` is review tooling only (local XComposite read, Pillow existing script dependency, no input automation, no network, not shipped in app runtime); (3) `PHO_DOCS_CAPTURE_STATE` only opens existing local UI states and is inactive when unset; no assets or reference images enter product/commits; disabled local options remain truthful; (4) tests cover titlebar drag/double-click/control exclusion, resize edges and BeginResize, theme contrast, icon ordering self-test, preferences/i18n; `./scripts/security-check.sh` remains required.
