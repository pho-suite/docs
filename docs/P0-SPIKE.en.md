# P0 spike report — LibreOfficeKit

**Tiếng Việt:** [P0-SPIKE.vi.md](P0-SPIKE.vi.md)

**Updated:** 2026-12-18. **Status:** P0 ran on Linux x86-64; no product source yet. This report
records the spike for [BUILD-PLAN.en.md](BUILD-PLAN.en.md) P0: whether LOK can be the PHO Docs
processing core, initial performance numbers, and findings that feed the plan/architecture.

## 1. Verdict

**Conditional go** for direction A1 (LOK through a separate bridge process): LibreOffice
26.8.3.1 works embedded through `libreofficekit_hook_2` with all four sample formats
(ODT/DOCX/RTF/TXT), tile rendering, text editing (including Vietnamese via `ExtTextInput`),
selection/copy/paste, ODT save and PDF export, and multiple documents in one process. **Not a
full Go yet:** P0 gates remain open — licence audit for a minimal package set (§5), a core
kill/restart test (not run), network sandbox could not be measured in this environment, full key
mapping/IME (Telex/VNI) remains P2 work, and the 3-OS survey has not run.

## 2. Environment and method

- Linux x86-64 with a display (`DISPLAY=:1`, Wayland); no system LibreOffice installed.
- Official **LibreOffice 26.8.3** package (build 26.8.3.1, `BuildId`
  `861effc5289d539f15c4c18d1ba8579ffd78728b`), x86-64 deb tarball from
  `download.documentfoundation.org`, official SHA-256
  `e7cd3538e85818ff9dd9bb65386769fde927011242aace5a144989f4000dcabf` — verified.
- 42 `.deb` packages extracted into a local prefix `/tmp/pho-docs-p0/lo/root` (`dpkg-deb -x`), no
  system install; `ldd libmergedlo.so` had no missing libraries.
- LibreOfficeKit headers from tag `libreoffice-26.8.3.1` (`include/LibreOfficeKit/*.h`), compiled
  with `-DLOK_USE_UNSTABLE_API`; spike code in `spike/p0-lok/` (`lok_spike.cpp`, `probe2.cpp`,
  `probe3.cpp`).
- Process ran with the minimal env: `PATH`, `LANG`/`LC_ALL`/`LC_CTYPE`, `TZ`; `HOME`, `TMPDIR`,
  `TEMP`, `TMP`, `XDG_CACHE_HOME`/`XDG_CONFIG_HOME`/`XDG_DATA_HOME`/`XDG_STATE_HOME` pointed into
  the session dir; profile passed explicitly as file URL
  `file:///tmp/pho-docs-p0/session/run1/profile/run1`.
- LOK init: `lok_init_2(<prefix>/program, <profile file URL>)`; `lok_init_2` needs the `program`
  directory (passing the install root made it look for `libmergedlo.so` in the wrong place).
- Original fixtures are in [`sample/p0/`](../sample/p0/README.en.md) with `SHA256SUMS`.

## 3. Measurements

| Format | Load (ms) | Tile mode | Paint 512×512 (ms) | Non-zero pixels (of 262144) | Save ODT (ms) | PDF export (ms) |
|---|---|---|---|---|---|---|
| ODT | 111 | 1 = `LOK_TILEMODE_BGRA` | 10 | 246344 | 166 | 5 |
| DOCX | 21 | 1 = BGRA | 5 | 247131 | 158 | 4 |
| RTF | 18 | 1 = BGRA | 3 | 247120 | 159 | 3 |
| TXT | 8 | 1 = BGRA | 3 | 247428 | 151 | 3 |

- First `lok_init_2`: **1291 ms**. Page size from `getDocumentSize`: 12808×16408 (twips, A4).
- Non-zero pixel counts only prove a tile rendered (not empty); they do **not** prove the correct
  BGRA/RGBA channel order or glyphs — a reference-bitmap comparison is P2 work, not checked here.
- Exported PDF is valid (`%PDF-1.7`), 10–23 KB; the saved ODT reopens and keeps all three original
  paragraphs (checked in the saved `content.xml`; DOCX is saved to a real ODT, not a renamed DOCX).
- `setClipboard` + `getClipboard`: `set=1 get=1 count=1`; `paste("text/plain;charset=utf-8",
  "PASTED-TOKEN")` returned `true` and the saved content contains the token.
- Selection: `getTextSelection` returns null before selecting; after `.uno:SelectAll` it returns
  all three paragraphs (123 UTF-8 bytes, Vietnamese included) — usable as the canvas text-reading
  fallback.
- `ExtTextInput`: `postWindowExtTextInputEvent(doc, 0, LOK_EXT_TEXTINPUT, "xin chào")` +
  `LOK_EXT_TEXTINPUT_END` inserted the expected "xin chào" into the saved document.
