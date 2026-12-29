# Kiến trúc PHO Docs

**English:** [ARCHITECTURE.en.md](ARCHITECTURE.en.md)

**Cập nhật:** 2026-12-21. **Trạng thái:** kiến trúc dự kiến; đã có scaffold UI P1, P2 slice 1–3c và P3 slices a/b/c (ribbon Home, schema lệnh chặt, toggle callback, key tip, context menu, đếm từ/zoom thật; chọn bàn phím modifier, AccessKit Text mode, menu Cửa sổ/nhiều đường dẫn; Tìm/Thay thế qua `.uno:ExecuteSearch`, handoff chỉ Linux; nền tảng khác biên dịch không có module này), P4 slice a (kế hoạch UI clean-room, command registry/lệnh disabled trung thực, seed tài liệu trống mới, pane Điều hướng/Kiểu, Ngắt trang, xem trước PDF) P4 slice b1 (Chèn bảng/ảnh, Layout Orientation/Size qua `.uno:Orientation` isLandscape giữ cỡ giấy, lỗ hổng Home, Ruler geometry trang, callback bridge thread-safe và chuyển tiếp event selection) P4 slice b2 local (command palette, lưu bền QAT/recent/pinned/ngôn ngữ/ruler mặc định trong state riêng, collapse/cuộn ribbon, slider/preset zoom, gallery/preview mẫu local, Inspect tài liệu, bộ Options đầu tiên) và P4 slice c1 (bằng chứng thăm dò LOK cache, snapshot Version History local, chỉ báo/toggle AutoSave, Options Proofing/Customize Ribbon/Trust Center, view Read/Focus) P4 slice c2 local (thước dọc từ geometry chiều cao trang, mini toolbar vùng chọn, Paste options text thuần, dialog Word Count, dialog Font/Paragraph cơ bản, blocker trang/GoTo trung thực và checklist parity) P4 slice c3 đóng parity UI (view Outline/Draft chỉ đọc có giới hạn; Web Layout/Side-by-Side/Split disabled blocker; memo quyết định R3) và P5a (bundle font A6 đã audit dưới `packaging/fonts/`, resolve đường dẫn/config runtime fail-closed, baseline a11y/perf) P5b Linux (sandbox lõi Landlock/seccomp, RLIMIT_FSIZE, theo dõi RSS/hạn mức session, chặn input sau dialog recovery) và P5d tinh chỉnh giao diện clean-room (token ngữ nghĩa, glyph icon tự vẽ, ribbon/QAT/status gọn, card trang giấy, lưu giao diện sáng/tối) tồn tại; sandbox macOS/Windows và P5c packaging/smoke 3 OS vẫn dự kiến. Thành phần, luồng dữ
liệu, lưu trữ, bảo mật và bảng quyết định. Phạm vi sản phẩm ở [PRODUCT.vi.md](PRODUCT.vi.md); quy
trình ở [SECURE-SDLC.vi.md](SECURE-SDLC.vi.md); threat model chi tiết ở
[SECURITY.vi.md](SECURITY.vi.md); thư viện ở [LIBRARIES.vi.md](LIBRARIES.vi.md); kế hoạch ở
[BUILD-PLAN.vi.md](BUILD-PLAN.vi.md).

## 1. Nguyên tắc

1. **Local-first:** tài liệu là file trên đĩa; không tài khoản, không server.
2. **Lõi LibreOffice là tiến trình riêng** (`pho-docs-core`), UI Rust nói chuyện qua IPC stdio;
   crash của lõi không làm chết UI.
3. **Không `unsafe` trong Rust:** `unsafe_code = "forbid"` cho toàn workspace; mọi FFI nằm trong
   cầu nối C++ `pho-docs-core` (MIT OR Apache-2.0; liên kết/wrap LOK MPL-2.0).
4. **Không tự xoá dữ liệu:** ghi atomic, từ chối ghi đè khi file đĩa đổi (`SourceChanged`),
   recovery draft; không có hành động nào xoá file khi chưa xác nhận.
5. **Macro luôn tắt; Java/Python scripting tắt; external link, `file://`, DDE/OLE và remote link
   update không tự tải; hyperlink chỉ mở `http`/`https` sau xác nhận người dùng; không mạng khi
   chưa được xem và xác nhận; không lưu/log secret.**
6. **License:** mã PHO Docs (Rust, C++, docs) là `MIT OR Apache-2.0`; không link GPL/LGPL/AGPL vào
   mã dự án. Runtime LibreOffice đóng gói (MPL-2.0 và thành phần đi kèm) tuân thủ theo audit ở P0:
   loại thành phần GPL, quản lý LGPL (link động + notice + nguồn) và notice/source notice MPL/CPL/CC-BY-SA/BSD/ICU/Apache/OpenLDAP theo P0-SPIKE §7 khi
   phân phối binary. Font bundle theo A6 (sửa 2026-12-20): chỉ font bundle đã audit dưới OFL 1.1
   hoặc Apache-2.0, kèm license text, copyright notice, tuân thủ reserved name và ghim release +
   checksum; LibreOffice chạy application-font-only qua `SAL_NON_APPLICATION_FONT_USE=1` +
   `FONTCONFIG_FILE=<install>/share/fonts/pho-fonts.conf` (không dùng cũng không reject font hệ thống; opt-in font hệ thống sau này là
   quyết định riêng); không bao giờ font Microsoft proprietary hay GPL/LGPL/AGPL.
7. **Giao diện kiểu Office, clean-room:** giống bố cục/hành vi chức năng, không tài sản/font
   proprietary hay nhãn hiệu Microsoft (font OFL/Apache theo A6 như Selawik được phép).
8. **Phiên bản ghim:** đóng gói runtime LibreOffice mặc định; chỉ nhận bản hệ thống khi khớp phiên
   bản ghim và qua kiểm tra đường dẫn/toàn vẹn binary (A2, A3).

## 2. Thành phần (dự kiến)

