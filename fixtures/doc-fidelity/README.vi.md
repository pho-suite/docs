# Bộ dữ liệu fidelity tài liệu PHO Docs (P0.1)

**English:** [README.md](README.md)

**Cập nhật:** 2026-12-21.

Fixture nguyên bản clean-room tương thích Word cho cổng fidelity P0.1. Không chứa template, asset,
font, icon hay screenshot Microsoft. Toàn bộ nội dung fixture được viết cho PHO Docs từ text/OOXML/ODF
thuần; chuyển đổi ODT/RTF và PDF/trang ảnh golden được tạo local bằng bản LibreOffice 26.8.3.1 cache
(`buildid=861effc5289d539f15c4c18d1ba8579ffd78728b`).

## Nhóm fixture (12 file, 5 nhóm)

| Fixture ID | Định dạng | Construct được phủ (đã test) |
|---|---|---|
| `basic-text` | DOCX, ODT, RTF, TXT | đoạn, run, Unicode tiếng Việt, tab, xuống dòng, ký tự đặc biệt |
| `styles` | DOCX, ODT | Title/Subtitle/Heading 1/Heading 2 dựng sẵn, style đoạn tùy chỉnh `PHOSubtitle` based on Subtitle, style ký tự tùy chỉnh `PHOStrong` based on DefaultParagraphFont |
| `lists` | DOCX, ODT | danh sách số, bullet, mục lồng nhiều cấp (cấp 0/1) |
| `tables` | DOCX, ODT | bảng, ô gộp (gridSpan / number-columns-spanned), độ rộng cột, viền, shading, hàng header lặp |
| `sections-layout` | DOCX, ODT | nhiều section, A4 trộn portrait/landscape, lề trang, page break rõ ràng |

`manifest.json` là nguồn sự thật: mỗi entry ghi `fixture_id`, `format`, `path`, `constructs`,
`license`, `sha256`, `expected` (`status`, `text_markers`, `structure_tokens` theo part,
`known_loss`, hash trang `golden`) và manifest liệt kê `unsupported_constructs` **không test/không claim**
(headers/footers, fields/TOC/cross-refs, hyperlink/bookmark, footnote/endnote/comment, revision theo dõi,
equation/chart/shape, ảnh nổi wrap, phân trang dài/hyphenation, file mã hoá/macro).

`structure_tokens` được scope theo part XML phải chứa construct (`document` = `word/document.xml`
hoặc `content.xml`; `styles` = `word/styles.xml` hoặc `styles.xml`; `numbering` = `word/numbering.xml`;
`file` = RTF/TXT thô). Token chỉ có trong `styles.xml` không thể thoả check áp dụng vào tài liệu.

License: fixture gốc của PHO Docs dưới `MIT OR Apache-2.0` (như code dự án).

## Harness

```sh
# Cần Pillow + công cụ PATH pdfinfo/pdftoppm nếu có.
python3 scripts/fidelity-check.py
```

Yêu cầu và gate:

- **Bắt buộc Pillow** cho cổng pixel golden; thiếu Pillow fail preflight khác 0 (không bao giờ coi là skip pass).
  `pdfinfo`/`pdftoppm` được dùng khi có để kiểm số trang và render trang.
- Validate manifest fail closed: path traversal/lệch `<id>.<format>`, sai format/đuôi, symlink/không phải
  file thường, file rỗng/quá cỡ, lệch SHA-256, fixture trùng, expected field sai hoặc part structure
  chưa scope/không hợp lệ. Tạo symlink lỗi là negative test fail rõ ràng (không skip im lặng). DOCX/ODT
  malformed phải bị bridge từ chối. Mỗi lần chạy còn self-test status classifier, check token theo part,
  decoder RTF và diff pixel mức thấp (1..255).
- Mỗi fixture: mở → tile khác rỗng → render PDF/header/trang gốc → marker text/structure → sửa cuối xác
  định → lưu → Undo → Redo → kiểm cấu trúc theo part + text giải mã trên từng bản lưu → mở lại tiến trình
  mới → kiểm số trang/kích thước trang PDF → diff pixel golden dùng **mọi pixel khác 0** (`hist[1:]`;
  mean abs ≤ 2.0/255, pixel khác ≤ 2.0% trong `image_diff_tolerance`). Marker text RTF được giải mã từ
  escape `\uN`/`\'hh` và cũng được kiểm.
- Ngữ nghĩa trạng thái: `pass` = mọi check qua; `known-loss` = expected status `known-loss` và **chỉ**
  failure nằm trong `expected.known_loss`; mọi failure bất ngờ (kể cả `golden_pixel_p*`) là `fail`, exit khác 0;
  failure toàn vẹn (`source_unchanged`, check mở lại/marker) luôn `corrupt` dù có liệt kê known loss;
  entry `unsupported` được bỏ qua không chặn và ghi là không claim. `fail`/`corrupt` exit khác 0.
- Artifact ghi ở `target/fidelity/<fixture>-<format>/` và `target/fidelity/report.json`; PNG golden nằm ở
  `golden/` kèm SHA-256 trong manifest.
- `--update-golden` tạo lại PNG golden, xoá trang cũ của fixture/format, cập nhật atomic pages/hash
  `expected.golden` trong manifest rồi ghi `manifest.json`; chạy mode thường sau đó để kiểm hash/diff.

## Kết quả thật 2026-12-21 (LO cache 26.8.3.1)

