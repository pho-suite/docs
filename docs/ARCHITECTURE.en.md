# PHO Docs architecture

**Tiếng Việt:** [ARCHITECTURE.vi.md](ARCHITECTURE.vi.md)

**Updated:** 2026-12-21. **Status:** planned architecture; P1 UI scaffold and P2 slices 1–3c and P3 slices a/b/c (Home editing ribbon, strict typed command schemas, state-callback toggles, key tips, context menu, real word/zoom status; keyboard selection modifiers, AccessKit Text mode fallback, Window menu/multi-path; Find/Replace via `.uno:ExecuteSearch`, Linux-only handoff channel; non-Linux compiles out) and P4 slice a (clean-room UI plan, command registry/truthful disabled commands, New blank seed, Navigation/Styles panes, Page Break, PDF print preview) and P4 slice b1 (Insert Table/Picture, Layout Orientation/Size via `.uno:Orientation` isLandscape preserving paper size, Home gaps, Ruler page geometry, thread-safe bridge callbacks and selection-event forwarding) P4 slice b2 local (command palette, persisted QAT/recent/pinned/language/ruler preference under private state, ribbon collapse/scroll overflow, zoom slider/presets, local sample gallery/preview, Inspect summary, Options first set) P4 slice c1 (cached-LO capability probe evidence, local Version History snapshots, AutoSave indicator/toggle, Proofing/Customize Ribbon/Trust Center Options, Read/Focus views) P4 slice c2 local (vertical ruler from page-height geometry, selection mini toolbar, plain-text Paste options, Word Count dialog, basic Font/Paragraph dialog, truthful page/GoTo blockers and parity checklist) P4 slice c3 UI closure (bounded read-only Outline/Draft views; Web Layout/Side-by-Side/Split disabled blockers; R3 decision memos) and P5a (bundled audited A6 fonts under `packaging/fonts/`, runtime path/config resolution fail-closed, a11y/perf baseline) P5b Linux (Landlock/seccomp core sandbox, RLIMIT_FSIZE, RSS/session-quota monitors, recovery-dialog input gating) and P5d clean-room visual polish (semantic tokens, code-drawn icon glyphs, compact ribbon/QAT/status, paper canvas card, persisted appearance) exist; macOS/Windows sandbox and P5c packaging/3-OS smoke remain planned. Components, data
flows, storage, security and the decision table. Product scope is in [PRODUCT.en.md](PRODUCT.en.md);
process in [SECURE-SDLC.en.md](SECURE-SDLC.en.md); detailed threat model in
[SECURITY.en.md](SECURITY.en.md); libraries in [LIBRARIES.en.md](LIBRARIES.en.md); plan in
[BUILD-PLAN.en.md](BUILD-PLAN.en.md).

## 1. Principles

1. **Local-first:** a document is a file on disk; no account, no server.
2. **The LibreOffice core is a separate process** (`pho-docs-core`); the Rust UI talks to it over
   stdio IPC; a core crash does not take the UI down.
3. **No `unsafe` in Rust:** `unsafe_code = "forbid"` for the whole workspace; all FFI lives in the
   C++ bridge `pho-docs-core` (MIT OR Apache-2.0; links/wraps LOK MPL-2.0).
4. **Never delete data by itself:** atomic writes, refuse overwrite when the on-disk file changed
   (`SourceChanged`), recovery drafts; no action deletes a file without confirmation.
5. **Macros always off; Java/Python scripting off; external links, `file://`, DDE/OLE and remote
   link updates are not auto-fetched; hyperlinks open `http`/`https` only after user confirmation;
   no network until the user has seen and confirmed the request; no secrets stored or logged.**
6. **Licence:** PHO Docs code (Rust, C++, docs) is `MIT OR Apache-2.0`; no GPL/LGPL/AGPL linked
   into project code. The bundled LibreOffice runtime (MPL-2.0 and bundled components) follows the
   P0 audit: exclude GPL components, handle LGPL (dynamic link + notice + source) and provide the
   MPL/CPL/CC-BY-SA/BSD/ICU/Apache/OpenLDAP notices per P0-SPIKE §7 when distributing binaries.
   Bundled fonts follow A6 (revised 2026-12-20): only audited bundled fonts under OFL 1.1 or
   Apache-2.0, with licence texts, copyright notices, reserved-name compliance and pinned release
   + checksum; LibreOffice runs application-font-only via `SAL_NON_APPLICATION_FONT_USE=1` +
   `FONTCONFIG_FILE=<install>/share/fonts/pho-fonts.conf` (system fonts not used or rejected; opting into system fonts is a separate
   decision); never Microsoft proprietary or GPL/LGPL/AGPL fonts.
7. **Office-style UI, clean-room:** same functional layout/behaviour, no Microsoft proprietary
   assets/fonts or trademarks (A6-approved OFL/Apache fonts such as Selawik are allowed).
8. **Pinned version:** the LibreOffice runtime is bundled by default; a system copy is accepted
   only when it matches the pinned version and passes path/integrity checks on the binary
   (A2, A3).

## 2. Components (planned)

