# Sản phẩm PHO Docs

**English:** [PRODUCT.en.md](PRODUCT.en.md)

**Cập nhật:** 2026-12-21. **Trạng thái:** kế hoạch/nguyên mẫu; đã có scaffold P1, P2 slice 1–3c và P3 slice a (ribbon Home, đồng bộ trạng thái, key tip, context menu, zoom/đếm từ thật) P3 slice b (chọn bàn phím modifier, AccessKit Text mode, menu Cửa sổ, nhiều đường dẫn CLI) và P3 slice c (Tìm/Thay thế, handoff chỉ Linux, bằng chứng gate P3) và P4 slice a (kế hoạch UI clean-room, command registry/placeholder disabled trung thực, tài liệu trống mới, pane Điều hướng/Kiểu, Ngắt trang, xem trước PDF) và P4 slice b1 (Chèn bảng dialog + Chèn ảnh local đã validate, Orientation/Size đổi hình học thật, Ruler từ geometry trang LOK, Home căn phải/thụt lề/khoảng cách đoạn+dòng/sub-superscript/xoá định dạng/dấu định dạng) và P4 slice b2 local (command palette, lưu bền QAT/recent/pinned/ngôn ngữ/ruler mặc định, collapse/cuộn ribbon, slider/preset zoom, gallery/preview mẫu local, Inspect tài liệu, bộ Options đầu tiên) P4 slice c1 (thăm dò capability với blocker disabled trung thực, snapshot Version History local, chỉ báo/toggle AutoSave, Options Proofing/Customize Ribbon/Trust Center, view Read/Focus) và P4 slice c2 local (thước dọc, mini toolbar vùng chọn, Paste options text thuần, dialog Word Count, dialog Font/Paragraph cơ bản) P4 slice c3 đóng parity UI (view Outline/Draft chỉ đọc chữ có giới hạn trung thực; Web Layout/Side-by-Side/Split disabled blocker) và P5a (bundle font A6 đã audit kèm license/checksum, resolve đường dẫn runtime install/dev-cache với font config fail-closed, baseline a11y và hiệu năng), P5b Linux (sandbox Landlock/seccomp, cap RSS/quota/RLIMIT_FSIZE, recovery UX) cùng P5d tinh chỉnh giao diện clean-room (theme/token, ribbon/QAT/status gọn, shadow/lề trang; nay mở rộng với 5 giao diện Office, icon Fluent MIT pin, tùy chọn màu trang/hiển thị dải lệnh và đặc tả giao diện mới ở [DESIGN-POLISH.vi.md](DESIGN-POLISH.vi.md); chín ảnh live đúng 1920×1032 đã commit, recapture đủ theme là follow-up) đã có; sandbox macOS/Windows và P5c đóng gói/smoke 3 OS vẫn dự kiến; Link/Lề/properties/khoảng trang/Go To và blocker còn lại vẫn disabled kèm bằng chứng; memo quyết định R3 cho native picker và rich clipboard đã ghi. Mô tả PHO Docs *là gì*,
*người dùng sẽ làm được gì* và *những gì cố ý không làm*. Kế hoạch triển khai ở
[BUILD-PLAN.vi.md](BUILD-PLAN.vi.md); kiến trúc ở [ARCHITECTURE.vi.md](ARCHITECTURE.vi.md);
blueprint tương đương UI ở [UI-PLAN.vi.md](UI-PLAN.vi.md); quy trình ở
[SECURE-SDLC.vi.md](SECURE-SDLC.vi.md).

## 1. Định vị

Ứng dụng xử lý văn bản **local-first, đơn người dùng** cho PHO Suite:

- lõi xử lý là **LibreOffice** chạy trong tiến trình riêng (`pho-docs-core`), giao tiếp qua IPC
  stdio; UI không gọi FFI;
- giao diện viết bằng **Rust** trên egui fork storytold + `craft-ui`/`craft-theme`/`craft-i18n`,
  mục tiêu **ngang Microsoft Word desktop 1:1** về bố cục, tương tác, chi tiết và flow (sáng + tối,
  môi trường tham chiếu cố định) theo hướng clean-room — không copy asset, icon, font, screenshot,
  code hay nhãn hiệu Microsoft; sản phẩm luôn gọi là PHO Docs;
- tài liệu là file trên đĩa; không tài khoản, không upload; macro luôn tắt.

