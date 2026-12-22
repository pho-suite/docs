# Performance and accessibility baseline (P5a + P5b Linux caps)

**Tiếng Việt:** [PERF.vi.md](PERF.vi.md)

**Updated:** 2026-12-21. **Status:** measured P5a baseline on cached-LO + headless UI tests plus P5b Linux sandbox/resource caps and P5d visual-polish contrast audit and P0.1 fidelity corpus baseline; proposed budgets are not enforced in CI yet, and macOS/Windows sandbox + release/3-OS measurement remain P5c.

## 1. Environment and method (2026-12-21)

- Host: Linux, 12 logical CPUs, AMD Ryzen 5 5600H, Rust 1.99.1.
- Cached LibreOfficeKit 26.8.3.1 runtime: `minimal-root-curated` (bundled audited font config).
- Bridge binary: `target/pho-docs-cpp/pho-docs-core` built by the security gate (Debug + ASan/UBSan).
  These numbers are a **debug/ASan baseline**, not a release benchmark; repeat with a Release build
  and on 3 OSes for P5c.
- Method: temporary Python harness using the existing framed bridge protocol; `hello`/open/paint/
  input/save measured with `time.perf_counter()`; 3 cold starts, warm tile/input medians after one
  warm-up. Headless UI: `cargo test -p pho-docs-ui-egui --offline -- --test-threads=1` wall time on
  the same host. RSS from `/usr/bin/time -v`-equivalent `max_rss_kb` of the harness.
- No numbers are invented or copied from another machine; re-measure before using as a gate.

## 2. Measured baseline (debug/ASan bridge + cached curated LOK)

| Operation | Measured | Proposed budget (P5c enforcement) |
|---|---|---|
| Cold bridge spawn + `hello` | 283 ms median (258–315 ms) | ≤ 1500 ms |
| Open + load `sample/p0/hello.odt` (`open`) | 564 ms | ≤ 2000 ms (per format; re-measure DOCX/RTF/TXT) |
| First 1024×1024 tile paint | 85 ms | ≤ 250 ms |
| Warm 1024×1024 tile paint | 16 ms median (14–17 ms) | ≤ 100 ms |
| Text input round trip (`ext_text_input` input+end) | 2.3 ms median (2.0–2.6 ms) | ≤ 50 ms |
| Key input round trip (`key_input`) | 0.2 ms median (0.2–5.2 ms first) | ≤ 20 ms |
| Save ODT | 212 ms | ≤ 2000 ms |
| Save PDF | 12 ms | ≤ 1000 ms |
| Paint after save | 17 ms | ≤ 100 ms |
| Headless UI tests (55 tests, single thread, debug) | 1.51 s wall | ≤ 10 s local gate sanity |
| Harness/bridge peak RSS (debug ASan + one LO) | 532 MB | below P5b default 2 GiB RSS cap; enforce budgets in release/P5c |

Notes: zoom is client-side tile/texture scaling; it performs no bridge request and was not directly
frame-profiled here (manual frame-time budget to be measured in P5c). Startup includes only bridge
spawn + LOK `hello`; full app window/eframe startup requires a display and is deferred to manual
P5c smoke. No performance regression threshold is wired into CI in this PR. P5b adds default resource caps (below); it does not claim a new timing baseline.

## 3. Accessibility audit checklist (current UI)

| Area | Check | Finding / action |
|---|---|---|
| AccessKit names/roles | Canvas has `Document` role; rulers/vertical ruler have labeled roles; craft-ui buttons/dialogs/tabs expose labels; Text mode fallback has line labels and bounded read | Existing tests cover fallback AccessKit labels; P5a adds explicit Escape exit for auxiliary views. No fake headings in Outline/Draft. |
| Keyboard paths | File/ribbon shortcuts, Ctrl+F/H, Alt+Q, dialog modal gating, Read/Focus/Outline/Draft exit | **Fixed P5a:** Escape exits Read/Focus/Outline/Draft and restores canvas chrome only when no Find, command palette, modal dialog, recovery/close dialog, insert panel or action panel is open; those overlays keep their own Escape handling, and modal overlays block canvas/find/palette shortcuts. Full OS screen-reader pass remains manual/P5c. |
| Focus visibility/trap | craft-ui controls focus ring; canvas requests focus on click; dialogs use craft-ui `Dialog` | No focus-trap regression found in headless checks; manual keyboard-only pass on Linux/macOS/Windows remains P5c. |
| Contrast/themes | All UI colors come from `theme.rs` tokens; raw colour guard in `scripts/ui-check.sh`; tokens resolve in light/dark (`theme::tests`) | Token guard passes; automated contrast ratio measurement is not yet wired (manual audit P5c). |
| Status/dialog text | Live status labels, disabled reasons, local-only notes, truncation notices | Outline/Draft truncation notices added in P4c3; reload/reopen flows report errors via craft-ui Alert. |
| Motion/zoom | No animation dependency; zoom slider/presets update client canvas | Manual zoom/frame budget measurement P5c. |

