# Attribution

Every asset in this repository is original work or is used under a licence that permits it. The
provenance is recorded here in the same change that adds the asset; dependency licence texts and
notices are generated at packaging time.

| Path | What it is | Author / source | Licence |
|---|---|---|---|
| `apps/pho-docs/`, `crates/ui-egui/`, `scripts/` | P1 Rust scaffold and gate scripts | PHO Docs contributors | MIT OR Apache-2.0 |
| `docs/*.md`, `sample/p0/`, `spike/p0-lok/` | Project documents, original P0 samples and probe sources | PHO Docs contributors | MIT OR Apache-2.0 |
| `crates/ui-egui/src/icons.rs`, `crates/ui-egui/src/theme.rs` | P5d/P5d-UI icon mapping (Fluent UI System Icons MIT) and semantic Office theme tokens/palettes | PHO Docs contributors (icons.rs mapping/theme.rs); Microsoft Corporation (Fluent SVG assets) | MIT OR Apache-2.0 (theme/mapping); MIT (Fluent SVG assets) |
| `crates/ui-egui/icons/fluent/` | Pinned Fluent UI System Icons 24 px monochrome regular and filled SVG assets (127 mappings over 124 canonical files; all unmodified and tinted by theme tokens; no color/fixed-layer assets), `manifest.json`, `LICENSE-MIT` (Copyright (c) 2020 Microsoft Corporation), `NOTICE.md`; generic UI icons only, no Microsoft logo/brand mark/font/screenshot | Microsoft Fluent UI System Icons, commit `acc9fdaa5aa29883ff9acf9b5c944c18d2eb7331`, <https://github.com/microsoft/fluentui-system-icons> | MIT |
| `crates/ui-egui/icons/pho/` | 11 original 24 px monochrome geometric glyphs; separate SHA-256 manifest; not traced from Office artwork | PHO Docs project | MIT OR Apache-2.0 |
| `assets/brand/pho-docs.svg`, `assets/brand/pho-docs-animated.svg`, `assets/brand/pho-docs-256.png` | PHO Docs logo set: original PHO Suite brand artwork (2026-12-21), static app mark/window/taskbar icon source, animated README variant, and 256 px PNG rasterised from the static SVG; SVGs unmodified from the suite logo set, in-app renderer adds only a layer class for color preservation | PHO Suite contributors | MIT OR Apache-2.0 |
| `docs/DESIGN-POLISH.en.md`, `docs/DESIGN-POLISH.vi.md`, `docs/images/visual-polish/` | P5d/UI-first visual specification, new Office look/theme/icon audit, P5d light/dark baseline screenshots and live 1920×1032 captures | PHO Docs contributors | MIT OR Apache-2.0 |
| `fixtures/doc-fidelity/` | P0.1 original DOCX/ODT/RTF/TXT fidelity fixtures, manifest and golden page PNGs (generated locally with cached LibreOffice 26.8.3.1; no Microsoft template/asset/font) | PHO Docs contributors | MIT OR Apache-2.0 |
| `LICENSE-MIT`, `LICENSE-APACHE` | Standard licence texts | SPDX / the respective licence authors | MIT / Apache-2.0 |
| `packaging/fonts/` | Bundled audited A6 font set: Noto Sans Symbols 2 v2.008, Noto Sans Symbols v2.003, Noto Sans Math v3.000, Noto Sans v2.015 (notofonts releases) and STIXGeneral v1.1.0 (STIX archive), unmodified; `pho-fonts.conf`, license texts and SHA256SUMS | Noto Project Authors / STIX Fonts contributors (see `packaging/fonts/SOURCE.txt` and `licenses/`) | SIL Open Font License 1.1; STIX Reserved Font Name; no Microsoft/GPL/LGPL/AGPL fonts |

No third-party images or templates are bundled in P1. The UI-first slice bundles generic SVG UI icons from Fluent UI System Icons under MIT (pinned commit, `LICENSE-MIT`, copyright notice, manifest hashes and `scripts/check-icons.py`), and original app screenshots; the PHO Docs app logo is original PHO Suite brand artwork under `assets/brand/`. No Microsoft screenshot/logo/avatar/font/trademark or research screenshot is copied. No Microsoft font (including Segoe Fluent Icons/Segoe MDL2 Assets) is bundled. Inter comes from the pinned craft-ui dependency, not a new bundled asset. The A6 font set is now bundled in `packaging/fonts/` (P5a, unmodified upstream binaries
with license texts, copyright notices, reserved-name notices and pinned checksums verified by
`scripts/check-fonts.py`).

## Dependencies

Dependencies are resolved by Cargo and keep their own licences; the exact versions and sources are
in `Cargo.lock`. The direct workspace dependencies (same pins as PHO Typeset at scaffold) are:

| Crate | Purpose | Licence | Source |
|---|---|---|---|
| `craft-ui`, `craft-theme`, `craft-i18n`, `craft-i18n-build`, `craft-host`, `craft-window` | UI runtime, tokens, catalogs, host and frame policy | MIT OR Apache-2.0 | <https://github.com/storytold/craft-libs> |
| `egui`, `eframe` (storytold fork) | Native UI foundation | MIT OR Apache-2.0 | <https://github.com/storytold/egui> |
| `winit` (storytold fork, patched) | Native windows | MIT OR Apache-2.0 | <https://github.com/storytold/winit> |

`cargo deny check` passed on the generated `Cargo.lock` with the scaffold `deny.toml`; it permits
only permissive and file-level copyleft licences and rejects GPL/LGPL/AGPL-only dependencies.
