# Đường cơ sở hiệu năng và accessibility (P5a)

**English:** [PERF.en.md](PERF.en.md)

**Cập nhật:** 2026-12-21. **Trạng thái:** baseline P5a đo trên cached-LO + test UI headless; ngân sách đề xuất chưa được ép trong CI.

## 1. Môi trường và phương pháp (2026-12-21)

- Máy: Linux, 12 CPU logic, AMD Ryzen 5 5600H, Rust 1.99.1.
- Runtime LibreOfficeKit cache 26.8.3.1: `minimal-root-curated` (config font đã audit bundled).
- Binary bridge: `target/pho-docs-cpp/pho-docs-core` do gate bảo mật build (Debug + ASan/UBSan).
  Đây là baseline **debug/ASan**, không phải benchmark release; cần đo lại Release và 3 OS ở P5c.
- Phương pháp: harness Python tạm dùng protocol bridge hiện có; đo `hello`/open/paint/input/save
  bằng `time.perf_counter()`; 3 lần cold start, median tile/input sau warm-up. UI headless:
  thời gian wall `cargo test -p pho-docs-ui-egui --offline -- --test-threads=1` cùng máy. RSS từ
  `max_rss_kb` của harness.
- Không bịa/sao chép số từ máy khác; đo lại trước khi dùng làm gate.

## 2. Baseline đo được (bridge debug/ASan + cached curated LOK)

| Thao tác | Đo được | Ngân sách đề xuất (ép ở P5c) |
|---|---|---|
| Cold spawn bridge + `hello` | median 283 ms (258–315 ms) | ≤ 1500 ms |
| Mở + nạp `sample/p0/hello.odt` (`open`) | 564 ms | ≤ 2000 ms (mỗi định dạng; đo lại DOCX/RTF/TXT) |
| Tile 1024×1024 đầu tiên | 85 ms | ≤ 250 ms |
| Tile 1024×1024 warm | median 16 ms (14–17 ms) | ≤ 100 ms |
| Vòng text input (`ext_text_input` input+end) | median 2.3 ms (2.0–2.6 ms) | ≤ 50 ms |
| Vòng key input (`key_input`) | median 0.2 ms (0.2–5.2 ms lần đầu) | ≤ 20 ms |
| Lưu ODT | 212 ms | ≤ 2000 ms |
| Lưu PDF | 12 ms | ≤ 1000 ms |
| Paint sau khi lưu | 17 ms | ≤ 100 ms |
| Test UI headless (55 test, đơn luồng, debug) | 1.51 s wall | sanity gate local ≤ 10 s |
| RSS đỉnh harness/bridge (debug ASan + một LO) | 532 MB | điều tra ở P5b; ép cap sau |

Ghi chú: zoom là scale tile/texture phía client, không gọi bridge và chưa được profile frame trực
tiếp ở đây (ngân sách frame-time thủ công đo ở P5c). Startup chỉ gồm spawn bridge + LOK `hello`;
startup đầy đủ app/window eframe cần display nên để smoke thủ công P5c. Chưa nối ngưỡng regression
vào CI trong PR này.

## 3. Checklist audit accessibility (UI hiện có)

| Khu vực | Kiểm tra | Phát hiện / xử lý |
|---|---|---|
| Tên/role AccessKit | Canvas role `Document`; thước/thước dọc role Label; button/dialog/tab craft-ui có nhãn; Text mode fallback có nhãn dòng và đọc giới hạn | Test fallback AccessKit hiện có; P5a thêm thoát Escape cho view phụ. Outline/Draft không giả heading. |
| Đường bàn phím | Phím tắt File/ribbon, Ctrl+F/H, Alt+Q, chặn shortcut khi dialog modal, thoát Read/Focus/Outline/Draft | **Đã sửa P5a:** Escape thoát Read/Focus/Outline/Draft và trả lại chrome canvas chỉ khi không có Find, command palette, dialog modal, dialog recovery/đóng, panel chèn hay action panel mở; các overlay đó giữ xử lý Escape riêng, overlay modal chặn shortcut canvas/find/palette. Rà screen-reader OS vẫn thủ công/P5c. |
| Focus/contrast | Control craft-ui có focus ring; canvas nhận focus khi click; dialog dùng `Dialog` craft-ui; màu chỉ từ token `theme.rs`, raw colour guard trong `scripts/ui-check.sh`; token resolve light/dark | Không thấy regression focus-trap trong test headless; rà bàn phím thủ công Linux/macOS/Windows ở P5c. Token guard xanh; chưa tự động đo tỷ lệ tương phản (audit thủ công P5c). |
| Chữ trạng thái/dialog | Nhãn status sống, lý do disabled, ghi chú local-only, cảnh báo truncation | Cảnh báo truncation Outline/Draft đã thêm P4c3; lỗi reload/reopen báo qua Alert craft-ui. |
| Motion/zoom | Không dependency animation; slider/preset zoom cập nhật canvas client | Đo frame budget thủ công ở P5c. |

## 4. Kiểm tra font/config P5a

- Font bundled: `packaging/fonts/` chứa đúng 5 font OFL 1.1 đã audit, license, `pho-fonts.conf`,
  `SOURCE.txt` và `SHA256SUMS` ghim; `scripts/check-fonts.py` chạy trong `scripts/ui-check.sh`, kiểm
  cây file chính xác, hash, XML config allowlist (dir `truetype` relative, chỉ include đã biết,
  alias strong đã audit) và self-test extra file, symlink thư mục cha, dir tuyệt đối, include lạ.
- Launcher/core resolve đường dẫn install-local (`<exe_dir>/lib/libreoffice/program`,
  `<exe_dir>/share/fonts/pho-fonts.conf`) hoặc fallback dev cache ở build debug; thiếu config hoặc
  symlink ở bất kỳ thành phần đường dẫn nào dưới trusted root thì fail-closed thay vì fallback sang
  font hệ thống. Override `PHO_DOCS_LO_PROGRAM` suy config từ install root của program đó (không
  trộn config install khác). Env truyền bridge là `SAL_NON_APPLICATION_FONT_USE=1` và
  `FONTCONFIG_FILE=<pho-fonts.conf đã resolve>` cùng allowlist đã lọc.
