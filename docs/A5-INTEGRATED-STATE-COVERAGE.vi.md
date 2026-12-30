# A5 — Đối chiếu toàn bộ màn hình PHO Docs

**Mốc:** stack #88, `b8e9c06`; ảnh Styles và hai trạng thái bổ sung từ nhánh A5. So sánh bộ Word 365 phiên bản 2611/build 20625.20262 do người dùng cung cấp (1920×1032, Windows 11, 100%, White/Black). Không tuyên bố giống 100% khi thiếu backend hoặc ảnh tham chiếu. Không đưa ảnh Word vào repository.

## Bằng chứng thực tế

Chạy PHO Docs native + LibreOfficeKit pinned trong Xvfb riêng, tệp mẫu DOCX dùng một lần, checksum đầu vào không đổi; không dùng desktop hay tài liệu đang mở của người dùng. Mỗi montage là ảnh chụp thật, không mockup. Điểm chụp #88: 1920×1032 White/EN, 1100×800 Black/VI, 640×480 White/EN. Các điểm chụp A5 mới ghi rõ bên dưới. Đối chiếu 44 trạng thái của bộ ảnh Word; **39/44 tuyến trạng thái được chụp lại trong sweep này**, tính tuyến Save ở 1100 và tính Options General là route Options, không phải 39 màn hình đã đạt parity. Năm còn lại có bằng chứng native ở các PR trước, xem bảng; chưa chạy lại ở A5. Không có một workflow native mới xuyên suốt tất cả bước; đây là ảnh từng trạng thái, các workflow chỉnh/saving/export vẫn có test và corpus hiện tại.

| Bộ ảnh PHO thực tế | Nội dung |
|---|---|
| [1920 ribbon](images/visual-polish/live/live-word-polish-a5-ribbons1920.png) | Home, Insert, Draw, Design, Layout, References, Mailings, Review, View, Help |
| [1920 File + Start](images/visual-polish/live/live-word-polish-a5-file1920.png) | Start, Home, New, Open, Recent, Info, SaveAs, Print, Export |
| [1920 dialogs](images/visual-polish/live/live-word-polish-a5-dialogs1920.png) | Font, Paragraph, Replace, Count, Table, Picture, grid |
| [1920 Options](images/visual-polish/live/live-word-polish-a5-options1920.png) | Tám category, mỗi ảnh được mở đúng category |
| [1920 views/panes](images/visual-polish/live/live-word-polish-a5-views1920.png) | Read, Outline, Draft, Focus, panes, Find, search |
| [1100 Black/VI ribbon](images/visual-polish/live/live-word-polish-a5-ribbons1100.png) | Tất cả 10 tab |
| [1100 Black/VI File](images/visual-polish/live/live-word-polish-a5-file1100.png) | Có Save, Options, Start và các đích File |
| [640 compact](images/visual-polish/live/live-word-polish-a5-compact640.png) | Home, Insert, overflow tabs, File, Options, Start |
| [A5 Info history](images/visual-polish/live/live-word-polish-a5-history.png) | Snapshot thật từ fixture; không có cloud giả |
| [A5 Text Mode](images/visual-polish/live/live-word-polish-a5-text-mode.png) | Chế độ riêng của PHO, không có tương đương Word chính xác |
| [A5 Styles](STYLE-GALLERY-A5-AUDIT.md) | Trước/sau, thực sự áp Heading 1 và mở pane |

## Inventory theo 44 ảnh tham chiếu

| Word state(s) | PHO hiện tại và chênh lệch còn lại |
|---|---|
| start, backstage-home, backstage-new | Tuyến Start/File/template thật; keyboard và gallery responsive đã sửa. Không có template online giả. |
| backstage-open, backstage-recent | Open tệp và pin/recent thật; native file chooser, cloud locations chưa có parity. |
| backstage-info, backstage-info-history | Snapshot local thật, Restore as copy; chỉ hiển thị metadata có nguồn. |
| backstage-save, backstage-saveas | Save hiện là tuyến File riêng ở PHO (ảnh 1100); Word quay về editor. Đây là gap UX có khả năng sửa với core hiện tại, không cần giả Save. SaveAs path/overwrite thực. |
| backstage-print, backstage-export-pdf | Xuất PDF thực; Word preview/printer/page selection chưa có renderer/native printer tương ứng. |
| backstage-options, options-general, options-display, options-proofing, options-save, options-language, options-keyboard, options-customize-ribbon, options-trust-center | 8 nhóm Options thực; QAT còn là danh sách đơn, Word là giao diện hai danh sách. Proofing/security/ribbon customization có phần backend thiếu; không giả hỗ trợ. |
| editor-home | A4: Font, Paragraph, line spacing đã đo; A5 Styles mới 674pt desktop. Clipboard Select/Copy ownership và Editing split còn khác; Format Painter chưa có thật. |
| editor-insert | Những command hỗ trợ đã chia nhóm; Table/Picture có picker/menu; media/fields/links/contextual backend còn thiếu. |
| editor-layout | Page Setup/Paragraph đã polish; kích thước glyph, nhóm đo trước; Arrange và phần geometry thiếu authority. |
| editor-references | Một số command thực; nhiều Word fields/citations/TOC workflow chưa triển khai. |
| editor-review | Count thực, comments/revisions/proofing còn thiếu backend. |
| editor-view | Có các view cục bộ, không giả view layout Word đầy đủ. |
| command-search, dialog-find | Search command và tìm nội dung thực, ownership tách editor; không có toàn bộ Word command catalog. |
| dialog-font-paragraph | Font thật chụp mới; Paragraph riêng cũng chụp mới. Thiếu ảnh Word Paragraph riêng nên chỉ so role, không tuyên bố hình học tuyệt đối. |
| dialog-insert-picture, dialog-insert-table | Input path / bảng thực; native file chooser chưa có; không có full Picture/Tab contextual commands. |
| dialog-replace, dialog-word-count | Thực, bám kết quả core; số trang/selection đếm không có authority đầy đủ. |
| dialog-alert, dialog-recovery, dialog-unsaved | Native thực ở [confirmation audit](CONFIRMATION-DIALOGS-AUDIT.md), chưa chụp lại sweep A5. |
| context-menu, selection-mini-toolbar | Native thực [A4 context audit](CONTEXT-TOOLS-A4-AUDIT.md) #88, chưa chụp lại sweep A5; menu/mini-toolbar dựa hành động hỗ trợ và không xuất hiện bởi Find. |
| panes-navigation-styles, panes-rulers | Pane thật, ruler quy đổi scale; không giả page jump/headings/drag khi backend chưa đủ. |
| view-read, view-outline, view-draft, view-focus | Native đã chụp cả 4; PHO là view đọc bounded/local, không là layout engine Word. Focus vẫn title/status, Word là full-screen; cần restore đúng kích thước và keyboard. |

