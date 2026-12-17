# Báo cáo P0 spike — LibreOfficeKit

**English:** [P0-SPIKE.en.md](P0-SPIKE.en.md)

**Cập nhật:** 2026-12-18. **Trạng thái:** P0 đã chạy trên Linux x86-64; chưa mã nguồn sản phẩm.
Báo cáo này ghi kết quả spike cho [BUILD-PLAN.vi.md](BUILD-PLAN.vi.md) P0: LOK có đáp ứng lõi xử
lý của PHO Docs không, đo hiệu năng ban đầu và các phát hiện cần đưa vào kế hoạch/kiến trúc.

## 1. Kết luận

**Go** cho hướng A1 (LOK qua tiến trình cầu nối riêng): LibreOffice 26.8.3.1 chạy được ở chế độ
nhúng qua `libreofficekit_hook_2`, với bốn định dạng mẫu ODT/DOCX/RTF/TXT, render tile, sửa văn
bản (kể cả chữ Việt qua `ExtTextInput`), chọn/copy/paste, lưu ODT và xuất PDF, nhiều tài liệu
trong một tiến trình. **Chưa đóng được** audit license cho gói đóng gói (mục 5), sandbox mạng
chưa đo được trong môi trường này, và ghép phím/IME đầy đủ (Telex/VNI) cần P2.

## 2. Môi trường và cách chạy

- Linux x86-64, có display (`DISPLAY=:1`, Wayland); không cài LibreOffice hệ thống.
- Gói chính thức **LibreOffice 26.8.3** (build 26.8.3.1, `BuildId`
  `861effc5289d539f15c4c18d1ba8579ffd78728b`), tarball deb x86-64 từ
  `download.documentfoundation.org`, SHA-256 chính thức
  `e7cd3538e85818ff9dd9bb65386769fde927011242aace5a144989f4000dcabf` — đã kiểm tra khớp.
- Giải nén 42 gói `.deb` vào prefix cục bộ `/tmp/pho-docs-p0/lo/root` (`dpkg-deb -x`), không cài
  hệ thống; `ldd libmergedlo.so` không thiếu thư viện.
- Header LibreOfficeKit lấy từ tag `libreoffice-26.8.3.1` (`include/LibreOfficeKit/*.h`), biên
  dịch với `-DLOK_USE_UNSTABLE_API`; mã spike ở `spike/p0-lok/` (`lok_spike.cpp`, `probe2.cpp`,
  `probe3.cpp`).
- Tiến trình chạy với env rút gọn: `PATH`, `LANG`/`LC_ALL`/`LC_CTYPE`, `TZ`; `HOME`, `TMPDIR`,
  `TEMP`, `TMP`, `XDG_CACHE_HOME`/`XDG_CONFIG_HOME`/`XDG_DATA_HOME`/`XDG_STATE_HOME` trỏ vào thư
  mục session; profile truyền tường minh bằng URL file `file:///tmp/pho-docs-p0/session/run1/profile/run1`.
- Kết nối LOK: `lok_init_2(<prefix>/program, <profile file URL>)`; `lok_init_2` cần thư mục
  `program` (truyền thư mục cài đặt gốc thì nó tìm `libmergedlo.so` sai chỗ).
- Tài liệu mẫu gốc ở [`sample/p0/`](../sample/p0/README.md) với `SHA256SUMS`.

## 3. Kết quả đo

| Định dạng | Load (ms) | Tile mode | Paint 512×512 (ms) | Pixel khác 0 (trên 262144) | Lưu ODT (ms) | Xuất PDF (ms) |
|---|---|---|---|---|---|---|
| ODT | 167 | 1 = `LOK_TILEMODE_BGRA` | 14 | 246344 | 181 | 9 |
| DOCX | 28 | 1 = BGRA | 5 | 247131 | 7 | 6 |
| RTF | 22 | 1 = BGRA | 5 | 247120 | 167 | 4 |
| TXT | 9 | 1 = BGRA | 4 | 247428 | 160 | 5 |

- `lok_init_2` lần đầu: **1896 ms**. Kích thước trang `getDocumentSize`: 12808×16408 (twips, A4).
- PDF xuất ra hợp lệ (`%PDF-1.7`), có kích thước 10–15 KB; ODT lưu lại mở được và giữ nội dung.
- `setClipboard` + `getClipboard`: `set=1 get=1 count=1`; `paste("text/plain;charset=utf-8",
  "PASTED-TOKEN")` trả `true` và nội dung đã lưu có token.
- Chọn văn bản: `getTextSelection` trả null trước khi chọn; sau `.uno:SelectAll` trả đủ văn bản
  3 đoạn (123 byte UTF-8, có tiếng Việt) — dùng được làm fallback đọc chữ cho canvas.
- `ExtTextInput`: `postWindowExtTextInputEvent(doc, 0, LOK_EXT_TEXTINPUT, "xin chào")` +
  `LOK_EXT_TEXTINPUT_END` chèn đúng "xin chào" vào tài liệu đã lưu.
