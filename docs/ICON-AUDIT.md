# Word desktop icon audit / Kiểm tra icon Docs

**2026-12-30 · Base `560abc1`.** Scope: every non-brand `UiIcon` and the Home ribbon dialog-launcher pictogram and Styles gallery. Reference: the existing private review-only Word Windows desktop pack (Microsoft 365 2611, 20625.20262, White, 1920×1032 client, 100%, EN-US); no reference screenshot or proprietary artwork is included here. The existing PHO live PNG is historical, not a capture of this build.

## Findings and changes

- The baseline 136 mappings (132 distinct Fluent files) were rasterized at 16, 24 and 32 px and individually inspected. 15 upstream sources accidentally pointed at locale variants, not canonical SVGs. Corrected Latin glyphs for Bold/Italic/Underline/Strikeout (regular/filled), Font Color, Clear Formatting, Paragraph Style, Footnote and generic Language; Formatting Marks and Vertical Ruler were replaced by original PHO symbols.
- Initial 16 original geometric assets: Formatting Marks, Hanging/First Line/Right Indent, Spacing Increase/Decrease, Multilevel List, Sort, Vertical Ruler, Page Gaps, Go To Page, Reset Zoom, Split View, Page Size, Cover Page and Format Painter. Reuse the existing 24-point monochrome tint pipeline. Disabled commands remain disabled.
- Find/Search, Blank Page/File and Modified/Edit intentionally share shapes for equivalent metaphors; all other generic mappings now have different assets. Existing eight filled/regular toggle pairs retain their state semantics.
- Reviewed app mark separately; original PHO brand remains unchanged. Dialog launchers use the conventional small down-right corner arrow, preserving the 16-point hit target, and show hover/focus feedback.
- Styles gallery: 58-point tall previews, distinct type sizes and accents, neutral selected border, visible hover/focus, localized No Spacing, and fitted preview text with accessible full names. The native captures revealed English clipping; the follow-up now verifies the actual painted galleys. Paper preview colors follow the document-page preference, including white samples on Black chrome. More Styles honors its existing availability predicate. Compact ribbon controls use the framework Tool glyph role without changing control size or dispatch.
- Initial result at `12cb987`: 138 non-brand mappings, 119 distinct pinned MIT Fluent SVGs and 16 original PHO SVGs; one separately registered PHO brand mark.

## Audit acceptance

`python3 scripts/check-icons.py --self-test`: validates both manifests, exact paths/hash and registry mappings, rejects locale drift, missing/modified assets, unlisted files, reordered map and external SVG content. `cargo test -p pho-docs-ui-egui --lib` checks actual icon registration, bounded SVG parsing and command distinctions in addition to the existing UI geometry/input suite. The asset sheet was rasterized with `rsvg-convert`; this is an asset inspection, not a native screenshot or pixel-matched UI claim.

## Native verification (code commit `12cb9876e5a69e1db76b7ba9de9023d2dbfca6a6`)

- [White, 1920×1032](images/visual-polish/live/live-word-polish-home-white.png) · [Black, 1920×1032](images/visual-polish/live/live-word-polish-home-black.png) · [White, 1100×800](images/visual-polish/live/live-word-polish-home-white-1100.png) · [Full icon sheet](images/visual-polish/live/live-word-polish-icon-audit.png).
- Native PHO Docs on Pop!_OS 24.04 LTS, X11/XComposite client captures, 100% UI scale, EN, Rust 1.99.1, bundled curated LibreOffice 26.8.3 runtime with previously built unchanged bridge, copied `sample/p0/hello.docx` fixture and private state directories, AutoSave off, page color unchanged. Each native app was launched and closed separately; the compact capture resizes the White test window, no interaction with real user documents. Images are unmodified PHO captures.
- The Word pack and PHO sample have different page size/font rendering conditions. Do not compare whole-frame pixel percentages or infer document fidelity from these screenshots. Native Windows/macOS, VI screen captures and 125% scale remain separate from the existing automated EN/VI/DPI geometry suite.

## Follow-up: prefer suitable official Fluent glyphs (30 December 2026)