**Mục tiêu ngang Word 1:1 và thực tế hiện tại (2026-12-21):** chủ dự án yêu cầu ngang Word từ chi tiết nhỏ nhất
đến flow, “đẹp như Word”. PHO Docs theo đuổi mục tiêu clean-room với môi trường tham chiếu cố định (Word cho
Microsoft 365 desktop, Windows 11 English, 1920×1080 scale 100%, Light trước/Dark sau, Print Layout, ribbon mở
rộng, A4 lề mặc định) và tolerance đo/duyệt; chi tiết ở [UI-PLAN.vi.md](UI-PLAN.vi.md) §8 và
[DESIGN-POLISH.vi.md](DESIGN-POLISH.vi.md) §7. Hiện **chưa ngang 1:1**: P5d cho shell theo phong cách Office nhất
quán và 90 ảnh app sáng/tối, baseline fidelity P0.1 (12 file fixture gốc / 5 nhóm) pass, nhưng fidelity/phân trang
DOCX phức tạp, References, Review, contextual tab, quản lý Styles, lề, in ra máy in và native picker vẫn chưa
chứng minh hoặc bị blocker. Chưa chụp baseline Word cố định. Chủ dự án quyết định (2026-12-21) **Phương án A**: spike backend có giới hạn 2–3 ngày
làm việc ưu tiên Linux cho năng lực LOK/UNO ([BACKEND-DECISION.vi.md](BACKEND-DECISION.vi.md)); không đổi pin/dependency
production trong spike và không claim hoàn thành parity Word. Không fake tính năng active, blocker pháp lý/TDF P0 vẫn
để sau (không claim hoàn thành P0/P5).

## 2. Giao diện và trải nghiệm (dự kiến, có đường nguyên mẫu P2 3b/3c + P3 a/b/c + P4a)

**Quyết định (2026-12-20):** toàn bộ UI lấy Microsoft Office desktop làm chuẩn hành vi clean-room
— không theo Typeset. PHO Docs tự dựng Backstage, Quick Access Toolbar, ribbon tab, status bar,
tile canvas và dialog trong `crates/ui-egui` từ primitive `craft-ui`/`craft-theme` + token
`theme.rs`, có i18n Anh/Việt và AccessKit name. Không dùng asset, icon, logo, font hay nhãn hiệu
Microsoft; không copy thành phần Typeset, không fork craft-ui.

Blueprint tương đương clean-room đầy đủ (màn hình/trạng thái, trang Backstage, giải phẫu editor,
toàn bộ tab ribbon/contextual, pane, dialog, view, nhóm lệnh, hành vi UX, ma trận trạng thái và
lộ trình P4a/b/c) ở [UI-PLAN.vi.md](UI-PLAN.vi.md); bề mặt cloud/account/add-in/macro/AI
local-first được disabled kèm lý do hoặc thay bằng tương đương local, không mô phỏng.

Nguyên mẫu hiện tại (P4c1): shell clean-room tương đương Word desktop với command registry và
trạng thái disabled trung thực, Backstage (File) làm điều hướng chính (Home/New/Open/Recent/
Info/Save/Save As/Print/Export PDF/Options), command search (Alt+Q/nút QAT), Quick Access Toolbar
lưu bền thêm/bỏ/reset, ribbon collapse và cuộn ngang cửa sổ hẹp, slider zoom trạng thái và preset
Page Width/Fit Page/100%, ribbon render từ registry (Home, Insert, Layout, References, Review,
View; Draw/Design/Mailings/Help vẫn dự kiến/disabled), Navigation/Styles pane, tài liệu trống mới
untitled (bắt buộc Save As), gallery/preview mẫu local (chỉ bundled `sample/p0`), danh sách
recent/pinned lưu bền, Inspect tài liệu, Tìm/Thay thế, PDF print preview (hộp thoại máy in OS để
sau), Ngắt trang/Chèn bảng/Chèn ảnh, Layout Orientation/Size, các lỗ hổng Home và Ruler từ
callback cỡ trang thật, snapshot Version History local của tệp đã lưu (file app-owned có biên; tài liệu dirty phải Lưu
trước khi snapshot rõ; khôi phục thành bản sao mới, không ghi đè), chỉ báo/toggle AutoSave khôi
phục local lan tới engine (không claim AutoSave đám mây; tắt chặn mọi draft mới), view Read/
Focus (Read giữ chọn/Copy/Select All) và Options local (General/Display/Save/Language/Quick Access Toolbar/Proofing/
Customize Ribbon/Trust Center; Advanced và Add-ins disabled kèm lý do), thêm thước dọc, mini
toolbar vùng chọn ngữ cảnh (Bold/Italic/Underline/Copy/Cut khi LOK báo selection; Read Mode chỉ
Copy), Paste options text thuần (HTML/RTF rich R3-blocked), dialog Word Count và dialog Font và
Paragraph cơ bản dùng control đã kiểm chứng (cỡ chữ/thụt lề/spacing không hỗ trợ hiện disabled kèm
blocker). Blocker vẫn disabled kèm
lý do từ thăm dò P4c1: Hyperlink, lề trang, properties tài liệu (LOK ghim không có API metadata),
lệnh References/Review (TOC, footnote/endnote, comments, spell/grammar, compare/restrict, header/
footer, số trang, symbol, equation; TrackChanges chỉ bật), tạo/sửa Styles, Cover/Blank Page,
Format Painter, cỡ chữ tuyệt đối, thụt đầu dòng/phải. Một cửa sổ native mỗi tài liệu, tile canvas
+ relay văn bản/IME/phím/chuột, Lưu/Lưu thành/Xuất PDF, đóng dirty với Lưu/Không lưu/Huỷ, cảnh
báo SourceChanged/recovery/lõi dừng, status bar, Copy/Cut/Paste text qua clipboard OS (chỉ text
thuần, cap), recovery Restore/Discard/Keep, tự restart với breaker 2 crash và lưu/xuất TXT UTF-8.
Blocker/đề xuất còn lại: clipboard HTML/RTF giàu định dạng (`.uno:Paste` không dùng; memo
R3-RICH-CLIPBOARD), gọi engine bất đồng bộ, native picker (memo R3-NATIVE-PICKER), sửa metadata/
quản lý Styles/Print phong phú/khoảng trang-multi-page, chiều sâu References/Review, handoff ngoài
Linux và smoke 3 OS; đề xuất P4 gate chấp nhận kèm blocker/debt đã ghi.