```text
apps/
  pho-docs        shell eframe/winit (mỗi tài liệu một cửa sổ native qua viewport) + craft-window
                  (A7: chính sách khung, bookkeeping/menu cửa sổ, khôi phục vị trí); gọi ui-egui
  pho-docs-core   cầu nối C++ dùng LibreOfficeKit (LOK); MIT OR Apache-2.0 (wrap LOK MPL-2.0);
                  tiến trình riêng; allowlist
                  `.uno:*` + schema args; cấu hình lo-profile tắt macro/script/link
crates/
  protocol        thông điệp IPC + giới hạn (khung độ dài, JSON lệnh/trạng thái, bytes cho tile;
                  trần kích thước + hàng đợi có giới hạn để tránh deadlock ống)
  core            tìm/khởi động LibreOffice/LOK, kiểm toàn vẹn bản hệ thống, supervisor nhóm tiến
                  trình riêng, handshake phiên bản, profile theo instance, lọc env, timeout, kill
                  cây, restart sau crash
  engine          Session, command catalog, vòng đời tài liệu, autosave/recovery, recent, settings,
                  xuất PDF
  ui-egui         Backstage, ribbon, canvas tile, thanh trạng thái, hội thoại, theme, i18n, icons,
                  tests
```

- **Mô hình cửa sổ:** mỗi tài liệu một cửa sổ native kiểu Office, tạo bằng viewport eframe/winit;
  `craft-window` cung cấp chính sách titlebar/khung, bookkeeping `WindowList`/`WindowMenu`, menu
  native macOS và khôi phục vị trí (A7; nó không tạo cửa sổ). Một supervisor core dùng chung hay
  một core mỗi tài liệu (A4 duyệt 2026-12-20); P0 thử nhiều tài liệu trong một tiến trình LOK.
- **Command catalog:** mọi hành động UI (ribbon, phím tắt, menu, test) là một engine command id
  trong `engine::commands`. Id sửa/định dạng tài liệu ánh xạ sang lệnh `.uno:*` trong allowlist
  của cầu nối; hành động app/file (New, Open, Save, Save As, Print, Export PDF, Options, zoom,
  cửa sổ) là engine command do Rust xử lý và **không** ánh xạ sang `.uno:*` — chúng vẫn có thể
  gọi thao tác export/lưu- vào-session của cầu nối — một nguồn cho ribbon, keymap, accessibility
  test và MCP sau này.
- **Phụ thuộc một chiều:** `ui-egui → engine + protocol`; `engine → core + protocol`; `core →
  protocol`; desktop app → `ui-egui + craft-window`. `engine` không biết gì về UI.
- **Định dạng file:** ODT (gốc), DOCX/RTF/TXT (nhập/xuất) qua filter của LibreOffice.

## 3. Luồng chính (dự kiến)

### 3.1. Mở tài liệu
Người dùng chọn file → Rust **mở đường dẫn trước** trên Unix bằng `O_RDONLY | O_NOFOLLOW |
O_NONBLOCK | O_CLOEXEC` (Windows: `FILE_FLAG_OPEN_REPARSE_POINT`, từ chối reparse point), kiểm
`S_ISREG`/regular-file + trần kích thước trên chính handle đó (từ chối ngay nếu không phải file
thường — FIFO không làm treo), ghi baseline danh tính (`SourceChanged`) từ handle đó, rồi sao bản sao vào
`<state>/pho-docs/session/<id>/source.<ext>` (0700/0600, áp trần byte trong vòng đọc) từ **cùng
handle** (không mở lại theo path) → `core` tạo profile LibreOffice theo instance
`<state>/pho-docs/lo-profile/<id>/` (0700), truyền tường minh qua
`-env:UserInstallation=<file URL>` với URL dựng từ `<state>/pho-docs/lo-profile/<id>/` bằng cách
chuyển path→file-URL/percent-encoding đúng chuẩn (chịu được khoảng trắng, ký tự không ASCII và ổ
đĩa Windows; LOK không được tự suy profile từ HOME/XDG/APPDATA) → cấu hình profile tắt macro,
Java/Python scripting, external link/remote link tự cập nhật, DDE/OLE và khoá file
(`UseLocking=false`); LOK vẫn load bản sao session và xuất qua URL `file://` → spawn lõi với
`TMPDIR`/`TEMP`/`TMP`/`HOME`/`XDG_*` trỏ vào `<state>/pho-docs/session/<id>/` → LOK chỉ load **bản
sao trong session** (không mở trực tiếp file người dùng, không tạo `.~lock.*`) → trả tile theo
định dạng pixel LOK báo (`getTileMode()`: BGRA/RGBA) và trạng thái ban đầu (trang, đếm từ, toggle
định dạng, thuộc tính tài liệu).

### 3.2. Sửa và lệnh
UI gửi sự kiện phím/chuột (caret, chọn, IME) hoặc lệnh ví dụ `format.bold` → `.uno:Bold` (đã kiểm
allowlist + schema args trong cầu nối) → LOK dispatch → callback trạng thái cập nhật toggle
ribbon; tile đổi được ghép và vẽ lại. IME dùng `postKeyEvent` + `postWindowExtTextInputEvent` và
callback caret/surrounding-text (Telex/VNI). Click hyperlink đi qua callback: chỉ mở `http`/
`https` sau xác nhận người dùng, bỏ qua scheme khác. Undo/redo đi qua lệnh LOK. Clipboard slice 3c: Copy/Cut đọc vùng chọn hiển thị có giới hạn
(`State`/`getTextSelection`, trần 256 KiB; UI từ chối vùng chọn chạm trần thay vì copy giá trị có
thể bị cắt), ghi vào clipboard OS qua craft-ui `ClipboardHandle`, rồi gửi `.uno:Copy`/`.uno:Cut`;
Paste yêu cầu clipboard OS (`RequestPaste`) và chỉ nhận text thuần (`Event::Paste`) tối đa 1 MiB,
từ chối NUL, rồi gửi từng đoạn `postWindowExtTextInputEvent`. Clipboard HTML/RTF **không** được
đọc hay nhận (chưa nối backend clipboard giàu định dạng nên không có markup HTML/RTF vào tài
liệu); `.uno:Paste` vẫn bị cấm — không chuyển thẳng clipboard OS vào `.uno:Paste`. Đường clipboard
giàu định dạng đã lọc (bỏ tham chiếu ngoài/`file://`, trần kích thước/ảnh) để sau khi có backend
clipboard R3 được duyệt.

**Nền tảng session bất đồng bộ (chỉ engine).** `SessionWorker` sở hữu một `Session` đã mở trên
một luồng riêng. API gửi job không chờ có một slot đợi, và lease render chỉ cho phép một tile
đang đợi/đang chạy/chưa đọc kết quả trong mỗi session, kể cả khi caller bỏ ticket. IPC vẫn tuần tự
và yêu cầu tile mang generation do caller quản lý. Hủy worker đợi các job đã nhận rồi đóng session;
UI không được join worker trên đường xử lý nhạy độ trễ. Bước tích hợp tiếp theo cần giữ thứ tự
callback/lệnh, loại tile generation cũ và poll kết quả giữa các frame. UI hiện vẫn gọi IPC đồng bộ.

