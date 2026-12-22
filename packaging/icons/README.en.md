# PHO Docs package icons

**Updated:** 2026-12-23.

[English](README.en.md) | [Tiếng Việt](README.vi.md)

Packaging for Linux/Windows/macOS is not implemented here yet (P5c). When it lands, use the
original PHO Docs brand artwork from `assets/brand/` directly:

- package/desktop icon: `assets/brand/pho-docs.svg` (static 512×512 SVG) or the rasterised
  `assets/brand/pho-docs-256.png` where a PNG is required;
- animated README/splash surface: `assets/brand/pho-docs-animated.svg`.

Do not copy a second vector file into this folder; the app window/taskbar icon is generated from
the same static SVG/PNG in `crates/ui-egui/src/lib.rs` and `icons.rs`. See `ATTRIBUTION.md` and
`NOTICE.md` for provenance (original PHO Suite logo set, 2026-12-21).