1. **Backstage (File):** New, Open, Recent, Info, Save, Save As, Print, Export PDF, Options —
   lớp điều hướng File chính; New tạo tài liệu trống untitled, Open/Save/Save As/Export PDF/
   Print preview chạy thật, Options bật bộ local đầu tiên; trang chưa hỗ trợ disabled kèm lý do.
2. **Cửa sổ tài liệu** (mỗi tài liệu một cửa sổ kiểu Office): Quick Access Toolbar, ribbon tab
   Home, Insert, Draw/Design/Layout/References/Mailings/Review/View/Help/Developer theo blueprint;
   contextual tab (Table/Picture/Shape/Chart/Header/Equation); thanh trạng thái; Navigation/Styles
   pane và pane khác theo P4c; context menu; light/dark; tiếng Anh + tiếng Việt.

## 3. Tính năng dự kiến (P2 slice 3b/3c có đường nguyên mẫu; còn lại dự kiến)

| Khu vực | Dự kiến | Ghi chú / giới hạn |
|---|---|---|
| Tài liệu | Mở/tạo/lưu ODT (định dạng gốc); nhập/xuất DOCX, RTF, TXT; recent; nhiều cửa sổ | Định dạng do LibreOffice hỗ trợ; roundtrip DOCX kiểm bằng tài liệu mẫu gốc |
| Soạn thảo | Gõ tiếng Anh/Việt (IME), chọn/caret, undo/redo, clipboard, tìm/thay thế, zoom | Canvas render tile từ lõi LibreOffice |
| Định dạng (Home) | Font, cỡ, B/I/U/gạch ngang, màu chữ, highlight, căn lề, list, styles gallery, line spacing; toggle đồng bộ trạng thái | P4b1: căn phải, tăng/giảm thụt lề, thụt treo, tăng/giảm khoảng cách đoạn, line spacing Single/1.15/1.5/Double, Subscript/Superscript, Xoá định dạng, Dấu định dạng; cỡ tuyệt đối/thụt đầu dòng/phải disabled kèm blocker; mọi lệnh qua command catalog → `.uno:*` |
| Chèn | Bảng, ảnh, liên kết, page break, header/footer, ký hiệu | P4b1: dialog Bảng (hàng×cột 1..20) và Chèn ảnh local đã validate (regular/không symlink/FIFO/≤10 MiB copy vào session) chạy; Ngắt trang chạy; Cover/Blank Page disabled blocker (thăm dò P4c1 không tác dụng); Link/Hyperlink blocked do LOK chỉ có dialog tương tác (disabled lý do); ảnh không tự tải từ mạng |
| Layout | Margins, orientation, page size, columns | P4b1: Orientation Portrait/Landscape và cỡ A4/A5/Letter/Legal đổi hình học ODT/PDF thật; lề trang blocked (LOK dialog-only) disabled kèm lý do; cột/ngắt/hyphenation disabled P4c |
| Tham chiếu | Mục lục (TOC), footnote/endnote | — |
| Review | Kiểm chính tả, track changes, comments | Theo hỗ trợ của LOK; P0 xác nhận |
| View | Ruler, Navigation pane, Styles pane, chế độ xem | Pane Điều hướng (dàn ý chữ giới hạn) và Kiểu chạy; P4b1 Ruler dùng geometry cỡ trang thật (không sửa lề); Read Mode, Focus, Outline (dàn ý chữ chỉ đọc có giới hạn) và Draft (xem trước chữ chỉ đọc có giới hạn) chạy; P4c2 toggle Thước dọc dùng geometry chiều cao trang thật (không tay nắm lề); Web Layout/Side-by-Side/Split disabled kèm blocker trung thực (split view P5/P6) |
| In / PDF | Xem trước khi in, Export PDF | PDF tạo bởi lõi LibreOffice trong vùng state người dùng; hộp thoại máy in OS để sau |
| Lưu & an toàn dữ liệu | Autosave (debounce, tắt được), recovery draft, ghi atomic, từ chối ghi đè khi file đĩa đổi (`SourceChanged`) | Không tự xoá dữ liệu; P4c1 chỉ toggle/trạng thái tự lưu khôi phục local (không AutoSave đám mây); snapshot local có biên app-owned và khôi phục thành file mới |
| Cài đặt | Theme, ngôn ngữ, autosave, font… lưu local | Ghi atomic có giới hạn; Unix file 0600/dir state 0700, cứng hoá ACL nền tảng khác để sau |
| An toàn | Macro tắt vĩnh viễn, external link không tự tải, không mạng ngầm, lõi tách tiến trình | Giới hạn sandbox ghi rõ theo OS |

