# PHO Docs architecture

**Tiếng Việt:** [ARCHITECTURE.vi.md](ARCHITECTURE.vi.md)

**Updated:** 2026-12-18. **Status:** planned architecture, no source code yet. Components, data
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
   Bundled fonts follow A6: OFL 1.1/Apache-2.0 licence texts, copyright notices, reserved-name
   compliance and pinned release + checksum, never Microsoft proprietary or GPL/LGPL/AGPL fonts.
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
  one core per document settled in P2 (A4); P0 tests multiple documents in one LOK process.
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
and clipboard go through LOK commands; for clipboard, Rust/the bridge inspects and sanitises
HTML/RTF payloads before they enter the document (strip external refs/`file://`, size/image caps)
— the raw OS clipboard is never forwarded directly to `.uno:Paste`.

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

Document viewports restore placement with `pho_behavior::placement::place` and the connected
monitors. With a saved position, the position is kept only when the top strip overlaps one monitor
by at least min(64 pt, width) × min(64 pt, height) (8 px slack per axis) and the fitted size is
unchanged; otherwise the target is the monitor with the greatest qualifying top-strip overlap,
else the window's saved monitor, else the monitor showing most of the window's area (nearest on
a tie), else the primary, with size clamped to usable area/min. Without a saved position, target
is the saved monitor key, else the caller's home monitor (primary when none) — no area/nearest
step. Position is dropped when `Defaults::no_position` is set (the runtime sets it from
`window_positions()`, e.g. Wayland); fullscreen returns only with `restore_fullscreen`. The eframe
root shell window is created before monitors are known and passes none, so `place` leaves its
position unchecked; once monitors are known `fit_first` maximizes it on non-macOS when
`desktop::fits` estimates its saved outer size does not fit (full monitor size minus the 48 pt
taskbar estimate, Normal windows only), but the app must still re-place the position (P1/P3).
With the hardened store below, the runtime flushes changed placement at most once per second;
the app adds a final flush on quit.

## 4. Storage (planned)

| Data | Location | Notes |
|---|---|---|
| User documents | folder the user chose | never deleted automatically; Rust writes temp (`O_CREAT\|O_EXCL\|O_NOFOLLOW`, 0600, preserve metadata on overwrite, `fsync` file + dir) + atomic exchange/no-replace publish |
| Session export | `<state>/pho-docs/session/<id>/` | 0700, copy of the user file + core temp files, ≤ 512 MiB per session, ≤ 1 GiB total; cleaned on close/startup |
| Recovery drafts | `<state>/pho-docs/recovery/<hash>/` | 0700, ≤ 64 MiB per draft, total ≤ 256 MiB; removed only after successful save or explicit user discard (autosave off only stops new drafts; never evict silently — over cap refuses the new draft + warning); refuse symlink/FIFO |
| Recent | `<state>/pho-docs/recent.json` | 0600, atomic write, ≤ 2 MiB, refuse symlink/FIFO |
| Settings | `<state>/pho-docs/settings.json` | 0600, atomic write, ≤ 1 MiB, refuse symlink/FIFO |
| Window placement | `<state>/pho-docs/window.json` | non-sensitive geometry only; persistence requires a hardened `pho_window::restore::Store` supplied by a new craft-libs rev (R3 prerequisite; pinned rev's `Store::at` reopens by path, follows symlinks, blocks on FIFO, reads unbounded and keeps mode; `Store::in_memory()` is the interim and writes nothing — do not call `Store::at`). Hardened read: Unix open `O_RDONLY\|O_NOFOLLOW\|O_NONBLOCK\|O_CLOEXEC`, `fstat` `S_ISREG`, mode 0600 (wider → refuse and ignore), `st_size` + bounded read ≤ 64 KiB on that handle; Windows `FILE_FLAG_OPEN_REPARSE_POINT`, refuse reparse points/non-regular, DACL granting access only to current user/system, bounded read ≤ 64 KiB. Hardened write: same-dir temp `O_CREAT\|O_EXCL\|O_NOFOLLOW` 0600 (Windows user-only DACL) + fsync file + atomic rename + fsync parent dir, unlink temp on failure, verify resulting Windows DACL, never follow a destination link; parse the same JSON placement schema; use the state folder, not the default config folder |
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
  `PYTHONPATH`, `USERPROFILE`, `APPDATA`).
- Every child process runs in its own group; cancel/timeout kills the whole group; the per-OS
  sandbox denies network (Linux Landlock/seccomp + deny network; macOS seatbelt `deny network`;
  Windows Job Object + AppContainer/Restricted Token — evaluated in P0).
- Core resource limits: memory cap enforced on actual RSS (Linux cgroup `memory.max`/RSS monitor,
  Windows Job Object memory limit; initial 2 GiB, tuned in P2; `RLIMIT_AS` only as a generous
  fallback because LibreOffice maps large virtual address space), per-file write cap
  (`RLIMIT_FSIZE`), and runtime enforcement of the session quota (monitor; kill core + clean when
  exceeded).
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
| A4 | One native window per document, Office-style; shared core vs per-document settled in P2 | Office-like, side-by-side/two monitors work. Approved 2026-12-17 |
| A5 | PHO Docs code licensed `MIT OR Apache-2.0`; no GPL/LGPL/AGPL linked into project code; bundled LibreOffice runtime per P0 audit (exclude GPL, LGPL dynamic link + notice + source, MPL/CPL/CC-BY-SA/BSD/ICU/Apache/OpenLDAP notices per P0-SPIKE §7) | Matches PHO Typeset, craft-libs and egui; works with LibreOffice MPL-2.0; keeps licence flexibility. Approved 2026-12-17 |
| A6 | Bundle audited open-source Office-compatible fonts under OFL 1.1 or Apache-2.0 only (Selawik OFL 1.1, Carlito OFL 1.1, Liberation 2.x OFL 1.1, Caladea with its pinned release matching licence — OFL 1.1 current, Apache-2.0 in LO 26.8.3.1; licence texts, copyright notices, reserved-name rules, release + checksum pin) with system fonts as fallback; never bundle Microsoft proprietary fonts or GPL/LGPL/AGPL fonts (`libobasis26.8-ooofonts` stays excluded) | Closer Office typography on all OSes and legally redistributable; avoids proprietary/copyleft font obligations. Approved 2026-12-18 |
| A7 | Use `craft-window` alongside eframe/winit viewports for one native window per document: titlebar/frame policy (`ui`), `WindowList`/`WindowMenu` bookkeeping, macOS native menu (`appkit`), placement restore; not a window-creation API | Matches A4 and PHO Typeset; provides multi-window bookkeeping, Window menu and restore without hand-rolling them; native windows themselves are eframe/winit viewports. Approved 2026-12-18 |

## 8. Technical debt

No source code yet. Record known debt and limits from P0 onward.
