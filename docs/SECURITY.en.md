# Threat model and security invariants

**Tiếng Việt:** [SECURITY.vi.md](SECURITY.vi.md)

**Updated:** 2026-12-17. **Status:** planned model, no source code yet. PHO Docs' threat model,
the invariants that must hold and the abuse-case groups to test. The working process is in
[SECURE-SDLC.en.md](SECURE-SDLC.en.md); report bugs per [`SECURITY.md`](../SECURITY.md);
architecture is in [ARCHITECTURE.en.md](ARCHITECTURE.en.md).

## 1. Assumptions

- The user runs the app on their own machine; local-first data, no account, no server.
- Documents opened from disk (ODT/DOCX/RTF/TXT), embedded objects/images, external links/`file://`/
  DDE/OLE, file names, IPC messages from the core process, `recent.json`/`settings.json` and
  recovery drafts are all **untrusted data**.
- The LibreOffice core is a large parser running in a separate process (`pho-docs-core`) that
  loads only the **session copy** of the user's document; its profile config disables macros,
  Java/Python scripting, external/remote link updates, DDE/OLE, `file://` and file locking
  (`UseLocking=false`). Macros never run in PHO Docs.
- Code-writing agents (AI) are untrusted contributors: least privilege, every change through
  mechanical gates and human review.

## 2. Threat surface