Reviewed all 3,041 named asset groups in the [pinned upstream asset tree](https://github.com/microsoft/fluentui-system-icons/tree/acc9fdaa5aa29883ff9acf9b5c944c18d2eb7331/assets) and rendered 36 available candidate 24px regular SVGs (three other candidate groups offered only 16/20px). See the [side-by-side follow-up audit](images/visual-polish/live/live-word-polish-fluent-recheck.png), rendered from the actual initial PHO and official upstream SVGs. The old 16-glyph audit sheet and native screenshots above remain evidence for their recorded code commit, not this follow-up.

| PHO command | Pinned Fluent candidate | Decision |
|---|---|---|
| Format Painter | Clipboard Brush; generic Paint Brush also available | Use Clipboard Brush: clipboard + brush communicates copy formatting |
| Sort | Text Sort Ascending | Use: A–Z and downward arrow |
| Zoom Reset | Document 100 | Use: actual-size page metaphor and 100 |
| Split View | Split Horizontal | Use: horizontal split, not vertical |
| Go To Page | Document Arrow Right | Use: page + navigation arrow |
| Multilevel List | Text Bullet List Tree | Keep PHO stepped glyph; candidate already maps to TOC. List Bar Tree variants are 16/20px only |
| Vertical Ruler | Ruler | Keep distinct PHO glyph; existing Ruler command already uses this SVG |
| Formatting Marks | Text Paragraph | Keep simple pilcrow; it matches the Word command metaphor more directly than line+pilcrow |
| Hanging / First Line / Right Indent | Text Indent Decrease/Increase LTR/RTL | No dedicated variant for these distinct indentation controls found; keep truthful originals |
| Spacing Increase / Decrease | Text Add Space Before / After | Before/after is not increase/decrease; keep +/− originals |
| Page Gaps | Document Page Break | Break is already a different command; keep original page-gap symbol |
| Page Size | Document Width / Document Fit | Width and fit are different operations; keep original page dimension symbol |
| Cover Page | Document Header / Book Letter | Header/book are not a cover-page command; keep original page with title/lines |

First follow-up catalog: **138 mapped non-brand entries, 124 distinct pinned Fluent SVGs and 11 original PHO drawings**, with unchanged PHO brand mark. All replacements are canonical original upstream bytes with SHA-256 in the existing manifest; availability and dispatch unchanged.

## Owner-directed final selection: stock Fluent unless already assigned

Use the remaining suitable distinct official variants even if they are approximate rather than custom word-processor pictograms. Swapped six additional original icons: Formatting Marks → Text Paragraph; Right Indent → Text Indent Increase RTL; Spacing Increase/Decrease → Text Add Space Before/After; Page Size → Document Width; Cover Page → Document Header. The exact labels and availability remain unchanged.

Five custom SVGs remain because the closest 24-Regular Fluent asset is already used by a distinct command, including byte-identical locale-direction filename aliases:

| Kept PHO glyph | Colliding Fluent command |
|---|---|
| Hanging Indent | Indent Decrease (Text Indent Decrease LTR = generic asset bytes) |
| First Line Indent | Indent Increase (Text Indent Increase LTR = generic asset bytes) |
| Multilevel List | Table of Contents (Text Bullet List Tree) |
| Vertical Ruler | Ruler |
| Page Gaps | Page Break (Document Page Break) |

A further byte-level check caught the legacy Bullet/Outline View alias (two Fluent filenames with identical SVG bytes). Outline View now uses Document Bullet List. The gate rejects unexpected identical digests across the catalog, preserving only established equivalent metaphors Find/Search, Blank Page/File, Modified/Edit.

Current catalogue: **138 mapped non-brand entries: 133 Fluent mappings over 130 distinct pinned official files, five original PHO glyphs**; original PHO brand mark unchanged. The side-by-side audit above represents the earlier 16-icon decision point; the [final-selection comparison](images/visual-polish/live/live-word-polish-fluent-final-selection.png) shows the six replacements and the five retained collisions.

## Visual consistency of the five remaining PHO originals

After owner feedback, redrew all five using the geometry conventions of the pinned Fluent Regular family: 1.5pt rounded capsules, round joined chevrons, circular list bullets, rounded outlined page/ruler forms, optical margins, and a vertical double-arrow cue for Vertical Ruler. Very short secondary gap marks are 1.25pt. These use original path geometry (not copied upstream SVG paths) and the existing separate hash manifest. Compare [before/after beside actual Fluent reference glyphs](images/visual-polish/live/live-word-polish-fluent-style-five.png), rendered at 16/24/48px in White and [Black](images/visual-polish/live/live-word-polish-fluent-style-five-black.png). Counts, icon registry identities, command availability, and dispatch remain unchanged. See `crates/ui-egui/icons/pho/README.md` for the style rule.

## Remaining Word parity

Word uses colored pictograms and differently sized image layers in several ribbon groups. PHO intentionally keeps the current theme-tinted, clean-room icon pipeline and disabled command truthfulness, rather than copying Office glyphs, fonts or branding. Ribbon density, wider Styles layout, adaptive popup/menu behavior, dialogs and canvas spacing still need live EN/VI, White/Black, 100%/125% viewport checks. The private Word captures are evidence for layout and recognizable command metaphors only.

**VI:** Đã rà toàn bộ icon, sửa 15 nguồn bị lệch locale và vẽ 16 pictogram PHO cho lệnh xử lý văn bản/trang; kiểm tra cả bản filled, các ID thực trong renderer và manifest. Không thay logic lệnh hoặc bật lệnh chưa triển khai. Kiểm tra ảnh SVG không đồng nghĩa đã đạt 1:1 với Word; các màn hình native và độ đậm/màu biểu tượng theo trạng thái vẫn cần đối chiếu tiếp.
