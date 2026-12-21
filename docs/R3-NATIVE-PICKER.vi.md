# Đề xuất R3 — hộp thoại chọn tệp native

**English:** [R3-NATIVE-PICKER.en.md](R3-NATIVE-PICKER.en.md)

**Cập nhật:** 2026-12-21. **Trạng thái:** memo quyết định đề xuất, chỉ tài liệu — **chưa approve**; không thêm dependency. Thay đổi R3 cần PR riêng chỉ người duyệt.

## Bối cảnh

PHO Docs hiện dùng ô nhập đường dẫn tuyệt đối đã kiểm cho Open/Save As/Export. Cách này không cần
dependency và dễ test, nhưng kém trực quan hơn hộp thoại native. Hộp thoại native đòi hỏi dependency
mới hoặc FFI theo nền tảng nên là quyết định R3 ngoài P4.

## Phương án

Đánh giá một crate chọn tệp được bảo trì tốt (ví dụ `rfd`) trong PR R3 riêng, ghim phiên bản/checksum
chính xác và chỉ approve sau audit licence/dependency chuyển tiếp. Memo này không thêm crate nào.

## Lợi ích

- Hộp thoại Open/Save native trên Linux/macOS/Windows giúp tìm tệp dễ hơn.
- Đường dẫn trả về vẫn đi qua kiểm đường dẫn tuyệt đối hiện có và kiểm `Session::open`/Save As của
  engine; UI giữ fallback nhập đường dẫn.

## Rủi ro/chi phí

- Cây dependency mới và chuyển tiếp (licence, advisory, bảo trì, ghim phiên bản); licence phải
  được `cargo-deny` xác minh, không giả định.
- Backend dialog Linux có thể kéo GTK/XDG portal hoặc crate nền tảng khác; CI headless/môi trường
  tối thiểu cần fallback không panic.
- Đường dẫn từ picker vẫn là không tin cậy: symlink cha, đích trong thư mục state, đuôi không hỗ
  trợ, tệp quá lớn và `SourceChanged` phải do engine giữ, không bỏ qua.
- Cần rà accessibility/bản địa hoá/luồng bàn phím; không chấp nhận picker cloud/mạng hay upload
  recent.

## Test cần có (nếu sau này approve)

- Audit dependency/licence + `cargo-deny`, ghim/checksum và kiểm MSRV trong PR R3.
- Unit/headless test quanh kiểm đường dẫn và cancel/lỗi (CI không cần dialog).
- Negative test: đường dẫn trong `<state>/pho-docs`/`pho-docs-new`, relative/`..`, symlink cha/đích,
  đuôi không hỗ trợ, kết quả rỗng; Save As vào seed/đường bảo vệ bị từ chối.
- Smoke thủ công Linux/macOS/Windows khi có; vẫn giữ fallback nhập đường dẫn.

## Đề xuất

Giữ đường dẫn nhập đã kiểm cho P4. Chỉ mở PR R3 riêng nếu ưu tiên dialog native cho P5/P6; không
trộn với thay đổi UI thường.
