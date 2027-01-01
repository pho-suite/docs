# Mô hình mối đe dọa và bất biến bảo mật

**English:** [SECURITY.en.md](SECURITY.en.md)

**Cập nhật:** 2026-12-21. **Trạng thái:** mô hình kèm nguyên mẫu P3 slices a/b/c, P4 slice b1, P4 slice b2 local, P4 slice c1 local, P4 slice c2 local, P4 slice c3 closure và P5 slices a/b (Linux) cùng P5d tinh chỉnh giao diện; đã có scaffold UI P1, P2 slice 1–3c, P3 slice a (ribbon Home/schema chặt/đồng bộ/key tip/context menu/đếm từ+zoom), P3 slice b (phím modifier, AccessKit Text mode, menu Cửa sổ/nhiều đường dẫn), P3 slice c (Tìm/Thay thế, handoff chỉ Linux), P4b1 (Chèn bảng/ảnh, Layout Orientation/Size, lỗ hổng Home, Ruler geometry, mutex callback) P4b2 local (state UI riêng, command search, lưu bền QAT/recent/pinned/ngôn ngữ/ruler, gallery/preview mẫu local, bộ Options đầu tiên) P4c1 local (bằng chứng thăm dò capability, snapshot Version History, toggle/trạng thái AutoSave, Options Proofing/Customize Ribbon/Trust Center, view Read/Focus) P4c2 local (thước dọc, mini toolbar vùng chọn, Paste options text thuần, dialog Word Count, dialog Font/Paragraph) P4c3 closure (view Outline/Draft chỉ đọc có giới hạn; Web/Side/Split disabled blocker; memo quyết định R3) và P5a (bundle font A6 đã audit, resolve config app-font-only fail-closed, baseline a11y/perf) cùng P5b Linux (sandbox Landlock/seccomp lõi, RLIMIT_FSIZE, theo dõi RSS/hạn mức session, chặn input canvas sau dialog recovery); sandbox macOS/Windows và P5c đóng gói/smoke 3 OS vẫn dự kiến. Threat model của PHO
Docs, các bất biến phải giữ và nhóm abuse case để test. Quy trình làm việc ở
[SECURE-SDLC.vi.md](SECURE-SDLC.vi.md); báo lỗi bảo mật ở [`SECURITY.md`](../SECURITY.md) (tiếng
Anh); kiến trúc ở [ARCHITECTURE.vi.md](ARCHITECTURE.vi.md).

## 1. Giả định

- Người dùng chạy app trên máy của chính họ; dữ liệu local-first, không tài khoản, không server.
- Tài liệu mở từ đĩa (ODT/DOCX/RTF/TXT), đối tượng/ảnh nhúng, external link/`file://`/DDE/OLE,
  tên file, thông điệp IPC từ tiến trình lõi, `recent.json`/`settings.json`/`window.json` và
  recovery draft đều là **dữ liệu không tin cậy**.
- Lõi LibreOffice là parser lớn, chạy trong tiến trình riêng (`pho-docs-core`), chỉ load **bản
  sao** của file người dùng trong thư mục session qua profile truyền tường minh
  (`-env:UserInstallation=<file URL>`, URL file được percent-encode đúng dựng từ
  `<state>/pho-docs/lo-profile/<id>/`, không tự suy từ HOME/XDG/APPDATA); cấu hình profile tắt
  macro, Java/Python scripting, external/remote link tự
  cập nhật, DDE/OLE và khoá file (`UseLocking=false`) — bản sao session vẫn được load/xuất qua
  URL `file://`. Macro không bao giờ được chạy trong PHO Docs.
- Agent viết code (AI) là contributor không tin cậy: quyền tối thiểu, mọi thay đổi qua gate máy
  và human duyệt.

## 2. Bề mặt mối đe dọa

