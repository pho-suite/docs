# Attribution

Every asset in this repository is original work or is used under a licence that permits it. The
provenance is recorded here in the same change that adds the asset; dependency licence texts and
notices are generated at packaging time.

| Path | What it is | Author / source | Licence |
|---|---|---|---|
| `apps/pho-docs/`, `crates/ui-egui/`, `scripts/` | P1 Rust scaffold and gate scripts | PHO Docs contributors | MIT OR Apache-2.0 |
| `docs/*.md`, `sample/p0/`, `spike/p0-lok/` | Project documents, original P0 samples and probe sources | PHO Docs contributors | MIT OR Apache-2.0 |
| `crates/ui-egui/src/icons.rs`, `crates/ui-egui/src/theme.rs` | P5d original code-drawn geometric vector icons (no image/SVG asset) and semantic theme tokens | PHO Docs contributors | MIT OR Apache-2.0 |
| `docs/DESIGN-POLISH.en.md`, `docs/DESIGN-POLISH.vi.md`, `docs/images/visual-polish/` | P5d visual-polish specification/audit and 90 original screenshots of the running app (light/dark) | PHO Docs contributors | MIT OR Apache-2.0 |
| `fixtures/doc-fidelity/` | P0.1 original DOCX/ODT/RTF/TXT fidelity fixtures, manifest and golden page PNGs (generated locally with cached LibreOffice 26.8.3.1; no Microsoft template/asset/font) | PHO Docs contributors | MIT OR Apache-2.0 |
| `LICENSE-MIT`, `LICENSE-APACHE` | Standard licence texts | SPDX / the respective licence authors | MIT / Apache-2.0 |
| `packaging/fonts/` | Bundled audited A6 font set: Noto Sans Symbols 2 v2.008, Noto Sans Symbols v2.003, Noto Sans Math v3.000, Noto Sans v2.015 (notofonts releases) and STIXGeneral v1.1.0 (STIX archive), unmodified; `pho-fonts.conf`, license texts and SHA256SUMS | Noto Project Authors / STIX Fonts contributors (see `packaging/fonts/SOURCE.txt` and `licenses/`) | SIL Open Font License 1.1; STIX Reserved Font Name; no Microsoft/GPL/LGPL/AGPL fonts |

No third-party images, icons or templates are bundled in P1. P5d ships original code-drawn icons
and original app screenshots (no Microsoft asset/icon/logo/screenshot/font/trademark and no
research screenshot copied); Inter comes from the pinned craft-ui dependency, not a new bundled
asset. The A6 font set is now bundled in `packaging/fonts/` (P5a, unmodified upstream binaries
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