### 3.3. Lưu và khôi phục
`pho-docs-core` chỉ xuất tài liệu vào thư mục session riêng
`<state>/pho-docs/session/<id>/` (0700) hoặc stream qua IPC — **không ghi vào thư mục người
dùng**. Rust ghi baseline danh tính file đích lúc mở qua handle `O_NOFOLLOW` (Unix thêm
`O_NONBLOCK | O_CLOEXEC`, kiểm `S_ISREG`; Windows: từ chối reparse point; không `stat(path)`
trước khi mở): Unix `(dev, ino, size, mtime, ctime)`; Windows `(file-index, size, mtime)` qua
crate an toàn — **kèm hash nội dung ghi lúc mở trên mọi filesystem**, so lúc lưu với handle đích
mở mới (danh tính + hash). Không giữ handle suốt phiên (tránh bỏ sót file bị thay bằng atomic
rename và không chặn tiến trình khác ghi/xoá trên Windows); nếu khác thì từ chối ghi đè
(`SourceChanged`). Khi lưu, Rust tạo file tạm (tên `.pho-docs-<session-id>.tmp`) cùng thư mục
đích bằng `O_CREAT | O_EXCL | O_NOFOLLOW`, mode 0600, ghi + `fsync`; chỉ ngay trước khi publish,
khi ghi đè, mới chép mode/owner/ACL/xattr gốc từ handle đích vừa mở mới (handle dùng cho kiểm
`SourceChanged`) sang file tạm nếu OS hỗ trợ, rồi publish bằng **atomic exchange trong lúc giữ
khoá độc quyền trên đích nếu có**: Linux `renameat2(RENAME_EXCHANGE)`, macOS
`renamex_np(RENAME_SWAP)`, Windows `ReplaceFileW` kèm backup; file mới dùng publish
không-ghi-đè (`RENAME_NOREPLACE`/`linkat`/`MoveFileExW` không replace). Với Save As hoặc Export
PDF đè lên file có sẵn, xác nhận ghi đè của người dùng trước hết ghi baseline mới (mở mới
`O_NOFOLLOW`: danh tính + hash nội dung) cho đích đó, rồi áp cùng quy tắc exchange/kiểm/rollback
— không có đường replace nào không có baseline. Sau exchange, kiểm file bị đẩy ra khớp baseline;
nếu không thì exchange ngược lại ngay và từ chối (`SourceChanged`). Đây **không phải
compare-and-swap thật**: writer ngoài bỏ qua lock vẫn có thể race trước bước kiểm — không bao giờ
xoá file bị đẩy ra nếu không khớp baseline. Trước exchange, ghi journal (đã `fsync`: đích, đường
dẫn temp, đường dẫn backup xác định, baseline) vào thư mục session và giữ file bị đẩy ra ở đường
dẫn backup xác định đó; recovery lúc khởi động đọc journal rồi khôi phục hoặc hoàn tất publish
tương ứng (sau đó xoá journal/backup). Lúc khởi động chỉ xoá temp/backup có trong journal của
app này (không đụng file khác). Nếu filesystem không hỗ trợ exchange/no-replace, từ chối ghi đè
và đề nghị Save As (không rename vô điều kiện). `fsync` thư mục đích sau khi publish. Cập nhật
baseline sau khi publish thành công. Autosave (debounce, có thể tắt) ghi recovery draft
`<state>/pho-docs/recovery/<hash>/`; file nguồn không bị chạm cho tới khi người dùng lưu. Lõi
crash → supervisor `crates/core` phát hiện, khởi động lại lõi và báo qua protocol/engine tới UI →
UI mở lại recovery draft; sau 2 lần crash liên tiếp
trên cùng draft thì dừng tự mở lại và hỏi người dùng. Tài liệu vượt trần thì không tạo draft và
cảnh báo người dùng. Tắt autosave chỉ ngừng tạo draft mới: draft hiện có chỉ được xoá sau khi lưu
thành công hoặc người dùng xác nhận bỏ, không bao giờ xoá âm thầm; khi chạm trần tổng recovery
(256 MiB), không tự đuổi draft cũ — từ chối draft mới kèm cảnh báo (hoặc hỏi người dùng dọn bớt).

### 3.4. Xuất PDF / in
LOK `storeToURL` chỉ ghi PDF tạm vào `<state>/pho-docs/session/<id>/` → Rust lưu ra đích người
dùng đã chọn bằng cùng quy tắc file tạm (`O_CREAT | O_EXCL | O_NOFOLLOW` trong thư mục đích,
0600, giữ metadata khi ghi đè, `fsync` file + thư mục, atomic exchange/no-replace publish); xem
trước trong UI. In = xuất PDF tạm rồi in qua luồng in của OS/Rust (`craft-pdf`/spooler); không
dựa vào dialog in gốc của LOK headless.