| Bề mặt | Mối đe dọa chính | Kiểm soát bắt buộc |
|---|---|---|
| Tài liệu và file (`pho-docs-core`, `crates/core`, `engine`) | path traversal, symlink, FIFO, reparse point, TOCTOU, ghi đè ngoài file đã chọn, mất dữ liệu, macro/script nhúng, `file://`/DDE/OLE/external link, hyperlink độc hại, archive/XML bomb | một helper containment (kiểm lexical: tuyệt đối/không `..`/`.`; mở `O_NOFOLLOW` trước, không `canonicalize()` trước khi mở); mở/sao chép, load/xuất chỉ qua session, publish có điều kiện và `SourceChanged` theo [ARCHITECTURE.vi.md](ARCHITECTURE.vi.md) §3.1, §3.3; khoá file tắt (`UseLocking=false`); macro/script tắt, không tự tải link, hyperlink chỉ `http`/`https` sau xác nhận; trần kích thước; recovery draft theo §2/§3 và [ARCHITECTURE.vi.md](ARCHITECTURE.vi.md) §4 |
| IPC và cầu nối LOK (`crates/protocol`, `pho-docs-core`) | khung hỏng/quá trần, tràn số, tile quá lớn, version lệch, lõi crash/treo, lệnh `.uno:*` ngoài allowlist, args bất thường, deadlock ống | handshake phiên bản, trần kích thước/số tile/số lệnh + hàng đợi có giới hạn, allowlist `.uno:*` + schema args trong cầu nối, timeout, process group + kill cây, restart lõi + recovery, đường dẫn chỉ file người dùng chọn/session/state |
| Tiến trình ngoài (`crates/core`, `pho-docs-core`) | chạy lệnh ngoài ý muốn, không kill được cây, thừa hưởng profile/env người dùng, gọi mạng, binary hệ thống bị tráo, cạn bộ nhớ/đĩa | nhóm tiến trình riêng, argv tách rời (không shell), profile theo instance `<state>/pho-docs/lo-profile/<id>/` truyền tường minh qua `-env:UserInstallation=file://...` (không tự suy từ HOME/XDG/APPDATA), allowlist env khi spawn + pin `TMPDIR`/`TEMP`/`TMP`/`HOME`/`XDG_*` vào session, sandbox Linux P5b fail-closed trước `lok_init_2` (Landlock allowlist filesystem + seccomp BPF chặn mạng + `PR_SET_NO_NEW_PRIVS`), trần ghi mỗi file (`RLIMIT_FSIZE` 1 GiB qua `PHO_DOCS_MAX_FILE_BYTES` (biên trên trần tài liệu 512 MiB), mặc định `SIGXFSZ`), supervisor theo dõi RSS (2 GiB ban đầu qua `/proc/<pid>/status` `VmRSS`, 50 ms; không dùng cgroup `memory.max` vì không giả định delegation không đặc quyền), theo dõi hạn mức session/profile (2 GiB file thường trên cả hai thư mục; lỗi quét fail closed; kill process group lõi và dọn file không phải source giữ bản source khi vượt), giới hạn 0 fail closed; sandbox macOS seatbelt `deny network`/Windows Job Object + AppContainer/Restricted Token vẫn dự kiến/blocked (không giả), kiểm tra đường dẫn/toàn vẹn binary khi nhận bản LibreOffice hệ thống, kill cả nhóm khi cancel/timeout |
| Lưu trữ người dùng (`recent.json`, `settings.json`, `window.json`, recovery) | symlink/FIFO/ghi đè, quyền file lộ, phình kích thước, vòng lặp crash do draft/store vị trí | 0600/0700, ghi atomic, trần kích thước (`window.json` ≤ 64 KiB; recovery mỗi draft ≤ 64 MiB, tổng ≤ 256 MiB), hardened `pho_window::restore::Store` cho `window.json` (điều kiện tiên quyết rev craft-libs R3; key mờ, chỉ hình học; Unix đọc `O_RDONLY\|O_NOFOLLOW\|O_NONBLOCK\|O_CLOEXEC`, `fstat` `S_ISREG`, `st_uid == geteuid()`, mode 0600 rộng hơn/sai chủ sở hữu → từ chối và bỏ qua, đọc có giới hạn ≤ 64 KiB trên handle; Windows `FILE_FLAG_OPEN_REPARSE_POINT`, từ chối reparse/file không thường, DACL chỉ user hiện tại+SYSTEM, đọc có giới hạn ≤ 64 KiB; ghi serialize ≤ 64 KiB (vượt trần → từ chối + cảnh báo), temp cùng thư mục tên duy nhất `O_WRONLY\|O_CREAT\|O_EXCL\|O_NOFOLLOW\|O_CLOEXEC` 0600 + fsync file + rename + fsync thư mục, xoá khi lỗi, dọn temp cũ lúc khởi động, Windows DACL temp user+SYSTEM được xác minh trước publish và kết quả sau replace (lỗi → xoá/báo file); tạm thời `Store::in_memory()` không ghi gì; không `Store::at`), tắt autosave chỉ ngừng tạo draft mới, draft chỉ xoá sau khi lưu thành công hoặc người dùng xác nhận bỏ, không tự đuổi (chạm trần → từ chối draft mới + cảnh báo), cầu dao 2 lần crash liên tiếp thì dừng tự mở lại và hỏi người dùng, không đọc symlink/FIFO |
| Mạng/AI | gửi nội dung tài liệu ra ngoài, lộ key | không mạng ngầm; request phải xem trước + xác nhận; hyperlink chỉ `http`/`https` sau xác nhận; AI ngoài v1; khi thêm thì key chỉ từ env, không lưu/log |
| Kênh chuyển file single-instance (`apps/pho-docs`) | tiến trình khác user/spoof gửi đường dẫn, khung hỏng/quá trần, đường dẫn traversal/symlink/FIFO | kênh chỉ per-user (macOS open-file event; Unix domain socket trong thư mục 0700 của user dưới `<state>/pho-docs/` hoặc `$XDG_RUNTIME_DIR`, `chmod 0600` sau bind, từ chối đường dẫn/socket dựng sẵn không thuộc user, kiểm peer credentials (`SO_PEERCRED`/`getpeereid`); Windows named pipe DACL per-user + `PIPE_REJECT_REMOTE_CLIENTS`), khung độ dài + trần kích thước, đường dẫn nhận phải tuyệt đối, không `..`/`.`, extension tài liệu cho phép (ODT/DOCX/RTF/TXT), không trong `<state>/pho-docs/` (kiểm lexical chuẩn hóa phân cách/hoa-thường theo OS, từ chối dạng Windows không chuẩn `\\?\`/`\\.\`/UNC/drive-relative), rồi mở trực tiếp `O_NOFOLLOW \| O_NONBLOCK \| O_CLOEXEC` + `S_ISREG` + trần (Windows: từ chối reparse point), không `canonicalize()` trước khi mở; sau khi mở xác minh từ handle/thư mục cha đã kiểm rằng file không nằm dưới `<state>/pho-docs/` |
| UI/a11y | focus kẹt, chuỗi chưa dịch, crash lõi làm mất draft | AccessKit test, ui-check + i18n check, lõi tách tiến trình, recovery |
| Supply chain | license cấm (GPL/LGPL/AGPL) trong mã dự án, phiên bản LibreOffice trôi, CVE | A2/A3/A5: ghim và đóng gói; audit license LibreOffice + third-party ở P0 (loại thành phần GPL, LGPL link động + notice + nguồn, MPL/CPL/CC-BY-SA/BSD/ICU/Apache/OpenLDAP notices per P0-SPIKE §7); dependency check trong CI khi scaffold; đổi pin là PR R3 riêng |

## 3. Bất biến (invariant)

1. Không `unsafe` trong Rust (`unsafe_code = "forbid"`); mọi FFI chỉ nằm trong cầu nối C++
   `pho-docs-core`.
2. Không lưu/log bí mật.
3. Không tự xoá dữ liệu người dùng: mọi ghi file atomic; lõi chỉ đọc bản sao trong session và
   chỉ xuất vào thư mục session, Rust ghi file đích; file đĩa đổi từ bên ngoài thì từ chối ghi
   đè; đóng/ghi đè phải xác nhận; recovery draft có cầu dao chống vòng lặp crash (2 lần liên
   tiếp → hỏi người dùng), trần tổng; tắt autosave chỉ ngừng tạo draft mới; draft chỉ xoá sau
   khi lưu thành công hoặc người dùng xác nhận bỏ, không bao giờ tự đuổi; tài liệu vượt trần thì
   không tạo draft mới và cảnh báo. Quy trình mở/sao chép, publish có điều kiện và `SourceChanged`
   ở [ARCHITECTURE.vi.md](ARCHITECTURE.vi.md) §3.1, §3.3.
4. Mọi đường dẫn đọc/ghi đến từ file người dùng chọn hoặc thư mục state (session/recovery/vị trí
   cửa sổ);
   kiểm containment lexical (tuyệt đối/không `..`/`.`); mở `O_NOFOLLOW` trước rồi mới xác minh,
   không `canonicalize()` trước khi mở; không coi symlink/FIFO/reparse point là file hợp lệ.
   Lõi không mở trực tiếp file người dùng và không tạo `.~lock.*` trong thư mục người dùng.
5. Macro và Java/Python scripting không bao giờ chạy; external link, `file://`, DDE/OLE, remote
   link update không tự tải; hyperlink chỉ mở `http`/`https` sau xác nhận người dùng.
6. Mạng chỉ khi người dùng yêu cầu và đã xem request; IPC chỉ qua stdio, không mở cổng mạng;
   kênh chuyển file single-instance chỉ per-user (macOS open-file event; Unix domain socket trong
   thư mục 0700 của user dưới `<state>/pho-docs/` hoặc `$XDG_RUNTIME_DIR`, `chmod 0600` sau bind,
   kiểm chủ sở hữu đường dẫn/socket, kiểm peer credentials; Windows named pipe DACL per-user +
   `PIPE_REJECT_REMOTE_CLIENTS`), có khung độ dài +
   trần kích thước; đường dẫn nhận phải tuyệt đối, không `..`/`.`, extension tài liệu cho phép
   (ODT/DOCX/RTF/TXT), không trong `<state>/pho-docs/` (kiểm lexical chuẩn hóa phân cách/hoa-thường
   theo OS, từ chối dạng Windows không chuẩn `\\?\`/`\\.\`/UNC/drive-relative), rồi mở trực tiếp
   `O_NOFOLLOW | O_NONBLOCK | O_CLOEXEC` + `S_ISREG` + trần (Windows: từ chối reparse point),
   không `canonicalize()` trước khi mở; sau khi mở xác minh từ handle/thư mục cha đã kiểm rằng
   file không nằm dưới `<state>/pho-docs/`.
7. Mọi tiến trình con chạy trong process group riêng, spawn với **allowlist** env ở
   [ARCHITECTURE.vi.md](ARCHITECTURE.vi.md) §5 (chỉ các biến được nêu được truyền, mọi biến khác
   bị bỏ; `HOME`/`TMPDIR`/`TEMP`/`TMP`/`XDG_*` trỏ vào thư mục session); cancel/timeout phải giết
   cả nhóm; Linux P5b cài Landlock allowlist filesystem fail-closed (session + profile ghi được;
   install root LO/fontconfig/runtime đọc được; ngoài bị từ chối) cùng seccomp BPF chặn mạng
   (họ socket/connect/bind/listen/send/recv/io_uring → `EPERM`) và `PR_SET_NO_NEW_PRIVS` trước
   `lok_init_2`; allowlist env thêm `PHO_DOCS_MAX_FILE_BYTES` và `PHO_DOCS_SANDBOX=required` trên
   Linux (nền tảng khác yêu cầu sandbox thì fail closed; macOS seatbelt/Windows Job Object +
   AppContainer/Restricted Token vẫn dự kiến/blocked; không sandbox giả).
8. Mọi đầu vào có giới hạn. Đang có hiệu lực: recovery ≤ 64 MiB mỗi draft và ≤ 256 MiB tổng
   (không bao giờ tự đuổi draft cũ; vượt trần thì từ chối draft mới + cảnh báo), recent ≤ 2 MiB,
   settings ≤ 1 MiB, hạn mức session/profile ≤ 2 GiB mặc định, bộ nhớ lõi ≤ 2 GiB khởi
   điểm trên RSS thực (supervisor theo dõi RSS Linux P5b, poll 50 ms, chỉ kill process group lõi
   không kill UI; Windows Job Object vẫn dự kiến; `RLIMIT_AS` chỉ là fallback rộng), trần ghi mỗi
   file (`RLIMIT_FSIZE` 1 GiB, mặc định `SIGXFSZ`), và theo dõi hạn mức session/profile lúc chạy
   (2 GiB trên session+profile; lỗi quét fail closed; vượt thì kill process group lõi và dọn file
   không phải source giữ bản source); giới hạn 0 fail closed. P2 slice 1–2 đã thực thi cap
   frame/queue IPC, cap tile/arg, file chỉ trong session dir và profile bridge đã cứng hóa; cgroup
   `memory.max` và cap macOS/Windows vẫn dự kiến/blocked P5c. Dự kiến với store vị trí đã vá (P1):
   `window.json` ≤ 64 KiB.
9. License: mã PHO Docs (Rust, C++, docs) là `MIT OR Apache-2.0` và không link GPL/LGPL/AGPL;
   kiểm kê license LibreOffice + thành phần đi kèm ở P0 — loại thành phần GPL khỏi runtime đóng
   gói, quản lý LGPL (link động + notice + nguồn), notice/source notice MPL/CPL/CC-BY-SA/BSD/ICU/Apache/OpenLDAP theo P0-SPIKE §7 cho binary đã phân
   phối, công bố file MPL bị sửa.
10. Không dùng tài sản/nhãn hiệu Microsoft; icon gốc qua `craft-ui`.
11. Thay đổi hành vi UI phải qua ratchet của `scripts/ui-check.sh` và có chuỗi i18n.

## 4. Abuse case theo bề mặt (phải có test âm tính khi động vào)

- **Tài liệu/IO:** tên có `..`/đường dẫn tuyệt đối; file là symlink/FIFO; file bị thay bằng symlink
  giữa lúc metadata và đọc; file lớn lên giữa lúc kiểm tra và đọc; FIFO không được làm treo
  (`O_NONBLOCK` + `S_ISREG`); file đĩa đổi giữa lúc mở và lưu, bị thay bằng atomic rename, hoặc
  **bị đổi sau bước kiểm tra trước lưu trong lúc đang ghi file tạm** (lưu phải kiểm lại ngay tại
  điểm rename và thay thế có điều kiện — không bao giờ rename vô điều kiện; xem
  [ARCHITECTURE.vi.md](ARCHITECTURE.vi.md) §3.3); tên file tạm bị dựng sẵn/symlink trong thư mục
  đích (tạo độc quyền 0600 phải từ chối); LibreOffice cố tạo `.~lock.*` trong thư mục người dùng
  (phải không xảy ra — chỉ load bản sao session, `UseLocking=false`); tài liệu có macro hoặc
  script Java/Python (không được chạy); `file://`/DDE/OLE/external link/remote link update
  (không tự tải); click hyperlink `file://`/`smb://`/scheme lạ (bị chặn; `http`/`https` phải hỏi);
  tài liệu quá trần kích thước; trùng tên khác hoa/thường; zip/XML bomb làm đầy `TMPDIR`/RAM/đĩa
  vượt trần bộ nhớ hoặc hạn mức session/profile (theo dõi lúc chạy kill lõi + dọn; hạn mức
  session/profile mặc định 2 GiB, trần recovery + dọn).
- **IPC/cầu nối:** khung thiếu/độ dài sai/quá trần; version lệch; lệnh `.uno:*` không có trong
  allowlist hoặc args sai schema; tile quá lớn/số tile quá trần; lõi crash giữa lúc load/save; lõi
  treo không trả lời (timeout + kill); lõi flood callback làm deadlock ống (hàng đợi có giới hạn,
  reader thread); lõi gửi đường dẫn ngoài file người dùng chọn/thư mục session.
- **Process/cancel:** cancel/timeout khi lõi đang chạy; thiếu kill; lõi sinh tiến trình con (không
  được để sót tiến trình mồ côi); profile không ghi được; env ngoài allowlist bị thừa hưởng (vd
  `LD_PRELOAD`, `LD_AUDIT`, `GCONV_PATH`, `LOCPATH`, `UNO_PATH`, `URE_BOOTSTRAP`, `HTTP_PROXY`,
  `JAVA_HOME`, `PYTHONPATH`, `USERPROFILE`, `APPDATA`) — phải bị bỏ, không chỉ lọc; `TMPDIR`/
  `TEMP`/`TMP`/`HOME`/`XDG_*` không trỏ vào session; lõi thử load profile từ
  HOME/XDG/APPDATA thay vì đường dẫn `-env:UserInstallation` tường minh (test phải xác nhận
  đúng profile được dùng); lõi vượt trần bộ nhớ Linux (RSS > cap), file (`RLIMIT_FSIZE`/`SIGXFSZ`)
  hoặc hạn mức session (monitor kill cả group; không orphan con); lõi thử gọi mạng (seccomp Linux
  từ chối họ socket/connect/bind/io_uring bằng `EPERM`) hoặc đọc/ghi ngoài allowlist Landlock
  (`EACCES`); setup sandbox/thiếu đường dẫn bắt buộc/chế độ không hỗ trợ fail closed; macOS
  seatbelt và Windows Job Object + AppContainer/Restricted Token vẫn dự kiến/blocked; bản
  LibreOffice hệ thống sai đường dẫn/không khớp checksum (từ chối).
- **Single-instance handoff:** tiến trình khác user/spoof gửi đường dẫn (DACL/socket `0600`
  sai); khung thiếu/quá trần; đường dẫn tương đối, có `..`/`.`, extension lạ, hoặc trong
  `<state>/pho-docs/`; dạng Windows không chuẩn (`\\?\`, `\\.\`, UNC, drive-relative); symlink thư mục
  cha trỏ vào `<state>/pho-docs/` (kiểm sau khi mở phải từ chối); symlink/FIFO/reparse point;
  kích thước vượt trần; FIFO không làm treo (`O_NONBLOCK` + `S_ISREG`); không `canonicalize()`
  trước khi mở; đường dẫn socket dựng sẵn/bị user khác thay, mode socket/thư mục sai, peer
  credentials không xác minh được (phải từ chối/không chuyển file).
- **Store:** `recent.json`/`settings.json`/`window.json`/recovery là symlink/FIFO/hỏng/quá lớn
  (`window.json` quá 64 KiB khi đọc, hoặc serialize vượt trần → từ chối ghi + cảnh báo và giữ
  file cũ; mode có sẵn rộng hơn 0600 hoặc sai chủ sở hữu → từ chối khi đọc và được thay chính
  entry bằng temp 0600 ở lần lưu sau, ghi thất bại khi lưu vị trí); symlink/FIFO/reparse point bị
  tráo trước khi mở `window.json` (đọc trên cùng handle, không mở lại theo đường dẫn), DACL
  Windows rộng hơn user hiện tại+SYSTEM bị từ chối, DACL temp được xác minh trước publish và kết
  quả sau replace (lỗi → xoá/báo file), hoặc đổi link lúc lưu (rename thay entry, không bao giờ
  thay đích của link); ghi thất bại giữa lúc rename (xoá temp, fsync thư mục cha); temp mồ côi
  sót lại được dọn lúc khởi động; key mờ (không có đường dẫn/tên tài liệu trong `window.json`); recovery gây crash lặp (sau 2 lần crash liên tiếp thì dừng tự mở lại, hỏi người
  dùng); chạm trần tổng recovery (từ chối draft mới + cảnh báo, không tự đuổi draft cũ); tắt
  autosave không được xoá draft hiện có; draft chỉ xoá sau khi lưu thành công hoặc người dùng xác
  nhận bỏ; vượt hạn mức temp session (dọn/từ chối).
- **Clipboard:** dán HTML/RTF có tracking pixel/ảnh lớn/quá trần (lọc/giới hạn trước khi đưa vào
  tài liệu).
- **UI:** chuỗi thiếu i18n; control thiếu AccessKit name; focus kẹt trong hộp thoại; đóng cửa sổ
  chưa lưu không hỏi; màu raw ngoài `theme.rs`; đường dẫn có `..`/tương đối/trong state bị engine
  từ chối; đóng dirty phải Lưu/Không lưu/Huỷ (Không lưu là rõ ràng); SourceChanged phải từ chối
  ghi đè và giữ draft; crash lõi liên tiếp mở breaker sau 2 lần và hiện cảnh báo; chỉ dán text
  thuần (không có `.uno:Paste`, không có đường HTML/RTF hay clipboard OS), tile mode/kích thước/
  độ dài được kiểm, lưới tile có trần. Test âm tính/state: test `document`/`shell` của
  `crates/ui-egui` (mở/list/menu cửa sổ, chuyển tile mode 0/1/7, kích thước hỏng, title dirty,
  cảnh báo SourceChanged + giữ draft, cảnh báo breaker và cảnh báo recovery khi mở lại) cùng các
  test âm tính protocol/engine/C++ hiện có.

## 5. Việc cần cải thiện đã biết

Đã có scaffold UI P1, P2 slice 1–3c, P3 slices a/b/c và P4 slice a (registry/UI disabled trung thực, seed tài liệu trống mới, pane Điều hướng/Kiểu giới hạn, Ngắt trang, xem trước PDF). P3c Tìm/Thay thế dùng `.uno:ExecuteSearch` schema chặt SearchString/Backward/ReplaceString/Command (≤512 byte, không quote/backslash/control; chỉ command 2/3). Handoff chỉ Linux (`#[cfg(target_os = "linux")]`; nền tảng khác biên dịch không có module) tại `<state>/pho-docs/handoff.sock`: state dir 0700, socket mode 0600, kiểm owner+mode, uid fail-closed qua `/proc/self`, file lock tham vấn std `handoff.lock` tuần tự hóa bind/dọn stale, poll nonblocking tăng dần (tối đa 8 kết nối pending, cap độ dài header trước cấp phát, frame cap 16 KiB, deadline 300ms), từ chối frame hỏng/protocol sai/symlink/socket sai owner/mode/path tương đối/./không UTF-8/symlink tổ tiên/không regular/thiếu/đuôi lạ/trong state; chỉ dọn socket cũ sau kiểm owner/mode/socket; query và replacement find validate riêng và đọc selection trực tiếp (chỉ Copy/Cut giữ cap 256 KiB); SO_PEERCRED cần libc/unsafe nên để sau, handoff ngoài Linux để sau. P3b modifier Key là mask 3 bit 0..=7, key_code gốc 0..=0x0FFF; sai trả bad_key_event; AccessKit Text mode chỉ đọc text qua SelectAll+State có cap 256 KiB vào view dòng chỉ đọc, không thêm đường file/mạng. P3 slice a giữ allowlist `.uno:*` chặt: lệnh không args từ chối mọi args; boolean chỉ đúng true/false; CharFontName.FamilyName chỉ [A-Za-z0-9 ._-]{1,128}; màu thập phân 0..=16777215 (CharBackColor thêm -1 để xoá); StyleApply whitelist chính xác cặp ParagraphStyles/NumberingStyles; các lệnh crash hoặc bị bỏ qua trong smoke LOK ghim (RightPara, SpacePara2, RemoveBullets, SpacePara115, DefaultNumbering, FontHeight tuyệt đối) bị loại. UI parse state callback cho toggle hai chiều và đếm từ/trang; payload lạ bị bỏ. Test âm bao sai kiểu, ký tự font xấu, màu vượt range, args trên lệnh không args và lệnh cấm; smoke bridge so baseline với ODT/PDF: Bold/Italic/Underline/Strikeout, font STIXGeneral, màu đỏ/vàng, xoá highlight bằng -1, căn giữa, giãn 150%, Grow, style Title/Standard, list bullet/số (Numbering 123). P3b thêm cờ modifier Key, AccessKit Text mode fallback (chỉ đọc, SelectAll bounded ≤256 KiB, cố khôi phục caret qua callback con trỏ, luôn thu gọn selection), menu Cửa sổ và nhiều đường dẫn CLI; handoff ở P3c, placement restore vẫn in-memory (R3 upstream), Text mode chỉ đọc và bỏ list vẫn để sau. P4a chỉ thêm lệnh allowlist không-args `.uno:InsertPagebreak` (từ chối args; smoke kiểm XML ngắt trang), seed RTF untitled private dưới `<state>/pho-docs-new/` (state root resolve tuyệt đối/không `./..`, giữ nguyên mode state root hiện có, dir 0700, create-new 0600, từ chối state symlink; mở/Save As/export người dùng và handoff từ chối cả `<state>/pho-docs` lẫn `<state>/pho-docs-new` nên seed không bị ghi đè/xoá; Save bị từ chối tới Save As; dọn seed và seed dở/lỗi), Navigation Pane đọc chữ giới hạn (SelectAll + State ≤256 KiB, luôn thu gọn/khôi phục caret; chỉ refresh, không nhảy tiêu đề), Styles Pane trong allowlist, và PDF preview thật tại đường dẫn no-clobber do engine tạo trong `<state>/pho-docs/` riêng, chỉ dọn có điều kiện nếu tệp đã xác minh còn nguyên; ở P4a bảng/ảnh/link/layout/references/review/ruler/contextual là placeholder disabled, không gọi in OS. P4b1 thêm InsertTable strict (Columns/Rows 1..20), InsertGraphic (file canonical session `image-N.ext` regular/không symlink/≤10 MiB đã validate; validate đường dẫn đích trước khi import và xoá ảnh đã copy nếu chèn lỗi), AttributePageSize (PaperFormat 4/5/8/9), Orientation (`isLandscape` strict boolean giữ cỡ giấy, re-apply cùng size đã track), lệnh không-args RightPara/indent/paragraph-space/line-space/sub-super/ResetAttributes/ControlCodes; State reply selection chuyển tiếp event callback/geometry tới UI thay vì bỏ; engine `Session::import_image` validate nguồn qua user path + mở no-follow/nonblocking và copy ảnh giới hạn vào session (dọn dở). Buffer callback C++ được bảo vệ bằng mutex. Link/Hyperlink và lề trang không nằm trong allowlist (LOK ghim chỉ dialog tương tác; đã thử InsertHyperlink/HyperlinkDialog/SetHyperlink/PageDialog/PageMargin không tác dụng phi tương tác), FontHeight/first-line/right-indent/spacing riêng vẫn disabled blocker; không chèn giả hay handle lề giả. Gói nghiên cứu Word nội bộ chỉ dùng hành vi; không screenshot/tài sản nào vào repo/sản phẩm. Profile config của bridge tắt macro, Python runtime,
active content (OLE/DDE), OLE automation và file locking; lệnh `.uno:*` phải qua allowlist và
arg schema; file bị giới hạn trong session dir và cap tile/arg/frame được thực thi. `crates/engine`
thực thi open-first copy không follow symlink, baseline identity+hash, từ chối `SourceChanged`,
publish qua temp file, recovery draft có cap/crash-loop breaker, khôi phục draft (kiểm magic ODT,
giới hạn, đọc no-follow), cập nhật source session sau khi lưu, tự restart core và kiểm UTF-8 khi
xuất TXT. UI slice 3c thêm Copy/Cut/Paste text qua clipboard OS (vùng chọn chạm trần 256 KiB bị
từ chối thay vì copy có thể bị cắt; paste text thuần trần 1 MiB/từ chối NUL, không đọc/nhận
HTML/RTF; `.uno:Paste` bị cấm), dialog Recovery Restore/Discard/Keep, tự restart core sau crash với
breaker dừng auto-reopen sau 2 lần liên tiếp, và lưu/xuất TXT UTF-8 (BOM) qua filter LOK
`txt`/`UTF8` kiểm lại UTF-8 trong Rust. Còn lại: clipboard HTML/RTF giàu định dạng không được
đọc/nhận (đường đã lọc cần backend clipboard R3 và test âm tính); copy từ chối ≥ 256 KiB và paste
> 1 MiB; gọi engine đồng bộ, tối đa 12 tile, trang 1/1/từ là placeholder; OS exchange/backup file
bị thay (hiện overwrite verify+rename fallback); ribbon/navigation pane đầy đủ P3/P4; sandbox đầy
đủ và smoke 3 OS còn ở P5; blocker P0 vẫn để sau.

Threat check R2 slice 3c (2026-12-20): (1) đầu vào không tin cậy là đường dẫn/nội dung tài liệu,
reply tile/callback/selection từ bridge và text thuần clipboard OS; (2) text clipboard chỉ đi qua
các đoạn `ExtTextInput` tới LOK (không qua `.uno:Paste`), không đọc định dạng HTML/RTF, draft ODT
recovery đọc no-follow có cap và kiểm magic, đầu ra TXT được kiểm UTF-8, ghi source session chỉ
trong session dir riêng; (3) mất dữ liệu được ngăn bởi từ chối vùng chọn có thể bị cắt, cap
1 MiB/NUL khi paste, giữ draft tới khi lưu/bỏ rõ ràng, khôi phục draft theo thao tác rõ ràng, và
tự restart core đã crash từ draft hoặc bản lưu gần nhất trong khi breaker dừng sau 2 lần; (4) test
trong `crates/ui-egui` (chọn/copy/cut, từ chối paste quá lớn/NUL, crash core giả thật → restart +
breaker + restore/discard draft) và `crates/engine` (từ chối TXT không UTF-8, restore draft/giữ tới


Threat check R2 P4a (2026-12-21): (1) đầu vào không tin cậy là trạng thái lệnh/phím tắt UI,
`state_root` cho seed trống, đường dẫn đích preview, args lệnh bridge và reply chữ LOK; gói
nghiên cứu Word nội bộ là tài liệu tham chiếu ngoài không tin cậy, không phải input runtime; (2)
seed trống chỉ do helper engine ghi dưới `<state>/pho-docs-new/` với state root tuyệt đối không
`./..`, dir 0700/create-new 0600, từ chối state symlink; Save từ chối seed và Save As dùng kiểm
đường dẫn engine thường; `.uno:InsertPagebreak` strict không-args và từ chối mọi args; Navigation
Pane dùng lại SelectAll+State giới hạn ≤256 KiB có thu gọn/khôi phục caret, không thêm đường
file/mạng; PDF preview qua kiểm export engine hiện có trong vùng state người dùng và chỉ xoá
preview do app sở hữu; lệnh dự kiến (bảng/ảnh/link/layout/references/review/ruler/contextual)
disabled và không nằm trong allowlist; screenshot/tài sản/chuỗi của gói nghiên cứu không được
copy vào repo/sản phẩm; không thêm dependency, unsafe, mạng hay shell; (3) mất dữ liệu được ngăn
bằng giữ seed untitled tới Save As rõ ràng, đóng-lưu chuyển Save As không đóng, giữ từ chối
SourceChanged và ranh giới dọn, chỉ xoá seed/preview do app sở hữu; (4) test bao availability/lý
do/phím tắt/hook contextual của registry, quyền seed/permission đường dẫn tuyệt đối/từ chối
symlink/AlreadyExists của engine, UI từ chối Save seed/Save As dọn seed, giới hạn dòng/cắt/
truncated/khôi phục caret dàn ý Điều hướng, allowlist Styles Pane, dọn PDF preview, Ngắt trang
dirty, và smoke bridge LOK cache cho seed RTF trống sửa/lưu ODT/PDF/mở lại, chênh XML ngắt trang
và ca âm args sai/lệnh bị cấm; Save As vào seed của mình/cửa sổ khác bị từ chối, quét seed qua file
có sẵn, resolve state root tương đối, giữ mode state root và dọn seed khi mở lỗi; cache trạng thái
draft trong availability; nhãn contextual tiếng Việt. Threat check R2 P4b1 (2026-12-21): (1) đầu vào không tin cậy là chuỗi hàng/cột UI, đường dẫn ảnh
local, lựa chọn layout, args lệnh bridge, callback LOK và byte ảnh import; (2) schema
table/layout canonical/giới hạn chữ số; nguồn ảnh validate qua `validate_user_path` + mở
no-follow/nonblocking (regular, không rỗng, ≤10 MiB, png/jpg/jpeg/gif/bmp, từ chối symlink/FIFO/
directory/thư mục state), copy thành tên session sinh tự động và C++ kiểm lại (parent canonical
== session dir riêng, đúng `image-<digits>.<ext>`, kích thước/đuôi, path không quote/backslash/
control/C1) trước postUnoCommand; vector callback LOK có mutex; Ruler dùng geometry thật từ
DOCUMENT_SIZE_CHANGED và bỏ qua metrics lề 0/thiếu; Link/Lề vẫn không allowlist; không mạng/shell/
unsafe/dependency mới; (3) an toàn dữ liệu: import lỗi xoá file session dở, cap/biên tránh bảng/
trang sai, orientation/size/Home đánh dấu dirty và SourceChanged vẫn bảo vệ lưu, lệnh chưa hỗ trợ
disabled kèm lý do; (4) test: smoke C++ negative schema/args noarg/lệnh cấm/đường dẫn ảnh trốn/
symlink/quá cỡ/rỗng và positive bảng/ảnh ODT+PDF, A4/Letter/landscape/portrait ODT+PDF MediaBox,
marker Home, Double line-height, ResetAttributes, callback ControlCodes; engine import_image
positive + symlink/FIFO/directory/quá cỡ/sai đuôi/rỗng/relative/trong-state negative; UI document/
workspace cho dialog/chèn/layout/home/ruler callback; gate xanh. Threat check R2 P4b2 local (2026-12-21): (1) đầu vào không tin cậy là text preference/danh sách UI local, đường dẫn recent/pinned và mẫu, query command search cùng nhãn registry/nhãn dịch, file state lưu bền và entry thư mục mẫu bundled; gói nghiên cứu vẫn là ngữ cảnh hành vi ngoài, không phải input runtime; (2) `crates/ui-egui/src/state.rs` chỉ lưu dưới `<state>/pho-docs/ui/` với dir 0700 (từ chối không phải dir/symlink), file 0600 tạo create_new temp+`fsync`+rename atomic, cap nội dung 16 KiB, đọc từ chối symlink/non-regular/quá cỡ, recent/pinned tối đa 20 và QAT tối đa 12, chỉ đường dẫn tuyệt đối UTF-8 không `./..`, loại đường dẫn state khỏi recent; trên Unix áp quyền 0700/0600, nền tảng khác dựa ACL thư mục trạng thái người dùng (cứng hoá ACL Windows để sau; không claim 0600 ở đó); bản ghi path giữ khoảng trắng, từ chối ký tự điều khiển/xuống dòng/NUL, payload lưu nằm trong ngân sách 16 KiB bằng cách bỏ dần entry cuối không vừa; mở đọc kiểm lại device/inode sau mở so với kiểm regular-file trước đó và không chmod thư mục khi đọc; QAT chỉ nhận lệnh hành động được và marker `qat=` rỗng tách QAT rỗng khỏi file cũ; Options dialog stage trong `options_draft`, chỉ lưu/áp khi OK (Cancel/Escape huỷ; có test cancel/commit), trang Options Backstage dùng wording immediate; trang local enabled gồm General/Display/Proofing/Save/Language/Customize Ribbon/Quick Access Toolbar/Trust Center, còn Accessibility/Advanced/Add-ins disabled kèm lý do; lỗi lưu rollback kèm status; gallery/preview mẫu local chỉ đọc file thường (không symlink, ≤10 MiB) đuôi odt/docx/rtf/txt trong `sample/p0` bundled và không copy; command search chỉ đọc nhãn/phím tắt/lý do tĩnh registry; không thêm mạng/shell/unsafe/dependency/picker remote/snapshot giả; (3) an toàn dữ liệu: parse lỗi/quá cỡ/symlink state fallback mặc định không theo target hay ghi đè target symlink, lỗi lưu recent được giữ lại sau khi mở thành công, lưu preference atomic có biên và rollback khi lỗi, ngôn ngữ/ruler/QAT chỉ áp dụng cửa sổ đang mở không đụng tài liệu, Properties/Version History vẫn disabled và không tạo file; (4) test phủ roundtrip state, quyền 0600/0700, giá trị sai/trùng/vượt biên, giữ target symlink khi oversize/symlink, lọc/biên recent/pinned/khoảng trắng/control/ngân sách payload, Options trung thực enabled/disabled, sentinel QAT rỗng/QAT hành động được/rollback, UI lưu state/QAT/recent/pinned/search/collapse/zoom/ngôn ngữ/ruler, render Options headless, gallery mẫu local, không tạo snapshot, smoke LOK cache vẫn xanh (`BRIDGE LOK SMOKE PASS`); toàn bộ `security-check.sh` xanh (fmt/clippy/tests/MSRV/cargo-deny/smoke C++); shutdown bridge huỷ doc/office rõ ràng, gửi bye đã flush rồi gọi `std::_Exit` (tránh teardown atexit của bên thứ ba treo dưới ASan). Threat check R2 P4c1 local (2026-12-21): (1) đầu vào không tin cậy là đường dẫn/nội dung tài liệu local cho copy snapshot, file/tên snapshot sẵn có, thư mục state, giá trị Preferences/Options local (autosave, tab ribbon ẩn) và lệnh thăm dò; gói nghiên cứu vẫn chỉ là ngữ cảnh hành vi ngoài; (2) `crates/ui-egui/src/versions.rs` validate đường dẫn tài liệu tuyệt đối (byte OS, không `./..`/control, đuôi ODT/DOCX/RTF/TXT không phân biệt hoa thường), key tài liệu bằng FNV-1a ổn định trên byte đường dẫn OS (hỗ trợ tên không UTF-8), chỉ tạo file snapshot app-owned dưới `<state>/pho-docs/versions/doc-<hash>/` (Unix dir 0700/file 0600, create_new/O_EXCL, 64 MiB/file, regular no-symlink + kiểm dev/inode sau mở, tên bất biến), từ chối lựa chọn snapshot symlink/traversal/control, không theo symlink state/versions, và restore-as-copy dùng thư mục cha canonical của tài liệu gốc (kiểm lại thư mục state/bảo vệ canonical; resolve parent tương đối hoặc symlink) với tên unique sinh tự động cắt theo biên UTF-8 <=255 byte qua create_new (không ghi đè file người dùng kể cả sau SourceChanged; không ghi vào `<state>/pho-docs` hay `<state>/pho-docs-new`). Cho nguồn 0 byte; nguồn >64 MiB bỏ qua kèm status không phải lỗi; snapshot rõ bị disable khi tài liệu dirty để chỉ chụp tệp đã lưu; prune sắp theo mtime và loại snapshot vừa tạo (lỗi dọn dẹp thành cảnh báo status và snapshot vẫn giữ). Prune chỉ xoá file cũ nhất khớp mẫu tên snapshot app-owned trong thư mục versions (10/tài liệu, tổng 50); file lạ không bị đụng. Options lưu autosave/ẩn tab khác Home qua cùng file state riêng 0600 atomic lưu trước commit rollback; Customize Ribbon không thể ẩn Home. Không thêm dependency/mạng/shell/unsafe hay tính năng remote giả; allowlist bridge C++ không đổi (harness thăm dò là tool local tạm, không ship); (3) an toàn dữ liệu: snapshot chỉ tạo khi người dùng Lưu/Lưu thành hoặc yêu cầu rõ ở Info, không khi autosave/discard; khôi phục không sửa file gốc và mở bản sao cạnh gốc; preference autosave lan tới session engine và chặn mọi recovery draft mới kể cả nhánh SourceChanged; lệnh references/review/styles/cover/blank/format-painter disabled kèm lý do blocker thăm dò trung thực; (4) test phủ permission/cap/ph prune mỗi tài liệu/tổng/giữ file lạ/symlink/traversal/restore-copy sau SourceChanged/bản sao unique versions, roundtrip autosave/ẩn tab state, UI Save snapshot/chặn dirty/autosave tắt-bật và SourceChanged tắt/Read-Focus loại trừ và quy tắc copy/select-all ở Read/ẩn tab/Options trung thực/nhãn view tiếng Việt, command search/lý do registry và smoke LOK cache vẫn xanh; toàn bộ `security-check.sh` xanh. Threat check R2 P4c2 local (2026-12-21): (1) đầu vào không tin cậy là payload callback LOK (TEXT_SELECTION/caret), trạng thái vùng chọn/định dạng tài liệu hiện có, nội dung paste text thuần và thao tác UI dialog/lệnh; không thêm đường dẫn filesystem/state hay mạng mới; gói nghiên cứu vẫn là ngữ cảnh hành vi ngoài; (2) mini toolbar vùng chọn chỉ hiện khi LOK phát TEXT_SELECTION khác rỗng kèm caret hợp lệ và không có modal chặn canvas; chỉ gọi lệnh định dạng/Copy/Cut đã allowlist hiện có kèm tooltip lệnh, bỏ qua pointer event canvas trong rect toolbar để click toolbar không đổi vùng chọn/caret (Read Mode giới hạn nó và menu canvas còn Copy/Select All); Paste options chỉ đi qua đường plain-text RequestPaste/Event::Paste hiện có với cap 1 MiB/NUL, HTML/RTF rich vẫn blocked (không `.uno:Paste`); thước dọc chỉ đọc geometry chiều cao trang hiện có, neo vào canvas content rect với offset thước ngang/scroll, preset zoom trừ độ dày thước trước layout (không tay nắm lề giả); dialog Word Count/Font-Paragraph đọc stats local/control đã kiểm và hiện blocker disabled cho lệnh chưa hỗ trợ; không thêm dependency/mạng/shell/unsafe/schema; (3) an toàn dữ liệu: dialog modal chặn input canvas tới khi đóng; Read Mode chặn gõ/định dạng nhưng giữ chọn/Copy/Select All; Page Gaps/GoTo chưa hỗ trợ vẫn disabled kèm lý do trung thực (Outline/Draft sau đó làm ở P4c3 dạng view chỉ đọc có giới hạn); không tạo/ghi đè file; (4) test phủ parse selection payload, render thước dọc headless, mở/render dialog headless, lý do lệnh blocked (PageGaps/GoTo/view P4c3), nhãn view/lệnh tiếng Việt, cùng toàn bộ negative path/state/versions hiện có và smoke LOK cache xanh. Threat check R2 P4c3 closure (2026-12-21): (1) đầu vào không tin cậy là văn bản tài liệu đọc giới hạn hiện có qua SelectAll+State (≤256 KiB, thu gọn/khôi phục caret) và toggle view UI; không thêm đường dẫn filesystem/state/mạng hay schema; gói nghiên cứu vẫn là ngữ cảnh hành vi ngoài; (2) Outline View và Draft View dùng lại trích xuất chữ giới hạn hiện có và chỉ vẽ nhãn chỉ đọc (Outline có Refresh/Thoát rõ và hiện cờ cắt byte/dòng/ký tự; Draft có Thoát và hiện cờ cắt 256 KiB), ẩn chrome sửa ribbon khi bật, loại trừ nhau với Read/Focus, không sửa nội dung tài liệu hay giả cấp tiêu đề/điều hướng click/bố cục nháp từ LOK ghim; lệnh Web Layout/Side-by-Side/Split disabled kèm blocker trung thực; không thêm dependency/mạng/shell/unsafe; memo quyết định R3 chỉ là tài liệu, không approve gì; (3) an toàn dữ liệu: view chỉ đọc không thay đổi byte tài liệu hay file state; chuyển view giữ/khôi phục hợp đồng selection/caret hiện có; không tạo/ghi đè file; (4) test phủ toggle/render/thoát Outline/Draft, chặn phím tắt, loại trừ với Read Mode, lý do blocked Web/Side/Split, nhãn vi, cùng toàn bộ negative path/state/versions và smoke LOK cache xanh. Threat check R2 P5a (2026-12-21): (1) đầu vào không tin cậy là file font/config bundled dưới `packaging/fonts/`, biến môi trường launcher (`PHO_DOCS_CORE`, `PHO_DOCS_LO_PROGRAM`, `PHO_DOCS_FONT_CONFIG`), đường dẫn layout install cạnh exe và sự hiện diện font config; gói nghiên cứu/cache ngoài không phải input runtime; (2) `scripts/check-fonts.py` ghim đúng 5 font SIL OFL 1.1 đã audit (hash nguyên bản từ cache audit), license/copyright/PDF reserved-name, hash `pho-fonts.conf` và `SHA256SUMS`; từ chối thiếu/thừa file/dir hoặc thành phần symlink, hash sai, tên font bị cấm và license GPL/LGPL/AGPL; `pho-fonts.conf` được parse XML với allowlist chính xác (dir `truetype` relative, chỉ include `/etc/fonts/fonts.conf` đã biết, alias strong đã audit) và self-test phủ extra file, symlink thư mục cha, dir tuyệt đối và include lạ; launcher `resolve_runtime_paths` ưu tiên layout install cạnh exe (`lib/libreoffice/program`, `share/fonts/pho-fonts.conf`), cho fallback dev cache `minimal-root-curated` chỉ ở debug, từ chối thành phần symlink ở mọi đoạn đường dẫn dưới trusted root, suy config từ install root của override `PHO_DOCS_LO_PROGRAM` (không trộn config install khác), và fail-closed khi không có config application-font-only; `EngineConfig`/`CoreConfig` mang `fontconfig` tường minh và supervisor kiểm config regular không rỗng/không symlink trước spawn, luôn truyền `SAL_NON_APPLICATION_FONT_USE=1` và `FONTCONFIG_FILE` tường minh; không thêm dependency/mạng/shell/unsafe; (3) an toàn dữ liệu: bundle copy đúng binary release đã audit + license không sửa; thiếu config không thể fallback im lặng sang font hệ thống (A6); wiring font/config không ghi file người dùng; (4) test phủ gate hash/tập/license font, thứ tự đường dẫn runtime (install, env tường minh, dev cache, thiếu/symlink fail-closed), supervisor forward fontconfig tường minh và từ chối thiếu/symlink, negative engine/UI hiện có và smoke LOK cache vẫn đạt. Threat check R2 P5b (2026-12-21): (1) đầu vào không tin cậy là nội dung/đường dẫn tài liệu và
callback LOK truyền vào lõi, biến môi trường (`PHO_DOCS_SANDBOX`, `PHO_DOCS_MAX_FILE_BYTES`),
đường dẫn fontconfig/install, file trong session dir ghi khi mở/lưu, và hành vi lõi chạy quá
giới hạn; gói nghiên cứu vẫn chỉ là ngữ cảnh hành vi ngoài; (2) sandbox Linux
(`core/src/sandbox.hpp`, cài trước `lok_init_2`) fail-closed khi setup/đường dẫn lỗi: Landlock
chỉ cho ghi trong session/profile riêng và đọc install root LO, thư mục/file fontconfig bundled,
thư viện/locale hệ thống và file `/etc`/device cụ thể; seccomp BPF kiểm arch native/x32 và từ chối
socket/socketpair/connect/bind/listen/accept*/send*/recv*/`io_uring_*` bằng `EPERM`;
`PR_SET_NO_NEW_PRIVS` được đặt; `PHO_DOCS_SANDBOX` chỉ nhận `required`/vắng trên Linux và fail
closed trên nền tảng khác; supervisor kiểm giới hạn khác 0, truyền `PHO_DOCS_MAX_FILE_BYTES`
(mặc định 1 GiB, biên trên trần tài liệu 512 MiB) và `SAL_NON_APPLICATION_FONT_USE=1`/fontconfig,
theo dõi `VmRSS` Linux mỗi
50 ms cho 2 GiB và byte file thường trong session+profile cho hạn mức 2 GiB (lỗi quét fail
closed; vượt RSS/hạn mức chỉ kill process group lõi; dọn file không phải source giữ bản source),
giới hạn 0 fail closed; giới hạn tài nguyên chỉ enforce trên Linux (không ghi violation giả ở nền tảng khác); `terminate`/phát hiện thoát gửi signal nốt thành viên
group, giữ timeout/restart/breaker 2 crash; không thêm dependency/mạng/shell/unsafe, không commit
binary GPL/LO; sandbox macOS/Windows chưa triển khai/test ở đây (blocker, không giả); (3) an toàn
dữ liệu: sandbox không có đường ghi ngoài session/profile, RLIMIT_FSIZE làm write quá cỡ kết thúc
lõi bằng SIGXFSZ, quota/RSS chỉ kill lõi và supervisor reap group; recovery Restore/Keep/Discard
và breaker 2 crash giữ nguyên, input canvas sau dialog recovery giờ bị chặn
(`canvas_input_blocked`) để gõ không sửa tài liệu sau modal; đường dẫn/kiểm symlink/FIFO và cap
recovery không đổi; (4) test phủ C++ sandbox negative/positive (`socket`/`socketpair`/`connect`/
`bind` bị từ chối, đọc/ghi ngoài bị từ chối, trong allowlist được phép, ghi `/dev/null` + đọc
zoneinfo trong default allowlist, chuỗi giới hạn sai/tràn/số âm bị từ chối, thiếu đường dẫn
Landlock fail-closed, RLIMIT_FSIZE đúng cap được phép và vượt cap SIGXFSZ), Rust supervisor env
allowlist/key mới, memory/session+profile quota/fsize/hang/crash/zero-limit dọn group có kiểm
con không orphan, quét quota lỗi unreadable fail-closed, dọn quota/restart không lặp ngay,
violation map qua `recv_timeout`, `is_running` lặp idempotent, test recovery, smoke cached-LO
với env sandbox, và app smoke thật thấy lõi `NoNewPrivs: 1`/`Seccomp: 2`. Threat check R2 P5d (2026-12-21): (1) đầu vào không tin cậy là giá trị preference `theme` lưu
trong `<state>/pho-docs/ui/preferences.txt` riêng hiện có cùng nhãn/dữ liệu UI local (gói
nghiên cứu ngoài chỉ là ngữ cảnh hành vi); không đổi parser tài liệu, schema IPC hay bề mặt
mạng; (2) P5d chỉ ở UI: dòng `theme` chỉ nhận `light`/`dark` (giá trị lạ giữ System), ghi qua
writer state atomic/giới hạn 0700/0600 hiện có và áp bằng `ctx.set_theme`; màu thô vẫn chỉ ở
`theme.rs`, token sáng/tối ngữ nghĩa suy từ craft-theme ghim; `crates/ui-egui/src/icons.rs` chứa
glyph vector tự vẽ bằng code (không asset ảnh/SVG, không icon/font/logo/screenshot/thương hiệu
Microsoft, không thêm dependency/font/shell/unsafe/mạng); lệnh disabled vẫn giữ lý do blocker
trung thực; contrast WCAG AA được test unit ở cả hai mode; ảnh trong
`docs/images/visual-polish/` là ảnh chụp app gốc; (3) an toàn dữ liệu: đổi theme chỉ cập nhật
giao diện (chỉ file preference hiện có), không đổi byte tài liệu/source/session hay recovery;
giá trị sai quay về System; không giả tính năng (page gaps/lề/Go To/lệnh disabled vẫn disabled);
(4) test phủ roundtrip theme lưu bền, dòng vi i18n, raw-colour guard, test contrast theme
sáng/tối, map icon exhaustive/khóa memo ổn định, 85 test UI, bộ ảnh baseline P5d sáng/tối cùng ảnh live đúng 1920×1032 (chụp đủ 44×2 còn chờ), và smoke
cached-LO + `./scripts/security-check.sh` vẫn xanh.

**Threat check R2 P0.1 (2026-12-21, script/fixture/docs; không đổi runtime sản phẩm/dependency/workflow):**
(1) đầu vào không tin cậy là file fixture local mà `fixtures/doc-fidelity/manifest.json` trỏ tới và ảnh local
cho `scripts/compare-word-screenshots.py`; không thêm gọi mạng, tải xuống, thực thi nội dung fixture, bật macro
hay kiểu IPC mới. (2) Harness (`scripts/fidelity-check.py`) validate schema manifest, regex fixture_id, path
bằng `<id>.<format>` (không dấu phân cách/`..`), format cho phép, file regular không symlink, cap 16 MiB/không rỗng,
khớp SHA-256 và từ chối trùng trước khi copy vào session riêng; chạy bridge hiện có với cùng hợp đồng sandbox/env/
font-config fail-closed Linux và chỉ gửi message allowlist `open/paint_tile/key/ext_text_input/command`/`save`;
negative test DOCX/ODT malformed, path traversal, symlink, hash mismatch và trùng chạy mỗi lần gọi. (3) Fixture là
nội dung gốc của dự án dưới MIT OR Apache-2.0, không template/asset/font/screenshot Microsoft; artifact PNG/PDF
golden nằm ở `fixtures/` (baseline commit) hoặc `target/fidelity/` (local); script PowerShell chụp tham chiếu là
công cụ tay trên máy Windows, validate slug, không thực thi nội dung tài liệu; script so sánh chỉ đọc PNG local.
(4) An toàn dữ liệu: file nguồn fixture được copy và kiểm không đổi; không ghi đè file tài liệu nguồn; không thêm
dependency/pin/workflow/CI mới (nối CI sau là R3); không claim pháp lý/TDF P0. Test: negative harness PASS +
12/12 round-trip fixture, 103 test workspace hiện có và `./scripts/security-check.sh` vẫn xanh.


**Ghi chú bảo mật quyết định backend A (2026-12-21):** chủ dự án chọn spike 2–3 ngày ưu tiên Linux (branch riêng
`spike/uno-backend`, không merge, không đổi pin/dependency/workflow production) cho nâng cấp/vá LOK hoặc UNO worker
allowlist local. Prototype spike phải giữ local/headless, không socket mạng (chỉ local pipe nếu sau này được duyệt), giữ
Landlock/seccomp/profile hardening/allowlist/size cap/test negative và ghi chênh lệch license/SBOM; đưa vào production cần
PR R3 riêng được duyệt và vẫn xử lý blocker pháp lý/TDF P0. Cloud/account/OneDrive/SharePoint/Copilot, Mail Merge,
Macros/VBA và Add-ins bị loại khỏi v1; native picker/rich clipboard/CI vẫn là R3 riêng chưa duyệt.


**Threat check R2 UI-first giao diện Office mới (2026-12-21):** (1) đầu vào không tin cậy mới là file SVG Fluent UI System Icons MIT pin (132 file regular/filled đơn sắc + asset logo PHO Docs gốc trong `assets/brand/`) chỉ được parser craft-ui `craft-svg` có giới hạn xử lý (không mạng, không loader ảnh/DTS ngoài) và giá trị preference local `theme`, `never_change_page_color`, `ribbon_display` trong file state 0600 riêng tư hiện có; (2) asset icon nạp compile-time bằng `include_bytes!`, được `scripts/check-icons.py` kiểm trong `ui-check.sh` (commit/nguồn pin, manifest SHA-256, license MIT đầy đủ + copyright Microsoft, chỉ file 24 px regular/filled đơn sắc; logo thương hiệu là artwork gốc của dự án (không phải asset Microsoft/bên thứ ba), không font/logo/thương hiệu, không file lạ, self-test negative), đăng ký qua craft-ui `AppIcons` và tint bằng ink theme (không đọc SVG từ đĩa/mạng lúc chạy, không thêm dependency/unsafe); (3) giá trị theme/ribbon/recolor nằm trong allowlist (`system`/`white`/`dark-gray`/`black`/`colorful`, `always`/`tabs`/`auto-hide`, boolean), ghi atomic bằng writer riêng tư có giới hạn hiện có; đổi màu trang là biến đổi pixel thuần trên tile hiện có (không ghi engine/tài liệu), giá trị sai quay về mặc định; cloud/Share/Catch up/Comments vẫn disabled kèm lý do trung thực, Editing chỉ đổi Read Mode local; (4) test phủ contrast AA/AAA mọi theme, validate/roundtrip preference, trạng thái apply/repaint theme, biến đổi màu trang, chế độ hiển thị ribbon, phủ icon + gate manifest/license; `./scripts/security-check.sh` vẫn bắt buộc. Không mở backend worker/R3; pháp lý/TDF P0 vẫn để sau.

Cập nhật mục này sau mỗi đợt review và ở rà soát hàng quý.

**Threat check R2 slice Word live-parity (2026-12-22):** (1) đầu vào mới chỉ là biến môi trường review cục bộ (`PHO_DOCS_WINDOW_SIZE`, `PHO_DOCS_CAPTURE_STATE`) và sự kiện/hình học cửa sổ X11 do winit/egui xử lý; không đổi parser tài liệu, schema IPC, mạng hay dependency; (2) frame tích hợp theo policy (`TitleBarPref::Integrated`, override `PHO_DOCS_TITLEBAR` vẫn thắng), chỉ gửi lệnh `StartDrag`/`Maximized`/`BeginResize` cho viewport của chính nó, loại control khỏi vùng kéo và giới hạn vùng resize ở cạnh 5 px; policy mặc định giữ Inset macOS/native tiling khi áp dụng; `scripts/capture-live-window.py` chỉ là tooling review (đọc XComposite cục bộ, dùng Pillow đã có, không tự động hóa input, không mạng, không ship runtime); (3) `PHO_DOCS_CAPTURE_STATE` chỉ mở trạng thái UI local hiện có và tắt khi không đặt; không đưa asset/ảnh tham chiếu vào sản phẩm/commit; tùy chọn disabled vẫn trung thực; (4) test phủ kéo titlebar/double-click/loại trừ control, cạnh resize và BeginResize, contrast theme, self-test thứ tự icon, preference/i18n; `./scripts/security-check.sh` vẫn bắt buộc.
