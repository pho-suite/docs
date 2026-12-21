# Đề xuất R3 — clipboard HTML/RTF giàu định dạng đã làm sạch

**English:** [R3-RICH-CLIPBOARD.en.md](R3-RICH-CLIPBOARD.en.md)

**Cập nhật:** 2026-12-21. **Trạng thái:** memo quyết định đề xuất, chỉ tài liệu — **chưa approve**; không thêm dependency. Thay đổi R3 cần PR riêng chỉ người duyệt.

## Bối cảnh

PHO Docs hiện chỉ nhận paste text thuần từ clipboard (cap 1 MiB, từ chối NUL) và Copy/Cut dùng
selection text qua craft-ui; `.uno:Paste` không được mở và HTML/RTF rich từ clipboard OS không bao
giờ vào tài liệu. P4c2 thêm Paste options text thuần trung thực; paste rich vẫn blocked.

## Phương án

Đánh giá backend clipboard rich đã làm sạch trong PR R3 riêng: dependency mới (hoặc mở rộng
clipboard craft-ui đã duyệt) đọc offer HTML/RTF/text thuần, parse và làm sạch thành lệnh paste rich
có giới hạn, không để dữ liệu clipboard OS thô tới `.uno:Paste` của LOK. Memo này không thêm
dependency.

## Lợi ích

- Giữ định dạng cơ bản (đậm/nghiêng/danh sách/bảng khi an toàn) khi dán từ ứng dụng local.
- Có thể hiện Paste Options (Chỉ giữ văn bản vs rich đã làm sạch) giống luồng kiểu Office.

## Rủi ro/chi phí

- Cây dependency mới và rà licence/bảo mật; parser/backend phải ghim và audit.
- Làm sạch HTML/RTF rất nhạy cảm bảo mật: bỏ script, event handler, ảnh/link mạng ngoài, tải remote,
  object nhúng, macro/active content, text ẩn và payload quá lớn; áp cap byte và giới hạn độ sâu/
  kích thước bảng.
- LOK `.uno:Paste` nhận nội dung clipboard OS trong code hiện tại và cố ý bị cấm; đường an toàn cần
  fragment tài liệu có cấu trúc qua trung gian hoặc schema lệnh chặt, kèm negative test chứng minh
  byte clipboard thô không bao giờ tới `postUnoCommand`.
- Định dạng clipboard đa nền tảng và accessibility; luôn có fallback text thuần.

## Test cần có (nếu sau này approve)

- Audit dependency/licence + `cargo-deny`, ghim/checksum, kiểm MSRV trong PR R3.
- Positive paste HTML/RTF đã làm sạch tạo định dạng giới hạn trong ODT; Keep Text Only thuần.
- Negative test: script/event handler/URL ngoài/ảnh remote/`file://`/object nhúng/macro/quá cap/NUL/
  control/rác binary/lồng sâu/bảng bùng nổ; clipboard sai định dạng; không request mạng; không gọi
  `.uno:Paste` clipboard thô.
- Fallback clipboard không khả dụng/định dạng không hỗ trợ và không mất dữ liệu khi recovery.

## Đề xuất

Giữ clipboard chỉ text thuần cho P4 và để `.uno:Paste` disabled. Chỉ mở PR R3 riêng nếu ưu tiên
paste rich; không trộn với sửa UI thường.