### 3.5. Cửa sổ và vòng đời
Mỗi cửa sổ tài liệu có một phiên tài liệu; đóng cửa sổ chưa lưu hỏi người dùng, không tự xoá.
Thoát app khi còn tài liệu chưa lưu hỏi xác nhận. Một tiến trình UI mỗi lúc; lần mở file thứ
hai chuyển đường dẫn cho tiến trình UI đang chạy để mở cửa sổ mới qua kênh **chỉ per-user**:
macOS open-file event; Unix domain socket trong thư mục 0700 của user dưới `<state>/pho-docs/`
(hoặc `$XDG_RUNTIME_DIR`), `chmod 0600` sau khi bind, từ chối đường dẫn/socket dựng sẵn không
thuộc user, kiểm peer credentials (`SO_PEERCRED`/`getpeereid`); Windows named pipe với DACL
per-user + `PIPE_REJECT_REMOTE_CLIENTS`; không mở cổng mạng. Thông điệp có khung + trần kích thước; đường
dẫn nhận được phải là đường dẫn tuyệt đối, không có thành phần `..` hoặc `.`, đúng extension tài
liệu cho phép (ODT/DOCX/RTF/TXT) và không nằm trong `<state>/pho-docs/` — kiểm lexical với chuẩn
hóa phân cách/hoa-thường theo OS, từ chối dạng Windows không chuẩn (`\\?\`, `\\.\`, UNC, drive-relative);
sau đó mở trực tiếp bằng `O_NOFOLLOW | O_NONBLOCK | O_CLOEXEC` + kiểm `S_ISREG` + trần kích thước
(Windows: từ chối reparse point) — **không** `canonicalize()` trước khi mở (tránh đi theo symlink);
sau khi mở, xác minh từ handle/thư mục cha đã kiểm rằng file không nằm dưới `<state>/pho-docs/`.

Viewport tài liệu khôi phục vị trí bằng `pho_behavior::placement::place` với các màn hình đang
nối và `Defaults` của nền tảng (`no_position` nơi vị trí bị ẩn, vd Wayland; `restore_fullscreen`
chỉ khi muốn). Hiển thị, kẹp kích thước, ưu tiên màn hình đã lưu và fallback do `place` cùng test
của nó quy định. Cửa sổ shell gốc của eframe tạo trước khi biết màn hình nên truyền danh sách
rỗng, vị trí không được kiểm; app phải đặt lại nó khi đã có màn hình (P1/P3). Với store đã vá
dưới đây, runtime flush vị trí thay đổi nhiều nhất mỗi giây một lần; app thêm lần flush cuối khi
thoát.

## 4. Lưu trữ (dự kiến)

| Dữ liệu | Vị trí | Ghi chú |
|---|---|---|
| Tài liệu người dùng | thư mục người dùng chọn | không tự xoá; Rust ghi temp (`O_CREAT\|O_EXCL\|O_NOFOLLOW`, 0600, giữ metadata khi ghi đè, `fsync` file + thư mục) + atomic exchange/no-replace publish |
| Session export | `<state>/pho-docs/session/<id>/` | 0700, bản sao file người dùng + file tạm của lõi, hạn mức session/profile mặc định 2 GiB (bản source ≤ 512 MiB; dọn file không phải source khi vượt quota); dọn khi đóng/khởi động |
| Recovery draft | `<state>/pho-docs/recovery/<hash>/` | 0700, ≤ 64 MiB mỗi draft, tổng ≤ 256 MiB; chỉ xoá sau khi lưu thành công hoặc người dùng xác nhận bỏ (tắt autosave chỉ ngừng tạo draft mới; không tự đuổi draft cũ — chạm trần thì từ chối draft mới + cảnh báo); từ chối symlink/FIFO |
| Recent | `<state>/pho-docs/recent.json` | 0600, ghi atomic, ≤ 2 MiB, từ chối symlink/FIFO |
| Settings | `<state>/pho-docs/settings.json` | 0600, ghi atomic, ≤ 1 MiB, từ chối symlink/FIFO |
| Vị trí cửa sổ | `<state>/pho-docs/window.json` | chỉ hình học không nhạy cảm, key cửa sổ mờ/băm (không bao giờ đường dẫn file hay tên tài liệu); lưu trữ cần `pho_window::restore::Store` đã vá từ rev craft-libs mới (điều kiện tiên quyết R3; `Store::at` ở rev ghim mở lại theo đường dẫn, theo symlink, chặn ở FIFO, đọc không giới hạn, giữ mode; tạm thời `Store::in_memory()` không ghi gì). Đọc đã vá: Unix `O_RDONLY\|O_NOFOLLOW\|O_NONBLOCK\|O_CLOEXEC`, `fstat` `S_ISREG`, `st_uid == geteuid()`, mode 0600 (rộng hơn hoặc sai chủ sở hữu → từ chối và bỏ qua), đọc có giới hạn ≤ 64 KiB trên chính handle; Windows `FILE_FLAG_OPEN_REPARSE_POINT`, từ chối reparse point/file không thường, DACL chỉ cấp quyền cho user hiện tại và SYSTEM, đọc có giới hạn ≤ 64 KiB. Ghi đã vá: output serialize ≤ 64 KiB (vượt trần → từ chối và cảnh báo, giữ file cũ); temp cùng thư mục tên duy nhất `O_WRONLY\|O_CREAT\|O_EXCL\|O_NOFOLLOW\|O_CLOEXEC` 0600 (Windows DACL user hiện tại+SYSTEM được xác minh trước khi publish), fsync file, rename atomic, fsync thư mục cha, xoá temp khi lỗi, xác minh DACL Windows sau khi thay (lỗi → xoá/báo file), dọn temp cũ lúc khởi động, không bao giờ theo link đích; cùng schema JSON; thư mục state, không phải thư mục config mặc định |
| Profile LibreOffice | `<state>/pho-docs/lo-profile/<id>/` | 0700, mỗi instance một profile, tách khỏi profile người dùng; dọn khi đóng/khởi động |

`<state>` là thư mục state theo người dùng của OS.

## 5. Bảo mật (dự kiến)

- Tài liệu mở từ đĩa là **dữ liệu không tin cậy**; parser là LibreOffice chạy trong tiến trình
  riêng: macro/script tắt, `file://`/DDE/OLE/external link không tự tải.
- Cầu nối chỉ nhận `.uno:*` trong allowlist + schema args; hyperlink chỉ `http`/`https` sau xác
  nhận.
- IPC chỉ qua stdio, có handshake phiên bản và trần kích thước/khung + hàng đợi có giới hạn;
  không mở cổng mạng.
- Spawn `pho-docs-core` bằng **allowlist** (không dùng blocklist): chỉ `PATH`, `LANG`/`LC_ALL`/
  `LC_CTYPE`, `TZ` và biến nền tảng (`SYSTEMROOT`/`WINDIR`/`COMSPEC` trên Windows) được truyền;
  `HOME`, `TMPDIR`/`TEMP`/`TMP` và mọi biến `XDG_*` trỏ vào
  `<state>/pho-docs/session/<id>/`; mọi biến khác bị bỏ (kể cả `LD_PRELOAD`, `LD_AUDIT`,
  `GCONV_PATH`, `LOCPATH`, `UNO_PATH`, `URE_BOOTSTRAP`, `HTTP_PROXY`, `JAVA_HOME`, `PYTHONPATH`,
  `USERPROFILE`, `APPDATA`). Supervisor Linux thêm `PHO_DOCS_SANDBOX=required` và
  `PHO_DOCS_MAX_FILE_BYTES`.
- Mọi tiến trình con chạy trong nhóm riêng; cancel/timeout kill cả nhóm; Linux P5b cài
  Landlock allowlist filesystem fail-closed (session/profile ghi được; install root LO, fontconfig
  bundled, thư viện runtime và file `/etc`/device cụ thể chỉ đọc; ngoài bị từ chối), seccomp BPF
  chặn mạng và `PR_SET_NO_NEW_PRIVS` trước `lok_init_2`. macOS seatbelt `deny network` và Windows
  Job Object + AppContainer/Restricted Token vẫn dự kiến/blocked (không giả).
- Giới hạn tài nguyên lõi (mặc định Linux P5b): theo dõi RSS 2 GiB (`/proc/<pid>/status` `VmRSS`,
  poll 50 ms; chỉ kill process group lõi, không kill UI; không dùng cgroup `memory.max` vì không
  giả định delegation không đặc quyền), trần ghi mỗi file (`RLIMIT_FSIZE` 1 GiB qua
  `PHO_DOCS_MAX_FILE_BYTES`, mặc định `SIGXFSZ`), và theo dõi hạn mức session/profile lúc chạy
  (2 GiB file thường trên cả hai thư mục riêng; lỗi quét fail closed; vượt thì kill process group
  lõi và dọn file không phải source giữ bản source); giới hạn 0 fail closed.
  Timeout/restart/phục hồi breaker 2 crash và dọn nhóm được giữ; cap Windows Job Object và sandbox
  macOS vẫn dự kiến/blocked.
- Mọi đường dẫn đọc/ghi đến từ file người dùng chọn hoặc thư mục state; từ chối symlink/FIFO.
- Chi tiết threat model, bất biến và abuse case ở [SECURITY.vi.md](SECURITY.vi.md).

## 6. Kiểm thử (dự kiến)

- Unit test Rust; test protocol/IPC (sai khung, quá trần, version lệch, pipe deadlock).
- Test lõi bằng tài liệu mẫu gốc (ODT/DOCX/RTF/TXT) có checksum; roundtrip.
- C++ `pho-docs-core`: build + clang-tidy/clang-format + ASan/UBSan trong CI.
- UI test headless qua AccessKit; render snapshot wgpu như PHO Typeset.
- Test âm tính bắt buộc cho R2; smoke thủ công 3 OS cho release.

## 7. Quyết định

| ID | Quyết định | Lý do |
|---|---|---|
| A1 | LOK nhúng qua tiến trình cầu nối C++ `pho-docs-core`, IPC stdio | Bố cục/sửa thật của LibreOffice; crash không giết UI; Rust không `unsafe`; không mở cổng. Duyệt 2026-12-17 |
| A2 | Đóng gói runtime LibreOffice làm mặc định; chỉ nhận bản hệ thống khi khớp phiên bản ghim và qua kiểm tra đường dẫn/toàn vẹn | Nhất quán 3 OS, cài là chạy, ghim phiên bản. Duyệt 2026-12-17 |
| A3 | Ghim một phiên bản LibreOffice/LOK; handshake từ chối lệch | ABI/hành vi ổn định, một ma trận test; nâng cấp là PR R3 riêng. Duyệt 2026-12-17 |
| A4 | Mỗi tài liệu một cửa sổ native kiểu Office; **một tiến trình `pho-docs-core` cho mỗi cửa sổ tài liệu mở** (session/profile/supervisor riêng); chỉ xem lại pool nếu đo lường biện minh | Giống Office, cô lập crash theo tài liệu, vòng đời đơn giản; chấp nhận đánh đổi RSS/khởi động ở P2. Chốt lựa chọn core 2026-12-20 |
| A5 | Mã PHO Docs cấp phép `MIT OR Apache-2.0`; không link GPL/LGPL/AGPL vào mã dự án; runtime LibreOffice đóng gói theo audit P0 (loại GPL, LGPL link động + notice + nguồn, MPL/CPL/CC-BY-SA/BSD/ICU/Apache/OpenLDAP notices per P0-SPIKE §7) | Khớp PHO Typeset, craft-libs và egui; dùng được LibreOffice MPL-2.0; giữ linh hoạt license. Duyệt 2026-12-17 |
| A6 | PHO Docs dùng **chỉ font bundle đã audit dưới OFL 1.1 hoặc Apache-2.0**; LibreOffice chạy application-font-only qua `SAL_NON_APPLICATION_FONT_USE=1` + `FONTCONFIG_FILE=<install>/share/fonts/pho-fonts.conf`, nên không dùng cũng không reject font hệ thống; opt-in dùng font hệ thống sau này là quyết định riêng. Font baseline cache P0 (đóng gói P5): Noto Sans Symbols 2/Symbols/Math, Noto Sans, STIXGeneral (OFL 1.1, license text/copyright/reserved name/release + checksum); font tương thích Office thêm sau (Selawik, Carlito, Liberation 2.x, Caladea) phải OFL 1.1/Apache-2.0 đã audit. Không bao giờ font Microsoft proprietary hay GPL/LGPL/AGPL (gói `libobasis26.8-ooofonts` bị loại) | Rendering deterministic, phân phối hợp pháp trên mọi OS không phụ thuộc font hệ thống; tránh nghĩa vụ font proprietary/copyleft. Sửa/duyệt 2026-12-20 (thay bản fallback font hệ thống 2026-12-18) |
| A7 | Dùng `craft-window` song song với viewport eframe/winit cho một cửa sổ native mỗi tài liệu: chính sách titlebar/khung (`ui`), bookkeeping `WindowList`/`WindowMenu`, menu native macOS (`appkit`), khôi phục vị trí; không phải API tạo cửa sổ | Khớp A4 và PHO Typeset; có sẵn bookkeeping đa cửa sổ, Window menu và restore, không phải tự dựng lại; cửa sổ native vẫn do viewport eframe/winit tạo. Duyệt 2026-12-18 |
| A8 | **UI Office-style clean-room, thành phần PHO Docs tự dựng**: theo bố cục/hành vi Microsoft Office desktop (Backstage là điều hướng File chính, Quick Access Toolbar, ribbon tab, status bar, key tip/phím tắt, context menu) nhưng tự dựng thành phần ribbon/Backstage/QAT/status/canvas/dialog riêng trong `crates/ui-egui` từ primitive `craft-ui`/`craft-theme` + token `theme.rs`; không copy bố cục/thành phần Typeset, không fork craft-ui, không dùng asset/icon/logo/font/nhãn hiệu Microsoft (asset/icon mới phải gốc/CC0 và ghi ATTRIBUTION) | Quyết định người dùng 2026-12-20: toàn bộ UI lấy Microsoft Office làm chuẩn hành vi, không theo Typeset; primitive clean-room giữ an toàn license/asset; slice 3b không thêm dependency |

### Quyết định A4 (duyệt 2026-12-20)

**Đã duyệt:** dùng **một tiến trình `pho-docs-core` cho mỗi cửa sổ tài liệu đang mở** (mỗi
session tài liệu có LOK process, profile và supervisor riêng). Đánh đổi được chấp nhận:
- **Lợi:** crash/treo một tài liệu không kéo các tài liệu khác; chỉ restart session đó; mỗi cửa sổ
  có profile/session và chủ vòng đời riêng; timeout/kill đơn giản, không cần khóa state chéo.
- **Hại:** mỗi process nạp runtime LibreOffice riêng (RSS cao hơn dùng chung) và thêm độ trễ mở
  tài liệu (P0 đo init nguội ~1,1 s; cần đo lại trên UI). Chia sẻ clipboard/export giữa tài liệu
  vẫn qua Rust trung gian.
- **Xem lại:** chỉ dùng chung/pool core nếu đo P2 cho thấy chi phí bộ nhớ/khởi động không chấp
  nhận được và vẫn giữ được cô lập crash.

## 8. Nợ kỹ thuật

Đã có scaffold UI P1, P2 slice 1–3c và P3 slices a/b/c. P3 slice a nối ribbon Home (font bundle, Grow/Shrink, B/I/U/S, màu/highlight, căn lề, thêm bullet/số, Normal/Title/Subtitle/Heading 1/Heading 2 qua StyleApply, giãn dòng Single/1.5) với schema `.uno:*` chặt (Bold/Italic/Underline/Strikeout, CharFontName.FamilyName, FontColor/CharBackColor kể cả -1 xoá, Left/Center/Justify, DefaultBullet, SpacePara1/15, Grow/Shrink, whitelist StyleApply), state callback hai chiều, key tip Alt, context menu clipboard và zoom reset thật; RightPara/SpacePara2/RemoveBullets/SpacePara115/DefaultNumbering/FontHeight tuyệt đối bị loại sau smoke LOK ghim crash/không tác dụng. Slice 3b nối `crates/ui-egui` với `crates/engine` bằng shell Office-style dựng clean-room (A8: Backstage, Quick Access Toolbar, ribbon, viewport mỗi tài liệu qua `WindowList`/`WindowMenu`, tile canvas, xác nhận đóng dirty, status bar, en/vi), Copy/Cut text riêng qua clipboard craft-ui, Paste cap 1 MiB/từ chối NUL, recovery Restore/Discard/Keep, restart core với breaker 2 crash và lưu/xuất TXT UTF-8; slice 3b thêm cờ modifier Key map bit VCL, AccessKit Text mode fallback (chỉ đọc, SelectAll ≤256 KiB, khôi phục caret), menu Cửa sổ và CLI nhiều đường dẫn. P3 slice c thêm Tìm/Thay thế qua `.uno:ExecuteSearch` schema chặt SearchString/Backward/ReplaceString/Command (query/replacement ≤512 byte validate riêng, không quote/backslash/control, chỉ command 2/3, boolean đúng tuyệt đối; so khớp selection dùng trực tiếp `session.selection_text()` còn cap 256 KiB chỉ áp Copy/Cut; LOK chỉ trả found/no-match, không count) và kênh handoff chỉ Linux tại `<state>/pho-docs/handoff.sock` (`#[cfg(target_os = "linux")]`; dir 0700, socket 0600, kiểm owner+mode, uid fail-closed qua `/proc/self`, file lock std `handoff.lock` tuần tự hóa bind/dọn stale, poll nonblocking tăng dần với cap 16 KiB/8 pending/timeout 300 ms, dọn socket cũ, path tuyệt đối UTF-8 regular không symlink tổ tiên/không nằm trong state/đuôi hợp lệ; nền tảng khác biên dịch không có module; SO_PEERCRED để sau). Giới hạn đã biết: overwrite publish dùng `std::fs::rename` sau kiểm identity+hash (chưa có OS exchange/backup file bị thay); clipboard HTML/RTF không được đọc/nhận (chỉ text thuần; `.uno:Paste` vẫn không có; backend clipboard R3 kèm test âm tính là việc sau); lời gọi đồng bộ và vẽ tối đa 12 tile; placement restore vẫn `Store::in_memory()` (R3 upstream); callback style/list được parse nếu LOK phát nhưng chưa quan sát được trong smoke LOK ghim; bỏ list, tab ribbon/navigation khác và handoff ngoài Linux còn để sau. P4 slice a thêm `docs/UI-PLAN.en.md`/`.vi.md` và `crates/ui-egui/src/commands.rs` (registry tab→group→command, lý do availability, metadata phím tắt, hook chọn contextual, placeholder disabled trung thực). Tài liệu trống mới do `pho_docs_engine::create_blank_document` tạo seed RTF private (`<state>/pho-docs-new/Untitled-N.rtf`, dir 0700/file 0600 create-new dưới state root resolve tuyệt đối không symlink và không đổi mode state root dùng chung), chỉ mở qua `Session::open_seed`, ở trạng thái untitled tới Save As và bị xoá sau Save As/đóng (dọn dở/lỗi); mở/Save As/export người dùng và handoff từ chối `<state>/pho-docs-new` cùng `<state>/pho-docs` nên Save không thể ghi đè/xoá seed. Navigation Pane dựng dàn ý chữ chỉ đọc có giới hạn qua SelectAll + `selection_text()` ≤256 KiB (thu gọn/khôi phục caret; refresh sau khi sửa), Styles Pane liệt kê kiểu đoạn trong allowlist, `.uno:InsertPagebreak` là lệnh không-args strict trong allowlist, và Print preview xuất PDF thật tại `<state>/print-preview-<session>.pdf` được dọn khi đóng (hộp thoại máy in OS để sau). Chèn bảng/ảnh/liên kết, Layout lề/hướng/cỡ, Ruler và chiều sâu References/Review/View khác vẫn là placeholder disabled rõ ràng cho P4b/P4c. P4 slice b1 thêm schema strict `.uno:InsertTable` (Columns/Rows 1..20 canonical), `.uno:InsertGraphic` (FileName phải resolve tới file regular canonical `image-N.ext` trực tiếp trong session dir riêng, ≤10 MiB, png/jpg/jpeg/gif/bmp), `.uno:AttributePageSize` (PaperFormat 4/5/8/9), `.uno:Orientation` strict `isLandscape` boolean (giữ cỡ giấy hiện tại; UI track page_size/page_orientation và re-apply orientation sau AttributePageSize để LOK không để chiều portrait với nhãn landscape), lệnh không-args RightPara/IncrementIndent/DecrementIndent/HangingIndent/ParaspaceIncrease/ParaspaceDecrease/SubScript/SuperScript/ResetAttributes/ControlCodes/SpacePara115/SpacePara2. `Session::selection_text_with_events` trả callback kèm State reply và DocumentWindow apply chúng (sửa mất STATE_CHANGED/DOCUMENT_SIZE_CHANGED/RULER_UPDATE). Đường dẫn đích ảnh được validate ký tự trước `import_image`, và ảnh đã import bị xoá nếu `.uno:InsertGraphic` lỗi. Engine `Session::import_image` validate nguồn qua kiểm user-path + mở no-follow/nonblocking (regular, không rỗng, ≤10 MiB, đuôi cho phép), copy vào session dir tên an toàn sinh tự động và xoá file dở khi lỗi. Buffer callback C++ dùng mutex quanh callback/flush để sửa data race callback/save. UI thêm dialog Chèn bảng/ảnh, lệnh orientation/size đổi hình học ODT/PDF thật, lỗ hổng Home, parse FormatState SubScript/SuperScript/ControlCodes/RightPara/SpacePara115/2, cập nhật geometry/tile theo DOCUMENT_SIZE_CHANGED, và Ruler ngang từ geometry trang thật (dải lề chỉ khi RULER_UPDATE khác 0 và xoá khi zero/invalid kèm repaint; không kéo lề). Link/Hyperlink và Margins vẫn disabled kèm blocker (LOK ghim chỉ dialog tương tác); FontHeight/thụt đầu/phải/spacing trước-sau riêng/At least line spacing vẫn blocked/disabled; chiều sâu khác P4c. P4 slice b2 local thêm `crates/ui-egui/src/state.rs` lưu dưới `<state>/pho-docs/ui/` (trên Unix dir 0700 và file 0600 atomic temp+rename; nền tảng khác dùng ACL thư mục state với cứng hoá ACL Windows để sau; cap 16 KiB, từ chối symlink/quá cỡ + kiểm lại dev/inode sau mở, đường dẫn tuyệt đối đã kiểm không `./..` và không control, giữ khoảng trắng, recent/pinned tối đa 20 và QAT hành động được tối đa 12 kèm sentinel QAT rỗng, đường dẫn state bị loại khỏi recent, lưu trước commit và hiện status khi lỗi); shutdown bridge huỷ doc/office rõ ràng, gửi `bye` đã flush rồi gọi `std::_Exit` để tránh teardown atexit/static của bên thứ ba treo sau phiên ASan dài; command search qua nhãn registry/nhãn dịch/phím tắt/lý do disabled tách khỏi Ctrl+F; tuỳ biến QAT, collapse ribbon và cuộn ngang; slider zoom 50–300% và preset Page Width/Fit Page/100% từ kích thước canvas thật; gallery/preview mẫu local chỉ từ file thường `sample/p0`; Inspect tài liệu và Properties/Version History disabled trung thực; bộ Options local đầu tiên với trang còn lại disabled kèm lý do; ngôn ngữ đã lưu áp dụng lúc khởi động. P4c2 thêm thước dọc từ geometry chiều cao trang, mini toolbar vùng chọn với Paste options text thuần, dialog Word Count và dialog Font/Paragraph cơ bản dùng control đã kiểm; Page Gaps và Go To vẫn disabled blocker. Để P4c3: sửa metadata, Print preview/thumbnail sâu hơn, quản lý Styles/dialog Styles đầy đủ, Cover/Blank Page, Format Painter, Go To/đếm vùng chọn/proofing, native picker (cần quyết định dependency R3 nếu buộc), khoảng trang/multi-page, Columns/Breaks/Design presets, view Outline/Draft/Web/Split, pane/dialog thêm. P4 slice c1 thêm `crates/ui-egui/src/versions.rs` snapshot dưới `<state>/pho-docs/versions/doc-<hash>/` (Unix 0700/0600, file regular bất biến O_EXCL, cap 64 MiB/file, mới nhất 10/tài liệu và tổng 50 chỉ prune snapshot app-owned cũ, từ chối symlink/control/traversal + kiểm dev/inode sau mở; khôi phục ghi bản sao create_new unique cạnh gốc và không ghi đè gốc sau SourceChanged), preference chỉ báo/toggle tự lưu khôi phục local với trạng thái Saved/Modified/AutoSave/recovery draft, Options Proofing (disabled trung thực/không mạng)/Customize Ribbon (ẩn tab khác Home local áp dụng ngay + lưu bền)/Trust Center (tóm tắt bảo mật local), Advanced/Add-ins probe-disabled, view Read Mode (canvas/chrome chỉ đọc) và Focus (ẩn chrome, vẫn sửa được); Outline/Draft sau đó hoàn tất ở P4c3 dạng view chỉ đọc có giới hạn; Web/Split vẫn disabled blocker P5/P6. P4c3 thêm Outline View và Draft View là view chữ chỉ đọc có giới hạn dựng từ đường trích xuất SelectAll+State ≤256 KiB/collapse/restore-caret hiện có (không cấp tiêu đề/điều hướng click hay bố cục nháp giả), ẩn chrome sửa ribbon và bị xoá khi vào Read/Focus; Web Layout/Side-by-Side/Split vẫn disabled kèm blocker (split view P5/P6). Ma trận parity cuối ở UI-PLAN là snapshot đóng P4c3; memo quyết định R3 `docs/R3-NATIVE-PICKER.*` và `docs/R3-RICH-CLIPBOARD.*` ghi đề xuất dependency/licence/rủi ro/test không thêm dependency, và P4 gate đề xuất chấp nhận kèm blocker/debt đã ghi. P5a bundle 5 font OFL đã audit nguyên bản trong `packaging/fonts/` (cài tại `<install>/share/fonts/{pho-fonts.conf,truetype/pho/*,licenses}`) kèm `SHA256SUMS`, `SOURCE.txt` và gate `scripts/check-fonts.py`; launcher resolve bridge/program/fontconfig từ layout install cạnh exe với fallback cache chỉ ở build debug, `EngineConfig`/`CoreConfig` mang `fontconfig` tường minh, supervisor/core fail-closed khi thiếu/symlink config và luôn truyền `SAL_NON_APPLICATION_FONT_USE=1` + `FONTCONFIG_FILE` tường minh. P5a cũng ghi baseline đo cached-LO/UI headless và audit accessibility trong `docs/PERF.en/vi.md` (kèm Escape thoát Read/Focus/Outline/Draft). P5b Linux đã triển khai: `core/src/sandbox.hpp` áp allowlist filesystem Landlock fail-closed, bộ lọc seccomp chặn mạng và `PR_SET_NO_NEW_PRIVS` trước `lok_init_2`; mặc định `CoreConfig` ép theo dõi RSS Linux 2 GiB, `RLIMIT_FSIZE` 1 GiB và hạn mức session/profile 2 GiB (chỉ kill process group lõi, giới hạn 0 fail closed), giữ timeout/phục hồi breaker 2 crash và chặn input canvas sau dialog recovery; sandbox macOS/Windows vẫn chưa triển khai/test (blocker, không giả), và P5c (đóng gói 3 OS/license bundle/workflow, audit a11y/tương phản thủ công và smoke hiệu năng release) vẫn dự kiến. Thăm dò capability LOK cache 26.8.3.1 ghi ở UI-PLAN §P4c1 (chỉ TrackChanges bật được; không tác dụng phi tương tác cho References/Review/header-footer/số trang/symbol/equation/comments/spell/compare/restrict/GoToPage/Cover/Blank/FormatPainter/Styles; không callback proofing hay đếm vùng chọn).

## 9. Hướng kiến trúc ngang Word 1:1 (2026-12-21)

Kiến trúc giữ shell Rust/egui + bridge LOK C++ + engine/supervisor hiện có (review độc lập không thấy lý do viết lại)
và thêm lớp có giới hạn trước khi mô phỏng thị giác: tách monolith `shell.rs` thành module (chrome/ribbon/backstage/
canvas/status/panes/dialogs) nhưng giữ command registry là nguồn sự thật; thêm interface tài liệu tường minh ở biên
engine/UI cho trang/geometry, selection context, style/heading và chọn đối tượng; thêm lớp hồi quy fidelity tài liệu.
**Chủ dự án quyết định 2026-12-21:** chọn Phương án A — spike 2–3 ngày ưu tiên Linux về nâng cấp/vá LOK hoặc UNO worker
allowlist ở branch riêng `spike/uno-backend` (không merge; deliverable `docs/BACKEND-SPIKE.en/vi.md` + bằng chứng), chỉ
nhận sau gate sandbox/license/negative/fixture; B là dự phòng, C không chọn. LOK pinned 26.8.3.1 giữ nguyên trong spike,
không duyệt đổi pin/dependency/workflow production, mọi thay đổi sau là PR R3 riêng
([BACKEND-DECISION.vi.md](BACKEND-DECISION.vi.md)). Cloud/account/OneDrive/SharePoint/Copilot, Mail Merge, Macros/VBA và
Add-ins bị loại hẳn khỏi v1; native picker/rich clipboard/CI vẫn là R3 riêng chưa duyệt.

Kiến trúc harness fidelity P0.1: `fixtures/doc-fidelity/` (12 file gốc, 5 nhóm + manifest + 16 PNG golden) và
`scripts/fidelity-check.py` điều khiển bridge C++ cache qua stdio giống app (session/profile cô lập, bắt buộc sandbox
trên Linux, allowlist env, file riêng tư), validate path/symlink/hash với test negative, và kiểm mở → tile → render PDF
→ sửa → undo/redo → lưu → mở lại bằng cấu trúc và thị giác. Artifact ở local dưới `target/fidelity/`; nối CI là R3 để sau.
Môi trường tham chiếu cố định và ánh xạ 45 trạng thái ở [DESIGN-POLISH.vi.md](DESIGN-POLISH.vi.md) §7; roadmap/tiêu chí ở
[UI-PLAN.vi.md](UI-PLAN.vi.md) §8. Không thêm dependency/pin hay hành vi nền tảng mới.

## 10. Kiến trúc theme/icon UI (slice giao diện Office mới, 2026-12-21)

`theme.rs` sở hữu palette ngữ nghĩa cho Use-system/White/Dark Gray/Black/Colorful (+ dải accent Colorful), token/biến đổi màu trang và `ThemeDef` craft-ui được pin; `state.rs` lưu key theme chuẩn, `never_change_page_color` và `ribbon_display` trong file preferences 0600 riêng tư hiện có. `document.rs` biến đổi pixel tile trang tối xác định mà không đổi dữ liệu engine. `icons.rs` ánh xạ mọi `UiIcon` sang SVG đơn sắc trong `crates/ui-egui/icons/fluent/` (Fluent UI System Icons commit pin, MIT license/notice/manifest, 132 file regular/filled 24 px generic cho 136 ánh xạ) và logo PHO Docs gốc ở `assets/brand/pho-docs.svg`, đăng ký một lần với craft-ui `register_app_icons` và vẽ qua `IconSpec::svg` với tint ink/state theme (logo giữ màu gốc); không thêm dependency, unsafe hay font/logo/screenshot Microsoft. `scripts/check-icons.py` nằm trong `ui-check.sh`. Frame cửa sổ mặc định titlebar tích hợp (`TitleBarPref::Integrated`, override `PHO_DOCS_TITLEBAR`; vẫn giữ Inset macOS và native trên compositor tiling) với vùng kéo/double-click và chạm cạnh resize 5 px gửi `ViewportCommand` tới đúng viewport; `scripts/capture-live-window.py` chụp cửa sổ sống đúng kích thước qua XComposite làm bằng chứng review. Chrome Office dùng lại được, không phụ thuộc document (nút caption, pill AutoSave, titlebar search/account, ribbon surface/group/launcher/tab, Start/Backstage rail/chips/template card/bảng search, dialog shell/options modal, status label), nằm ở `crates/ui-egui/src/office.rs` để Sheets/Presentations dùng lại cùng module hoặc tách shared crate sau. Shell UI tạm hoãn prototype backend worker; production LOK/UNO và mọi mục R3 giữ nguyên/chờ duyệt.