- Negative test + self-test helper: PASS (từ chối traversal, symlink, lệch hash, trùng, sai đuôi/format/part
  chưa scope, DOCX/ODT malformed; decoder RTF/scope part/diff pixel thấp/classifier pass).
- Cả 12 entry fixture: **pass**; 16 trang golden (sections-layout 3 trang mỗi định dạng; trang 1 portrait,
  trang 2–3 landscape); baseline vs golden mean abs diff 0.0, pixel khác 0.0%.
- `sections-layout` nhiều section/trộn hướng được kiểm cấu trúc và kích thước render trang; mở lại giữ marker
  đã sửa, số trang/kích thước trang.
- Giới hạn đã biết: đây chỉ là baseline Linux/LOK cache; chưa có oracle Word/Windows trực tiếp; chưa phủ
  headers/footers/fields/comments/revisions/equations/images phức tạp — các mục đó nằm trong
  `unsupported_constructs` và phải giữ disabled trung thực trong UI. Nối CI để sau vì đổi workflow là R3.


## P1-A1 Ngữ nghĩa đoạn văn tiếng Việt Unicode (kiểm chứng native 2027-01-02)

Hai fixture gốc `unicode-vi-paragraph.docx` và `.odt` được tạo tái lập bởi
`scripts/build-fidelity-vi-fixtures.py`. Nội dung gồm nhiều dấu tiếng Việt,
một đoạn sử dụng dấu tổ hợp, khoảng trắng lặp, tab, xuống dòng, kiểu đoạn
kế thừa căn lề/thụt lề/giãn dòng và một ghi đè căn lề trực tiếp.
`expected.semantics.paragraphs` kiểm tra thứ tự và nội dung đoạn thực tế,
thuộc tính kiểu có hiệu lực, qua nguồn/sửa/hoàn tác/làm lại và đọc lại từ
lõi mới. So sánh chính xác trừ đoạn tổ hợp được cho phép tương đương NFC;
lựa chọn văn bản khi mở lại cho phép tương đương Unicode và chuẩn hoá CRLF
cùng một dấu xuống dòng cuối. Không bỏ dấu, không đổi hoa/thường, không gộp
khoảng trắng. Không thay đổi 12 fixture/golden cũ.

**Đã kiểm chứng bằng renderer native Linux/LOK 26.8.3.1 được ghim.** Hai
fixture mới vượt qua toàn bộ 64 kiểm tra riêng lẻ (32 mỗi định dạng) trong
lần chạy native cô lập. Chỉ bổ sung hai PNG golden đã kiểm tra trực quan
và hash tương ứng; giữ nguyên 12 entry manifest và 16 trang golden cũ.
Sau đó, cổng kiểm tra strict ở chế độ thường đạt 14/14 fixture với 18 trang
golden. Đây không phải đối chiếu trực tiếp Microsoft Word/Windows, cũng
không tuyên bố hỗ trợ trật tự hiển thị bidi, fallback phông chữ, ghép chữ
Ả Rập hay tiếng Hebrew.

## P1-A2a Bộ kiểm tra fallback phông chữ đi kèm (kiểm chứng native 2027-01-02)

Hai fixture gốc tái lập `unicode-font-fallback.docx` và `.odt` chỉ yêu cầu
Noto Sans trong nguồn. Các ký tự đối chứng tiếng Việt, Hy Lạp, Cyrillic đi kèm
ba ký hiệu có đúng một họ phông ứng viên theo CMAP đi kèm đã kiểm toán:
⚙ và ⑩ trong Noto Sans Symbols, ➔ trong Noto Sans Symbols 2; Noto Sans không
chứa ba ký hiệu này. Kiểm tra tùy chọn `expected.pdf_glyph_fonts` yêu cầu
ký tự Unicode chính xác trong các span văn bản PDF có kích thước dương, ứng
với họ phông đã kiểm toán được nhúng và có ánh xạ Unicode, ở cả bản gốc và
bản mở lại từ lõi mới. Dùng công cụ Poppler hiện có, thất bại nếu thiếu bằng
chứng, không suy luận phông render chỉ từ XML nguồn hoặc danh sách phông
của toàn PDF. Các kiểm tra ngữ nghĩa hiện có tiếp tục yêu cầu nội dung logic
chính xác qua nguồn/sửa/hoàn tác/làm lại/mở lại.

**Đã kiểm chứng bằng renderer native Linux/LOK 26.8.3.1 được ghim.** Hai
fixture mới vượt qua toàn bộ 68 kiểm tra (34 mỗi định dạng), gồm 24 quan sát
ký tự/phông chữ chính xác ở bản gốc và bản mở lại từ lõi mới: Ắ/Ω/Ж dùng
Noto Sans, ⚙/⑩ dùng Noto Sans Symbols và ➔ dùng Noto Sans Symbols 2.
Các span PDF thô xác nhận đúng họ phông; PDF chỉ nhúng ba phông đã kiểm
toán này với ánh xạ Unicode. Chỉ bổ sung hai trang golden mới đã kiểm tra
trực quan cùng hash; giữ nguyên 14 entry fixture và 18 golden cũ. Cổng
strict ở chế độ thường sau đó đạt 16/16 fixture với 20 trang golden.
Không tuyên bố trật tự hiển thị bidi, ghép chữ Ả Rập, độ phủ Hebrew/CJK/emoji,
thay thế phông tùy ý hoặc tương đương Microsoft Word/Windows trong phạm vi này.
