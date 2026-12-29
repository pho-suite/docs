# Word desktop icon audit / Kiểm tra icon Docs

**2026-12-30 · Base `560abc1`.** Scope: every non-brand `UiIcon` and the Home ribbon dialog-launcher pictogram and Styles gallery. Reference: the existing private review-only Word Windows desktop pack (Microsoft 365 2611, 20625.20262, White, 1920×1032 client, 100%, EN-US); no reference screenshot or proprietary artwork is included here. The existing PHO live PNG is historical, not a capture of this build.

## Findings and changes

- The baseline 136 mappings (132 distinct Fluent files) were rasterized at 16, 24 and 32 px and individually inspected. 15 upstream sources accidentally pointed at locale variants, not canonical SVGs. Corrected Latin glyphs for Bold/Italic/Underline/Strikeout (regular/filled), Font Color, Clear Formatting, Paragraph Style, Footnote and generic Language; Formatting Marks and Vertical Ruler were replaced by original PHO symbols.
- 16 original geometric assets: Formatting Marks, Hanging/First Line/Right Indent, Spacing Increase/Decrease, Multilevel List, Sort, Vertical Ruler, Page Gaps, Go To Page, Reset Zoom, Split View, Page Size, Cover Page and Format Painter. Reuse the existing 24-point monochrome tint pipeline. Disabled commands remain disabled.
- Find/Search, Blank Page/File and Modified/Edit intentionally share shapes for equivalent metaphors; all other generic mappings now have different assets. Existing eight filled/regular toggle pairs retain their state semantics.
- Reviewed app mark separately; original PHO brand remains unchanged. Dialog launchers use the conventional small down-right corner arrow, preserving the 16-point hit target, and show hover/focus feedback.
- Styles gallery: 58-point tall previews, distinct type sizes and accents, neutral selected border, visible hover/focus, localized No Spacing, and bounded preview text with accessible full names. More Styles honors its existing availability predicate.
- Result: 138 non-brand mappings, 119 distinct pinned MIT Fluent SVGs and 16 original PHO SVGs; one separately registered PHO brand mark.

## Audit acceptance

`python3 scripts/check-icons.py --self-test`: validates both manifests, exact paths/hash and registry mappings, rejects locale drift, missing/modified assets, unlisted files, reordered map and external SVG content. `cargo test -p pho-docs-ui-egui --lib` checks actual icon registration, bounded SVG parsing and command distinctions in addition to the existing UI geometry/input suite. The asset sheet was rasterized with `rsvg-convert`; this is an asset inspection, not a native screenshot or pixel-matched UI claim.

## Remaining Word parity

Word uses colored pictograms and differently sized image layers in several ribbon groups. PHO intentionally keeps the current theme-tinted, clean-room icon pipeline and disabled command truthfulness, rather than copying Office glyphs, fonts or branding. Ribbon density, wider Styles layout, adaptive popup/menu behavior, dialogs and canvas spacing still need live EN/VI, White/Black, 100%/125% viewport checks. The private Word captures are evidence for layout and recognizable command metaphors only.

**VI:** Đã rà toàn bộ icon, sửa 15 nguồn bị lệch locale và vẽ 16 pictogram PHO cho lệnh xử lý văn bản/trang; kiểm tra cả bản filled, các ID thực trong renderer và manifest. Không thay logic lệnh hoặc bật lệnh chưa triển khai. Kiểm tra ảnh SVG không đồng nghĩa đã đạt 1:1 với Word; các màn hình native và độ đậm/màu biểu tượng theo trạng thái vẫn cần đối chiếu tiếp.