## 4. Ngoài phạm vi (đã chốt / mặc định trừ khi chủ dự án mở lại)

- Cộng tác realtime, cloud/lịch sử chia sẻ, tài khoản, OneDrive/SharePoint sync, Copilot và cloud AI khác,
  Add-ins store — **loại hẳn khỏi v1 (quyết định chủ dự án 2026-12-21)**. Chỉ tương đương local hoặc disabled
  kèm lý do trung thực; không fake control active.
- Macro/VBA/extension; chạy script nhúng — **loại khỏi v1 (2026-12-21)**.
- Bản web/mobile; Mail Merge — **loại khỏi v1 (2026-12-21)**.
- AI trong v1 (mở lại sau qua `craft-ai-core` nếu có scope mới).
- Telemetry, auto-update, tự tải external link/đối tượng nhúng khi mở tài liệu.
- Nhiều tiến trình UI cùng lúc.
- Sao chép asset, icon, logo, screenshot, template, font, thương hiệu hay code của Microsoft.

## 5. Tiêu chí chất lượng

- Không mất dữ liệu: mọi ghi atomic; từ chối ghi đè khi file đĩa đã đổi; không có hành động UI nào
  tự xoá file người dùng khi chưa xác nhận.
- Mọi control dùng được bằng bàn phím và có AccessKit name; canvas có accessible tree từ lõi hoặc
  chế độ chữ fallback tối thiểu (AccessKit text + điều hướng bàn phím); hai theme đạt contrast
  (kiểm bằng test).
- Không có gì đi ra mạng khi người dùng chưa xem và xác nhận.
- Macro không bao giờ chạy.
- Hiệu năng theo budget đo được ở P0/P2 và ghi vào [BUILD-PLAN.vi.md](BUILD-PLAN.vi.md).
- Tuyên bố ngang thị giác/tương tác cần ảnh Word tham chiếu cố định ở môi trường đã ghi và tolerance được duyệt;
  không claim pixel-identity từ ảnh qualitative/khác ngôn ngữ hoặc commit cũ. Tuyên bố fidelity cần bộ P0.1/harness
  (baseline hiện 12/12 pass; cấu trúc chưa hỗ trợ liệt kê rõ) và không mất dữ liệu âm thầm khi lưu/mở lại.
- Tính năng disabled/ngoài phạm vi luôn trung thực; workflow nâng cao References/Review/contextual/margins/print vẫn
  disabled tới khi quyết định/spike backend qua gate.

## 6. Slice giao diện Office mới (2026-12-21)

Slice UI-first triển khai 5 giao diện Office (Dùng cài đặt hệ thống/Trắng/Xám đậm/Đen/Nhiều màu) lưu bền riêng tư, tùy chọn *Không bao giờ đổi màu trang tài liệu* (đổi màu tile trang với Xám đậm/Đen), Tùy chọn hiển thị dải lệnh (Luôn hiển thị/Chỉ hiển thị thẻ/Tự ẩn), Fluent UI System Icons MIT có pin (chỉ icon UI generic; không logo/avatar/font/screenshot/thương hiệu Microsoft; manifest/license/gate check-icons) và giao diện title/QAT/search/ribbon/Backstage/Options/dialog/pane/view/status mới. Giữ local-first và trạng thái trung thực: Share/Catch up/Comments cloud disabled kèm lý do, Editing đổi Read/Edit local, backend worker prototype tạm hoãn, cloud/account/Copilot/Mail Merge/Macros/Add-ins ngoài v1, pháp lý/TDF P0 để sau. Đã commit chín ảnh live đúng 1920×1032 (recapture khớp đủ 44×2 là follow-up); chưa claim hoàn thành 1:1/pixel-perfect.
