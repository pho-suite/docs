# Underlying libraries in PHO Docs

**Tiếng Việt:** [LIBRARIES.vi.md](LIBRARIES.vi.md)

**Updated:** 2026-12-20. **Status:** planned, not pinned yet. What is used from
`storytold/craft-libs`, the egui fork, LibreOffice and other Rust libraries; what may be used later
and under what conditions.

## 1. Planned (pinned in `Cargo.toml` at scaffold)

| Component (alias) | Rev / version | Used for |
|---|---|---|
| `egui`/`eframe` (storytold fork) | same rev as PHO Typeset at scaffold | UI foundation; do **not** add egui/eframe from crates.io |
| `winit` (storytold fork) | same rev as PHO Typeset | Native windows |
| `pho-ui` (package `craft-ui`) | craft-libs same rev | Runtime, buttons, badges, `IconButton`, `DialogHost`, `paint_icon`, original icon set |
| `pho-theme` (package `craft-theme`) | craft-libs same rev | Colour tokens (theme.rs reads the suite theme defaults) |
| `pho-i18n`, `pho-i18n-build` (package `craft-i18n`, `craft-i18n-build`) | craft-libs same rev | English/Vietnamese catalogs |
| `pho-behavior` (package `craft-behavior`) | craft-libs same rev | `IconId` and shared UI behaviour |
| `pho-host` (package `craft-host`), `pho-svg` (package `craft-svg`) | craft-libs same rev | Host, SVG icon; `pho-svg` uses `default-features = false`, feature `draw` |
| `pho-window` (package `craft-window`; feature `ui`; `appkit` on macOS) | craft-libs same rev | A7: titlebar/frame policy (`ui`), `WindowList`/`WindowMenu` bookkeeping, placement restore, macOS AppKit services with `appkit` (system pointer/buttons/modifiers, discard marked text, traffic-light measure, movable flag, native menu; no-op elsewhere); creates no windows (eframe/winit viewports do); its `restore::Store` is not used for `window.json` until upstream-hardened (R3) |
| `pho-pdf` (package `craft-pdf`) | craft-libs same rev | PDF preview/print preview (hayro); `default-features = false`, features `read`, `interpret`, `raster` |
| `serde`, `serde_json` | pinned at scaffold | IPC protocol |
| LibreOffice/LOK | one pinned version (A3), MPL-2.0 | Processing core; bundled runtime by default (A2) |

`pho-window` pulls the craft-libs crates `craft-atomic`, `craft-behavior`, `craft-host`,
`craft-settings` (Windows: `craft-win32`; macOS with `appkit`: `craft-appkit`), plus direct
third-party crates `serde`, `serde_json`, Linux/BSD `wayland-client`/`x11rb`, Windows
`winsafe`/`raw-window-handle`, macOS `muda`/`objc2*`; deeper transitive crates (e.g. `toml`,
`toml_edit` via `craft-settings`) enter `Cargo.lock` and the scaffold licence audit. The
craft-libs crates listed in this table are MIT OR Apache-2.0 (workspace default); not every
crate in the suite shares that (e.g. `craft-http-url` is Apache-2.0 only) — check each crate in
the SBOM.

In `Cargo.toml`, upstream `craft-*` crates are aliased `pho-*` like PHO Typeset; the original
package names remain in `Cargo.lock`, `NOTICE` and `ATTRIBUTION.md` (planned at scaffold). `[patch.crates-io]` pins
`hayro`, `hayro-interpret`, `hayro-syntax`, `hayro-jbig2`, `hayro-cmap`, `hayro-postscript`,
`vello_common` and `vello_cpu` to the same craft-libs rev (as PHO Typeset does). Sources:
craft-libs <https://github.com/storytold/craft-libs>, storytold egui fork
<https://github.com/storytold/egui> (fork of <https://github.com/emilk/egui>), storytold winit
fork <https://github.com/storytold/winit>; PHO Docs code is `MIT OR Apache-2.0`.

## 2. Candidates (not yet used)

`craft-atomic` and `craft-settings` arrive transitively with `pho-window` (A7); declare them
directly at the same craft-libs rev only when PHO Docs's own storage (`recent.json`/
`settings.json`/recovery) reuses them. `window.json` persistence waits for the hardened
`pho_window::restore::Store` (bounded same-handle no-follow read and no-follow temp+rename write, size/mode/owner/DACL checks)
in a new craft-libs rev — a separate R3 pin bump; until then use `Store::in_memory()` (runtime
flushes write nothing) and persist no placement; do not call `Store::at` or use `craft-atomic`
for this file.

| Library | To replace / do | Condition |
|---|---|---|
| `craft-keymap`, `craft-menu` | Hand-written shortcuts and menus | Needs the command catalog |
| `craft-proof` | Spelling (if LOK is not enough) | Has dictionaries, i18n integration |
| `craft-ai-core` | AI adapter | Outside v1; needs a new scope decision |
| `craft-control`, `craft-mcp*` | Automation/MCP | Every UI action is already an engine command |

## 3. Not used

- Cloud crates (`craft-cloud*`, `craft-suite-account`, `craft-esign`): PHO Docs is local-first,
  single-user; cloud needs a new scope decision.
- GPL/LGPL/AGPL code in the project's Rust/C++ code; for the bundled LibreOffice runtime: exclude
  GPL components, LGPL dynamic link + notice + source, MPL-2.0 with source notice; every library
  must pass the P0 licence audit.
- `egui`/`eframe` from crates.io.

## 4. Pin-change rules

- Any dependency/rev/SHA-256 manifest/LOK manifest change is **R3** (human only, separate PR).
- Raising the craft-libs rev or LibreOffice version re-runs all gates + sample-document tests +
  smoke.

## 5. Fonts (A6, revised 2026-12-20)

PHO Docs uses **only audited bundled fonts under OFL 1.1 or Apache-2.0**; LibreOffice runs
application-font-only with `SAL_NON_APPLICATION_FONT_USE=1` + `FONTCONFIG_FILE=<install>/share/fonts/pho-fonts.conf` (system fonts are
neither used nor rejected; opting into system fonts later is a separate decision). Cached for
the P0 spike baseline (untracked cache, not shipped in this repo); P5 must bundle them:
Noto Sans Symbols 2 v2.008, Noto Sans Symbols v2.003, Noto Sans Math v3.000, Noto Sans v2.015
(official notofonts releases) and STIXGeneral v1.1.0 (STIX archive) — OFL 1.1, unmodified,
with licence texts, copyright notices, reserved-name compliance, pinned release + checksum.
Future Office-compatible additions (Selawik OFL 1.1, Carlito OFL 1.1, Liberation 2.x OFL 1.1,
Caladea with pinned release matching licence — OFL 1.1 current, Apache-2.0 in LO 26.8.3.1)
must be audited OFL 1.1/Apache-2.0; never Microsoft proprietary or GPL/LGPL/AGPL fonts
(`libobasis26.8-ooofonts` stays excluded).