- `.uno:SelectAll` + `.uno:Bold` với JSON args `{"Bold":{"type":"boolean","value":"true"}}` tạo
  đúng span chữ đậm trong ODT đã lưu; callback `LOK_CALLBACK_STATE_CHANGED` bắn
  `.uno:SelectionMode`, `.uno:StateWordCount` ("17 words, 114 characters"),
  `.uno:StateAccessibilityCheck`. Không thấy callback trạng thái `.uno:Bold` trong lần chạy này.
- Nhiều tài liệu trong một tiến trình: ODT + DOCX cùng load, cùng `paintTile` (256×256) thành
  công trong cùng `lok_init`.
- Lockfile: không thấy `.~lock.*` hay `*lock*` trong thư mục session sau load/save (vẫn sẽ đặt
  `UseLocking=false` trong profile thật).
- Profile: cây profile được tạo đúng tại URL tường minh (`<…>/profile/run1/...`); `HOME` chỉ có
  `.config` rỗng, không có profile LibreOffice.

## 4. Phát hiện kỹ thuật

- **Tên API IME:** header 26.8.3.1 không có `postExtTextInputEvent`; API là
  **`postWindowExtTextInputEvent(doc, windowId, LOK_EXT_TEXTINPUT | _POS | _END, text)`**. Đã
  sửa tên trong `docs/ARCHITECTURE.*` và `docs/BUILD-PLAN.*`.
- **`getTileMode()` trả 1 = `LOK_TILEMODE_BGRA`** trên Linux; cầu nối phải truyền định dạng này
  cho UI, không mặc định RGBX/RGBA.
- **`getCommandValues` trả null** cho các thử nghiệm `.uno:Selection`, `.uno:StateBold`,
  `.uno:WordCount`, `.uno:StateWordCount`, `.uno:StatePageNumber`, `.uno:CurrentPage` trong
  Writer. Trạng thái/đếm từ đi qua callback `LOK_CALLBACK_STATE_CHANGED`; UI cần đọc payload
  callback làm nguồn cho toggle/word count.
- **Accessibility:** LOK có API một phần: `setAccessibilityState(viewId, true)`,
  `getA11yFocusedParagraph()` (JSON `content`, `position`, `start`, `end`,
  `listPrefixLength`), `getA11yCaretPosition()`, và callback `LOK_CALLBACK_A11Y_*`; không có API
  dump toàn bộ cây accessible. Kế hoạch fallback chữ (SelectAll/getTextSelection + AccessKit
  text) là cần thiết; `getSelectionTypeAndText` trả 0/null trong lần thử này.
- **`postKeyEvent` với char code thô không chèn chữ** (`X`/`Y`/`Z` không xuất hiện trong ODT đã
  lưu). Cần map virtual key/char code đúng (và bộ gõ Telex/VNI) ở P2; `ExtTextInput` đã là đường
  đi cho văn bản đã soạn.
- **Profile tường minh:** `lok_init_2` nhận profile URL file và dùng đúng thư mục đó; trên Linux
  không thấy nó tự tạo profile dưới `HOME`.
- **License gói chính thức:** tarball đầy đủ có 42 deb, gồm Python core, `access2base.py`,
  `scriptforge.py`, extension…; `LICENSE.html` nhắc nhiều giấy phép GPL/AGPL (đếm thô: 68 "GNU
  General Public License", 4 "GNU Affero General Public License"). Vì A5 cấm thành phần
  GPL/LGPL/AGPL trong bundle, **không thể đóng gói nguyên tarball**; cần chọn tập gói tối thiểu,
  loại extension/Python/script và audit from-scratch trước P5.
- **Sandbox:** `unshare -n` không được phép trong môi trường này (`Operation not permitted`),
  nên phần chặn mạng/Landlock/Job Object vẫn chỉ là kế hoạch; kiểm ở P5/host hỗ trợ.

## 5. Việc tiếp theo

- **P0 còn mở:** audit license/third-party cho tập gói tối thiểu (loại GPL/AGPL), xác nhận
  sandbox mạng trên máy hỗ trợ, khảo sát 3 OS (macOS/Windows chưa chạy), trả lời `postKeyEvent`
  mapping và quyết định nền đa cửa sổ (`eframe` viewports vs `craft-window`).
- **P1/P2:** scaffold Rust theo `BUILD-PLAN`, import các phát hiện trên vào cầu nối C++ (profile
  `-env:UserInstallation`, `postWindowExtTextInputEvent`, `getTileMode`, callback trạng thái,
  `UseLocking=false`, allowlist `.uno:*`), test âm tính theo SECURITY §4.

## 6. Quyết định license (2026-12-18)

Giữ **`MIT OR Apache-2.0`** (A5) cho mã PHO Docs; không chuyển dự án sang GPL/AGPL. Gói
LibreOffice chính thức đầy đủ không được bundle nguyên trạng; P0 phải chọn tập gói tối thiểu
(core/writer cần thiết) và audit để loại thành phần GPL/AGPL, quản lý LGPL (link động + notice +
nguồn) và thông báo nguồn MPL-2.0. Chỉ xem lại quyết định license nếu audit chứng minh
core/writer bắt buộc phải có thành phần GPL/AGPL; khi đó cân nhắc GPL-3.0 cho toàn bộ tác phẩm
kết hợp (AGPL-3.0 chỉ đặt ra nếu sau này có dịch vụ mạng).