- `.uno:SelectAll` + `.uno:Bold` with JSON args `{"Bold":{"type":"boolean","value":"true"}}`
  produced the expected bold text spans in the saved ODT; callbacks `LOK_CALLBACK_STATE_CHANGED`
  fired `.uno:SelectionMode`, `.uno:StateWordCount` ("17 words, 114 characters") and
  `.uno:StateAccessibilityCheck`. No `.uno:Bold` state callback was observed in this run.
- Multiple documents in one process: ODT + DOCX loaded and `paintTile`d (256×256) in the same
  `lok_init`.
- Lock files: no `.~lock.*` or `*lock*` in the session dir after load/save (still set
  `UseLocking=false` in the real profile).
- Profile: the profile tree was created exactly at the explicit URL (`<…>/profile/run1/...`);
  `HOME` only had an empty `.config`, no LibreOffice profile.

## 4. Technical findings

- **IME API name:** the 26.8.3.1 header has no `postExtTextInputEvent`; the API is
  **`postWindowExtTextInputEvent(doc, windowId, eventType, text)`**, where `eventType` is one of
  `LOK_EXT_TEXTINPUT`, `LOK_EXT_TEXTINPUT_POS`, `LOK_EXT_TEXTINPUT_END` (one value per call —
  sequential 0/1/2 values, not a bitmask). Names fixed in `docs/ARCHITECTURE.*` and
  `docs/BUILD-PLAN.*`.
- **`getTileMode()` returned 1 = `LOK_TILEMODE_BGRA`** on Linux; the bridge must pass this pixel
  format to the UI, not assume RGBX/RGBA.
- **`getCommandValues` returned null** for the tried `.uno:Selection`, `.uno:StateBold`,
  `.uno:WordCount`, `.uno:StateWordCount`, `.uno:StatePageNumber`, `.uno:CurrentPage` in Writer.
  State/word counts arrive through `LOK_CALLBACK_STATE_CHANGED`; the UI should use callback
  payloads as the toggle/word-count source.
- **Accessibility:** LOK has a partial API: `setAccessibilityState(viewId, true)`,
  `getA11yFocusedParagraph()` (JSON with `content`, `position`, `start`, `end`,
  `listPrefixLength`), `getA11yCaretPosition()`, and `LOK_CALLBACK_A11Y_*` callbacks; no full
  accessible-tree dump API. The text fallback (SelectAll/getTextSelection + AccessKit text) is
  needed; `getSelectionTypeAndText` returned 0/null in this attempt.
- **`postKeyEvent` with raw char codes does not type text** (`X`/`Y`/`Z` did not appear in the
  saved ODT). Proper virtual-key/char-code mapping (and Telex/VNI composition) needs P2 work;
  `ExtTextInput` is the working path for composed text.
- **Explicit profile:** `lok_init_2` accepted the file URL profile and used that directory; on
  Linux it did not create a profile under `HOME`.
- **Official package licences:** the full tarball has 42 debs including Python core,
  `access2base.py`, `scriptforge.py`, and extensions; `LICENSE.html` mentions GPL/AGPL licences
  (rough counts: 68 "GNU General Public License", 4 "GNU Affero General Public License"). Because
  A5 excludes **GPL** components from the bundled runtime (LGPL only with dynamic link + notice +
  source; MPL-2.0 needs the source notice), **the full tarball cannot be bundled**; select a
  minimal package set, drop extensions/Python/scripts, and do a from-scratch audit before P5.
- **Sandbox:** `unshare -n` is not permitted in this environment (`Operation not permitted`), so
  network denial/Landlock/Job Object remain plan-only; verify in P5/a capable host.

## 5. Next steps

- **Still open in P0:** licence/third-party audit for a minimal runtime package set (no
  GPL/AGPL), core kill/restart test, network-sandbox verification on a capable host, 3-OS survey
  (macOS/Windows not run), `postKeyEvent` mapping, and the multi-window stack decision (eframe
  viewports vs `craft-window`).
- **P1/P2:** scaffold Rust per `BUILD-PLAN`, feed these findings into the C++ bridge
  (`-env:UserInstallation`, `postWindowExtTextInputEvent`, `getTileMode`, state callbacks,
  `UseLocking=false`, `.uno:*` allowlist), add the negative tests from SECURITY §4.

## 6. Licence decision (2026-12-18)

PHO Docs code stays **`MIT OR Apache-2.0`** (A5); the project is not switching to GPL/AGPL. The
full official LibreOffice tarball is not bundled as-is; P0 must pick a minimal package set
(required core/writer) and audit it to exclude GPL/AGPL components, manage LGPL (dynamic link +
notice + source) and the MPL-2.0 source notice. Revisit the licence decision only if the audit
shows core/writer cannot work without a GPL/AGPL component; then consider GPL-3.0 for the whole
combined work (AGPL-3.0 only if a network service is planned later).