```text
apps/
  pho-docs        eframe/winit shell (native window per document via viewports) + craft-window
                  (A7: frame policy, window bookkeeping/menu, placement restore); calls ui-egui
  pho-docs-core   C++ bridge using LibreOfficeKit (LOK); MIT OR Apache-2.0 (wraps LOK MPL-2.0);
                  separate process; `.uno:*` allowlist + arg schema; lo-profile config disabling
                  macros/scripts/links
crates/
  protocol        IPC messages + limits (length framing, JSON commands/state, bytes for tiles;
                  size caps + bounded queues to avoid pipe deadlock)
  core            find/start LibreOffice/LOK, integrity-check a system copy, supervisor in its
                  own process group, version handshake, per-instance profile, env filtering,
                  timeout, kill tree, restart after crash
  engine          Session, command catalog, document lifecycle, autosave/recovery, recent,
                  settings, PDF export
  ui-egui         Backstage, ribbon, tile canvas, status bar, dialogs, theme, i18n, icons, tests
```

- **Window model:** one native window per document, Office-style, created as an eframe/winit
  viewport; `craft-window` supplies titlebar/frame policy, `WindowList`/`WindowMenu` bookkeeping,
  native macOS menu and placement restore (A7; it creates no windows). Shared core supervisor vs
  one core per document (A4 approved 2026-12-20); P0 tests multiple documents in one LOK process.
- **Command catalog:** every UI action (ribbon, shortcut, menu, test) is an engine command id in
  `engine::commands`. Document-editing/formatting ids map to `.uno:*` commands on the bridge
  allowlist; app/file actions (New, Open, Save, Save As, Print, Export PDF, Options, zoom, window)
  are engine commands handled by Rust and are **not** mapped to `.uno:*` — they may still call the
  bridge's export/save-to-session operations — one source for the ribbon, keymap, accessibility
  tests and MCP later.
- **One-way dependencies:** `ui-egui → engine + protocol`; `engine → core + protocol`; `core →
  protocol`; desktop app → `ui-egui + craft-window`. `engine` knows nothing about the UI.
- **File formats:** ODT (native), DOCX/RTF/TXT (import/export) through LibreOffice filters.

## 3. Main flows (planned)

### 3.1. Opening a document
The user picks a file → Rust **opens the path first** on Unix with `O_RDONLY | O_NOFOLLOW |
O_NONBLOCK | O_CLOEXEC` (Windows: `FILE_FLAG_OPEN_REPARSE_POINT`, refuse reparse points), checks
`S_ISREG`/regular-file type + size cap on that same handle (reject immediately if not a regular
file — a FIFO cannot hang it), records the baseline file identity (`SourceChanged`) from that
handle, then copies the
document into `<state>/pho-docs/session/<id>/source.<ext>` (0700/0600, byte cap enforced during
the read loop) from that **same handle** (never reopens by path) → `core` creates a per-instance
LibreOffice profile `<state>/pho-docs/lo-profile/<id>/` (0700), passed explicitly as
`-env:UserInstallation=<file URL>` where the URL is built from `<state>/pho-docs/lo-profile/<id>/`
by proper path-to-file-URL conversion/percent-encoding (works with spaces, non-ASCII and Windows
drives; LOK must not derive its profile from HOME/XDG/APPDATA) → the profile config disables
macros, Java/Python scripting, external-link/remote-link auto-updates, DDE/OLE and file locking
(`UseLocking=false`); LOK still loads the session copy and exports via `file://` URLs → the core is
spawned with `TMPDIR`/`TEMP`/`TMP`/`HOME`/`XDG_*` pinned into `<state>/pho-docs/session/<id>/` → LOK loads only
the **session copy** (never opens the user's
file directly, never creates `.~lock.*`) → returns tiles in the pixel format LOK reports
(`getTileMode()`: BGRA/RGBA) and initial state (page, word count, formatting toggles, document
properties).

### 3.2. Editing and commands
The UI sends key/mouse events (caret, selection, IME) or a command such as `format.bold` →
`.uno:Bold` (checked against the allowlist + arg schema inside the bridge) → LOK dispatch → state
callbacks update ribbon toggles; changed tiles are composed and repainted. IME uses `postKeyEvent`
+ `postWindowExtTextInputEvent` and caret/surrounding-text callbacks (Telex/VNI). Hyperlink clicks go
through a callback: `http`/`https` only after user confirmation, other schemes ignored. Undo/redo
go through LOK commands. Slice 3c clipboard: Copy/Cut read the bounded visible selection
(`State`/`getTextSelection`, 256 KiB cap; UI refuses a selection at the cap instead of copying a
possibly truncated value), write it to the OS clipboard through craft-ui `ClipboardHandle`, then
send `.uno:Copy`/`.uno:Cut`; Paste requests the OS clipboard (`RequestPaste`) and accepts only
plain text (`Event::Paste`) up to 1 MiB, rejecting NUL, then sends `postWindowExtTextInputEvent`
chunks. HTML/RTF clipboard is **not** read or accepted (no rich clipboard backend is wired, so no
HTML/RTF markup enters the document); `.uno:Paste` remains disallowed — the raw OS clipboard is
never forwarded directly to `.uno:Paste`. A sanitized rich clipboard path (strip external
refs/`file://`, size/image caps) is deferred until an R3 clipboard backend is approved.

