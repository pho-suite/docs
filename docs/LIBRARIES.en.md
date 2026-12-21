# Underlying libraries in PHO Docs

**Tiếng Việt:** [LIBRARIES.vi.md](LIBRARIES.vi.md)

**Updated:** 2026-12-20. **Status:** P1 scaffold and P2 slices 1–3c pinned in `Cargo.toml`/`Cargo.lock`;
the UI prototype calls the internal engine crate (no new external dependency in 3b/3c; craft-ui clipboard handle is already pinned). What is used
from `storytold/craft-libs`, the egui fork, LibreOffice and other Rust libraries; what may be used
later and under what conditions.

## 1. Pinned in `Cargo.toml` (P1 scaffold)

| Component (alias) | Rev / version | Used for |
|---|---|---|
| `egui`/`eframe` (storytold fork) | `b9770908e0f304896f9658d239a7b29cf8af1564` (0.37.0) | UI foundation; do **not** add egui/eframe from crates.io |
| `winit` (storytold fork) | `a517b3846ee8457d84ee4975110bfda6797c44dc` (0.30.13; patched in `[patch.crates-io]`) | Native windows |
| `pho-ui` (package `craft-ui`) | craft-libs `39c7c75c52aca67716e5b4bb46dd1196ae1943cc` | Runtime install, `Button`, AccessKit-aware controls |
| `pho-theme` (package `craft-theme`) | craft-libs `39c7c75...` | Colour tokens (theme.rs resolves the suite theme defaults) |
| `pho-i18n`, `pho-i18n-build` (package `craft-i18n`, `craft-i18n-build`) | craft-libs `39c7c75...` | English/Vietnamese catalogs |
| `pho-host` (package `craft-host`) | craft-libs `39c7c75...` | `ShellInfo` for the craft-ui runtime |
| `pho-window` (package `craft-window`; feature `ui`) | craft-libs `39c7c75...` | A7: `policy::apply` frame policy, `WindowList`/`WindowMenu` for slice 3b document windows, and placement `Store::in_memory()` (runtime placement currently writes nothing); macOS `appkit` services remain later P3; hardened `restore::Store` waits for a new craft-libs rev (R3) |
| `pho-behavior` (package `craft-behavior`) | transitive via `pho-ui`/`pho-window` | `IconId` and shared UI behaviour; direct declaration only when icons arrive |
| `pho-svg` (package `craft-svg`), `pho-pdf` (package `craft-pdf`) | planned; not direct P1 dependencies | UI icon asset, PDF preview/print later (same craft-libs rev when added) |
| `serde`, `serde_json` | `serde` 1 (derive), `serde_json` 1 (direct in P2 `crates/protocol`) | IPC JSON framing/messages |
| LibreOffice/LOK | one pinned version (A3), MPL-2.0 | Processing core; bundled runtime by default (A2) |

`pho-window` pulls the craft-libs crates `craft-atomic`, `craft-behavior`, `craft-host`,
`craft-settings` (Windows: `craft-win32`; macOS with `appkit`: `craft-appkit`), plus direct
third-party crates `serde`, `serde_json`, Linux/BSD `wayland-client`/`x11rb`, Windows
`winsafe`/`raw-window-handle`, macOS `muda`/`objc2*`; deeper transitive crates (e.g. `toml`,
`toml_edit` via `craft-settings`) enter `Cargo.lock` and the scaffold licence audit. The
craft-libs crates listed in this table are MIT OR Apache-2.0 (workspace default); not every
crate in the suite shares that (e.g. `craft-http-url` is Apache-2.0 only) — check each crate in
the SBOM.

`Cargo.lock` (updated 2026-12-20 for P2 slices 1–3c) records 574 package entries (569 external +
five workspace packages); slice 3b added only internal edges from `pho-docs-ui-egui` to
`pho-docs-engine`/`pho-docs-protocol` and slice 3c adds no dependency (craft-ui clipboard handle is
already pinned); no new external crate or pin; `cargo deny check` (advisories, bans,
licences, sources) passes with the scaffold `deny.toml` and no new licence exception. The
workspace `[patch.crates-io]` mirrors the egui/winit fork revs; craft-libs crates used by P1 are
pinned to the craft-libs rev above. Upstream `craft-*` crates are aliased `pho-*` in
`Cargo.toml`; the original package names remain in `Cargo.lock`, `NOTICE` and
[`../ATTRIBUTION.md`](../ATTRIBUTION.md). `hayro`/`vello`/`pho-svg` are not direct P1
dependencies yet; add their patches with the same craft-libs rev when PDF/SVG work starts.
Sources: craft-libs <https://github.com/storytold/craft-libs>, storytold egui fork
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
neither used nor rejected; opting into system fonts later is a separate decision). **P5a bundles**
them unmodified in `packaging/fonts/` (installed at `<install>/share/fonts/`): Noto Sans Symbols 2
v2.008, Noto Sans Symbols v2.003, Noto Sans Math v3.000, Noto Sans v2.015 (official notofonts
releases) and STIXGeneral v1.1.0 (STIX archive) — OFL 1.1, license texts, copyright notices,
reserved-name compliance, pinned release + checksums (`SHA256SUMS`, `SOURCE.txt`, verified by
`scripts/check-fonts.py`).
Future Office-compatible additions (Selawik OFL 1.1, Carlito OFL 1.1, Liberation 2.x OFL 1.1,
Caladea with pinned release matching licence — OFL 1.1 current, Apache-2.0 in LO 26.8.3.1)
must be audited OFL 1.1/Apache-2.0; never Microsoft proprietary or GPL/LGPL/AGPL fonts
(`libobasis26.8-ooofonts` stays excluded).
