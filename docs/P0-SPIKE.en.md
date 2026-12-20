# P0 spike report — LibreOfficeKit

**Tiếng Việt:** [P0-SPIKE.vi.md](P0-SPIKE.vi.md)

**Updated:** 2026-12-20. **Status:** P0 ran on Linux x86-64; no product source yet. This report
records the spike for [BUILD-PLAN.en.md](BUILD-PLAN.en.md) P0: whether LOK can be the PHO Docs
processing core, initial performance numbers, and findings that feed the plan/architecture.

## 1. Verdict

**Conditional go** for direction A1 (LOK through a separate bridge process): LibreOffice
26.8.3.1 works embedded through `libreofficekit_hook_2` with all four sample formats
(ODT/DOCX/RTF/TXT), tile rendering, text editing (including Vietnamese via `ExtTextInput`),
selection/copy/paste, ODT save and PDF export, and multiple documents in one process. **Not a
full Go yet:** P0 gates remain open — final SBOM/legal review (blocked; §7.1–§7.2: no supplier
SBOM/legal sign-off, help/numbertext notices remain, 2A/2B glyph fallback still fails after adding OFL fonts; MariaDB connector
and OpenSymbol removed in the stripped baseline) for the provisional 6-package Linux set (§7;
font policy A6 decided: bundle audited open-source Office-compatible fonts under
OFL 1.1/Apache-2.0, never Microsoft proprietary or GPL/LGPL/AGPL fonts), product core
bridge kill/restart (standalone LOK worker verified in
§8), full Telex/VNI composition in the UI (`postKeyEvent` Unicode mapping is verified in §9),
and the 3-OS survey has not run. A7 is decided (`craft-window` for frame policy/bookkeeping/
restore alongside eframe/winit viewports), planned for P1–P3 and not tested here. Linux seccomp network sandbox is verified in §10; Landlock/filesystem and
macOS/Windows sandbox checks remain P5 work.

## 2. Environment and method

- Linux x86-64 with a display (`DISPLAY=:1`, Wayland); no system LibreOffice installed.
- Official **LibreOffice 26.8.3** package (build 26.8.3.1, `BuildId`
  `861effc5289d539f15c4c18d1ba8579ffd78728b`), x86-64 deb tarball from
  `download.documentfoundation.org`, official SHA-256
  `e7cd3538e85818ff9dd9bb65386769fde927011242aace5a144989f4000dcabf` — verified.
- 42 `.deb` packages extracted into a local prefix `/tmp/pho-docs-p0/lo/root` (`dpkg-deb -x`), no
  system install; `ldd libmergedlo.so` had no missing libraries on this host; about 67 system libraries were resolved from the host, not bundled (§7).
- LibreOfficeKit headers from tag `libreoffice-26.8.3.1` (`include/LibreOfficeKit/*.h`), compiled
  with `-DLOK_USE_UNSTABLE_API`; spike code in `spike/p0-lok/` (`lok_spike.cpp`, `probe2.cpp`,
  `probe3.cpp`, `lok_worker.cpp`, `supervisor_spike.py`, `probe_keys.cpp`, `probe_sandbox.cpp`,
  `probe_glyphs.cpp` with `check_glyphs.py` and `glyphs.odt`/`glyphs-focused.odt`).
- Process ran with the minimal env: `PATH`, `LANG`/`LC_ALL`/`LC_CTYPE`, `TZ`; `HOME`, `TMPDIR`,
  `TEMP`, `TMP`, `XDG_CACHE_HOME`/`XDG_CONFIG_HOME`/`XDG_DATA_HOME`/`XDG_STATE_HOME` pointed into
  the session dir; profile passed explicitly as file URL
  `file:///tmp/pho-docs-p0/session/run1/profile/run1`.
- LOK init: `lok_init_2(<prefix>/program, <profile file URL>)`; `lok_init_2` needs the `program`
  directory (passing the install root made it look for `libmergedlo.so` in the wrong place).
- Original fixtures are in [`sample/p0/`](../sample/p0/README.en.md) with `SHA256SUMS`.

## 3. Measurements