**Async session foundation (engine only).** `SessionWorker` owns one already-open `Session`
on a dedicated thread. Its nonblocking submission API has one waiting slot, and the paint lease
allows only one queued/running/unread tile response per session, including after the caller abandons
a ticket. The IPC stream remains strictly serialized and a paint request carries caller-owned generation
metadata. Dropping the worker drains accepted jobs and closes the session; UI close must not join it
on a latency-critical path. The next integration must preserve callback/command order, invalidate
stale paint generations and poll results across UI frames. The current UI still uses synchronous IPC.

### 3.3. Saving and recovery
`pho-docs-core` exports only into the per-session directory `<state>/pho-docs/session/<id>/`
(0700) or streams over IPC — **it never writes into the user's folder**. Rust records the baseline
identity of the destination file at open through an `O_NOFOLLOW` handle (Unix also
`O_NONBLOCK | O_CLOEXEC` + `S_ISREG` check; Windows: refuse reparse points; never `stat(path)`
before open): Unix `(dev, ino, size, mtime, ctime)`; Windows `(file-index, size, mtime)` through a
safe crate — **plus a content hash recorded at open on every filesystem**, compared at save
against a freshly opened destination handle (identity + hash). It does not keep a handle open
across the session (so an external atomic-rename replacement is not missed and other processes
are not blocked from writing/deleting on Windows); any difference refuses the overwrite
(`SourceChanged`). At save it creates a temp file (name `.pho-docs-<session-id>.tmp`) in the
destination folder with `O_CREAT | O_EXCL | O_NOFOLLOW`, mode 0600, writes + `fsync`; only
immediately before publish, on overwrite, it copies the original mode/owner/ACL/xattrs from the
freshly opened destination handle (the one used for the `SourceChanged` check) onto the temp file
where the OS supports it, then publishes with an **atomic exchange while holding an exclusive lock
on the destination where available**: Linux `renameat2(RENAME_EXCHANGE)`, macOS
`renamex_np(RENAME_SWAP)`, Windows `ReplaceFileW` with backup; new files use a no-replace publish
(`RENAME_NOREPLACE`/`linkat`/`MoveFileExW` without replace). For Save As or Export PDF over an
existing file, the user's overwrite confirmation first records a new baseline (fresh
`O_NOFOLLOW` open: identity + content hash) for that destination, and the same exchange/verify/
rollback applies — there is no baseline-free replace path. After an exchange, verify the
displaced file matches the baseline; if not, exchange back immediately and refuse
(`SourceChanged`). This is **not a true compare-and-swap**: an external writer that ignores the
lock can still race before verification — never delete a displaced file that does not match the
baseline. Before the exchange, write an fsynced journal entry (destination, temp path,
deterministic backup path, baseline) under the session dir and keep the displaced file at that
deterministic backup path; startup recovery reads the journal and restores or completes the
publish accordingly (then removes journal/backup). Startup removes only journal-listed
temp/backup files of this app (never unrelated files). If the filesystem lacks exchange/no-replace
support, refuse overwrite and ask for Save As (no unconditional rename). `fsync` the destination
directory after publish. Update the baseline after a successful publish. Autosave (debounced, can be turned off) writes a recovery
draft `<state>/pho-docs/recovery/<hash>/`; the source file stays untouched until the user saves.
Core crash → the `crates/core` supervisor detects it, restarts the core and reports via
protocol/engine to the UI → the UI reopens the recovery draft;
after 2 consecutive crashes on the same draft it stops auto-reopening and asks the user. Documents
over a cap get no draft and warn the user. Turning autosave off only stops new drafts: existing
drafts are removed only after a successful save or explicit user discard, never silently; when the
total recovery cap (256 MiB) is reached, existing drafts are never evicted — the new draft is
refused with a warning (or the user is asked to prune).

### 3.4. PDF export / print
LOK `storeToURL` writes the temp PDF only to `<state>/pho-docs/session/<id>/` → Rust saves it to
the destination the user chose using the same temp-file rule (`O_CREAT | O_EXCL | O_NOFOLLOW` in
the destination folder, 0600, preserve metadata on overwrite, `fsync` file + directory, atomic
exchange/no-replace publish); preview in the UI. Print = export a temp PDF, then print through
the OS/Rust print flow (`craft-pdf`/spooler); no reliance on a headless LOK native dialog.