## 4. P5a font/config checks

- Bundled fonts: `packaging/fonts/` contains exactly the five audited OFL 1.1 fonts, licenses,
  `pho-fonts.conf`, `SOURCE.txt` and pinned `SHA256SUMS`; `scripts/check-fonts.py` runs in
  `scripts/ui-check.sh` and verifies hashes, set, license/forbidden checks.
- Launcher/core resolve install-local paths (`<exe_dir>/lib/libreoffice/program`,
  `<exe_dir>/share/fonts/pho-fonts.conf`) or dev-cache fallback in debug builds; a missing config
  or symlink in any path component under the trusted root fails closed instead of falling back to
  system fonts. A `PHO_DOCS_LO_PROGRAM` override derives its config from that program's install
  root (and must not mix with another install's config). `check-fonts.py` validates the exact file
  tree and XML config allowlist (relative `truetype` dir, known include only, strong audited
  aliases) plus a self-test for extra files, symlinked parents, absolute dirs and extra includes.
  Env passed to bridge is `SAL_NON_APPLICATION_FONT_USE=1` and
  `FONTCONFIG_FILE=<resolved pho-fonts.conf>` plus the scrubbed allowlist.

## 5. P5b Linux sandbox and resource caps (2026-12-21)

- Implemented Linux-only core sandbox before `lok_init_2` (`core/src/sandbox.hpp`):
  `PR_SET_NO_NEW_PRIVS`; Landlock filesystem allowlist (write: session + profile directories;
  read: LibreOffice install root, bundled fontconfig parent/file, runtime system libraries,
  locale and specific `/etc`/device files needed by smoke; outside read/write denied); seccomp
  BPF arch-checked network-deny filter (socket family, connect/bind/listen/send/recv/io_uring →
  `EPERM`); fail-closed on setup failure or a missing required path. macOS/Windows sandbox is
  not implemented or tested here (blocker, no fake); `PHO_DOCS_SANDBOX=required` fails closed on
  non-Linux, and P5c still covers 3-OS packaging/release smoke.
- Supervisor defaults (`CoreConfig`): Linux RSS monitor 2 GiB (`/proc/<pid>/status` `VmRSS`
  every 50 ms; kills the core process group, never the UI), per-file `RLIMIT_FSIZE` 1 GiB
  forwarded via `PHO_DOCS_MAX_FILE_BYTES` (default `SIGXFSZ` termination), and session/profile
  quota 2 GiB monitored over regular files in both private directories (scan errors fail closed;
  overrun kills the group and cleans non-source private files while preserving source copies);
  zero limits fail closed. cgroup
  v2 `memory.max` is not used because unprivileged delegation is not assumed; the RSS monitor is
  the initial mechanism.
- Existing handshake/request timeout and process-group kill are preserved; exit detection and
  termination now also clean remaining group members to avoid orphans. The crash-recovery UX
  audit fixed canvas input leaking behind the recovery modal (`canvas_input_blocked`) while
  keeping Restore/Discard/Keep and the 2-crash breaker tests.
- Evidence: C++ `pho-docs-sandbox-test` negative/positive checks and `RLIMIT_FSIZE` `SIGXFSZ`
  in `scripts/cpp-check.sh`; Rust supervisor memory/quota/fsize/hang/zero-limit tests; cached-LO
  smoke passes with `PHO_DOCS_SANDBOX=required`; app smoke showed core `NoNewPrivs: 1` and
  `Seccomp: 2` while opening the sample. No release/3-OS timing or RSS gate yet; re-measure in
  P5c.


## 6. P5d visual polish contrast and a11y (2026-12-21)

P5d originally added semantic light/dark theme tokens in `crates/ui-egui/src/theme.rs`, the 4/8
spacing and Inter typography scale, icon mapping, compact ribbon/QAT/status/tabs, the paper card on
the workspace and Start/Backstage/Options card layouts. It is now extended by the UI-first new Office
look slice (§8): five Office theme palettes (Use system/White/Dark Gray/Black/Colorful), page-color
recolor option and Fluent UI System Icons MIT SVGs. The 90 existing PNGs are the P5d baseline; the
Word live-parity slice added nine exact 1920×1032 live captures (`docs/images/visual-polish/live/`,
§9), while full 44×2 Office-theme recapture remains follow-up. Unit test
`theme::tests::semantic_tokens_meet_wcag_aa_and_primary_aaa_contrast_for_every_theme` verifies AA
≥ 4.5 and primary-text AAA ≥ 7 contrast for every theme (plus page-recolor/apply tests); raw-colour
guard remains only in `theme.rs`. 79 UI unit tests pass headless (0.53 s on the same host as the P5a
baseline). Visual evidence: committed `docs/images/visual-polish/` is the P5d light/dark 90-screen
baseline plus nine exact 1920×1032 live captures in `docs/images/visual-polish/live/` (White/Black
editor/Start and White Options/Find/Replace/Font/Paragraph via `scripts/capture-live-window.py`);
full 44×2 recapture and Dark Gray/Colorful screens remain follow-up. No new timing/frame/RSS budget
is claimed and release/3-OS visual/perf re-measure remains P5c.

## 7. P0.1 fidelity corpus baseline (2026-12-21)

- Command: `python3 scripts/fidelity-check.py` (requires Pillow for the golden pixel gate; missing Pillow fails preflight) against the cached LibreOffice 26.8.3.1 runtime
  (`861effc5289d539f15c4c18d1ba8579ffd78728b`) and debug/ASan cached bridge; local-only artifacts
  in `target/fidelity/` + `report.json`; golden page PNGs in `fixtures/doc-fidelity/golden/`.
- Result: negative tests PASS; **12/12 fixture entries pass** (5 groups: basic-text DOCX/ODT/RTF/TXT,
  styles DOCX/ODT, lists DOCX/ODT, tables DOCX/ODT, sections-layout DOCX/ODT); 16 golden pages
  (sections-layout 3 pages each); baseline vs golden mean abs diff 0.0/255, differing pixels 0.0%
  (harness tolerance 2.0/255 and 2.0% for future drift review); reopened page count/size matches.
- Local run observation (not a CI budget): ~18.5 s wall, ~11.3 s user, ~6.9 s sys, max RSS ~500 MB
  for the Python harness plus child bridge (debug/ASan build), on the same Linux workspace as P5a.
- Not covered/claimed: complex headers/footers, fields/TOC, links/bookmarks, notes/comments/
  revisions, equations/charts/shapes, floating image wrap, long-pagination/hyphenation and
  encrypted/macro files are listed in manifest `unsupported_constructs`; matching PHO recapture at the
  1920×1032 Word reference client size and release-build perf budgets remain P1.9/P2.7. CI workflow wiring is R3 deferred.

## 8. UI-first new Office look baseline (2026-12-21; live-parity update 2026-12-22)

- UI unit tests: **79 passed** (adds integrated titlebar drag/double-click/resize-edge/blocker tests, responsive titlebar regions, modal overlay captions, size validation) (adds Office theme palettes/page recolor/AA+AAA contrast, theme preference/apply, ribbon display modes/reveal, caption order, old preference-file default, Fluent icon coverage); `scripts/ui-check.sh` passes with `check-icons.py` (131 mappings / 128 SVGs, pinned commit + MIT license + hashes) and its negative self-test.
- Fluent icon asset footprint: ~205 KB for 128 SVG files + manifest/license/notice; no new dependency; SVG rendering uses the existing pinned craft-ui/craft-svg stack. No new startup/tile performance measurement is claimed here; P5d baseline plus nine exact 1920×1032 live UI-first captures (`docs/images/visual-polish/live/`, via `scripts/capture-live-window.py` XComposite) are committed; full 44×2 recapture remains follow-up. App smoke/recapture status is recorded in DESIGN-POLISH §8/§9/README.