Measurements below are from the full 42-package extraction (baseline); the 6-package minimal-set
run is in §7.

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
- Lock files: loading creates `.~lock.source.odt#` inside the session dir next to the copy (not
  in the user's folder); destroying the document removes it. SIGKILL/SIGSTOP-kill leaves the
  lock/profile in that instance's session dir for startup cleanup; the real profile sets
  `UseLocking=false`.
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
- **`postKeyEvent` mapping verified (§9):** text is inserted from a nonzero Unicode codepoint
  in `nCharCode` (`'X'`=88, `'à'`=U+00E0); `nKeyCode`=0 is the recommended value but does not
  gate insertion (`'X'` with key code 88 also inserts `XXX`), while `nCharCode`=0 with a real
  VCL key code (`KEY_X`=535) inserts nothing. Events are asynchronous
  (`SfxLokHelper::postKeyEventAsync`), so the queue must be pumped (`paintTile`/event loop or
  unipoll `runLoop`) before reading back. Vietnamese precomposed codepoints insert correctly
  ("Xin chào " after AutoCorrect capitalizes the sentence start). `postWindowKeyEvent` with
  window id 0 did not insert in this spike. Telex/VNI composition stays client/OS-IME-side (or
  `postWindowExtTextInputEvent`); full UI composition is P2 work.
- **Explicit profile:** `lok_init_2` accepted the file URL profile and used that directory; on
  Linux it did not create a profile under `HOME`.
- **Official package licences:** the full tarball has 42 debs including Python core,
  `access2base.py`, `scriptforge.py`, and extensions; `LICENSE.html` mentions GPL/AGPL licences
  (rough counts: 68 "GNU General Public License", 4 "GNU Affero General Public License"). Because
  A5 excludes **GPL** components from the bundled runtime (LGPL only with dynamic link + notice +
  source; MPL-2.0 needs the source notice), **the full tarball cannot be bundled**; select a
  minimal package set; drop extensions and the Python core; then satisfy A5 across the remaining
  scripts and libraries recorded in §7 — LGPL dynamic-link + notice + source (decision 1A removes
  the statically linked MariaDB connector, §7.2; no relink planned), MPL/MPL-1.1/CPL/CC-BY-SA
  3.0/MIT-style/OpenLDAP/BSD/ICU notices and MPL/CPL source notices, Apache-2.0 NOTICE — and complete the final SBOM/legal
  review for the provisional Linux 6-package set as the P0 exit gate. Font policy A6 allows
  bundling audited open-source Office-compatible fonts (Selawik/Carlito/Caladea/Liberation-class
  OFL 1.1/Apache-2.0) but never Microsoft proprietary or GPL/LGPL/AGPL fonts.
- **Sandbox:** unprivileged seccomp network denial works on this Linux host and LOK still loads,
  paints and exports PDF with the filter active (§10); `unshare -n` is not permitted here
  (`Operation not permitted`). Landlock/filesystem confinement and macOS/Windows sandboxes remain
  P5 integration work.

## 5. Next steps

- **Still open in P0:** final SBOM/legal review (including A6/2B font audit; blocked, §7.1–§7.2)
  for the provisional 6-package Linux set (§7; use the stripped baseline in §7.2), product core
  bridge kill/restart (spike worker verified
  in §8), and 3-OS survey (macOS/Windows not run).
  Linux network seccomp is verified (§10); Landlock/filesystem and macOS/Windows sandbox
  integration is P5.
- **P1/P2/P3:** scaffold Rust per `BUILD-PLAN`; wire `craft-window` (A7: frame policy in P1,
  `WindowList` with document windows in P2, `WindowMenu`/smoke test in P3; eframe/winit viewports
  create the windows) and hardened-persistence `craft-window` placement store in P1 (R3 craft-libs
  prerequisite; `Store::in_memory()` until then); feed these
  findings into the C++ bridge (`-env:UserInstallation`, `postWindowExtTextInputEvent`,
  `getTileMode`, state callbacks, `UseLocking=false`, `.uno:*` allowlist), add the negative tests
  from SECURITY §4.

## 6. Licence decision (2026-12-18)

PHO Docs code stays **`MIT OR Apache-2.0`** (A5); the project is not switching to GPL/AGPL. The
full official LibreOffice tarball is not bundled as-is; the provisional 6-package Linux set is
trialled provisionally in §7 (selection locked only after the §7 SBOM/legal review and P5
repackaging) and the P0 exit gate requires its final SBOM/legal review with the obligations
recorded there (LGPL dynamic-link + notice + source; decision 1A removes the static MariaDB
connector, §7.2 — no relink; MPL/MPL-1.1/CPL/CC-BY-SA/Apache/BSD/ICU notices and source notices). Font policy A6
allows bundling audited open-source Office-compatible fonts (Selawik/Carlito/Caladea/Liberation
OFL 1.1/Apache-2.0) and never Microsoft proprietary or GPL/LGPL/AGPL fonts. Revisit
the licence decision only if the audit shows core/writer cannot work without a GPL/AGPL
component; then consider GPL-3.0 for the whole combined work (AGPL-3.0 only if a network service
is planned later).

## 7. Minimal package-set audit (2026-12-18)

Checked the official 42-package tarball and tried a minimal Writer + LOK set:

| Package | Deb | Role |
|---|---|---|
| `libreoffice26.8-ure` | 12.4 MiB | URE runtime |
| `libobasis26.8-core` | 88.1 MiB | core, `libmergedlo.so`, shared config |
| `libobasis26.8-writer` | 3.7 MiB | Writer + ODT/DOCX/RTF/TXT filters |
| `libobasis26.8-en-us` | 77 KiB | English language pack |
| `libreoffice26.8` | 601 KiB | launcher/config/licence/notice |
| `libobasis26.8-libreofficekit-data` | 1.9 KiB | LOK data |

- Total 6 `.deb` files: 104.9 MiB (110.0 MB decimal); 391 MiB extracted on disk. Main exclusions
  include Base/Calc/Impress/Math/Draw, extensions (script providers, mediawiki, nlpsolver,
  pdf-import, report-builder), `pyuno`/Python core, dictionaries, images,
  `libobasis26.8-ooofonts`, plus the other dropped packages (`ooolinguistic`, `graphicfilter`,
  `xsltfilter`, `firebird`, `postgresql-sdbc`, `onlineupdate`, `librelogo`, `ogltrans`,
  `gnome-integration`, `kde-integration`, `libreoffice26.8-debian-menus`, `libreoffice26.8-en-us`,
  `libreoffice26.8-writer`).
- **Not dependency-closed / not self-contained:** this is a hand-extracted tree (`dpkg-deb -x`
  does not enforce `Depends`). `libobasis26.8-core` declares `Depends: libobasis26.8-ooofonts`,
  and `libreoffice26.8` declares `Depends: libobasis26.8-images`: plain `dpkg -i` fails on the
  unmet dependencies, while `apt install` resolves both and pulls the excluded `ooofonts`
  (GPLv2 Culmus fonts) and `images` (~50 MiB) back in. `ldd libmergedlo.so` also resolves about
  67 host libraries not in the tree (NSS/NSPR, cairo, glib/dbus, X11, cups, fontconfig/
  freetype, krb5, …). P5 must repackage a curated runtime; under A6 bundle only audited
  open-source Office-compatible font files (never the GPL-bearing `ooofonts` package as-is or
  Microsoft proprietary or GPL/LGPL/AGPL fonts), bundle or declare the system libraries and audit the dependency-closed set;
  this is a provisional Linux baseline, not the final bundle. The P0 gate applies only to this
  hand-extracted tree; the distributed `.deb`/apt set does not meet it until dependency-closed
  repackaging passes the same audit (P5).
- Re-ran `lok_spike` with the 6 packages (fresh session/profile): exit 0; ODT/DOCX/RTF/TXT load,
  `paintTile` (tile mode BGRA; non-empty tiles, channel/glyph correctness not compared — §3), ODT save keeping content, PDF export, clipboard and multi-document all passed. `lok_init` 1068 ms; load 7–247 ms; paint 3–22 ms; ODT save 155–171 ms; PDF 4–6 ms.
  Without `ooofonts`, rendering used system fonts (still produced non-empty tiles). Also ran
  `probe2` and `probe3` on the same 6-package set: selection (`getTextSelection` after
  SelectAll: 123 bytes UTF-8), paste token, `ExtTextInput` "xin chào", `.uno:Bold` bold spans,
  `STATE_CHANGED` callbacks and accessibility focused paragraph all passed; key-only
  `postKeyEvent` (`nCharCode`=0) still did not type (Unicode mapping in §9).
- Preliminary licence audit of the 6-package set:
  - A source-header/licence-entry scan found no GPL-only/AGPL component in this set (dual/tri-licensed files take the non-GPL branches recorded below)
    (file headers + `LICENSE`/`LICENSE.html`/`NOTICE`; `LICENSE` and `LICENSE.html` carry
    full-edition entries, so filter those to the actual set when generating
    `THIRD-PARTY-LICENSES.txt`; review `NOTICE` entry-by-entry: keep Redland (bundled, Apache-2.0
    branch) and OpenSSL (3.5.9 statically linked in `libcurl.so.4`, `libldapbe2lo.so`,
    `libmysqlclo.so`, Apache-2.0); remove/verify excluded entries such as Apache Lucene and
    BeanShell). This is a preliminary text scan, **not** the binary/SBOM legal review; the P0
    no-GPL gate stays open until that review.
  - `program/access2base.py`, `program/scriptforge.py`, `program/scriptforge.pyi`,
    `share/Scripts/python/ScriptForgeHelper.py`, `share/basic/Access2Base/_License.xba` and
    `share/basic/ScriptForge/__License.xba` (+ other SF* `__License.xba`) are **MPL-2.0 or
    LGPL-3.0+** (take the MPL-2.0 branch when distributing). `share/numbertext/hr.sor`, `sh.sor`
    and `sr.sor` carry **CC-BY-SA 3.0 + LGPL-3.0+** headers, while `LICENSE` lists libnumbertext
    under **BSD-3-Clause**; record both and let the SBOM/legal review settle the notice text.
  - `program/` bundles third-party shared libraries (non-exhaustive). Chosen licence branches for
    PHO distribution: CLucene and raptor2/rasqal/rdf → **Apache-2.0**;
    libwpd/libwpg/libwps/libmwaw/libstaroffice/librevenge/libodfgen/liblangtag/liborcus/
    libetonyek → **MPL-2.0**; libcmis → **MPL-1.1** (alternatives MPL 1.1 / LGPL v2+ / GPL v2+,
    not MPL-2.0); still LGPL (dynamic shared libraries; notice + source offer): lpsolve, GPGME,
    libassuan, libgpg-error; CoinMP → CPL; PDFium/Skia → BSD; libxml2/libxslt/lcms2/libcurl →
    MIT-style; OpenSSL 3.5.9 → Apache-2.0 (statically linked into `libcurl.so.4`,
    `libldapbe2lo.so` and `libmysqlclo.so`); ICU → ICU licence; OpenLDAP → OpenLDAP licence;
    HSQLDB → HSQL/BSD-style. Statically embedded in `libmergedlo.so`: Hyphen (`hnj_hyphen_*`,
    GPL-2.0/LGPL-2.1/MPL-1.1 tri-licence → take **MPL-1.1**, not GPL/LGPL because static LGPL
    fails A5) and MyThes (BSD-3). MariaDB Connector/C is **statically compiled into
    `program/libmysqlclo.so`** (no `libmariadb` NEEDED entry) under LGPL-2.1, which does not meet
    A5's dynamic-link condition: decision 1A (2026-12-20) removes this connector and its MySQL
    SDBC registration from the curated bundle (§7.2; no relink planned) and excludes it from
    notices/source. All need the resulting notices (including
    MIT-style/OpenLDAP notices and CC-BY-SA 3.0 attribution/share-alike for numbertext),
    MPL/MPL-1.1/CPL source notices, Apache-2.0 NOTICE, LGPL source offer where applicable, and
    SBOM/legal review.
  - Excluded packages are mostly size/attack-surface savings (extensions, `pyuno`/Python core,
    dictionaries) and `ooofonts` (includes Culmus GPLv2 fonts and the Linux Libertine/Biolinum
    group — A6 confirms this package stays excluded; no further font re-check). The excluded Python core also carries vendored files with
    GPL/LGPL notices, and extensions carry their own mixed licences, so audit them if ever
    included.
- **Font policy A6 (2026-12-18):** allow bundling audited open-source Office-compatible fonts
  under **OFL 1.1 or Apache-2.0 only** — Selawik (OFL 1.1, Segoe UI-like), Carlito (OFL 1.1,
  Calibri-like), Liberation 2.x (OFL 1.1, Arial/Times/Courier-like), Caladea (OFL 1.1 in the
  current release; LO 26.8.3.1 `LICENSE` lists Apache-2.0 for its bundled copy — pin each font
  release + checksum and record its matching licence/notice) — with licence texts/copyright
  notices and reserved-name compliance; never bundle Microsoft proprietary fonts or
  GPL/LGPL/AGPL fonts (`libobasis26.8-ooofonts` includes GPL Culmus/Libertine fonts, so that
  package stays excluded); system fonts remain the fallback.
- Remaining (blocked, §7.1–§7.2): use the stripped baseline (§7.2), resolve the 2B glyph-fallback
  blocker (OFL fonts bundled, tests blocked), lock the package list + font files, build the
  SBOM/`THIRD-PARTY-LICENSES.txt` from the actual set (excluding removed MariaDB Connector/C
  and OpenSymbol; including the five 2B fonts + OFL licences), legal review as the P0 exit gate. This
  6-package set is the Linux baseline (provisional); P5 repeats the component/licence audit for
  the macOS/Windows packages after the 3-OS survey, and re-audits the repackaged Linux bundle
  (MariaDB connector removed by 1A, bundled or declared host libraries, selected A6/2B fonts);
  re-audit
  whenever the package set changes.

### 7.1. SBOM/legal review — blocked (2026-12-20)

Re-downloaded the official tarball (SHA-256 verified) and extracted the six packages. Local
technical audit artifacts (untracked, outside this repo) are in the workspace cache
`../.cache/pho-docs/libreoffice-26.8.3/audit/` from this repo root (`inventory.json`, `elf.json`,
`needed-resolution.txt`, `license-scan-all.json`, `debs-6.sha256`, `key-files.sha256`, `external/`).
Inventory: 8,689 files / 385,437,129 bytes; 154 ELF (144 shared objects, 10 executables).
Unique `NEEDED` sonames: 117 — 62 in-tree, 55 host (not in tree). Licence scan of all 8,535
non-ELF files (including 22 JARs) plus ELF string checks found no GPL-only or AGPL-only
component in this set; 11 ScriptForge/Access2Base files are MPL-2.0 or LGPL-3.0+ (take MPL-2.0).

**Gate result: blocked — not clean.** A local scan is not a supplier SBOM or legal sign-off;
these items remain:

- **No authoritative SBOM/component manifest.** The tarball ships 42 `.deb` files + readmes
  only. `LICENSE`/`LICENSE.html` are full-edition (include excluded fonts, dictionaries,
  extensions); `NOTICE` includes Apache Lucene, absent from this set, and BeanShell — its
  extension/engine is excluded, but 17 `.bsh` sample scripts remain in `share/Scripts/beanshell/`
  (verify their headers/notice; do not drop the BeanShell notice blindly); `LICENSE` has no
  OpenSymbol entry. Statically embedded components cannot be exhaustively attributed
  from stripped binaries (confirmed examples: in `libmergedlo.so` libjpeg-turbo 3.1.0, libpng,
  libtiff, expat, libeot, Zstd, Hyphen, MyThes, Numbertext; OpenSSL 3.5.9 inside
  `libcurl.so.4`/`libldapbe2lo.so`/`libmysqlclo.so` (original tree; libmysqlclo removed in §7.2);
  libcmis inside `libucpcmis1lo.so`). Need the TDF source tag/build manifest or a supplier component SBOM, then human legal review.
- **Static MariaDB Connector/C (1A resolved in stripped baseline, §7.2).** `libmysqlclo.so` has
  no `NEEDED` `libmariadb` entry; it contains `mariadb-connector-c` path strings, MariaDB and
  LGPL markers, and a static OpenSSL 3.5.9. Decision 1A removes the connector and its MySQL
  SDBC registration from the curated tree; exclude Connector/C from third-party notices/source
  offers; the final package must use the stripped tree (dynamic relink no longer planned).
- **Font A6 (2A removed OpenSymbol; glyph test fails, §7.2).** The original six packages contain
  exactly one font file, `program/resource/common/fonts/opens___.ttf` (OpenSymbol 102.12,
  207,992 bytes, SHA-256 `f543e6e2d7275557a839a164941c0a86e5f2c3f2a0042bfc434c88c6dde9e140`).
  It has no `LICENSE` font entry and no licence field in the TTF name table; the upstream SFD has
  no licence header, and Debian copyright (libreoffice `4:26.8.3.1-3`) records `OpenSymbol.sfd`
  as MPL-2.0 (some Apache-2.0 material). A6 permits bundled fonts only under OFL 1.1 or
  Apache-2.0; decision 2A removes the font (exclude OpenSymbol from notices/source); decision 2B
  adds five unmodified OFL 1.1 fonts (Noto Sans Symbols 2/Symbols/Math, Noto Sans, STIXGeneral)
  with licences/reserved names and a fallback config (§7.2), but the glyph-fallback test is
  **still blocked** (system-font fallback bug) → 2B blocker remains; no OFL/Apache single font
  found covering all glyphs.
- **Help third-party assets lack notices.** `help/flexsearch.compact.debug.js` (FlexSearch
  0.8.200, Apache-2.0), `help/prism.js` and `help/prism.css` (PrismJS 1.28.0, MIT),
  `help/normalize.css` (normalize.css 8.0.0, MIT), `help/paginathing.js` (Paginathing, MIT),
  `help/polyfills.js` (jszhou polyfill MIT; Larry Davis snippet BSD; further MDN polyfills
  `String.prototype.startsWith`/`Element.prototype.matches` and a StackOverflow `Set`-iterator
  snippet with no licence terms recorded in the file — verify or replace) are not in
  `LICENSE`/`NOTICE`. Add notices or drop `help` from the bundle; Colibre icons in
  `help/media/icon-themes` are CC0 (`COPYING-ICONS`).
- **Numbertext conflict.** `share/numbertext/hr.sor`, `sh.sor`, `sr.sor` carry CC-BY-SA 3.0 +
  LGPL-3.0+ headers, while `LICENSE` lists libnumbertext as BSD-3. Legal review must settle
  the chosen branch, attribution/share-alike and source obligations.
- **Deliverables not produced.** Filtered `THIRD-PARTY-LICENSES.txt` covering all notice
  families in §7 (MPL, MPL-1.1, CPL, CC-BY-SA 3.0, BSD, ICU, MIT-style, OpenLDAP, Apache-2.0
  NOTICE, LGPL source offer), source notices/offers for MPL/LGPL/CPL, Apache-2.0 `NOTICE`
  (trim absent Lucene only), and human/legal sign-off; exclude the removed MariaDB Connector/C
  and OpenSymbol from the notice/source scope, and include the five 2B OFL fonts with their
  licence/copyright/reserved-name notices. Missing data must come from TDF/legal, not be
  guessed.

### 7.2. Approved fixes 1A/2A/2B and stripped baseline (2026-12-20)

Decisions approved 2026-12-20: **1A** remove `libmysqlclo.so` (MariaDB Connector/C) from the
curated bundle; **2A** remove `opens___.ttf` (OpenSymbol) and fall back to system fonts; **2B**
(after 2A's glyph test failed) bundle audited OFL 1.1 symbol fallback fonts and configure the
fallback: Noto Sans Symbols 2 v2.008, Noto Sans Symbols v2.003, Noto Sans Math v3.000, Noto Sans
v2.015 (official notofonts releases) and STIXGeneral-Regular v1.1.0 (STIX archive). All are
unmodified OFL 1.1 fonts with licence texts, copyright notices and reserved names kept.

Curated tree: `../.cache/pho-docs/libreoffice-26.8.3/minimal-root-stripped/` (original
`minimal-root/` kept for comparison). Changes:
- removed `program/libmysqlclo.so` (6,251,312 bytes) and
  `program/resource/common/fonts/opens___.ttf` (207,992 bytes);
- removed the `libmysqlclo.so`/`MysqlCDriver` component from `program/services/services.rdb` and
  the `sdbc:mysql:mysqlc:*` MySQL SDBC driver node from `share/registry/main.xcd` (XML valid;
  JDBC/ODBC entries untouched);
- added the five fonts under `share/fonts/truetype/pho/` with their OFL/licence files under
  `licenses/`, and `share/fonts/pho-fonts.conf` (`<dir prefix="relative">truetype</dir>`,
  includes system `/etc/fonts/fonts.conf`, rejects Noto Color Emoji, maps `OpenSymbol` ->
  `Noto Sans Symbols 2`, prefers STIXGeneral/Noto for missing symbols). Tests set
  `FONTCONFIG_FILE=<install>/share/fonts/pho-fonts.conf`; wiring that env into the product
  launcher is P1/P2 work.
- audit/SBOM/notice scope now excludes MariaDB Connector/C and OpenSymbol and includes the five
  OFL fonts + licence files; third-party licence text still not regenerated.

| Font | Release / pin | SHA-256 |
|---|---|---|
| NotoSansSymbols2-Regular.ttf | notofonts/symbols v2.008 (zip `346c930b…688f`) | `3ce38effdb615dd929c8b0f52768dfa2cd21f206e3824bc7df61e4074b41ae52` |
| NotoSansSymbols-Regular.ttf | notofonts/symbols v2.003 (zip `0c113cdc…07f3`) | `0088617baec0e8ac47e022cc1f38695f772301c9ef6d1f24a785abbef1e05d79` |
| NotoSansMath-Regular.ttf | notofonts/math v3.000 (zip `ac351837…8356`) | `7283c396e9b22699bb542d9631030dc804a7e5b954f193d8f8f5b5f1162fbc61` |
| NotoSans-Regular.ttf | notofonts/latin-greek-cyrillic v2.015 (zip `0c34df07…58f5`) | `f5f552c8c5edb61fe6efb824baf4d4de47b1a8689ab4925ff43f7bd6a4ebece5` |
| STIXGeneral-Regular.otf | stipub/stixfonts archive/STIXv1.1.0, commit `ad8621d…9273` | `5add3f3f2bd7fd897d2fa5ccbe468607c52111dc44cdfaaf2d851a574f5357a7` |

Full release-zip and licence hashes, sources, reserved names (`STIX Fonts`, `TM Math`; Noto
none declared) are in cache `fonts/SHA256SUMS.zip`, `fonts/SHA256SUMS.fonts` and
`audit-stripped/FONTS-2B.md`.

Stripped audit (`audit-stripped/`): 8,698 files / 383,087,714 bytes; 153 ELF (143 shared objects,
10 executables); 117 unique `NEEDED` sonames (62 in-tree, 55 host). No `libmysqlclo.so` file,
`NEEDED` entry, service or registry reference; `readelf`/`ldd`/grep log in
`audit-stripped/stripped-checks.log`. Generic LO binaries still contain `sdbc:mysql:mysqlc`
driver-ID strings (`libdbalo.so`, `libdbaxmllo.so`, `libmergedlo.so`, `libmysql_jdbclo.so`) and
three `share/config/soffice.cfg/dbaccess/ui/*mysql*.ui`/`specialjdbcconnectionpage.ui` files
contain MariaDB labels; `LICENSE`/`LICENSE.html` still mention MariaDB (no loadable driver or
component registration).

**1A validation — pass on the stripped tree:**
- `lok_spike` exit 0: ODT/DOCX/RTF/TXT load, paint, save ODT, PDF export, clipboard and
  multi-document; saved ODT/PDF contain the fixture text.
- `probe2`/`probe3` exit 0 on fresh sessions: selection after SelectAll (123 bytes), paste token,
  `postWindowExtTextInputEvent` "xin chào" and `.uno:Bold` spans in saved ODT,
  `STATE_CHANGED` callbacks and a11y focused paragraph. (`probe2` async input is timing-sensitive:
  one unpumped run missed the IME/Bold saves; a fresh run produced both.)
- Re-ran `lok_spike`/`probe2`/`probe3` with the 2B fonts + `pho-fonts.conf`: all exit 0 and the
  saved outputs have the expected text/bold/paste token (`audit-stripped/2b-*.log`, `out-2b-*`).

**2A validation — failed (historical, 2026-12-20):** default system-font fallback on
`glyphs.odt` missed ① ② ③, reordered Symbols C and used colored emoji/Webdings/Baekmuk; the
shorter `glyphs-focused.odt` passed 45/45. That led to the approved 2B fonts/config above.

**2B validation — BLOCKED (not pass):**
- With the final system-included `pho-fonts.conf`, `glyphs-focused.odt` passes the text checker
  (45/45) but its PDF visually overlaps/collapses the Symbols row (`out-2b-glyphs-focused/`);
  `glyphs.odt` fails `check_glyphs.py`: **missing ⎋ (U+238B), ⑩ (U+2469)**, and Symbols C drops/
  reorders enclosed digits (earlier configs missed ①② or ①②③; no config misses ①②③).
- An isolated config with only Liberation plus the bundled/STIX fonts (no other system font dirs,
  `out-stix-test/`) passes `glyphs.odt` text+visual 82/82, and setting the base font to Noto Sans
  Symbols/Symbols 2 also passes; neither is an acceptable product default (A6 requires
  system-font fallback and Office-style typography).
- **Tested alternative (not enabled; needs A6 decision):** with `SAL_NON_APPLICATION_FONT_USE=1`
  (LibreOffice uses application/bundled fonts only) + same `pho-fonts.conf`, both `glyphs.odt`
  (82/82) and `glyphs-focused.odt` (45/45) PASS `check_glyphs.py` and visual inspection
  (`out-apponly-*/`, `apponly-*.log`); PDF embeds only STIXGeneral/Noto fonts. Trade-off: system
  fonts are disabled (no system-font fallback, contrary to current A6; documents using Liberation/
  user fonts fall back to bundled fonts). Not enabled.
- **Blocker:** LibreOffice 26.8.3.1 fallback with competing system fonts (FreeSerif/DejaVu/
  Webdings/Baekmuk etc.) drops/reorders glyphs in mixed-symbol paragraphs; no single unmodified
  official OFL/Apache font found covers all 82 fixture glyphs (Noto/STIX split; FreeSerif 84 and
  DejaVu 83 are GPL-exception/Bitstream-Vera, not A6-allowed). **Decision needed (A6 unchanged):**
  (a) approve A6 change allowing app config to exclude system fonts / application-font-only mode
  (both fixtures pass; loses system-font fallback); (b) upstream LibreOffice fallback fix/new
  pinned rev (R3); (c) A6 exception for a full-coverage font (DejaVu/FreeSerif not OFL/Apache; not
  recommended) or an OFL merged derivative; OpenSymbol exception alone would not help (original
  also missed glyphs). 2B remains a P0 blocker until decision.
- Evidence: `audit-stripped/glyph-check-2b.log`, `glyph-check-apponly.log`, `out-final-font-test/`
  (full fail), `out-2b-glyphs-focused/` (focused visual fail), `out-stix-test/` (isolated pass),
  `out-apponly-*/` (pass option), plus earlier
  `out-glyphs2/`, `out-2b-*`. Font/licence metadata in `audit-stripped/FONTS-2B.md`; cache
  `fonts/` holds official release zips/extracts/licences and `SHA256SUMS.{zip,fonts}`.

## 8. Kill/restart and supervisor spike (2026-12-18)

Harness: `spike/p0-lok/lok_worker.cpp` (long-lived worker: `lok_init_2` → load
`session-*/source.odt` → paint → read commands on stdin) and `spike/p0-lok/supervisor_spike.py`
(spawn in its own session/process group with the env allowlist, fresh session/profile dirs per
instance, kill and restart). Run against the 6-package minimal set (§7) with
`sample/p0/hello.odt` copied into each session dir.

| Case | Result |
|---|---|
| I1 spawn → load+paint ready | 1657 ms (`init_ready_ms` 1633), nonzero 241906; paint command 0 ms (cached) |
| I1 SIGKILL process group | rc -9, `group_left=[]`, source ODT SHA-256 unchanged |
| I2 hung worker (SIGSTOP group, T state) | group alive while stopped; SIGKILL → rc -9, `group_left=[]` |
| I3 restart → ready | 1096 ms (`init_ready_ms` 1094); paint OK (nonzero 241906) |
| I3 graceful `quit` | `BYE`, rc 0, `group_left=[]` |

The supervisor asserts READY/PAINTED prefixes, non-zero pixels, kill return codes, empty process
group, stopped state `T` for I2 and unchanged source hashes, and exits non-zero on any mismatch
(latest run: `ALL CHECKS PASSED`).

- Each instance used a fresh temp dir (`inst-<n>-*/session`, `inst-<n>-*/profile`) with path
  URLs; stale profiles from killed instances were not required or reused.
- After SIGKILL/SIGSTOP-kill no process remained in the worker's process group (no orphaned LOK
  child processes in this setup), and the source copy in the session dir stayed byte-identical.
- Restart uses a new worker process; measured spawn→ready ~1.2 s (after first cold init ~1.8 s).
  Recovery-draft UI flow is P2, not exercised here.

## 9. postKeyEvent mapping (2026-12-18)

Harness: `spike/p0-lok/probe_keys.cpp`, run on the 6-package set (§7) with `sample/p0/hello.odt`
copied to `<session_dir>/source.odt` and fresh profiles.

| Case (fresh doc each, pumped via paintTile/poll) | Observed selection after SelectAll |
|---|---|
| `postKeyEvent(KEYINPUT, 'X'=88, 0)` ×3 | `XXXPHO Docs P0 sample` |
| `postKeyEvent(KEYINPUT, 0, KEY_X=535)` ×3 | unchanged `PHO Docs P0 sample` |
| `postKeyEvent(KEYINPUT, 'X'=88, 'X'=88)` ×3 | `XXXPHO Docs P0 sample` (`nKeyCode` does not gate text) |
| `postKeyEvent(KEYINPUT, codepoint, 0)` for `xin chào ` | `Xin chào PHO Docs P0 sample` (AutoCorrect capitalizes first letter) |
| `postWindowKeyEvent(doc, 0, KEYINPUT, 'X'=88, 0)` ×3 | unchanged `PHO Docs P0 sample` |

- Mapping: text comes from a nonzero Unicode codepoint in `nCharCode` (BMP; precomposed
  Vietnamese `à`=U+00E0 works). `nKeyCode`=0 is recommended but does not gate insertion; a
  key-only event (`nCharCode`=0 with real VCL `KEY_X`=535) inserts nothing.
  `LOK_KEYEVENT_KEYINPUT` + `KEYUP` are both posted.
- Events are asynchronous (`SfxLokHelper::postKeyEventAsync` → `Application::PostUserEvent`).
  The queue must be pumped before reading back; `probe_keys.cpp` pumps with `paintTile` and
  polls with a timeout instead of fixed sleeps. An immediate SelectAll/read saw nothing.
- `postWindowKeyEvent(id=0)` did not insert in this headless spike; use `postKeyEvent` for the
  Writer document, or a real view/window id if the window path is needed.
- Telex/VNI composition itself is client/OS-IME work: the UI composes characters and sends the
  resulting Unicode codepoints via `postKeyEvent` or `postWindowExtTextInputEvent` (already
  verified, §4); no LOK-side Vietnamese IME mode was found.
- Each case destroys its document; `probe_keys.cpp` destroys the office and `_exit`s. A clean
  turn (destroy doc → destroy office → `_exit`) left no `.~lock.*` in the session dir; non-unipoll
  process return after `postKeyEvent` had aborted in LOK global destructors (exit 139), so the
  real bridge should run a unipoll/event loop and re-verify clean shutdown in P2.

## 10. Network sandbox probe (2026-12-18)

Harness: `spike/p0-lok/probe_sandbox.cpp`, run on the 6-package set (§7) with
`sample/p0/hello.odt` copied to `<session_dir>/source.odt`.

- Installs an unprivileged seccomp BPF filter (`PR_SET_NO_NEW_PRIVS` + `PR_SET_SECCOMP`) that
  first requires `seccomp_data.arch == AUDIT_ARCH_X86_64` (non-native ABIs such as i386
  `int 0x80` get `EPERM`) and rejects the x32 syscall bit, then returns `EPERM` for socket,
  socketpair, connect, bind, listen, accept, accept4, sendto, recvfrom, sendmsg, recvmsg,
  sendmmsg, recvmmsg and io_uring_setup/enter/register.
- The probe calls all 16 denied syscalls via `syscall(nr, -1, 0, …)`; each returns `-1` with
  `errno` `EPERM` (`denied_syscalls=16 eperm=16`), and `socket(AF_INET, SOCK_STREAM, 0)` returns
  `-1` (`Operation not permitted`).
- With the filter active, `lok_init_2` loads `source.odt`, `paintTile` 512×512 yields 241906
  non-zero pixels, and `saveAs` writes a PDF whose first bytes are `%PDF`; `SANDBOX_PROBE=PASS`,
  exit 0.
- Limits: `unshare -n` fails with `Operation not permitted` in this environment, so network
  namespace isolation was not tested. Landlock/filesystem confinement and macOS/Windows sandbox
  mechanisms (seatbelt, Job Object/AppContainer) remain P5 integration; P5 must enable the
  filter on the real `pho-docs-core` spawn and add a negative network-attempt test.
