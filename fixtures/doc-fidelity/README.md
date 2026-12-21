# PHO Docs document fidelity corpus (P0.1)

**Updated:** 2026-12-21.

Original clean-room Word-compatible fixtures for the P0.1 fidelity gate. No Microsoft template,
asset, font, icon or screenshot is included. All fixture content was written for PHO Docs from
plain text/OOXML/ODF; ODT/RTF conversions and golden PDF/page images were generated locally with
the cached LibreOffice 26.8.3.1 build (`buildid=861effc5289d539f15c4c18d1ba8579ffd78728b`).

## Fixture families (12 files, 5 cases)

| Fixture ID | Formats | Constructs covered (tested) |
|---|---|---|
| `basic-text` | DOCX, ODT, RTF, TXT | paragraphs, runs, Vietnamese Unicode, tabs, line break, special characters |
| `styles` | DOCX, ODT | built-in Title/Subtitle/Heading 1/Heading 2, custom paragraph style `PHOSubtitle` based on Subtitle, custom character style `PHOStrong` based on DefaultParagraphFont |
| `lists` | DOCX, ODT | numbered list, bullet list, multilevel nested items (levels 0/1) |
| `tables` | DOCX, ODT | table, merged cells (gridSpan / number-columns-spanned), column widths, borders, shading, repeating header row |
| `sections-layout` | DOCX, ODT | multiple sections, mixed portrait/landscape A4, page margins, explicit page break |

`manifest.json` is the source of truth: each entry records `fixture_id`, `format`, `path`,
`constructs`, `license`, `sha256`, `expected` (`status`, `text_markers`, `structure_tokens`,
`known_loss`, `golden` page hashes) and the manifest lists `unsupported_constructs` that are
**not tested and not claimed** (headers/footers, fields/TOC/cross-refs, hyperlinks/bookmarks,
footnotes/endnotes/comments, tracked revisions, equations/charts/shapes, floating image wrap,
large-pagination/hyphenation, encrypted/macro files).

License: original PHO Docs fixtures under `MIT OR Apache-2.0` (same as project code).

## Harness

```sh
# Requires cached LOK bridge + runtime; optional PATH tools pdfinfo/pdftoppm and Pillow.
python3 scripts/fidelity-check.py
```

The harness (R2 local test tool; no network) verifies manifest paths/hashes/symlinks/duplicates and
malformed documents (negative tests), then for every fixture runs: open -> non-empty tile ->
baseline PDF/header/page render -> text/structure markers -> deterministic end edit -> save ->
Undo -> Redo -> structural/text checks on each save -> fresh-process reopen -> PDF page count/size
check -> golden page pixel diff (mean abs ≤ 2.0/255, differing pixels ≤ 2.0). Artifacts are written
to `target/fidelity/<fixture>-<format>/` and `target/fidelity/report.json`; golden PNGs live in
`golden/`. Report status is `pass`, `known-loss` (explicitly listed expected loss), `unsupported`
(not claimed), `corrupt`/`fail` (blocking).

## Current verified result (2026-12-21, cached LO 26.8.3.1)

- Negative tests: PASS (traversal, symlink, hash mismatch, duplicate, wrong extension/format,
  malformed DOCX/ODT rejected by bridge).
- All 12 fixture entries: **pass**; 16 golden pages (sections-layout: 3 pages each; page 1
  portrait, pages 2–3 landscape); baseline vs golden mean abs diff 0.0, differing pixels 0.0%.
- `sections-layout` multi-section/mixed orientation verified structurally and by page render
  dimensions; reopen retains edited marker and page count.
- Known limits: this is a Linux/cached-LOK baseline only; no live Word/Windows oracle, no complex
  headers/footers/fields/comments/revisions/equations/images yet; those remain in
  `unsupported_constructs` and must stay disabled/truthful in UI. CI wiring is deferred because
  workflow changes are R3.
