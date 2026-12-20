# Sản phẩm PHO Docs

**English:** [PRODUCT.en.md](PRODUCT.en.md)

**Cập nhật:** 2026-12-20. **Trạng thái:** kế hoạch; đã có scaffold UI P1 và P2 bridge/engine slice, chờ tích hợp UI. Mô tả PHO Docs *là gì*,
*người dùng sẽ làm được gì* và *những gì cố ý không làm*. Kế hoạch triển khai ở
[BUILD-PLAN.vi.md](BUILD-PLAN.vi.md); kiến trúc ở [ARCHITECTURE.vi.md](ARCHITECTURE.vi.md); quy
trình ở [SECURE-SDLC.vi.md](SECURE-SDLC.vi.md).

## 1. Định vị

Ứng dụng xử lý văn bản **local-first, đơn người dùng** cho PHO Suite:

- lõi xử lý là **LibreOffice** chạy trong tiến trình riêng (`pho-docs-core`), giao tiếp qua IPC
  stdio; UI không gọi FFI;
- giao diện viết bằng **Rust** trên egui fork storytold + `craft-ui`/`craft-theme`/`craft-i18n`,
  bố cục và hành vi theo **Microsoft Office** (Backstage, ribbon, Quick Access Toolbar, key tips,
  phím tắt) theo hướng clean-room — không dùng tài sản/nhãn hiệu Microsoft;
- tài liệu là file trên đĩa; không tài khoản, không upload; macro luôn tắt.

## 2. Giao diện và trải nghiệm (dự kiến)

1. **Backstage (File):** New, Open, Recent, Info, Save, Save As, Print, Export PDF, Options.
2. **Cửa sổ tài liệu** (mỗi tài liệu một cửa sổ kiểu Office): Quick Access Toolbar, ribbon tab
   Home, Insert, Layout, References, Mailings (sau), Review, View; contextual tab (Table, Picture);
   thanh trạng thái (trang, đếm từ, ngôn ngữ, zoom); Navigation pane, Comments/Track changes pane;
   context menu; light/dark; tiếng Anh + tiếng Việt.

## 3. Tính năng dự kiến (chưa có gì chạy)

| Khu vực | Dự kiến | Ghi chú / giới hạn |
|---|---|---|
| Tài liệu | Mở/tạo/lưu ODT (định dạng gốc); nhập/xuất DOCX, RTF, TXT; recent; nhiều cửa sổ | Định dạng do LibreOffice hỗ trợ; roundtrip DOCX kiểm bằng tài liệu mẫu gốc |
| Soạn thảo | Gõ tiếng Anh/Việt (IME), chọn/caret, undo/redo, clipboard, tìm/thay thế, zoom | Canvas render tile từ lõi LibreOffice |
| Định dạng (Home) | Font, cỡ, B/I/U/gạch ngang, màu chữ, highlight, căn lề, list, styles gallery, line spacing; toggle đồng bộ trạng thái | Mọi lệnh qua command catalog → `.uno:*` |
| Chèn | Bảng, ảnh, liên kết, page break, header/footer, ký hiệu | Ảnh không tự tải từ mạng |
| Layout | Margins, orientation, page size, columns | — |
| Tham chiếu | Mục lục (TOC), footnote/endnote | — |
| Review | Kiểm chính tả, track changes, comments | Theo hỗ trợ của LOK; P0 xác nhận |
| View | Ruler, Navigation pane, chế độ xem | — |
| In / PDF | In, Export PDF | PDF tạo bởi lõi LibreOffice |
| Lưu & an toàn dữ liệu | Autosave (debounce, tắt được), recovery draft, ghi atomic, từ chối ghi đè khi file đĩa đổi (`SourceChanged`) | Không tự xoá dữ liệu |
| Cài đặt | Theme, ngôn ngữ, autosave, font… lưu local | 0600, ghi atomic |
| An toàn | Macro tắt vĩnh viễn, external link không tự tải, không mạng ngầm, lõi tách tiến trình | Giới hạn sandbox ghi rõ theo OS |

## 4. Ngoài phạm vi (đã chốt)

- Cộng tác realtime, cloud/lịch sử chia sẻ, tài khoản.
- Macro/VBA/extension; chạy script nhúng.
- Bản web/mobile; Mail Merge.
- AI trong v1 (mở lại sau qua `craft-ai-core` nếu có scope mới).
- Telemetry, auto-update, tự tải external link/đối tượng nhúng khi mở tài liệu.
- Nhiều tiến trình UI cùng lúc.

## 5. Tiêu chí chất lượng

- Không mất dữ liệu: mọi ghi atomic; từ chối ghi đè khi file đĩa đã đổi; không có hành động UI nào
  tự xoá file người dùng khi chưa xác nhận.
- Mọi control dùng được bằng bàn phím và có AccessKit name; canvas có accessible tree từ lõi hoặc
  chế độ chữ fallback tối thiểu (AccessKit text + điều hướng bàn phím); hai theme đạt contrast
  (kiểm bằng test).
- Không có gì đi ra mạng khi người dùng chưa xem và xác nhận.
- Macro không bao giờ chạy.
- Hiệu năng theo budget đo được ở P0/P2 và ghi vào [BUILD-PLAN.vi.md](BUILD-PLAN.vi.md).
