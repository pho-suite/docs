# PHO Docs document fidelity corpus (P0.1)

**Tiếng Việt:** [README.vi.md](README.vi.md)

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
`constructs`, `license`, `sha256`, `expected` (`status`, `text_markers`, part-scoped
`structure_tokens` mapping, `known_loss`, `golden` page hashes) and the manifest lists
`unsupported_constructs` that are **not tested and not claimed** (headers/footers, fields/TOC/
cross-refs, hyperlinks/bookmarks, footnotes/endnotes/comments, tracked revisions, equations/
charts/shapes, floating image wrap, long-pagination/hyphenation, encrypted/macro files).

`structure_tokens` is scoped to the XML part that must contain the construct (`document` =
`word/document.xml` or `content.xml`; `styles` = `word/styles.xml` or `styles.xml`; `numbering` =
`word/numbering.xml`; `file` = raw RTF/TXT). A token present only in `styles.xml` cannot satisfy a
document-application check.

License: original PHO Docs fixtures under `MIT OR Apache-2.0` (same as project code).

## Harness

```sh
# Requires Pillow + optional PATH tools pdfinfo/pdftoppm.
python3 scripts/fidelity-check.py
```

Requirements and gates:

- **Pillow is required** for the golden pixel gate; a missing Pillow fails preflight non-zero
  (it is never treated as a skipped pass). `pdfinfo`/`pdftoppm` are used when available for PDF
  page count and page rendering.
- Manifest validation fails closed on path traversal/`<id>.<format>` mismatch, wrong
  format/extension, symlink/regular-file violation, empty/oversized file, SHA-256 mismatch,
  duplicate fixture, invalid expected fields or unscoped/unknown structure parts. Symlink test
  creation failure is an explicit negative-test failure (not a silent skip). Malformed DOCX/ODT
  must be rejected by the bridge. Each harness run also self-tests the status classifier,
  part-scoped token check, RTF decoder and low-level (1..255) pixel diff.
- Per fixture: open → non-empty tile → baseline PDF/header/page render → text/structure markers →
  deterministic end edit → save → Undo → Redo → part-scoped structural + decoded text checks on
  each save → fresh-process reopen → PDF page count/size check → golden pixel diff using **all
  non-zero** differing pixels (`hist[1:]`; mean abs ≤ 2.0/255, differing pixels ≤ 2.0% in
  `image_diff_tolerance`). RTF text markers are decoded from `\uN`/`\'hh` escapes and checked too.
- Status semantics: `pass` = all checks pass; `known-loss` = expected status `known-loss` and
  **only** failures explicitly listed in `expected.known_loss`; any unexpected failure (including
  `golden_pixel_p*`) is `fail` and exits non-zero; integrity failures (`source_unchanged`,
  reopen/marker checks) are always `corrupt` even if listed as known loss; `unsupported` manifest
  entries are skipped non-blocking and listed as not claimed. `fail`/`corrupt` exit non-zero.
- Artifacts are written to `target/fidelity/<fixture>-<format>/` and
  `target/fidelity/report.json`; golden PNGs live in `golden/` and carry SHA-256 hashes in the
  manifest.
- `--update-golden` regenerates golden PNGs, removes stale pages for the fixture/format, updates
  the manifest `expected.golden` pages/hashes atomically, then writes `manifest.json`; run normal
  mode afterwards to verify hashes and diffs.

## Current verified result (2026-12-21, cached LO 26.8.3.1)

- Negative tests + helper self-tests: PASS (traversal, symlink, hash mismatch, duplicate, wrong
  extension/format/unscoped part, malformed DOCX/ODT rejected; RTF decode/part scope/low-pixel diff/
  status classifier pass).
- All 12 fixture entries: **pass**; 16 golden pages (sections-layout: 3 pages each; page 1
  portrait, pages 2–3 landscape); baseline vs golden mean abs diff 0.0, differing pixels 0.0%.
- `sections-layout` multi-section/mixed orientation verified structurally and by page render
  dimensions; reopen retains edited marker and page count/size.
- Known limits: this is a Linux/cached-LOK baseline only; no live Word/Windows oracle, no complex
  headers/footers/fields/comments/revisions/equations/images yet; those remain in
  `unsupported_constructs` and must stay disabled/truthful in UI. CI wiring is deferred because
  workflow changes are R3.


## P1-A1 Unicode Vietnamese paragraph semantics (native-verified 2027-01-02)

The new `unicode-vi-paragraph.docx` and `.odt` are original deterministic
fixtures generated by `scripts/build-fidelity-vi-fixtures.py` (fixed ZIP
member order/time/mode, stored entries). They cover multitone Vietnamese,
a deliberately decomposed combining-mark row, repeated spaces, tabs and a
line break, and applied inherited paragraph alignment/indent/line spacing
with one direct alignment override. The optional manifest
`expected.semantics.paragraphs` checks ordered actual body text and effective
paragraph style properties through source/edit/undo/redo and a native fresh
reopen selection. Text is exact except the single expressly designated NFC
equivalence row; no casefold or whitespace collapse. Reopen selection uses
canonical Unicode equivalence with only CRLF and one terminal line-break
normalization. The existing 12 fixture checks/goldens are unchanged.

**Verified with the pinned native Linux/LOK 26.8.3.1 renderer.** Both new
fixtures passed all 64 individual checks (32 per format) in an isolated
native run. Only their two visually inspected golden PNGs and hashes were
added; the original 12 manifest entries and 16 golden pages remain unchanged.
The subsequent normal strict gate passed all 14 fixtures with 18 golden
pages. This is not a live Microsoft Word/Windows comparison and does not
claim bidi visual ordering, font fallback, joined Arabic shaping, or Hebrew
coverage.

## P1-A2a Bundled font fallback corpus (native-verified 2027-01-02)

The original deterministic `unicode-font-fallback.docx` and `.odt`
fixtures request only Noto Sans in the source. Vietnamese, Greek and
Cyrillic control characters are accompanied by three symbols whose audited
bundled CMAPs have exactly one candidate family each: ⚙ and ⑩ in Noto Sans
Symbols, ➔ in Noto Sans Symbols 2; none is covered by Noto Sans. The optional
`expected.pdf_glyph_fonts` check requires exact Unicode characters in actual
positive-size PDF text spans with the corresponding embedded, Unicode-mapped,
audited font families, at both baseline and fresh reopen. It uses the existing
Poppler tools, fails when evidence is unavailable, and does not infer rendered
font identity from source XML or a document-wide font list alone. The existing
semantic checks still require exact logical text through source/edit/Undo/Redo
and reopen.

**Verified with the pinned native Linux/LOK 26.8.3.1 renderer.** Both new
fixtures passed all 68 checks (34 per format), including 24 exact glyph/font
observations across baseline and fresh reopen: Ắ/Ω/Ж in Noto Sans, ⚙/⑩
in Noto Sans Symbols, and ➔ in Noto Sans Symbols 2. The raw PDF spans
confirmed those families and the PDF embedded only these three audited
Unicode-mapped fonts. Only the two visually inspected new golden pages and
their hashes were added; the original 14 fixture entries and 18 goldens are
unchanged. The subsequent normal strict gate passed 16/16 fixtures with
20 golden pages. This is not a claim of bidi visual ordering, joined Arabic
shaping, Hebrew/CJK/emoji coverage, arbitrary font substitution, or
Microsoft Word/Windows parity.