| Surface | Main threats | Required controls |
|---|---|---|
| Documents and files (`pho-docs-core`, `crates/core`, `engine`) | path traversal, symlink, FIFO, reparse point, TOCTOU, overwriting outside the chosen file, data loss, embedded macros/scripts, `file://`/DDE/OLE/external links, hostile hyperlinks, archive/XML bombs | one containment helper (lexical check: absolute/no `..`; open `O_NOFOLLOW` first, no `canonicalize()` before open), Rust opens the chosen path first on Unix with `O_RDONLY | O_NOFOLLOW | O_NONBLOCK | O_CLOEXEC` (Windows: refuse reparse points/`FILE_FLAG_OPEN_REPARSE_POINT`), checks `S_ISREG` + size cap on that same handle, records the baseline + copies the document into the session dir from that same handle, core loads only that copy and exports only into the session dir, file locking off (`UseLocking=false`); at save Rust freshly opens the destination with `O_NOFOLLOW | O_NONBLOCK | O_CLOEXEC` + `S_ISREG` check (Windows: refuse reparse points) to compare `SourceChanged` (Unix dev/ino/size/mtime; Windows file-index/size/mtime or content hash) + temp + atomic rename; macros/scripts off, no auto-fetch, hyperlinks `http`/`https` only after confirmation, size caps, recovery drafts |
| IPC and LOK bridge (`crates/protocol`, `pho-docs-core`) | malformed/oversized frames, integer overflow, oversized tiles, version mismatch, core crash/hang, `.uno:*` command outside the allowlist, abnormal args, pipe deadlock | version handshake, caps on size/tile count/command count + bounded queues, `.uno:*` allowlist + arg schema inside the bridge, timeout, process group + kill tree, core restart + recovery, paths restricted to user-chosen file/session/state |
| External process (`crates/core`, `pho-docs-core`) | running unintended commands, failing to kill the tree, inheriting the user's profile/env, network access, trojaned system binary | own process group, separate argv (no shell), per-instance profile `<state>/pho-docs/lo-profile/<id>/`, env allowlist on spawn + `TMPDIR`/`TEMP`/`TMP`/`HOME` pinned to the session dir, per-OS sandbox denying network (Linux Landlock/seccomp + deny network; macOS seatbelt `deny network`; Windows Job Object + AppContainer/Restricted Token — evaluated in P0), path/integrity check for a system LibreOffice fallback, cancel/timeout kills the whole group |
| User storage (`recent.json`, `settings.json`, recovery) | symlink/FIFO/overwrite, file-permission leaks, size growth, crash loop from a draft | 0600/0700, atomic writes, caps (≤ 64 MiB per draft, ≤ 256 MiB total), cleanup on clean close/autosave off, breaker after 2 consecutive crashes stops auto-reopen and asks the user, over cap → no draft + warning, never read symlinks/FIFOs |
| Network/AI | sending document content out, leaking keys | no hidden network; request must be previewed + confirmed; hyperlinks `http`/`https` only after confirmation; AI outside v1; when added, keys only from env and never stored/logged |
| Single-instance handoff (`apps/pho-docs`) | another user/spoofed sender passing paths, malformed/oversized frames, traversal/symlink/FIFO paths | per-user-only channel (macOS open-file event; Unix domain socket `0600`; Windows named pipe per-user DACL + `PIPE_REJECT_REMOTE_CLIENTS`), length framing + size cap, received paths must be absolute, without `..`/`.`, with an allowed document extension (ODT/DOCX/RTF/TXT), not inside `<state>/pho-docs/` (lexical check with OS separator/case normalisation, reject non-canonical Windows `\\?\`/`\\.\`/UNC/drive-relative forms), then opened directly with `O_NOFOLLOW | O_NONBLOCK | O_CLOEXEC` + `S_ISREG` + size cap (Windows: refuse reparse points), no `canonicalize()` before open; after open, verify from the checked handle/parent directory that the file is not under `<state>/pho-docs/` |
| UI/a11y | stuck focus, untranslated strings, core crash losing drafts | AccessKit tests, ui-check + i18n check, core in its own process, recovery |
| Supply chain | banned licences (GPL/LGPL/AGPL) in project code, drifting LibreOffice version, CVEs | A2/A3/A5: pin and bundle; P0 licence audit of LibreOffice + third-party components (exclude GPL, LGPL dynamic link + notice + source, MPL-2.0 source notice); dependency check in CI at scaffold; pin changes are separate R3 PRs |

## 3. Invariants

1. No `unsafe` in Rust (`unsafe_code = "forbid"`); all FFI lives in the C++ bridge `pho-docs-core`.
2. No secrets stored or logged.
3. Never delete user data by itself: every file write is atomic; Rust opens the user's path first
   on Unix with `O_RDONLY | O_NOFOLLOW | O_NONBLOCK | O_CLOEXEC` (Windows: refuse reparse points),
   checks `S_ISREG` + size cap on that same handle, records the baseline and copies the session
   copy from that same handle; the core reads only the session copy and exports only into the
   session dir, Rust writes the destination file; if the on-disk file changed externally, refuse
   overwrite (`SourceChanged`: baseline recorded at open; at save freshly open the destination with
   `O_NOFOLLOW | O_NONBLOCK | O_CLOEXEC` + `S_ISREG` check (Windows: refuse reparse points) and
   compare the baseline, never hold a handle across the session — Unix dev/ino/size/mtime;
   Windows file-index/size/mtime through a safe crate or content hash; update the baseline after
   atomic rename); closing/overwriting needs confirmation; recovery drafts have a crash-loop
   breaker (2 consecutive crashes → ask the user), a total cap, cleanup on clean close/autosave
   off, and over-cap documents get no draft + a warning.
4. Every read/write path comes from a file the user chose or the state folder (session/recovery);
   check lexical containment (absolute/no `..`); open with `O_NOFOLLOW` first then verify, no
   `canonicalize()` before open; never treat a symlink/FIFO/reparse point as a valid file. The
   core never opens the user's file directly and never creates `.~lock.*` in the user's folder.
5. Macros and Java/Python scripting never run; external links, `file://`, DDE/OLE and remote link
   updates are not auto-fetched; hyperlinks open `http`/`https` only after user confirmation.
6. Network only when the user asks and has seen the request; IPC only over stdio, no network port;
   the single-instance file channel is per-user only (macOS open-file event; Unix domain socket
   `0600`; Windows named pipe per-user DACL + `PIPE_REJECT_REMOTE_CLIENTS`), length-framed with a
   size cap; received paths must be absolute, without `..`/`.`, with an allowed document
   extension (ODT/DOCX/RTF/TXT), not inside `<state>/pho-docs/` (lexical check with OS
   separator/case normalisation, reject non-canonical Windows `\\?\`/`\\.\`/UNC/drive-relative forms),
   then opened directly with `O_NOFOLLOW | O_NONBLOCK | O_CLOEXEC` + `S_ISREG` + size cap
   (Windows: refuse reparse points), no `canonicalize()` before open; after open, verify from the
   checked handle/parent directory that the file is not under `<state>/pho-docs/`.
7. Every child process runs in its own process group, spawned with an env allowlist (filter
   `LD_PRELOAD`, `LD_LIBRARY_PATH`, `DYLD_*`, `UNO_PATH`, `URE_BOOTSTRAP`, `HOME`, `HTTP_PROXY`,
   `JAVA_HOME`, `PYTHONPATH`) and `TMPDIR`/`TEMP`/`TMP`/`HOME` pinned to the session dir;
   cancel/timeout kills the whole group; the per-OS sandbox denies network (Linux Landlock/seccomp
   + deny network; macOS seatbelt `deny network`; Windows Job Object + AppContainer/Restricted
   Token — evaluated in P0; Landlock alone does not block network).
8. Every input has a cap (file, IPC, tile, bounded IPC queues/backpressure to avoid pipe deadlock,
   recent/settings, recovery; exact caps settled in P2).
9. Licence: PHO Docs code (Rust, C++, docs) is `MIT OR Apache-2.0` with no GPL/LGPL/AGPL linked;
   P0 audits LibreOffice + bundled component licences — exclude GPL components from the bundled
   runtime, handle LGPL (dynamic link + notice + source), provide the MPL-2.0 source notice for
   distributed binaries and publish modified MPL files.
10. No Microsoft assets or trademarks; original icons via `craft-ui`.
11. UI behaviour changes pass the `scripts/ui-check.sh` ratchet and have i18n strings.

## 4. Abuse cases by surface (negative tests required when touched)

- **Documents/IO:** names with `..`/absolute paths; symlink/FIFO files; file replaced by a symlink
  between metadata check and read; file growing between check and read; on-disk file changed between
  open and save (`SourceChanged` TOCTOU: open the path first on Unix with `O_RDONLY | O_NOFOLLOW |
  O_NONBLOCK | O_CLOEXEC` + `S_ISREG` check (Windows: refuse reparse points) — a FIFO must not
  hang it — check size cap on that same handle then copy the session copy from that same handle;
  baseline recorded at open; at save freshly open the destination with `O_NOFOLLOW | O_NONBLOCK |
  O_CLOEXEC` + `S_ISREG` check (Windows: refuse reparse points) and compare, never hold the fd
  across the session — detects a file replaced by atomic rename; Unix dev/ino/size/mtime, Windows
  file-index/size/mtime or content hash); LibreOffice attempting to
  create `.~lock.*` in the user's folder (must not happen — it loads only the session copy with
  `UseLocking=false`); macro or
  Java/Python script documents (must not run); `file://`/DDE/OLE/external link/remote link update
  (not auto-fetched); hyperlink click `file://`/`smb://`/unknown scheme (blocked; `http`/`https`
  must ask); documents over the size cap; case-variant duplicate names; zip/XML bomb filling
  `TMPDIR`/RAM (memory/temp caps + cleanup).
- **IPC/bridge:** missing/wrong-length/oversized frames; version mismatch; `.uno:*` command not in
  the allowlist or args failing the schema; oversized tile/too many tiles; core crash mid-load/save;
  core hang with no reply (timeout + kill); core flooding callbacks causing pipe deadlock (bounded
  queues, reader thread); core sending a path outside the user-chosen file/session dir.
- **Process/cancel:** cancel/timeout while the core runs; missing kill; core spawning children (no
  orphan processes left); profile not writable; dangerous env (`LD_PRELOAD`, `LD_LIBRARY_PATH`,
  `DYLD_*`, `UNO_PATH`, `URE_BOOTSTRAP`, `HOME`, `HTTP_PROXY`, `JAVA_HOME`, `PYTHONPATH`) filtered;
  `TMPDIR`/`TEMP`/`TMP`/`HOME` not pointing outside the session dir; core attempting network
  (sandbox blocks: Linux Landlock/seccomp + deny network, macOS seatbelt, Windows Job Object +
  AppContainer/Restricted Token); system LibreOffice at a wrong path/bad checksum (refused).
- **Single-instance handoff:** another user/spoofed sender passing paths (bad DACL/socket
  `0600`); missing/oversized frames; relative/`..`/`.` paths, odd extensions, or paths inside
  `<state>/pho-docs/`; non-canonical Windows forms (`\\?\`, `\\.\`, UNC, drive-relative); symlinked parent
  directory pointing into `<state>/pho-docs/` (post-open check must refuse); symlink/FIFO/reparse
  points; size over cap; FIFO does not hang (`O_NONBLOCK` + `S_ISREG`); no `canonicalize()` before
  open.
- **Stores:** `recent.json`/`settings.json`/recovery as symlink/FIFO/corrupt/oversized; write
  failure mid-rename; recovery causing a crash loop (after 2 crashes stop auto-reopen, ask the
  user); draft over the total cap; autosave off/clean close must clean drafts.
- **Clipboard:** pasting HTML/RTF with tracking pixels/large images/over cap (filter/limit before
  it enters the document).
- **UI:** missing i18n strings; control with no AccessKit name; focus trapped in a dialog; closing
  an unsaved window without asking.

## 5. Known improvements

No source code yet. Update this section after every review and at the quarterly review.