Bốn ribbon bổ sung của PHO (Draw, Design, Mailings, Help) đều chụp ở 1920/1100 nhưng không nằm trong 44 ảnh tham chiếu cố định. Contextual Table Design/Layout, Picture Format không có ảnh và backend đủ; không vẽ placeholder trông như dùng được. PHO Text Mode có bằng chứng riêng.

## Ưu tiên tiếp theo (không sửa cho có)

1. **File Save trực tiếp**: Word route Save quay về tài liệu. Dùng hành vi save thật, untitled -> SaveAs, giữ lỗi/overwrite/discard an toàn. Kiểm thử pointer, shortcut, focus, thất bại, tệp lưu thật, EN/VI và 640/1100/1920.
2. **Options QAT**: hai danh sách command available/selected, Add/Remove/Move đúng vector QAT đã persist; OK/Cancel/restore mặc định thật. Không giả global keyboard customize.
3. **Clipboard**: audit trạng thái Cut/Copy khi không có text/graphic selection, so với menu context #88; dùng state callback thật, không disable vô điều kiện hoặc đổi raw key. Caption và spacing chỉ sửa khi đo được; không thêm Paste split/Format Painter giả.
4. **Focus mode**: Word full-screen/paper; kiểm chứng khả năng viewport native, restore đúng size/maximized state/focus và Escape; không đổi document layout nếu core không có authority.
5. **Editing/QAT button style**: chỉ sửa icon Fluent đúng chức năng, radius/border/pressed/focus/disabled, caption và hit targets theo ảnh. Giữ Find/Replace/SelectAll thật; không vẽ split không có menu.

### B-stage cần capability thật, không chỉ CSS/egui

* B1: native chooser (SaveAs/Open/Picture), platform keyboard/focus/DPI.
* B2: per-page geometry, heading and page/selection authority, true ruler handles/columns/margins, print renderer + native printer.
* B3: contextual table/picture, format painter, advanced palette/styles, fields/links và nested popup ownership.
* B4: proofing/comment/revision/metadata/count/recovery workflow có nguồn.
* B5: Draw/Design/mail merge/help nâng cao, AT toàn màn hình. Cloud/account/online template không phải parity bắt buộc cho local-first.

## Checklist ảnh Word bổ sung

Chưa nhận thêm ảnh Windows ở mốc A5. Không cần chụp lại 88 ảnh hiện có trừ trường hợp version/theme đổi. Ưu tiên:
- P0: Home > Paragraph launcher; Font/Size/Color/Highlight/Line Spacing mở menu, checked, hover, pressed, keyboard focus, disabled; Paste/Select/Styles More; QAT Customize; File Save/SaveAs actual untitled; populated Recent/pin; native file chooser.
- P1: Insert Table grid, Illustrations; Layout Margins/Orientation/Size/Break; View Zoom, panes; title/ribbon collapsed/QAT menus; contextual Table Design/Layout và Picture Format với bảng/ảnh thật đang chọn. Draw/Design/Mailings/Help tab.
- P2: 640/1100 px cửa sổ, 125/150/200% DPI, EN/VI White/Black/Colorful/System; focus/hover/pressed/disabled/selected trong button, split, icon-only, dialog default/cancel; Windows và macOS nếu có.

Giữ version/build và ảnh toàn cửa sổ, ghi kích thước/scale, ghi cú click/shortcut. Không gửi tài liệu cá nhân.

## Kiểm thử và giới hạn

A5 exact local full security gate: **292 Rust / 248 UI**, C++ formatting/tidy và sanitizer smoke pinned, i18n/fonts/icons, MSRV và dependency deny đều qua. Pinned fidelity **12/12** và native build qua. Styles 32 profile cụ thể xem audit. Hosted #87 và #88 exact green tại thời điểm audit; A5 chỉ ghi green khi hosted thực sự hoàn thành. Rare blank-edit trước đây vẫn chưa xác định nguyên nhân; không tuyên bố fix bằng rerun. Không có thay đổi core, không nới gate ở A5.