### 3.5. Windows and lifecycle
Each document window has one document session; closing an unsaved window asks the user, never
deletes. Quitting with unsaved documents asks for confirmation. One UI process at a time; a second
launch hands the file path to the running UI process to open a new window over a **per-user-only**
channel: macOS open-file event; Unix domain socket in a user-owned 0700 directory under
`<state>/pho-docs/` (or `$XDG_RUNTIME_DIR`), `chmod 0600` after bind, reject pre-existing
paths/sockets not owned by the user, verify peer credentials (`SO_PEERCRED`/`getpeereid`); Windows
named pipe with a per-user DACL + `PIPE_REJECT_REMOTE_CLIENTS`; no network port. Messages are
length-framed with a size cap;
received paths must be absolute, without `..` or `.` components, with an allowed document
extension (ODT/DOCX/RTF/TXT) and not inside `<state>/pho-docs/` — lexical check with OS
separator/case normalisation, reject non-canonical Windows forms (`\\?\`, `\\.\`, UNC, drive-relative);
they are then opened directly with `O_NOFOLLOW | O_NONBLOCK | O_CLOEXEC` + `S_ISREG` check + size
cap (Windows: refuse reparse points) — **no** `canonicalize()` before opening (never follow
symlinks); after opening, verify from the checked handle/parent directory that the file is not
under `<state>/pho-docs/`.

Document viewports restore placement using `pho_behavior::placement::place` with the connected
monitors and the platform's `Defaults` (`no_position` where positions are hidden, e.g. Wayland;
`restore_fullscreen` only when intended). Visibility, clamping, saved-monitor preference and
fallback are defined by `place` and its tests. The eframe root shell window is created before
monitors are known and passes none, so its position is unchecked; the app must re-place it once
monitors exist (P1/P3). With the hardened store below, the runtime flushes changed placement at
most once per second; the app adds a final flush on quit.

## 4. Storage (planned)

| Data | Location | Notes |
|---|---|---|
| User documents | folder the user chose | never deleted automatically; Rust writes temp (`O_CREAT\|O_EXCL\|O_NOFOLLOW`, 0600, preserve metadata on overwrite, `fsync` file + dir) + atomic exchange/no-replace publish |
| Session export | `<state>/pho-docs/session/<id>/` | 0700, copy of the user file + core temp files, ≤ 2 GiB default session/profile quota (source copy ≤ 512 MiB; non-source private files cleaned on quota overrun); cleaned on close/startup |
| Recovery drafts | `<state>/pho-docs/recovery/<hash>/` | 0700, ≤ 64 MiB per draft, total ≤ 256 MiB; removed only after successful save or explicit user discard (autosave off only stops new drafts; never evict silently — over cap refuses the new draft + warning); refuse symlink/FIFO |
| Recent | `<state>/pho-docs/recent.json` | 0600, atomic write, ≤ 2 MiB, refuse symlink/FIFO |
| Settings | `<state>/pho-docs/settings.json` | 0600, atomic write, ≤ 1 MiB, refuse symlink/FIFO |
| Window placement | `<state>/pho-docs/window.json` | non-sensitive geometry only, opaque/hashed window keys (never file paths or document names); persistence requires a hardened `pho_window::restore::Store` from a new craft-libs rev (R3 prerequisite; pinned `Store::at` reopens by path, follows symlinks, blocks on FIFO, reads unbounded, keeps mode; interim `Store::in_memory()` writes nothing). Hardened read: Unix `O_RDONLY\|O_NOFOLLOW\|O_NONBLOCK\|O_CLOEXEC`, `fstat` `S_ISREG`, `st_uid == geteuid()`, mode 0600 (wider or wrong owner → refuse and ignore), bounded read ≤ 64 KiB on that handle; Windows `FILE_FLAG_OPEN_REPARSE_POINT`, refuse reparse points/non-regular, DACL grants access only to current user and SYSTEM, bounded read ≤ 64 KiB. Hardened write: serialized output ≤ 64 KiB (over cap → refuse and warn, keep old file); unique same-dir temp `O_WRONLY\|O_CREAT\|O_EXCL\|O_NOFOLLOW\|O_CLOEXEC` 0600 (Windows current-user+SYSTEM DACL verified before publish), fsync file, atomic rename, fsync parent dir, unlink temp on failure, verify resulting Windows DACL after replace (failure → remove/report the file), startup cleanup of stale temp files, never follow a destination link; same JSON schema; state folder, not default config folder |
| LibreOffice profile | `<state>/pho-docs/lo-profile/<id>/` | 0700, one profile per instance, separate from the user's profile; cleaned on close/startup |

`<state>` is the OS per-user state folder.

## 5. Security (planned)

- Documents opened from disk are **untrusted data**; the parser is LibreOffice running in a
  separate process: macros/scripts off, `file://`/DDE/OLE/external links not auto-fetched.
- The bridge accepts only allowlisted `.uno:*` commands + arg schema; hyperlinks only
  `http`/`https` after confirmation.
- IPC only over stdio, with a version handshake, frame/size caps and bounded queues; no network
  port.
- Spawn `pho-docs-core` with an **allowlist** (not a blocklist): only `PATH`, `LANG`/`LC_ALL`/
  `LC_CTYPE`, `TZ`, and platform basics (`SYSTEMROOT`/`WINDIR`/`COMSPEC` on Windows) pass through;
  `HOME`, `TMPDIR`/`TEMP`/`TMP` and every `XDG_*` variable are pinned into
  `<state>/pho-docs/session/<id>/`; every other variable is dropped (including `LD_PRELOAD`,
  `LD_AUDIT`, `GCONV_PATH`, `LOCPATH`, `UNO_PATH`, `URE_BOOTSTRAP`, `HTTP_PROXY`, `JAVA_HOME`,
  `PYTHONPATH`, `USERPROFILE`, `APPDATA`). Linux `PHO_DOCS_SANDBOX=required` and
  `PHO_DOCS_MAX_FILE_BYTES` are added by the supervisor.
- Every child process runs in its own group; cancel/timeout kills the whole group; Linux P5b
  installs a fail-closed Landlock filesystem allowlist (session/profile writable; LO install root,
  bundled fontconfig, runtime libs and specific `/etc`/device files read-only; outside denied),
  seccomp BPF network denial and `PR_SET_NO_NEW_PRIVS` before `lok_init_2`. macOS seatbelt
  `deny network` and Windows Job Object + AppContainer/Restricted Token remain planned/blocked
  (no fake).
- Core resource limits (Linux P5b defaults): RSS monitor at 2 GiB (`/proc/<pid>/status` `VmRSS`,
  50 ms poll; kills the core process group, never the UI; cgroup `memory.max` is not used because
  unprivileged delegation is not assumed), per-file write cap (`RLIMIT_FSIZE` 1 GiB via
  `PHO_DOCS_MAX_FILE_BYTES`, default `SIGXFSZ` termination), and runtime session/profile-quota
  monitor (2 GiB regular files across the private session+profile dirs; scan errors fail closed;
  overrun kills the core process group and cleans non-source private files while preserving
  source copies); zero limits fail closed. Timeout/restart/2-crash recovery and group cleanup remain; Windows
  Job Object caps and macOS sandbox remain planned/blocked.
- Every read/write path comes from a file the user chose or the state folder; symlink/FIFO
  refused.
- Threat model, invariants and abuse cases are in [SECURITY.en.md](SECURITY.en.md).

## 6. Testing (planned)

- Rust unit tests; protocol/IPC tests (malformed frames, over cap, version mismatch, pipe
  deadlock).
- Core tests with original sample documents (ODT/DOCX/RTF/TXT) and checksums; roundtrip.
- C++ `pho-docs-core`: build + clang-tidy/clang-format + ASan/UBSan in CI.
- Headless UI tests via AccessKit; wgpu render snapshots like PHO Typeset.
- Negative tests mandatory for R2; manual smoke on 3 OSes for releases.

## 7. Decisions

| ID | Decision | Why |
|---|---|---|
| A1 | Embedded LOK through the C++ bridge process `pho-docs-core`, stdio IPC | Real LibreOffice layout/editing; crash does not kill the UI; Rust stays `unsafe`-free; no open port. Approved 2026-12-17 |
| A2 | Bundle the LibreOffice runtime by default; accept a system copy only when it matches the pinned version and passes path/integrity checks | Consistent on 3 OSes, install and run, pinned version. Approved 2026-12-17 |
| A3 | Pin one LibreOffice/LOK version; handshake refuses mismatch | Stable ABI/behaviour, one test matrix; upgrade is a separate R3 PR. Approved 2026-12-17 |
| A4 | One native window per document, Office-style; **one `pho-docs-core` process per open document window** (per-document session/profile/supervisor); revisit pooling only if measurements justify it | Office-like, crash isolation per document, simple lifecycle; RSS/startup trade-off accepted for P2. Core choice approved 2026-12-20 |
| A5 | PHO Docs code licensed `MIT OR Apache-2.0`; no GPL/LGPL/AGPL linked into project code; bundled LibreOffice runtime per P0 audit (exclude GPL, LGPL dynamic link + notice + source, MPL/CPL/CC-BY-SA/BSD/ICU/Apache/OpenLDAP notices per P0-SPIKE §7) | Matches PHO Typeset, craft-libs and egui; works with LibreOffice MPL-2.0; keeps licence flexibility. Approved 2026-12-17 |
| A6 | PHO Docs uses **only audited bundled fonts under OFL 1.1 or Apache-2.0**; LibreOffice runs application-font-only via `SAL_NON_APPLICATION_FONT_USE=1` + `FONTCONFIG_FILE=<install>/share/fonts/pho-fonts.conf`, so system fonts are neither used nor rejected; opting into system fonts later is a separate decision. P0 cached baseline fonts (P5 package): Noto Sans Symbols 2/Symbols/Math, Noto Sans, STIXGeneral (OFL 1.1, licence texts/copyright/reserved names/release + checksum); future Office-compatible additions (Selawik, Carlito, Liberation 2.x, Caladea) must be OFL 1.1/Apache-2.0 audited. Never Microsoft proprietary or GPL/LGPL/AGPL fonts (`libobasis26.8-ooofonts` excluded) | Deterministic, legally redistributable rendering on every OS without system-font dependence; avoids proprietary/copyleft font obligations. Revised/approved 2026-12-20 (supersedes 2026-12-18 system-font fallback) |
| A7 | Use `craft-window` alongside eframe/winit viewports for one native window per document: titlebar/frame policy (`ui`), `WindowList`/`WindowMenu` bookkeeping, macOS native menu (`appkit`), placement restore; not a window-creation API | Matches A4 and PHO Typeset; provides multi-window bookkeeping, Window menu and restore without hand-rolling them; native windows themselves are eframe/winit viewports. Approved 2026-12-18 |
| A8 | **Office-style clean-room UI, self-built PHO Docs components**: follow Microsoft Office desktop layout/behaviour (Backstage as main File navigation, Quick Access Toolbar, ribbon tabs, status bar, key tips/shortcuts, context menu) but build PHO Docs's own ribbon/Backstage/QAT/status/canvas/dialog components in `crates/ui-egui` from `craft-ui`/`craft-theme` primitives + `theme.rs` tokens; do not copy Typeset layout/components, fork craft-ui, or use Microsoft assets, icons, logos, fonts or trademarks (new icons/assets must be original/CC0 and recorded in ATTRIBUTION) | User decision 2026-12-20: Microsoft Office is the behavioural target for the whole UI, not Typeset; clean-room reusable primitives keep licences/assets safe; no new dependency in slice 3b |

### A4 decision (approved 2026-12-20)

**Approved:** use **one `pho-docs-core` process per open document window** (each document
session has its own LOK process, profile and supervisor). Trade-offs accepted:
- **Pros:** a crash or hang in one document cannot take down other open documents; restart only
  that session; one profile/session directory and lifecycle owner per window; simpler timeout/kill
  and no cross-document state locking.
- **Cons:** each process loads its own LibreOffice runtime (higher RSS than sharing one process)
  and adds startup latency per document (P0 measured ~1.1 s cold init; still to be measured in the
  UI). Clipboard/export sharing across documents still goes through Rust mediation.
- **Revisit:** share or pool a core only if P2 measurements show memory/startup cost is
  unacceptable and crash isolation can still be met.

## 8. Technical debt

P1 UI scaffold, P2 slices 1–3c and P3 slices a/b/c exist. P3 slice a wires the Home ribbon (bundled font families, Grow/Shrink, B/I/U/S, colour/highlight, alignment, bullet/numbering add, Normal/Title/Subtitle/Heading 1/Heading 2 via StyleApply, Single/1.5 spacing) with strict typed `.uno:*` schemas (Bold/Italic/Underline/Strikeout, CharFontName.FamilyName, FontColor/CharBackColor incl. -1 clear, Left/Center/Justify, DefaultBullet, SpacePara1/15, Grow/Shrink, StyleApply whitelist), two-way state callbacks, Alt key tips, right-click clipboard menu and real zoom reset; RightPara/SpacePara2/RemoveBullets/SpacePara115/DefaultNumbering/absolute FontHeight are excluded after pinned-LOK smoke crash/no-op. Slice 3b connects `crates/ui-egui` to `crates/engine` with the Office-style shell built clean-room (A8: Backstage, Quick Access Toolbar, ribbon, viewport per document via `WindowList`/`WindowMenu`, tile canvas, dirty close, status bar, en/vi), own text Copy/Cut through craft-ui clipboard, Paste with 1 MiB cap/NUL rejection, recovery Restore/Discard/Keep, core restart with 2-crash breaker and UTF-8 TXT save/export; slice 3b adds Key modifiers mapped to VCL bits, AccessKit Text mode fallback (read-only, SelectAll ≤256 KiB, caret restore), Window menu and multi-path CLI. P3 slice c adds Find/Replace via `.uno:ExecuteSearch` strict SearchString/Backward/ReplaceString/Command schemas (query/replacement ≤512 bytes validated separately, no quotes/backslashes/controls, command 2/3 only, exact boolean; selection match uses direct `session.selection_text()` while only Copy/Cut keep the 256 KiB cap; LOK gives found/no-match, no count) and the Linux-only handoff channel at `<state>/pho-docs/handoff.sock` (`#[cfg(target_os = "linux")]`; 0700 dir, 0600 socket, owner+mode checks, fail-closed `/proc/self` uid, `handoff.lock` std file lock serializing bind/stale cleanup, nonblocking incremental poll with 16 KiB cap/8 pending/300 ms timeout, stale cleanup, absolute UTF-8 regular paths with no symlink ancestor/inside-state paths/unsupported extensions; non-Linux compiles out; SO_PEERCRED deferred). Known limits: overwrite publish uses `std::fs::rename` after identity+hash verification (no OS exchange/displaced-file backup); rich HTML/RTF clipboard is not read/accepted (plain text only; `.uno:Paste` stays unavailable; an R3 clipboard backend with negative tests is future work); calls are synchronous and paint at most 12 tiles; placement restore stays `Store::in_memory()` (upstream R3); style/list callbacks are parsed when emitted but were not observed in pinned-LOK smoke; list removal, other ribbon tabs/navigation and non-Linux handoff remain deferred. P4 slice a adds `docs/UI-PLAN.en.md`/`.vi.md` and `crates/ui-egui/src/commands.rs` (tab→group→command registry, availability reasons, shortcut metadata, contextual selection hook, truthful disabled placeholders). New blank documents are created by `pho_docs_engine::create_blank_document` as private RTF seeds (`<state>/pho-docs-new/Untitled-N.rtf`, 0700 dir/0600 create-new under a resolved absolute no-symlink state root without changing the shared state root mode), open only via `Session::open_seed`, stay untitled until Save As and are removed after Save As/close (partial/error cleanup); user open/Save As/export and handoff reject `<state>/pho-docs-new` as well as `<state>/pho-docs`, so Save cannot overwrite/delete a seed. Navigation Pane builds a bounded read-only text outline via SelectAll + `selection_text()` ≤256 KiB (collapse/caret restore; refresh after edits), Styles Pane lists the allowlisted paragraph styles, `.uno:InsertPagebreak` is a strict no-arg allowlist command, and Print preview exports a real PDF under `<state>/print-preview-<session>.pdf` cleaned on close (OS printer dialog deferred). Insert table/picture/link, Layout margins/orientation/size, Ruler and further references/review/view depth remain explicitly disabled placeholders for P4b/P4c. P4 slice b1 adds strict `.uno:InsertTable` (Columns/Rows 1..20 canonical), `.uno:InsertGraphic` (FileName must resolve to a canonical `image-N.ext` regular file directly inside the private session dir, ≤10 MiB, png/jpg/jpeg/gif/bmp), `.uno:AttributePageSize` (PaperFormat 4/5/8/9), `.uno:Orientation` strict `isLandscape` boolean (preserves current paper size; UI tracks page_size/page_orientation and re-applies orientation after AttributePageSize so LOK never leaves portrait dimensions with a landscape label), no-arg RightPara/IncrementIndent/DecrementIndent/HangingIndent/ParaspaceIncrease/ParaspaceDecrease/SubScript/SuperScript/ResetAttributes/ControlCodes/SpacePara115/SpacePara2. `Session::selection_text_with_events` returns State-reply callbacks and DocumentWindow applies them (fixing dropped STATE_CHANGED/DOCUMENT_SIZE_CHANGED/RULER_UPDATE). Image destination path characters are validated before `import_image`, and an imported image is removed if `.uno:InsertGraphic` fails. Engine `Session::import_image` validates source via user-path check and no-follow/nonblocking open (regular, non-empty, ≤10 MiB, allowed ext), copies into the session directory with a generated safe name and removes partial files on error. C++ callback event buffering uses a mutex around callbacks/flush to fix a callback/save data race. UI adds Insert Table/Picture dialogs, orientation/size commands with real ODT/PDF geometry, Home gaps, FormatState SubScript/SuperScript/ControlCodes/RightPara/SpacePara115/2 parsing, DOCUMENT_SIZE_CHANGED geometry/tile updates, and a horizontal Ruler from real page geometry (margin bands only when RULER_UPDATE is nonzero and cleared on zero/invalid metrics with repaint; no margin drag). Link/Hyperlink and Margins stay disabled with blockers (pinned LOK only interactive dialogs); FontHeight/first-line/right indent/separate before-after spacing/At least line spacing remain blocked/disabled; further depth remains P4c. P4 slice b2 local adds `crates/ui-egui/src/state.rs` persistence under `<state>/pho-docs/ui/` (on Unix 0700 directory and 0600 atomic temp+rename files; other platforms use state-directory ACLs with Windows ACL hardening deferred; 16 KiB cap, symlink/oversize rejection + post-open dev/inode verification, validated absolute no-`./..` control-free paths with whitespace preserved, bounded recent/pinned 20 and actionable QAT 12 including empty-QAT sentinel, state paths excluded from recent, save-before-commit with status on error); bridge shutdown explicitly destroys doc/office, sends a flushed `bye` and calls `std::_Exit` to avoid third-party atexit/static teardown hangs after long ASan sessions; command search across registry/localized labels/shortcuts/disabled reasons with separated Ctrl+F; QAT customization, ribbon collapse and horizontal scroll overflow; status zoom slider 50–300% and Page Width/Fit Page/100% presets from real canvas size; local sample gallery/preview from bundled `sample/p0` regular files only; Inspect summary and truthful disabled Properties/Version History; Options first local set with remaining pages disabled and reasons; saved language applied at startup. P4c2 adds vertical ruler from page-height geometry, selection mini toolbar with plain-text Paste options, Word Count dialog, and a basic Font/Paragraph dialog using verified controls; Page Gaps and Go To remain disabled blockers. Deferred P4c3: editable metadata, richer Print preview/thumbnails, Styles manage/full Styles dialog, Cover/Blank Page, Format Painter, Go To/selection count/proofing, native pickers (R3 dependency decision if needed), page gaps/multi-page views, Columns/Breaks/Design presets, Outline/Draft/Web/Split views, extra panes/dialogs. P4 slice c1 adds `crates/ui-egui/src/versions.rs` snapshots under `<state>/pho-docs/versions/doc-<hash>/` (Unix 0700/0600, O_EXCL immutable regular files, 64 MiB/file cap, newest 10 per document/50 total pruning only app-owned oldest snapshots, symlink/control/traversal rejection and post-open dev/inode check; restore writes a unique sibling create_new copy and never overwrites the original after SourceChanged), persisted AutoSave local-recovery toggle/status with Saved/Modified/AutoSave/recovery draft display, Options Proofing (truthful disabled/no network)/Customize Ribbon (local hidden non-Home tabs applied live and persisted)/Trust Center (local security summary), Advanced/Add-ins probe-disabled, Read Mode (read-only canvas/chrome) and Focus (hidden chrome, editable) views; Outline/Draft were later completed in P4c3 as bounded read-only views; Web/Split remain disabled P5/P6 blockers. P4c3 adds Outline View and Draft View as bounded read-only text views built from the existing SelectAll+State ≤256 KiB extraction/collapse/restore-caret path (no heading levels/click navigation or fake draft layout), hiding ribbon edit chrome and clearing when Read/Focus is entered; Web Layout/Side-by-Side/Split remain disabled with blockers (split views P5/P6). Final parity matrix in UI-PLAN is the P4c3 closure snapshot; R3 decision memos `docs/R3-NATIVE-PICKER.*` and `docs/R3-RICH-CLIPBOARD.*` record dependency/licence/risk/test proposals without adding dependencies, and P4 gate is proposed accepted with documented blockers/debt. P5a bundles the five audited OFL fonts unmodified in `packaging/fonts/` (installed at `<install>/share/fonts/{pho-fonts.conf,truetype/pho/*,licenses}`) with `SHA256SUMS`, `SOURCE.txt` and `scripts/check-fonts.py` gate; launcher resolves bridge/program/fontconfig from exe-relative install layout with a debug-only cache fallback, `EngineConfig`/`CoreConfig` carry explicit `fontconfig`, and supervisor/core fail closed on missing/symlink config while always passing `SAL_NON_APPLICATION_FONT_USE=1` and explicit `FONTCONFIG_FILE`. P5a also records the measured cached-LO/UI headless baseline and accessibility audit in `docs/PERF.en/vi.md` (with Escape exit for Read/Focus/Outline/Draft). P5b Linux is implemented: `core/src/sandbox.hpp` applies a fail-closed Landlock filesystem allowlist, seccomp network-deny filter and `PR_SET_NO_NEW_PRIVS` before `lok_init_2`; `CoreConfig` defaults enforce 2 GiB Linux RSS monitoring, 1 GiB `RLIMIT_FSIZE` and 2 GiB session/profile quota (kill core process group only, zero limits fail closed), preserving timeout/2-crash recovery and blocking canvas input behind the recovery modal; macOS/Windows sandbox remain not implemented/tested (blocker, no fake), and P5c (3-OS packaging/licence bundles/workflows, manual a11y/contrast and release perf smoke) remains planned. Cached-LO 26.8.3.1 capability probe recorded in UI-PLAN §P4c1 (only TrackChanges enable-only; no non-interactive effect for References/Review/header-footer/page-number/symbol/equation/comments/spell/compare/restrict/GoToPage/Cover/Blank/FormatPainter/Styles; no proofing or selection-count callback).

## 9. Word 1:1 parity architecture direction (2026-12-21)

The architecture keeps the existing Rust/egui shell + C++ LOK bridge + engine/supervisor layering
(no rewrite justified by the independent review) and adds bounded layers before visual imitation:
split the `shell.rs` monolith into focused modules (chrome/ribbon/backstage/canvas/status/panes/
dialogs) while keeping the command registry as source of truth; introduce an explicit document
interface at the engine/UI boundary for pages/geometry, selection context, styles/headings and
object selection; and add a document fidelity regression layer. **Owner decision 2026-12-21:** Option A selected — a bounded 2–3 working-day Linux-first spike of a LOK
upgrade/patch or allowlisted UNO worker in separate branch `spike/uno-backend` (never merged; deliverable
`docs/BACKEND-SPIKE.en/vi.md` + evidence), adopting only after sandbox/license/negative/fixture gates;
B is fallback and C not selected. Pinned LOK 26.8.3.1 remains during the spike, no production pin/
dependency/workflow change is approved, and any later change is a separate R3 PR
([BACKEND-DECISION.en.md](BACKEND-DECISION.en.md)). Cloud/account/OneDrive/SharePoint/Copilot, Mail
Merge, Macros/VBA and Add-ins are definitively out of v1; native picker/rich clipboard/CI remain
separate unapproved R3 items.

P0.1 fidelity harness architecture: `fixtures/doc-fidelity/` (12 original files, 5 groups +
manifest + 16 golden page PNGs) and `scripts/fidelity-check.py` drive the cached C++ bridge over
stdio exactly like the app (isolated session/profile, sandbox required on Linux, env allowlist,
private files), validate paths/symlinks/hashes with negative tests, and check open → tile → PDF
render → edit → undo/redo → save → reopen structurally and visually. Artifacts stay local under
`target/fidelity/`; CI workflow wiring is R3 deferred. The fixed reference environment and 45-state
capture mapping are in [DESIGN-POLISH.en.md](DESIGN-POLISH.en.md) §7; roadmaps/acceptance are in
[UI-PLAN.en.md](UI-PLAN.en.md) §8. No new dependency/pin or platform behaviour was added.

## 10. UI theme/icon architecture (new Office look slice, 2026-12-21)

`theme.rs` owns explicit semantic palettes for Use-system/White/Dark Gray/Black/Colorful (plus Colorful accent strip), page-recolor tokens/transform and pinned craft-ui `ThemeDef`s; `state.rs` persists canonical theme key, `never_change_page_color` and `ribbon_display` in the existing private 0600 preferences file. `document.rs` transforms dark-page tile pixels deterministically without changing engine data. `icons.rs` maps all `UiIcon`s to monochrome SVG assets in `crates/ui-egui/icons/fluent/` (pinned Fluent UI System Icons commit, MIT license/notice/manifest, 132 generic 24 px regular/filled files for 136 mappings) and the original PHO Docs brand logo in `assets/brand/pho-docs.svg`, registered once with craft-ui `register_app_icons` and drawn through `IconSpec::svg` with theme ink/state tint (brand logo keeps its original colours); no new dependency, unsafe code or bundled Microsoft font/logo/screenshot. `scripts/check-icons.py` is part of `ui-check.sh`. Window frames default to an integrated app titlebar (`TitleBarPref::Integrated`, `PHO_DOCS_TITLEBAR` override; macOS `Inset` traffic lights and tiling-native policy preserved) with drag/double-click and 5 px edge-resize hit zones routed to own-viewport `ViewportCommand`s; `scripts/capture-live-window.py` captures exact-size live windows through XComposite for review evidence. Reusable document-independent Office chrome (caption buttons, AutoSave pill, titlebar search/account, ribbon surface/group/launcher/tab, Start/Backstage rail/chips/template cards/search table, modal dialog shell/options dialog, status labels) lives in `crates/ui-egui/src/office.rs` so Sheets/Presentations can reuse the same components or a later shared crate. The UI shell optionally pauses the backend worker prototype; production LOK/UNO and all R3 items remain unchanged/pending.
