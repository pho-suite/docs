# Kế hoạch UI PHO Docs — blueprint tương đương trình xử lý văn bản desktop (clean-room)

**English:** [UI-PLAN.en.md](UI-PLAN.en.md)

**Cập nhật:** 2026-12-21. **Trạng thái:** blueprint + snapshot triển khai P4 và P5a/P5b/P5d (font/a11y/perf baseline ở [PERF.vi.md](PERF.vi.md), đặc tả/audit thị giác ở [DESIGN-POLISH.vi.md](DESIGN-POLISH.vi.md)). Trạng thái code ở
[BUILD-PLAN.vi.md](BUILD-PLAN.vi.md), quyết định ở [ARCHITECTURE.vi.md](ARCHITECTURE.vi.md),
ranh giới sản phẩm ở [PRODUCT.vi.md](PRODUCT.vi.md).

## 1. Ranh giới clean-room và chuẩn tương đương

**Ngoại lệ A8 (2026-12-21):** dùng SVG generic Fluent UI System Icons (MIT, commit pin `acc9fdaa…`, LICENSE/NOTICE/manifest + `scripts/check-icons.py`) cho icon UI; không chứa logo/thương hiệu hay font Microsoft (Segoe Fluent Icons/MDL2). Ảnh/gói tham chiếu untracked, không phải input runtime.


**Chuẩn tương đương:** khớp **luồng, cấu trúc bố cục, tổ chức nhóm/lệnh, hành vi trạng thái và
khả năng khám phá** của trình xử lý văn bản desktop tham chiếu (Microsoft Word for Windows desktop)
theo gói nghiên cứu hành vi nội bộ (2026-12-21, giữ untracked ngoài repo; không bao giờ commit hay
phát hành). Sản phẩm luôn tên **PHO Docs**, không gọi là Word hay Microsoft Office. Tương đương là
về hành vi/cấu trúc, không phải tài sản:

- Không copy screenshot, hình ảnh, icon, logo, font, theme, template, chuỗi, bitmap dialog hay
  tài sản Microsoft nào vào code, docs hay repo. Gói nghiên cứu không là input runtime/dependency.
- PHO Docs dựng mọi bề mặt trong `crates/ui-egui` từ primitive `craft-ui`/`craft-theme`/
  `craft-i18n` và nhãn chữ gốc (catalog Anh/Việt). Màu chỉ từ token `theme.rs` (quyết định A8).
- Tên gọi tham chiếu trong blueprint này chỉ mục tiêu hành vi/tương đương; nhãn phát hành là
  chuỗi gốc PHO Docs cùng nghĩa/vị trí; không hiển thị tên thương mại/nhãn Microsoft trong sản phẩm.
- **Thích ứng local-first:** không account/cloud/sync/telemetry/tải link ngoài/add-in store/macro/AI.
  Bề mặt phụ thuộc chúng hoặc có tương đương local (Recent thay vì cloud recents; snapshot phiên
  bản local; properties local) hoặc **disabled kèm lý do rõ ràng**, không giả hoạt động.
- **Quy tắc UI trung thực:** mọi lệnh trong tab/group/context menu/pane hoặc đã nối backend và bật,
  hoặc disabled kèm tooltip lý do (hoặc ẩn khi cả năng lực không có). Không máy in giả, cloud sync
  giả, đếm match giả, macro giả, AI giả hay control im lặng không làm gì. Lệnh dự kiến ghi rõ lý do
  P4c/sau hoặc blocker.

Chú giải: **P4a/P4b1/P4b2 local** đã làm trong lịch sử slice; **disabled** placeholder trung thực kèm lý do; **P4c/sau**
dự kiến; **tương đương local** đã làm với thích ứng local-first; **ngoài phạm vi** disabled/ẩn tới
khi có quyết định mở scope riêng.

## 2. Bao phủ màn hình và trạng thái

### 2.1 Start / Home (cửa sổ gốc)

Cửa sổ gốc là Start/Home của PHO Docs, vẫn mở khi có cửa sổ tài liệu.

| ID nghiên cứu | Bề mặt / trạng thái | Hành vi PHO Docs và slice |
|---|---|---|
| ST-01 | Splash/loading | Khởi động gốc ngắn; không artwork/logo vendor; **P4a** shell PHO Docs đơn giản, không progress giả |
| ST-02 | Đăng nhập/first run | Không áp dụng local-first (không account); bỏ, không prompt cloud |
| ST-03 | Start Home recent/pinned | **P4b2** danh sách recent và pinned local (lưu riêng tư (Unix 0600) trong state UI riêng, tối đa 20, Open/Pin/Unpin) cùng danh sách tài liệu mở; không tab cloud/shared |
| ST-04 | New / tài liệu trống | **P4a** tài liệu trống untitled thật trong state người dùng; bắt buộc Save As |
| ST-05 | Thư viện mẫu | **P4b2** gallery mẫu local từ file thường bundled `sample/p0`; không mẫu online |
| ST-06 | Xem trước mẫu | **P4b2** preview mẫu local (tên, định dạng, byte, đường dẫn local); không remote, không copy vào tài liệu người dùng |
| ST-07 | Open (local) | **P4a/P4b2** nhập đường dẫn tuyệt đối; native file picker để **P4c** (cần đường không dependency riêng hoặc quyết định R3); cloud bỏ/disabled |
| ST-08 | Khôi phục tài liệu | **P4a** đã có draft recovery Restore/Discard/Keep và breaker crash-loop; chỉ local |

### 2.2 Backstage (File) — BK-01..13

Backstage là **File view toàn cửa sổ** với điều hướng trái + nội dung trang đầy đủ, thay bề mặt
soạn thảo tới khi Back/File quay lại. Code hiện giữ đúng luồng này.

| ID nghiên cứu | Trang Backstage | Hành vi PHO Docs và slice |
|---|---|---|
| BK-01 | Home | **P4a** tổng quan local, Back về tài liệu, Open/New nhanh; không recent cloud |
| BK-02 | New | **P4a** Blank document; **P4b2** gallery/preview mẫu local ở Home/New và Backstage New; không mẫu online |
| BK-03 | Open | **P4a/P4b2** đường dẫn tuyệt đối local và danh sách recent/pinned lưu bền; Browse/native picker để **P4c**; cloud bỏ/disabled |
| BK-04 | Info | **P4a** tên/đường dẫn/Modified/Saved; **P4b2** Inspect tài liệu local (tên, vị trí, cỡ trang, trang/từ khi LOK báo, trạng thái core); Properties (title/author/subject/tags) disabled kèm blocker vì LOK ghim không có API metadata; **P4c1** snapshot Version History local (tối đa 10/tài liệu, tổng 50, 0600, khôi phục thành bản sao mới, không ghi đè); Protect/mã hoá **P4c**/disabled kèm lý do |
| BK-05 | Save | **P4a** lưu vào đường gốc; untitled chuyển Save As; giữ từ chối SourceChanged |
| BK-06 | Save As | **P4a** đường đích tuyệt đối được kiểm, ODT/DOCX/RTF/TXT theo đuôi; native picker để **P4c** |
| BK-07 | Print | **P4a (một phần)** trang Print đầy đủ với tạo PDF preview, đường dẫn/state preview, link Export PDF; copy/range/printer/driver controls disabled kèm lý do; **P4b2** ghi chú định dạng xuất (PDF đã hỗ trợ); thumbnail/trang preview sâu hơn để **P4c**; hộp thoại máy in OS **P4c/để sau** (blocker ghi rõ, không máy in giả) |
| BK-08 | Share | **P4a (disabled)** local-first: không share/link cloud; ẩn/disabled kèm lý do; Save As/Export là tương đương local |
| BK-09 | Export | **P4a** Export PDF có kiểm đường dẫn; **P4b2** ghi chú trung thực (PDF đã hỗ trợ, định dạng/tuỳ chọn khác để **P4c**); không upload |
| BK-10 | Close | **P4a** luồng đóng dirty Save/Discard/Cancel hiện có; Save của untitled chuyển Save As |
| BK-11 | Account | Ngoài phạm vi local-first: **disabled/ẩn** kèm lý do; không đăng nhập/subscription/account cloud |
| BK-12 | Feedback | **P4a (disabled)** local-first: không gửi feedback qua mạng; disabled kèm lý do (diagnostics opt-in sau là quyết định riêng) |
| BK-13 | Options | **P4b2/P4c1** Options: General, Display (ruler mặc định), Save (bật/tắt tự lưu khôi phục cục bộ), Language, Quick Access Toolbar, Proofing (trung thực: không từ điển ngoại tuyến/không mạng), Customize Ribbon (ẩn/hiện tab local Insert/Layout/References/Review/View; Home cố định), Trust Center (tóm tắt bảo mật local); Advanced và Add-ins disabled kèm lý do trung thực |

**Các trang con Options (BK-13):** **P4b2/P4c1 đã làm:** General, Display (ruler mặc định), Save
(bật/tắt tự lưu khôi phục cục bộ, ngữ nghĩa Lưu tường minh), Language, Quick Access Toolbar, Proofing
(trung thực: không từ điển ngoại tuyến/không mạng), Customize Ribbon (ẩn/hiện tab local), Trust
Center (thông tin bảo mật local trung thực), lưu dưới `<state>/pho-docs/ui/` (Unix file 0700/0600
có giới hạn). **P4c2/ngoài phạm vi:** Advanced (disabled: không có tùy chọn chưa kiểm chứng),
Add-ins (ngoài phạm vi disabled kèm lý do). Trang chưa có disabled kèm lý do, không toggle giả.

### 2.3 Giải phẫu Editor — ED-01..16

| ID nghiên cứu | Thành phần | Hành vi PHO Docs và slice |
|---|---|---|
| ED-01 | Title bar / tên tài liệu / trạng thái lưu | **P4a** title theo cửa sổ `name — PHO Docs`, dấu `*` dirty, status Modified/Saved; **P4c1** trạng thái Saved/Modified/AutoSave bật-tắt/recovery draft từ state engine local |
| ED-02 | AutoSave toggle/trạng thái | **P4c1** toggle tự lưu khôi phục local ở Options Save và thanh trạng thái, lưu bền có rollback; hiện trạng thái Saved/Modified/recovery draft; không gọi AutoSave cloud |
| ED-03 | Quick Access Toolbar | **P4a** Save/Undo/Redo từ registry; **P4b2** tuỳ biến (thêm/bỏ lệnh registry có thể chạy, reset, tối đa 12, lưu riêng tư (Unix 0600), áp dụng cửa sổ đang mở) |
| ED-04 | Search / Tell Me (command search) | **P4b2** palette (nút QAT hoặc Alt+Q) tìm lệnh từ registry (nhãn, nhãn dịch, phím tắt, lý do disabled; lệnh chạy được thì chạy; lệnh danh sách chưa map trung thực); Find chữ canvas vẫn Ctrl+F **P4a** và đóng palette |
| ED-05 | Ribbon tab strip | **P4a** File + tab, key tip; contextual tab thêm khi có context; **P4b2** nút collapse/expand và cuộn ngang khi cửa sổ hẹp |
| ED-06 | Ribbon command area | **P4a** render tab→group→command với lý do disabled trung thực; mọi group được catalog bên dưới |
| ED-07 | Canvas/trang tài liệu | **P4a** tile canvas (cap 12 tile); **P4b1** hình học trang cập nhật từ LOK DOCUMENT_SIZE_CHANGED khi đổi cỡ/hướng; **P4c2** lệnh Page Gaps disabled kèm blocker (LOK ghim báo trang hiện tại/cỡ giấy, không báo tổng số trang hay geometry từng trang); chế độ nhiều trang vẫn để sau |
| ED-08 | Caret/vùng chọn/object handles | **P4a** relay caret/vùng chọn chữ; **P4c2** mini toolbar vùng chọn (Bold/Italic/Underline/Copy/Cut, chỉ Copy ở Read Mode) chỉ hiện khi LOK phát TEXT_SELECTION khác rỗng kèm caret; Paste options chỉ text thuần (HTML/RTF rich vẫn blocked R3); object handles vẫn disabled blocker, không giả |
| ED-09 | Thước ngang | **P4b1** View > Ruler vẽ vạch inch từ hình học cỡ trang thật (DOCUMENT_SIZE_CHANGED) với dải lề chỉ khi RULER_UPDATE báo pageWidth khác 0; kéo margin/indent không khả dụng (LOK ghim trả ruler metrics 0; disabled lý do, không handle giả) |
| ED-10 | Thước dọc | **P4c2** toggle View vẽ vạch inch từ hình học chiều cao trang thật (`document_height_px × zoom`); không tay nắm lề (LOK chỉ cung cấp lề thước ngang), ẩn/không có khi thiếu geometry |
| ED-11 | Dock navigation/task pane | **P4a** Navigation Pane trái, Styles Pane phải; comments/pane khác **P4c** |
| ED-12 | Scroll bar | **P4a** scroll canvas; điều hướng trang bị disabled blocker **P4c2** (thăm dò GoToPage không có tác dụng phi tương tác) |
| ED-13 | Status bar | **P4a** status local, đếm trang/từ (khi LOK phát), đổi ngôn ngữ, dirty; **P4b2** ký tự (khi LOK phát), chỉ báo/toggle AccessKit Text mode, ngôn ngữ lưu bền; đếm vùng chọn/proofing disabled blocker **P4c3** vì LOK ghim không có callback proofing/đếm vùng chọn |
| ED-14 | View shortcuts | **P4c1** Read Mode (canvas/chrome chỉ đọc) và Focus (ẩn ribbon/pane, vẫn sửa được) trong View > Views; Outline/Draft đã làm **P4c3** dạng xem chữ chỉ đọc có giới hạn; Web/Side-by-Side/Split disabled kèm blocker P5/P6 |
| ED-15 | Zoom slider / fit | **P4a** zoom in/out/reset qua Home/View/status; **P4b2** slider trạng thái 50–300% và preset Page Width/Fit Page/100% tính từ kích thước canvas thật |
| ED-16 | Hiện diện cộng tác | Collab real-time ngoài phạm vi; chỉ đa cửa sổ/window menu local; cloud presence **disabled/ẩn** kèm lý do |

### 2.4 Tab Ribbon và contextual tab

Thứ tự parity: **File, Home, Insert, Draw, Design, Layout, References, Mailings, Review, View,
Help, Developer (ẩn mặc định)**. Contextual tab thêm qua hook selection context và vẫn disabled
tới khi có cả phát hiện lẫn backend lệnh.

- **P4b1:** File, Home (Clipboard/Font/Paragraph tập chạy với placeholder FontSize/first-line/right-indent
  disabled kèm lý do; Styles/Editing/Zoom), Insert (Ngắt trang, dialog Chèn bảng, Chèn ảnh đường
  dẫn local; Cover/Blank Page và Link disabled có lý do), Layout (Orientation Portrait/Landscape
  và cỡ A4/A5/Letter/Legal chạy thật; Margins blocked dialog-only), shell References/Review/View
  với lệnh disabled trung thực/hook và Ruler hình học trang chạy; Draw, Design, Mailings, Help,
  Developer vẫn ẩn/disabled kèm lý do tới P4b2/P4c. Contextual tab (Table Design/Layout, Picture
  Format) đã mô hình nhưng chưa hoạt động tới khi LOK phơi callback chọn đối tượng; Shape/Chart/
  Header/Equation dự kiến cùng hook.
- Collapse/expand và overflow group **P4b2** (cuộn ngang cửa sổ hẹp), giữ truy cập bàn phím.

### 2.5 Pane — PN-01..14

| Pane | Mục đích / parity | Kế hoạch PHO Docs |
|---|---|---|
| PN-01 Navigation Pane | Search/headings/pages/results | **P4a** dàn ý chữ chỉ đọc giới hạn (SelectAll+State ≤256 KiB, thu gọn/khôi phục caret, Refresh, không nhảy tiêu đề giả); pages/tìm từ khoá **P4c** khi LOK state cho phép |
| PN-02 Editor Pane | Gợi ý proofing/style | **P4c** proofing local nếu có backend; không có thì disabled lý do; không AI cloud |
| PN-03 Comments Pane | Nhận xét review | **P4c** comment local nếu LOK API kiểm chứng; Share/mention cloud ngoài phạm vi |
| PN-04 Reviewing Pane | Danh sách tracked changes | **P4c** nếu LOK cho list/schema; không thì placeholder disabled |
| PN-05 Clipboard Pane | Lịch sử clipboard | **P4c** lịch sử local trong phiên (opt-in, giới hạn, không snoop OS) |
| PN-06 Styles Pane | Áp/quản lý style | **P4a** áp kiểu đoạn dựng sẵn trong allowlist; quản lý/tạo/sửa disabled blocker **P4c3** (thăm dò cho thấy InsertStyle/StyleNewByExample/StyleUpdateByExample/EditStyle không có tác dụng phi tương tác) |
| PN-07 Selection Pane | Danh sách đối tượng/hiện-ẩn/thứ tự | **P4c** khi có object model; disabled trước |
| PN-08 Format Picture Pane | Định dạng ảnh | **P4c** sau backend Picture; contextual Picture Format disabled tới lúc đó |
| PN-09 Format Shape Pane | Định dạng shape/text box | **P4c** sau backend shape; disabled |
| PN-10 Help Pane | Trợ giúp/tìm local | **P4c** tài liệu/phím tắt local; không trợ giúp mạng |
| PN-11 Accessibility Pane/Checker | Phát hiện/hướng dẫn | **P4c** kiểm local (tên AccessKit/contrast/thiếu alt) nơi có dữ liệu; không finding giả |
| PN-12 AI/Copilot Pane | Hỗ trợ AI | Ngoài phạm vi local-first; ẩn/disabled kèm lý do, không mạng |
| PN-13 Add-ins Pane | Office add-in | Ngoài phạm vi; ẩn/disabled lý do local-first |
| PN-14 Dictation/Transcription | Nhập giọng nói | Ngoài phạm vi P4; IME/tiếng Việt hiện có vẫn giữ; disabled lý do nếu hiện |

Pane manager (tối thiểu **P4a**): dock trái/phải theo tài liệu, rộng token cố định, ID theo cửa
sổ, vùng cuộn, trạng thái refresh, reset/dọn khi đóng. Float/thứ tự/lưu-rộng/restore và pane thêm
là **P4c**.

### 2.6 Dialog, dropdown và context menu (nghiên cứu §9)

Mọi dialog dùng `Dialog`/`Alert` craft-ui có kiểm input và focus bàn phím; cái chưa có disabled
tại launcher kèm lý do, không stub âm thầm không làm gì.

| Nhóm | Dialog/menu tham chiếu | Kế hoạch PHO Docs |
|---|---|---|
| Chữ/đoạn | Font, Paragraph, Tabs, Borders and Shading, Bullets and Numbering, Styles/Modify Style | **P4b1**: control nhanh Font/Paragraph (cỡ chữ blocked, first/right indent blocked); **P4c2** dialog Font và Paragraph cơ bản dùng control LOK đã kiểm chứng, hiện blocker cho FontHeight/thụt đầu-phải/spacing riêng/At least; dialog Styles đầy đủ/quản lý không cung cấp (thăm dò tạo style P4c1 không tác dụng); Tabs/Borders/Shading/Numbering **P4c3/blocker** |
| Trang/layout | Page Setup (Margins/Paper/Layout), Columns, Breaks, Line Numbers, Hyphenation, Position, Wrap Text, Arrange/Align/Group | **P4b1**: Orientation (Portrait/Landscape) và cỡ trang (A4/A5/Letter/Legal) qua schema LOK chặt; Margins blocked (chỉ dialog tương tác) disabled kèm lý do; Columns/Breaks/Line Numbers/Hyphenation/Arrange **P4c** disabled |
| Chèn/đối tượng | Insert Table grid/dialog, Picture picker, Link/Hyperlink, Bookmark/Cross-reference, Caption, Footnote/Endnote, Equation/Symbol, Text Box/WordArt/Object | **P4b1**: dialog Chèn bảng (hàng×cột 1..20 schema chặt) và Chèn ảnh đường dẫn local (validate regular/không symlink/≤10 MiB, copy vào session, schema chặt); Link/Hyperlink blocked do LOK chỉ có dialog tương tác, disabled kèm lý do; Cover/Blank Page disabled blocker (thăm dò P4c1 không tác dụng); Footnote/Endnote/Symbol disabled blocker (thăm dò P4c1 chỉ tương tác/không tác dụng); object/Equation sau |
| Review/tài liệu | Find/Replace/Go To, Word Count, Spelling/Grammar/Editor, Accessibility Checker, Compare/Combine, Restrict Editing, Manage Sources/Citation, Bibliography | Find/Replace **P4a** find bar; **P4c2** dialog Word Count dùng số liệu từ/char/trang hiện tại LOK local thật; Go To Page disabled blocker (thăm dò GoToPage không tác dụng); spell/checker/compare/restrict/citations disabled blocker/P4c3 |
| File/hệ thống | Open/Save/Save As picker, Printer Properties, Options/customize ribbon/QAT | Đường dẫn Backstage **P4a**; native picker **P4c** và bộ Options local đầu **P4b2**; Printer Properties **P4c/OS để sau** (disabled lý do, không driver giả) |

Dropdown/context menu cùng quy tắc: context menu clipboard chuột phải canvas chạy **P4a**; Paste
options/mini toolbar/formatting marks menu/ruler context **P4c** kèm test (Formatting marks đã ở P4b1).

### 2.7 View — VW-01..09

| View | Kế hoạch PHO Docs |
|---|---|
| VW-01 Print Layout | **P4a** tile canvas mặc định |
| VW-02 Read Mode | **P4c1** view tile canvas chỉ đọc, ẩn chrome, chặn input/context menu/palette, có Thoát chế độ Đọc rõ |
| VW-03 Web Layout | **Disabled blocker trung thực (đóng P4c3):** không có renderer bố cục web riêng trong bản thử nghiệm/LOK ghim; lệnh Web Layout disabled, không web view giả |
| VW-04 Outline | **P4c3 đã làm (tối thiểu trung thực):** View > Outline View hiện dàn ý chữ chỉ đọc có giới hạn từ SelectAll+State ≤256 KiB với Refresh và Thoát rõ; không cấp tiêu đề/điều hướng click (LOK ghim thiếu state heading) |
| VW-05 Draft | **P4c3 đã làm (tối thiểu trung thực):** View > Draft View hiện xem trước chữ chỉ đọc có giới hạn; LOK ghim không có chế độ bố cục nháp phi tương tác; có Thoát rõ |
| VW-06 Focus | **P4c1** ẩn ribbon/QAT/pane nhưng canvas vẫn sửa được và có Thoát Focus rõ |
| VW-07 Immersive Reader | Không copy chế độ vendor; trợ đọc/accessibility local cân nhắc **sau**, disabled lý do |
| VW-08 Side-by-Side | **Disabled blocker để P5/P6:** chưa làm chế độ xem độc lập đồng bộ cho một tài liệu; lệnh disabled, không chia đôi dở dang |
| VW-09 Split | **Disabled blocker để P5/P6:** chưa làm pane độc lập đồng bộ cho một tài liệu; lệnh disabled |

### 2.8 Review, cộng tác và trạng thái quyền

- **Viewing / Reviewing / Editing:** tài liệu local sửa được trừ chế độ chỉ đọc/view không hỗ trợ;
  quyền gắn cloud **ngoài phạm vi disabled** kèm lý do local-first. Read mode là view, không phải
  quyền cloud giả.
- **Track Changes / Comments:** disabled kèm blocker thăm dò P4c1 trung thực (không có comment
  phi tương tác; TrackChanges chỉ bật ghi nhận và không tắt được phi tương tác). Không giả
  comment/track-changes local.
- **Version History:** **P4c1** tương đương snapshot local (khi người dùng Lưu hoặc yêu cầu rõ, file app-owned có biên, khôi phục thành bản sao mới cạnh file, không ghi đè); version history cloud ngoài
  phạm vi/disabled.
- **Share:** share cloud ngoài phạm vi; Export/Save As là tương đương local **P4a**.
- **Offline/xung đột:** từ chối `SourceChanged`, draft recovery và thông báo lỗi là mô hình xung
  đột **P4a**; không tuyên bố cloud offline sync.

## 3. Ma trận tương đương lệnh

Group điều khiển bởi registry. Lệnh chưa làm được render disabled kèm lý do (hoặc ẩn cả group
khi trì hoãn), giữ đúng nhóm tham chiếu. Nhãn phát hành là nhãn gốc PHO Docs; tên bên dưới chỉ
hành vi tương đương.

### 3.1 Home

| Group | Lệnh tương đương | Kế hoạch / trạng thái P4a |
|---|---|---|
| Clipboard | Paste, Cut, Copy, Format Painter, Paste options | Paste/Cut/Copy **P4a**; **P4c2** Paste options text thuần Keep Text Only đã làm, Keep Source Formatting disabled (HTML/RTF rich cần backend R3); Format Painter **thăm dò P4c1 không tác dụng, disabled blocker** |
| Font | Font family, cỡ tuyệt đối, Grow/Shrink, Bold/Italic/Underline/Strikethrough, Subscript/Superscript, Text Effects, Highlight, Font Color, clear formatting | Family (5 bundle), Grow/Shrink, B/I/U/S, Subscript/Superscript, Highlight kể cả xoá, màu chữ, Clear formatting (`ResetAttributes`) **P4b1**; cỡ tuyệt đối disabled kèm blocker (LOK ghim `FontHeight` no-op); Text Effects **P4c** disabled |
| Paragraph | Bullets, Multilevel list, Numbering, Align Left/Center/Right/Justify, Indent first/hanging/left/right, Line spacing, Paragraph spacing before/after, Borders, Shading, Sort, Formatting marks | **P4b1**: Align Left/Center/Right/Justify, thêm Bullets/Numbering, Tăng/Giảm thụt lề trái, Hanging Indent, line spacing Single/1.15/1.5/Double, Tăng/Giảm khoảng cách đoạn (gộp trước/sau), Formatting marks (`ControlCodes`); first-line và right indent disabled kèm blocker; multilevel/borders/shading/sort **P4c** |
| Styles | Styles gallery, Styles Pane, quản lý/sửa style | Normal/Title/Subtitle/Heading 1/Heading 2 + Styles Pane **P4a**; quản lý/tạo/sửa + gallery local lớn hơn để **P4c** |
| Editing | Find, Replace, Go To, Select All/Select objects | Find/Replace bar, Select All **P4a**; Go To disabled blocker **P4c2** (thăm dò không tác dụng); Select objects **P4c3**/blocker |
| Undo/Redo/Zoom | Undo, Redo, zoom controls | **P4a** |

### 3.2 Insert

| Group | Lệnh tương đương | Kế hoạch / trạng thái P4a |
|---|---|---|
| Pages | Cover Page, Blank Page, Page Break | Page Break **P4a** (allowlist strict không-args); Cover/Blank Page **thăm dò P4c1 không tác dụng, disabled blocker** |
| Tables | Insert Table, Draw Table, Quick Tables | Dialog Chèn bảng hàng×cột 1..20 schema chặt **P4b1** (ODT kiểm); Draw/Quick Tables **P4c** disabled |
| Illustrations | Pictures, Shapes, Icons, SmartArt, Charts, Screenshot | Chèn ảnh đường dẫn local validate/copy session ≤10 MiB schema chặt **P4b1** (ODT nhúng kiểm); Shapes/Icons/Charts/Screenshot **P4c/sau** disabled |
| Links | Link/Hyperlink, Bookmark, Cross-reference | Link/Hyperlink blocked do LOK ghim chỉ có dialog tương tác, disabled kèm lý do (đã thử InsertHyperlink/HyperlinkDialog/SetHyperlink không có schema phi tương tác); Bookmark/Cross-reference **P4c** disabled |
| Comments | New Comment | **P4c** (chỉ local; mention cloud ngoài phạm vi) |
| Header & Footer | Header, Footer, Page Number | **P4c** sau schema kiểm; disabled P4a |
| Text | Text Box, WordArt, Drop Cap, Signature Line, Date & Time, Object | **P4c/sau**, disabled P4a; không embedded active content |
| Symbols | Equation, Symbol | **P4c**; disabled P4a |

### 3.3 Draw, Design, Layout

- **Draw:** pen/highlighter/eraser/lasso ngoài phạm vi tới khi có hạ tầng touch/ink riêng; tab ẩn
  hoặc disabled kèm lý do, không ink giả.
- **Design:** Themes, Document Formatting, Colors, Fonts, Paragraph Spacing, Watermark, Page
  Color, Page Borders — **P4c** sau schema LOK kiểm; chỉ preset local; disabled trước.
- **Layout:** **P4b1** Orientation Portrait/Landscape (`.uno:Orientation` strict `isLandscape`
  boolean, giữ cỡ giấy hiện tại) và Size A4/A5/Letter/Legal (`AttributePageSize` allowlist
  PaperFormat 4/5/8/9) với schema chặt, track size/orientation và re-apply khi đổi, smoke hình
  học ODT/PDF thật; Margins blocked (LOK ghim chỉ có dialog tương tác) disabled kèm
  lý do; Columns/Breaks/Line Numbers/Hyphenation **P4c** disabled. Lệnh nhanh Paragraph Indent/
  Spacing là **P4b1** (trên); Arrange Position/Wrap/Bring Forward/Send Backward/Align/Group/Rotate
  **P4c** sau object model; disabled trước.

### 3.4 References, Mailings, Review, View, Help, Developer

- **References:** Table of Contents, Footnotes, Endnotes, Citations & Bibliography, Captions,
  Table of Figures, Index, Table of Authorities — **P4c/sau** chỉ khi schema LOK kiểm chứng;
  disabled P4a kèm lý do; không giả field sinh tự động.
- **Mailings:** Envelopes, Labels, Start Mail Merge, recipients, address block, greeting line,
  merge fields, preview/finish — **ngoài phạm vi local-first** (cần nguồn dữ liệu ngoài); tab
  ẩn/disabled kèm lý do tới quyết định riêng nếu mở mail merge local sau.
- **Review:** Spelling/Grammar/Editor, Language/Translate (dịch mạng ngoài phạm vi), Comments,
  Track Changes/Display for Review/Reviewing Pane, Accept/Reject, Previous/Next, Compare/Combine,
  Restrict Editing, Accessibility — **P4c** hoặc disabled lý do, trừ toggle ngôn ngữ hiện có; chỉ
  từ điển/kiểm local, không dịch mạng.
- **View:** Read Mode/Print Layout/Web/Outline/Draft/Focus, Navigation Pane, Styles Pane, Ruler,
  Gridlines, Zoom, Page Width/100%/Multiple Pages, New Window, Arrange All, Split, Side-by-Side,
  Switch Windows. **P4a** Navigation/Styles pane + zoom; **P4b1** Ruler toggle với hình học cỡ
  trang thật (sửa lề blocked/không khả dụng); New Window/đa cửa sổ đã hỗ trợ; Gridlines/Page Width/
  views/arrange **P4c**, placeholder disabled khi hiển thị; zoom Page Width chạy **P4b2**.
- **Help:** phím tắt local/giới thiệu/chẩn đoán **P4c**; không link hỗ trợ/trợ giúp mạng;
  disabled/ẩn kèm lý do tới khi có nội dung local.
- **Developer (ẩn mặc định):** Macros/VBA/XML mapping/controls — **ngoài phạm vi** (macro luôn tắt
  theo kiến trúc); ẩn mặc định, không control giả.

### 3.5 Contextual tab

Mọi contextual tab dùng hook selection-context và chỉ hiện khi đối tượng thực được chọn + backend
tồn tại:

- **Table Design / Table Layout:** dự kiến **P4c** sau chèn bảng/state chọn bảng; whitelist table
  style, borders/shading, chèn/xoá/gộp/tách hàng cột, alignment, AutoFit.
- **Picture Format:** dự kiến **P4c** sau backend ảnh (corrections/colour/crop/size/position/wrap/
  alt text; không ảnh stock/mạng).
- **Shape Format:** dự kiến **P4c/sau** (fill/outline/effects/position/size).
- **Chart Design / Format:** dự kiến **sau/P4c** (chart type/data/elements/styles; chỉ local).
- **Header & Footer:** dự kiến **P4c** với chèn header/footer, different first/odd-even, link to
  previous, page number, close.
- **Equation tools:** dự kiến **sau/P4c** nếu làm chèn phương trình local.

Tới khi có cả phát hiện context lẫn backend, hook được test nhưng tab không hoạt động và lệnh
placeholder nếu hiện đều disabled kèm lý do P4c/ngoài phạm vi.

## 4. Hành vi UX và quy tắc tương tác

1. **Backstage toàn cửa sổ:** File/Backstage thay bề mặt tài liệu bằng nav trái + trang đầy đủ;
   Back/Escape/File quay lại tab trước; cửa sổ tài liệu vẫn mở.
2. **Cấu trúc Ribbon:** tab trên cùng, group có caption, nút/combo; dialog launcher nhỏ ở group mở
   dialog chi tiết. Focus bàn phím và tên AccessKit đầy đủ. Collapse/expand + overflow cửa sổ hẹp
   **P4b2** (đã làm, cuộn ngang, test state).
3. **Quick Access Toolbar:** lệnh registry Save/Undo/Redo gần title; tuỳ biến (thêm/bỏ/reset,
   lưu local riêng tư (Unix 0600), tối đa 12) **P4b2** (đã làm); chưa có nút tuỳ biến giả.
4. **Key tips:** Alt bật/tắt key tip tab/lệnh; Escape huỷ; **P4a** key tip tab chạy, key tip mức
   lệnh **P4c**.
5. **Command search / Tell Me:** **P4b2** palette (nút QAT/Alt+Q) tìm nhãn registry, nhãn dịch,
   phím tắt và lý do disabled; không tìm web/trợ giúp mạng.
6. **Context menu và mini toolbar:** context menu clipboard chuột phải canvas **P4a**; Paste options
   và mini toolbar vùng chọn **P4c** với kiểm backend trung thực.
7. **Formatting marks và ruler:** **P4b1** toggle Formatting marks qua `.uno:ControlCodes` đã kiểm
   với state callback; **P4b1** thước ngang vẽ từ width/hình học trang thật qua LOK
   DOCUMENT_SIZE_CHANGED (dải lề chỉ khi RULER_UPDATE khác 0); kéo lề/indent và thước dọc vẫn
   disabled/không khả dụng (blocker LOK ghim).
8. **Pane:** panel cạnh gắn dock có tiêu đề/đóng/refresh; float/thứ tự/lưu **P4c**; state pane reset
   khi đóng; không chặn UI (Navigation Pane chỉ SelectAll+State giới hạn khi mở hoặc Refresh rõ
   ràng, không mỗi frame).
9. **Dialog/dropdown:** dialog modal craft-ui cho lựa chọn phức tạp/phá huỷ; kiểm trước khi thực
   hiện; Escape/Cancel không đổi dữ liệu; lỗi báo thông báo rõ và không publish dở dang.
10. **Title bar/AutoSave/Start:** title theo cửa sổ có dấu dirty, trạng thái autosave local để **P4c**,
    cửa sổ Start gốc vẫn mở cho New/Open/Recent/Pinned/mẫu local.
11. **Trạng thái trung thực:** lệnh disabled có tooltip lý do; tính năng cloud/account/add-in/macro/
    AI không hỗ trợ không mô phỏng; print preview báo đường PDF thật hoặc lỗi.

## 5. Ma trận trạng thái và accessibility (nghiên cứu §12)

| Nhóm | Trạng thái | Hành vi PHO Docs mong đợi |
|---|---|---|
| Cửa sổ | Maximized/restored/hẹp | Panel vẫn truy cập được; ribbon group wrap; collapse/overflow **P4b2**; pane cạnh giữ chiều rộng không đè canvas |
| Tài liệu | Trống/ngắn/rất dài | Seed trống mở sạch; dàn ý nav giới hạn ≤256 KiB/100 dòng/80 ký tự; cap tile canvas báo trung thực |
| Vùng chọn | Chữ / bảng / ảnh / shape | Sửa chữ **P4a**; contextual tab chỉ khi context đúng và lệnh đã làm; không thì disabled lý do |
| Lưu | Saved/Modified/Saving/offline/conflict | Modified/Saved **P4a**; autosave/recovery local để **P4c**; SourceChanged chặn ghi đè, báo và giữ draft |
| Quyền | Viewing/Reviewing/Editing/protected | Chỉ editing/view local; quyền/protected cloud disabled lý do; protect local **P4c** nếu kiểm chứng |
| Review | Track changes on/off, lọc markup | Placeholder disabled tới khi schema review LOK kiểm (**P4c**); không markup giả |
| Theme | Light/dark/system | Chỉ token theme; kiểm contrast cả hai mode; raw-colour guard xanh |
| Ngôn ngữ | UI và soạn Anh/Việt | Mọi chuỗi mới trong catalog vi; fallback Anh; IME/gõ vẫn theo contract P2/P3 |
| Accessibility | Có/không finding | Tên AccessKit trên control; text mode fallback chạy; pane checker **P4c** chỉ khi có kiểm thật |
| In | Máy in có/không, giấy khác | Không giả định máy in OS; PDF preview chạy mọi nơi; control máy in disabled lý do; lỗi báo khi preview lỗi |
| Cloud | Online/offline/account | Local-first: không UI account/cloud, ẩn/disabled kèm lý do; không request mạng |
| Core | Chạy/dừng/dừng lặp | Lệnh cần core disabled lý do core dừng; thông báo recovery/breaker; New blank/control UI-only vẫn dùng |
| Tài liệu mới | Untitled sạch/sửa/đóng | Save chuyển Save As; Save As xoá untitled + seed; đóng-lưu mở Save As không đóng; discard/đóng xoá seed/preview do app sở hữu |
| Find/Nav/Styles | Focus/refresh/truncation | Gating Find giữ; Navigation sửa thì mất hiệu lực, hiện truncation; Styles chỉ allowlist; pane reset khi đóng |
| Insert/Layout | Bảng/Ảnh/Orientation/Size/Margins/Link | Bảng hàng×cột 1..20 và đường dẫn ảnh validate schema chặt; copy ảnh giới hạn 10 MiB/không symlink/FIFO; Orientation/Size đổi hình học ODT/PDF thật + callback geometry; Margins/Link disabled kèm blocker LOK rõ; không chèn giả |
| Ruler | Tắt/bật/cập nhật geometry/không margin | View > Ruler vẽ vạch cỡ trang từ DOCUMENT_SIZE_CHANGED thật; dải lề chỉ hiện khi ruler metrics LOK khác 0; không handle giả cho kéo lề |

## 6. Lộ trình, tiêu chí nghiệm thu và ranh giới local-first

### P4 slice a — nền tảng + lỗ hổng Phase A (nhánh này)
- Blueprint tương đương UI-PLAN; command registry map mọi lệnh hiện có, lý do disabled trung
  thực/tooltip, metadata/dispatch phím tắt, hook contextual; Backstage nav + QAT/ribbon render từ
  registry; Options disabled kèm lý do.
- Tài liệu mới trống local (seed RTF private, untitled, bắt buộc Save As, dọn), Navigation Pane
  dàn ý chữ giới hạn, Styles Pane, Insert Page Break, PDF print preview kèm blocker in OS; test +
  smoke LOK cache thật (mở/sửa/format/pagebreak/seed trống/lưu-mở ODT/PDF) và test âm.
- Nghiệm thu: gate xanh; không mất dữ liệu ở blank/Save As/SourceChanged; test registry trung
  thực; smoke XML ngắt trang + roundtrip seed trống; docs song ngữ cập nhật; audit clean-room A8 sạch.

### P4 slice b1 — Insert/Layout/lỗ hổng Home + Ruler (đã làm trong slice này)
- **Insert:** dialog Chèn bảng (hàng/cột 1..20, schema `.uno:InsertTable` chặt); Chèn ảnh đường
  dẫn local (engine import ảnh regular/không symlink/không FIFO/≤10 MiB đã validate vào session
  riêng; schema `.uno:InsertGraphic` chặt); Cover/Blank Page và Link/Hyperlink vẫn disabled kèm
  lý do (blocker LOK).
- **Layout:** Orientation Portrait/Landscape qua schema strict `.uno:Orientation` `isLandscape`
  (giữ cỡ giấy; track size/orientation và re-apply sau đổi size để LOK không để kích thước/label
  lệch); Size A4/A5/Letter/Legal qua schema chặt `AttributePageSize PaperFormat`; smoke LOK cache
  kiểm hình học ODT/PDF thật; Margins disabled kèm blocker (chỉ dialog tương tác); Columns/Breaks/Line
  Numbers/Hyphenation disabled P4c.
- **Xử lý event State:** event bridge kèm State reply (STATE_CHANGED/geometry/RULER_UPDATE) được
  apply thay vì bỏ khi đọc selection (Copy/Cut/Find/Navigation/orientation).
- **Lỗ hổng Home:** Align Right, Tăng/Giảm indent, Hanging indent, Tăng/Giảm khoảng cách đoạn
  (gộp trước/sau), line spacing Single/1.15/1.5/Double, Subscript/Superscript, Clear formatting
  (`ResetAttributes`), Formatting marks (`ControlCodes` + callback); cỡ chữ tuyệt đối, first-line/
  right indent disabled kèm blocker.
- **Ruler:** toggle ngang vẽ hình học cỡ trang từ LOK DOCUMENT_SIZE_CHANGED; dải lề chỉ khi
  RULER_UPDATE khác 0 (không handle/kéo lề giả).
- **Nghiệm thu:** allowlist/schema bridge chặt + test âm cho mọi lệnh/đường dẫn mới; smoke LOK
  cache kiểm bảng ODT, ảnh nhúng ODT/PDF, MediaBox ODT/PDF A4/Letter/landscape/portrait, marker
  Home so baseline, line-height 200%, xoá clear formatting, callback ControlCodes; test ảnh engine
  phủ symlink/FIFO/quá cỡ/đuôi/sai rỗng/trong state; test UI phủ dialog/thao tác/layout/ruler; không
  thêm dependency.

### P4 slice b2 — shell/Start/Options local (đã làm, tập local trong timebox)
- **Shell:** palette tìm lệnh (Alt+Q/nút QAT; nhãn registry/nhãn dịch/phím tắt/lý do disabled; lệnh
  chạy được thì thực thi; Ctrl+F tìm chữ tách biệt); QAT thêm/bỏ/reset lưu riêng tư (Unix 0600) tối đa 12 lệnh hành động được; ribbon
  collapse/expand + cuộn ngang; slider zoom trạng thái 50–300% (craft-ui SliderField) và preset Page Width/Fit Page/100% giữ
  trạng thái chọn và tự fit lại từ vùng canvas thật sau bố cục ruler/scrollbar; ký tự và trạng thái AccessKit Text mode khi có.
- **Start/Backstage:** recent và pinned lưu bền (tối đa 20, Open/Pin/Unpin, Unix 0600); gallery/preview
  mẫu local chỉ từ file thường `sample/p0`; Inspect tài liệu; Properties và Version History
  disabled trung thực kèm blocker (snapshot Version History, toggle/trạng thái AutoSave, Options local còn lại và view Read/Focus ở P4c1 dưới); ghi chú định dạng xuất; bộ Options local đầu tiên
  (General/Display/Save/Language/Quick Access Toolbar) với các trang còn lại disabled kèm lý do; khởi
  động áp dụng ngôn ngữ đã lưu.
- **Lưu local (`crates/ui-egui/src/state.rs`):** `<state>/pho-docs/ui/` trên Unix 0700, file
  0600 qua temp+rename atomic (nền tảng khác dùng ACL thư mục trạng thái người dùng; cứng hoá ACL
  Windows để sau, không claim 0600 ở đó), giới hạn 16 KiB, từ chối symlink/quá cỡ và kiểm lại
  device/inode sau khi mở, chỉ đường dẫn tuyệt đối không `./..` và không ký tự điều khiển/xuống
  dòng (giữ khoảng trắng trong path), danh sách/QAT có biên vừa ngân sách file; QAT chỉ nhận lệnh
  hành động được và marker rỗng tường minh sống qua restart; đường dẫn state bị loại khỏi recent.
- **Để P4c (tách rõ):** snapshot Version History, sửa properties tài liệu, Print preview/thumbnail
  trang phong phú hơn, quản lý/tạo/sửa Styles, Cover/Blank Page, Format Painter, Go To/đếm vùng
  chọn/proofing, chỉ báo AutoSave, native picker (không thêm dependency ở slice này), dialog
  Font/Paragraph/Styles đầy đủ, khoảng trang/multi-page, Columns/Breaks/Design presets, thước dọc,
  Paste options/mini toolbar.
- **Nghiệm thu:** test crate UI cho preference/danh sách biên/symlink/quá cỡ/Unix 0600, sentinel
  QAT rỗng, QAT chỉ lệnh hành động được, từ chối control/khoảng trắng path và ngân sách payload,
  rollback/lỗi lưu hiện status, giữ status lỗi lưu recent, trạng thái QAT/search/collapse/zoom
  (Zoom In/Out chỉnh không reset), Options enabled/disabled trung thực, gallery mẫu local (ứng
  viên đường dẫn runtime/install với fallback build tree), render Options headless, không tạo
  snapshot; smoke LOK cache vẫn xanh; không thêm dependency; threat check R2 ghi trong SECURITY.

### P4 slice c1 — thăm dò capability + snapshot/autosave/options/view local (đã làm)
- **Thăm dò capability (2026-12-21, LibreOffice 26.8.3.1 cache curated minimal, harness C++
  postUnoCommand tạm; ODT lưu so hash content.xml/styles.xml):** mọi lệnh ứng viên được gửi phi
  tương tác trên bản sao mới `sample/p0/hello.odt`. Không output nào khác baseline trừ
  `.uno:TrackChanges` với argument `{"RecordChanges":{"type":"boolean","value":"true"}}` bật ghi
  nhận (`<text:tracked-changes text:track-changes="true"/>` và sau đó `<text:insertion>`/
  `<text:deletion>`); argument `false` không tắt được phiên đã bật nên không hiển thị thành toggle.
  Không thấy tác dụng tài liệu với InsertTableOfContents, InsertMultiIndex, InsertFootnote,
  InsertEndnote, InsertHeader, InsertFooter, InsertPageNumberField, InsertPageCountField,
  InsertBookmark, InsertCrossReference, InsertSymbol, InsertMath, InsertObjectStarMath,
  InsertFormula, SpellCheck, SpellOnline, SpellingAndGrammarDialog, InsertAnnotation, PostIt,
  InsertComment, RecordChanges, CompareDocuments, Protect, EditDoc, GoToPage, InsertBlankPage,
  InsertCoverPage, FormatPaintbrush, FormatPainter, CopyFormat, InsertStyle, StyleNewByExample,
  StyleUpdateByExample, EditStyle, ReadOnly, SetDocumentReadOnly. Header/callback LOK ghim không có
  callback proofing; SelectAll chỉ phát selection/state/word-count (không payload đếm vùng chọn/
  proofing). Các lệnh này disabled kèm lý do blocker thăm dò trung thực; không thêm UI/schema giả.
- **Version History:** snapshot local dưới `<state>/pho-docs/versions/doc-<hash>/` chỉ tạo khi người
  dùng Lưu/Lưu thành hoặc yêu cầu rõ ở Info cho tệp đã lưu (tài liệu dirty phải Lưu trước; nút rõ
  bị disable kèm ghi chú khi dirty); `<hash>` là FNV-1a 64-bit ổn định trên byte đường dẫn OS
  (chạy với tên không UTF-8; đuôi so không phân biệt hoa thường), Unix dir 0700/file 0600, file
  O_EXCL bất biến, cap 64 MiB/file (cho file 0 byte; file lớn hơn bỏ qua snapshot kèm status không
  phải lỗi), mới nhất 10/tài liệu và tổng 50 sắp theo mtime, loại trừ file vừa tạo khỏi prune
  (không đụng file lạ; lỗi dọn dẹp thành cảnh báo status và snapshot vẫn giữ). Từ chối symlink/
  control/traversal và kiểm dev/inode sau mở. Info liệt kê theo mtime và tạo snapshot rõ; Khôi phục
  thành bản sao kiểm parent canonical với thư mục state bảo vệ canonical, cắt stem UTF-8 dài còn
  <=255 byte, ghi file cạnh gốc unique create_new (không ghi đè gốc kể cả sau SourceChanged) và mở
  cửa sổ tài liệu mới. Không tự snapshot khi autosave/discard.
- **Chỉ báo/toggle AutoSave:** preference tự lưu khôi phục local lưu bền (mặc định bật) với checkbox
  Options Save và toggle thanh trạng thái, lan tới session engine và cũng chặn draft an toàn
  SourceChanged; tắt thì ngừng mọi recovery draft mới và trạng thái hiện Saved / Modified —
  AutoSave bật/tắt / đã lưu recovery draft. Không claim AutoSave đám mây.
- **Options local-only:** trang Proofing có control disabled trung thực (không dictionary offline,
  không kiểm qua mạng); Customize Ribbon ẩn/hiện tab Insert/Layout/References/Review/View (Home cố
  định, lưu bền, áp dụng cửa sổ đang mở, tab active bị ẩn fallback); Trust Center tóm tắt bảo mật
  local (macro tắt, không mạng, lõi local, không cloud/active content/add-ins); Advanced/Add-ins
  vẫn disabled kèm lý do; Save có toggle autosave. Lưu atomic rollback khi lỗi như P4b2.
- **View:** Read Mode (tile view chỉ đọc, ẩn chrome; kéo chọn, Ctrl+C, Ctrl+A và menu chuột phải
  Copy/Select All vẫn dùng được; chặn gõ/IME/paste/phím sửa, định dạng, palette và find; có Thoát
  chế độ Đọc) và Focus (ẩn ribbon/QAT/pane, canvas vẫn sửa được, có Thoát Focus) trong View >
  Views; Outline/Draft sau đó hoàn tất ở P4c3 dạng view chỉ đọc có giới hạn; Web/Side-by-Side/Split vẫn disabled blocker P5/P6. Không chế độ giả.
- **Nghiệm thu:** test versions phủ permission, cap/tài liệu/tổng, prune theo mtime giữ file mới và
  file lạ, lỗi prune, đuôi hoa thường, vector FNV ổn định, file 0 byte/lớn bỏ qua, tên không UTF-8/dài,
  từ chối symlink/traversal/parent state bảo vệ, restore-copy sau SourceChanged không ghi đè và bản
  sao unique; test state phủ autosave/hidden-tab; test UI/i18n phủ Save snapshot, chặn snapshot khi
  dirty, autosave tắt/bật và SourceChanged tắt, Read/Focus loại trừ nhau và quy tắc copy/select-all
  ở Read, ẩn tab, Options trung thực và nhãn view/lệnh tiếng Việt; smoke LOK cache vẫn xanh; không
  thêm dependency.

### P4 slice c2 — parity UI local (tập đã làm) + tách P4c3
- **Thước dọc (P4c2):** toggle View > Show > Vertical Ruler; thước bên trái vẽ vạch inch từ
  geometry chiều cao trang thật (`document_height_px × zoom`), neo vào canvas content rect sau
  offset thước ngang và scroll offset canvas; preset zoom trừ độ dày thước trước khi render; không
  dải/tay nắm lề vì LOK ghim chỉ có lề thước ngang; nhãn AccessKit/hover ghi rõ giới hạn.
- **Công cụ vùng chọn ngữ cảnh (P4c2):** mini toolbar vùng chọn chỉ hiện khi LOK phát callback
  TEXT_SELECTION khác rỗng kèm vị trí caret (và không có modal/dialog chặn canvas), cung cấp
  Bold/Italic/Underline/Copy/Cut đã kiểm chứng (Read Mode chỉ Copy), kèm tooltip lệnh kể cả lý do
  disabled; pointer event canvas trong rect toolbar bị bỏ qua để click toolbar không di chuyển/thu
  gọn vùng chọn; menu chuột phải canvas thêm Paste options với "Chỉ giữ văn bản"
  (đường Paste request, cap 1 MiB/NUL) và "Giữ định dạng nguồn" disabled trung thực (HTML/RTF rich
  vẫn blocked R3; không HTML/RTF nào vào tài liệu).
- **Dialog Word Count (P4c2):** Review > Word Count modal hiện Words, Characters và Current page từ
  callback trạng thái LOK local, ghi "chưa báo cáo" nếu LOK chưa phát số liệu, kèm ghi chú
  local-only; không mạng/upload.
- **Dialog Font và Paragraph (P4c2):** Home > Font and Paragraph… modal chỉ mở control đã kiểm
  chứng (font family, Grow/Shrink, B/I/U/S, sub/superscript, màu chữ, highlight, căn lề, bullet/
  numbering, tăng/giảm/hanging indent, line spacing Single/1.15/1.5/Double, tăng/giảm khoảng cách
  đoạn, style đoạn dựng sẵn, xoá định dạng); FontHeight, thụt đầu/phải, spacing trước/sau riêng
  và At least line spacing hiện là blocker disabled; tạo/sửa Styles không cung cấp (thăm dò P4c1
  không tác dụng).
- **Blocker trung thực/tách P4c3 (P4c2):** Page Gaps/chỉ báo nhiều trang disabled vì LOK ghim báo
  trang hiện tại/cỡ giấy nhưng không tổng số trang/geometry từng trang; Go To Page disabled vì
  thăm dò GoToPage không có tác dụng phi tương tác; Outline View và Draft View sau đó làm ở P4c3 dạng view chữ chỉ đọc có giới hạn; Web Layout/
  Side-by-Side/Split disabled blocker trung thực (split view P5/P6); blocker/ngoài phạm vi còn lại
  (chiều sâu References/Review, Properties sửa được, quản lý Styles, Print preview phong phú,
  native picker, pane/dialog/contextual tab thêm, Mailings) được ghi rõ, không giả.
- **Checklist parity cuối (snapshot đóng P4c3, theo nhóm nghiên cứu UI-PLAN):**
  - Tab: Home (font/paragraph/combo/dialog đã kiểm, gallery style, editing/clipboard text thuần,
    undo/redo, zoom nhanh) tập đã làm; Insert (Ngắt trang, Bảng, Ảnh) đã làm, Cover/Blank/Link
    blocker; Layout (Orientation, Size) đã làm, Lề blocker, Columns/Breaks/Hyphenation P5/P6/
    blocker; References toàn bộ probe-disabled; Review Word Count đã làm, spelling/comments/track
    changes probe-disabled; View (pane, Ruler, Vertical Ruler, Zoom, Read/Focus/Outline/Draft) đã
    làm ở P4c2/P4c3, Page Gaps/Go To Page blocker, Web/Side-by-Side/Split disabled blocker P5/P6;
    contextual tab mô hình hóa nhưng disabled (không có callback chọn đối tượng).
  - Pane: Navigation Pane (dàn ý chữ giới hạn) và Styles Pane (áp style dựng sẵn) đã làm; quản lý
    style blocker; pane khác P4c3.
  - Dialog: Chèn bảng/ảnh, recovery, đóng dirty, Word Count, Font và Paragraph cơ bản đã làm; dialog
    Styles đầy đủ/P4c3, Tabs/Borders/Shading/Lề trang blocker.
  - View: Print Layout mặc định, Read Mode, Focus, Outline (dàn ý chữ chỉ đọc có giới hạn) và
    Draft (xem trước chữ chỉ đọc có giới hạn) đã làm; Web Layout, Side-by-Side và Split disabled
    kèm blocker trung thực (P5/P6 cho view chia đôi), không chế độ giả.
  - Backstage/Options: New/Open/Recent/Info/Save/Save As/Print/Export PDF/Options như đã ghi; Version
    History local đã làm; Properties/metadata blocker; Options General/Display/Save/Language/
    Quick Access Toolbar/Proofing/Customize Ribbon/Trust Center đã làm, Advanced/Add-ins disabled kèm lý do.
  - Ngoài phạm vi: cloud account/share/sync, template/help/dịch/ảnh online, add-ins, macro/VBA,
    AI/Copilot vẫn disabled/ẩn kèm lý do; P0 deferred/không Go.
- Nghiệm thu: checklist parity từng tab/pane/dialog/view với ma trận enabled/disabled, test ma trận
  state (đối tượng chọn, quyền/review tương đương local, lỗi print preview, ngôn ngữ/theme/
  accessibility), smoke LO thật cho mọi schema mới, không hành vi cloud/add-in/macro/AI giả.

### P4 slice c3 — đóng parity UI (view đã làm + blocker; đề xuất P4 gate)
- **Outline View & Draft View (P4c3 đã làm):** View > Views > Outline View và Draft View là view chữ
  chỉ đọc có giới hạn: Outline dùng cùng trích xuất SelectAll+State ≤256 KiB giới hạn như pane Điều
  hướng với Refresh và Thoát rõ, hiện cảnh báo cap byte, giới hạn 100 dòng và rút gọn 80 ký tự
  (không cấp tiêu đề/điều hướng click từ LOK ghim); Draft hiện xem trước chữ chỉ đọc có giới hạn
  với Thoát rõ và cảnh báo cắt 256 KiB (không engine bố cục nháp giả). Cả hai ẩn ribbon/QAT
  sửa khi bật; Read Mode/Focus xoá chúng.
- **Web Layout / Side-by-Side / Split (disabled blocker trung thực):** Web Layout disabled vì không
  có renderer bố cục web riêng; Side-by-Side và Split disabled, để P5/P6 vì chưa làm view/pane độc
  lập đồng bộ (không chia đôi dở dang).
- **Ma trận parity cuối phía trên là snapshot đóng P4c3:** trạng thái implemented / disabled trung
  thực + blocker / out-of-scope local-first / planned P5-P6 được ghi theo từng nhóm nghiên cứu.
  Còn phụ thuộc R3: native file picker (memo `R3-NATIVE-PICKER.*`), clipboard HTML/RTF đã làm sạch
  (memo `R3-RICH-CLIPBOARD.*`), hộp thoại máy in OS; blocker LOK ghim còn lại: lệnh References/
  Review, sửa properties, quản lý Styles, lề trang/link, FontHeight/thụt đầu-phải/spacing riêng,
  page gaps/Go To/đếm vùng chọn/proofing, Cover/Blank/Format Painter. Đề xuất P4 gate: **chấp nhận
  kèm blocker/debt đã ghi và bằng chứng thăm dò** (người quyết định; slice này không mở P5).
### Chia roadmap P5 (font/a11y/perf)
- **P5a (xong):** 5 font A6 OFL đã audit bundle nguyên bản dưới `packaging/fonts/` kèm license/
  notice/`SHA256SUMS` và `scripts/check-fonts.py`; resolve đường dẫn runtime install/dev-cache với
  `pho-fonts.conf` fail-closed (không fallback font hệ thống), `SAL_NON_APPLICATION_FONT_USE=1` +
  `FONTCONFIG_FILE` tường minh; baseline đo cached-LO/UI headless + ngân sách đề xuất và audit
  a11y trong [PERF.vi.md](PERF.vi.md) (Escape thoát Read/Focus/Outline/Draft).
- **P5b Linux (xong):** sandbox lõi Linux Landlock/seccomp fail-closed + `RLIMIT_FSIZE` + monitor
  RSS/hạn mức session+profile của supervisor và sửa crash-recovery UX ở PR #30; macOS seatbelt và
  Windows Job Object/AppContainer chưa triển khai/test ở đây (blocker, không giả); đo RSS/frame
  release và kiểm 3 OS vẫn thuộc P5c.
- **P5d tinh chỉnh giao diện (xong):** design system clean-room ở [DESIGN-POLISH.vi.md](DESIGN-POLISH.vi.md)
  và 90 ảnh chụp app thật sáng/tối ở [docs/images/visual-polish](images/visual-polish/README.md):
  token sáng/tối ngữ nghĩa + test unit contrast chữ WCAG AA, thang khoảng cách 4/8/typography,
  icon vector tự vẽ bằng code cho mọi lệnh/Backstage/status (slice UI-first sau thay bằng SVG Fluent
  MIT pinned), nhóm ribbon kiểu Office gọn/divider/
  nhãn dưới, QAT/titlebar, card trang/shadow/workspace/ruler, card Start/Backstage/Options, icon
  pane/view/dialog/status, lưu preference Office theme (Dùng cài đặt hệ thống/Trắng/Xám đậm/Đen/
  Nhiều màu), màu trang và hiển thị dải lệnh (mở rộng bởi slice UI-first ở §9). Không sao chép asset/icon/font/
  screenshot Microsoft; khoảng trống thị giác còn lại (overflow kiểu Office, command search nổi,
  page gaps là tính năng, titlebar OS, preference reduced-motion, audit tay a11y/3 OS) ghi ở
  DESIGN-POLISH §5 và thuộc P5c/tiếp theo.
- **P5c (dự kiến):** đóng gói 3 OS với `THIRD-PARTY-LICENSES.txt`/SHA-256, workflow R3 PR riêng,
  smoke tay 3 OS/accessibility/tương phản, perf release. Blocker pháp lý P0/TDF SBOM vẫn để sau,
  không claim hoàn tất P0/P5.

### Ánh xạ Phase của nghiên cứu
- **Phase A (Core Editor):** nền tảng P4a + New/Styles/Navigation/Page Break/Print preview; hoàn
  tất P4b2 local (Home/Insert/Layout cơ bản, print preview, status/zoom, QAT/search).
- **Phase B (Professional Writing):** P4c1 snapshot/autosave/options/Read/Focus local; P4c2
  parity local (thước dọc, mini toolbar vùng chọn/Paste options text thuần, dialog Word Count,
  dialog Font/Paragraph cơ bản, blocker trang/GoTo trung thực); P4c3 còn lại References/TOC/
  footnote/comments/track changes/compare nếu kiểm và bảng nâng cao.
- **Phase C (Advanced Platform):** để sau/ngoài phạm vi local-first: Mail Merge nguồn ngoài,
  Developer/Macro (luôn tắt), Add-ins, cloud collaboration/versioning, protection nâng cao và AI
  assistant vẫn disabled/ẩn trừ quyết định scope riêng.

### Ranh giới P5/P6
- **P5** cứng hoá/đóng gói: sandbox/đóng gói 3 OS, tài sản licence khi bundle, hiệu năng, audit
  a11y, smoke đa OS. **P6** phát hành: human tag/publish.
- Non-goal local-first: collaboration real-time/cloud sync/account/telemetry, template/help/
  translation/image online, add-ins, macros/VBA, AI/Copilot. Đây là mục **disabled hoặc bỏ kèm lý
  do**, không mô phỏng.

## 7. Giới hạn và blocker P4c2 hiện tại

- LOK ghim không phơi callback nhảy tiêu đề/chọn đối tượng ở đây: Navigation Pane là dàn ý chữ
  chỉ đọc giới hạn; contextual tab không hoạt động/disabled tới P4c.
- Hộp thoại/dispatch máy in OS chưa nối (không gọi shell/spooler); Print tạo PDF preview thật
  trong vùng state người dùng và chỉ tới Export PDF/in từ OS.
- P4b1 đã làm chèn Bảng/Ảnh, Orientation/Size, lỗ hổng Home và Ruler cỡ trang thật; P4b2 local
  thêm command search, lưu bền QAT/recent/pinned/ngôn ngữ/ruler mặc định, collapse/overflow
  ribbon, slider/preset zoom, gallery/preview mẫu local, Inspect tài liệu và các trang Options đầu;
  P4c1 thêm bằng chứng thăm dò capability, snapshot Version History local, chỉ báo/toggle AutoSave,
  Options Proofing/Customize Ribbon/Trust Center và view Read/Focus. Vẫn blocked/disabled kèm lý do
  trung thực: **lề trang** (LOK ghim chỉ có điều khiển lề qua dialog tương tác), **Link/Hyperlink**
  (LOK ghim chỉ có dialog tương tác, không có schema chèn phi tương tác sau khi thử),
  **properties tài liệu** (LOK ghim không có API metadata), **lệnh References/Review** (thăm dò
  P4c1: TOC/footnote/comment/spell/compare/restrict/header-footer/số trang/symbol/equation không có
  tác dụng phi tương tác; TrackChanges chỉ bật ghi nhận và không tắt được phi tương tác),
  **tạo/sửa Styles** (thăm dò không tác dụng), **Cover/Blank Page và Format Painter** (thăm dò
  không tác dụng), **cỡ chữ tuyệt đối** (FontHeight no-op/crash trước đây), **thụt đầu dòng/thụt
  phải** (lệnh no-op trên LOK ghim), **spacing before/after riêng** và **line spacing At least**
  (chỉ có ParaspaceIncrease/Decrease gộp và Single/1.15/1.5/Double), đếm vùng chọn/proofing (không
  callback trên LOK ghim). P4c2 thêm thước dọc, mini toolbar vùng chọn, Paste options text thuần (HTML/RTF rich vẫn
  R3-blocked), dialog Word Count và dialog Font/Paragraph cơ bản; Page Gaps/chỉ báo nhiều trang và
  Go To Page vẫn disabled blocker (không tổng số trang/geometry từng trang; thăm dò GoToPage không
  tác dụng). Properties sửa được, Print preview phong phú, quản lý Styles, view Outline/Draft/Web/
  Split, chiều sâu Design/References/Review và pane/dialog khác để P4c3.
- Placement restore (`Store::in_memory()`), clipboard HTML/RTF giàu định dạng, handoff ngoài Linux
  vẫn để sau như ghi ở ARCHITECTURE §8; blocker P0 vẫn để sau (không claim P0 Go).
- Đường mở/Save As/Export và handoff từ chối thư mục state của app (`<state>/pho-docs` và
  `<state>/pho-docs-new`) để seed không bị ghi đè/xoá qua Save As; state root dùng chung giữ nguyên
  mode hiện có và state root tương đối trong config được resolve thành tuyệt đối.

## 8. Chương trình ngang Word 1:1 (tích hợp review độc lập, 2026-12-21)

**Mục tiêu:** đạt **ngang Microsoft Word desktop 1:1** clean-room về layout, tương tác, chi tiết và flow
(sáng + tối, môi trường tham chiếu cố định) nhưng giữ bản sắc PHO Docs và bảo mật local-first. Sản phẩm luôn
gọi là PHO Docs, không phải Word hay Microsoft Office. **Clean-room A8:** không sao chép asset, icon, logo,
screenshot, template, font, thương hiệu hay code Microsoft; Word chỉ là tham chiếu hành vi/thị giác.
Cloud/account/OneDrive/SharePoint/Copilot/Mail Merge/Macros/VBA/Add-ins mặc định **ngoài phạm vi** trừ khi chủ
dự án ghi quyết định phạm vi riêng; chỉ tương đương local hoặc disabled kèm lý do trung thực (không fake control active).

### 8.1 Tích hợp và sửa review độc lập

Review độc lập (2026-12-21) xem source `811c2e1` với ảnh handoff từ `5c38f69`. Source P5d đã merge hiện là
`be2cd6d`; mọi finding dựa trên ảnh của review phải kiểm lại bằng ảnh mới từ `be2cd6d`/commit cuối. Các điểm sửa chính:

- Source có sẵn và đã kiểm: `cargo test --workspace --offline` → 126 pass (61 test UI tại baseline review; hiện 84 test UI); cached-LO `cpp-check.sh`
  → `SANDBOX_TEST=PASS`, `BRIDGE LOK SMOKE PASS` cho 4 định dạng + sửa/lưu/mở lại + PDF + find/replace +
  table/picture/layout/home gaps + đường âm.
- Danh sách Recent/Pinned của Start đã có trong source (file local riêng tư có giới hạn); ảnh handoff chỉ là
  state mới với một mục.
- DOCX/ODT/RTF/TXT sửa/lưu/mở lại cơ bản đã chứng minh, nhưng fidelity/phân trang DOCX phức tạp chưa — rủi ro
  P0 lớn nhất (bộ P0.1 bắt đầu chốt baseline).
- Thiếu Draw/Mailings/Developer/cloud là quyết định phạm vi đã ghi, không phải tất cả lỗi; thiếu References/
  Review/contextual/Styles/margins/print là blocker backend LOK pinned.
- 89 mục tham chiếu là taxonomy hành vi, không phải 89 ảnh Word khớp; 6 ảnh Word local khác ngôn ngữ/độ phân giải.
  Chưa có baseline Word cố định trực tiếp.
- Print chỉ là PDF preview; Navigation/Outline đọc giới hạn; Styles manage/create blocked; native picker và rich
  clipboard vẫn là memo R3 riêng (chưa duyệt, không thêm dependency).

### 8.2 Giao thức môi trường tham chiếu cố định

Giao thức chi tiết và ánh xạ đúng 45 trạng thái (`start`, 6 tab editor, 11 trang Backstage, 8 trang Options,
3 overlay, 9 dialog, 2 pane, 5 view) nằm ở [DESIGN-POLISH.vi.md](DESIGN-POLISH.vi.md) §7 (English:
[DESIGN-POLISH.en.md](DESIGN-POLISH.en.md) §7). Môi trường tham chiếu: Microsoft Word cho Microsoft 365 desktop
trên Windows 11, English (US), 1920×1080 scale 100%, maximize, Light trước/Dark sau, Print Layout, ribbon mở rộng,
Home active, A4 lề mặc định; ghi build Word, build Windows, display scale, theme, locale và công cụ chụp; phía PHO
ghi commit, build LO cache (`861effc5289d539f15c4c18d1ba8579ffd78728b`), hash font config, OS/locale/scale và viewport.
Script chụp: `scripts/capture-word-reference.ps1` (chỉ máy tham chiếu); so sánh: `scripts/compare-word-screenshots.py`
(hỗ trợ đo, không phải claim pixel-identity).

### 8.3 Tiêu chí nghiệm thu roadmap (P0/P1/P2)

| ID | Hạng mục | Tiêu chí nghiệm thu (từ roadmap độc lập) |
|---|---|---|
| P0.1 | Bộ fixture fidelity + harness **(baseline xong 2026-12-21)** | `fixtures/doc-fidelity/` 12 file gốc (5 nhóm: basic-text DOCX/ODT/RTF/TXT, styles DOCX/ODT, lists DOCX/ODT, tables DOCX/ODT, sections-layout DOCX/ODT) + manifest + `scripts/fidelity-check.py`; mở→tile→render PDF/trang→sửa→undo/redo→lưu→mở lại; kiểm XML/text cấu trúc, header/số trang/kích thước trang PDF, diff pixel golden; test negative; **12/12 pass**, 16 PNG golden, diff 0.0, negative PASS. Cấu trúc chưa hỗ trợ ghi rõ (headers/footers, fields/TOC, link/bookmark, note/comment/revision, equation/shape, ảnh nổi, phân trang dài/hyphenation, file mã hoá/macro). Nối CI là R3 để sau. |
| P0.2 | Phân trang / canvas nhiều trang | Print Layout nhiều trang, page count/geometry thật, page gaps/thumbnail, fixture 20+ trang khớp tolerance đã duyệt; cần backend page API hoặc model. |
| P0.3 | Pháp lý/SBOM (P0 để sau) | TDF SBOM/component manifest + chữ ký pháp lý người; chưa claim P0 Go. |
| P0.4 | Sandbox + package 3 OS | Linux xong; sandbox từng OS macOS/Windows, resource caps, package có license/SHA-256, smoke tay; đổi workflow là R3 riêng. |
| P0.5 | An toàn lưu | Đánh giá atomic exchange/backup (renameat2/renamex_np/ReplaceFileW) với test crash/TOCTOU trên 3 OS, không unsafe/dependency nếu chưa R3. |
| P1.1 | Quy trình Review | Comments, track changes accept/reject, pane review, compare/restrict, spelling bằng API thật; roundtrip fixture + test UI/negative, nếu không thì scope-out rõ. |
| P1.2 | References | TOC, footnote/endnote, header/footer/số trang, citation/caption/cross-ref, symbol/equation; roundtrip fixture + PDF render; chỉ enable khi thật. |
| P1.3 | Tab contextual | Model/callback selection; định dạng Table/Picture/Shape/Chart; tab chỉ hiện khi có selection thật và thao tác roundtrip. |
| P1.4 | Đủ Layout/Paragraph/Link | Margins, Link, FontHeight tuyệt đối, thụt đầu/phải, khoảng cách trước/sau riêng, At least spacing qua probe backend + dialog/test negative. |
| P1.5 | Navigation/Outline/Styles manage | Metadata heading/style/object; nhảy heading/tìm kiếm; test outline 1000 dòng; roundtrip tạo/sửa style. |
| P1.6 | Native file picker (memo R3; chưa duyệt) | Giữ validate path/caps; test chấp nhận/từ chối picker; smoke OS. |
| P1.7 | Rich clipboard (memo R3; chưa duyệt) | HTML/RTF đã sanitize, bỏ ref ngoài/file://, caps, test negative/corpus; không để nội dung active vào tài liệu. |
| P1.8 | Quy trình in | Máy in/bản sao/page range/duplex/collation/thumbnail preview/driver properties qua OS; không fake print; smoke 3 OS. |
| P1.9 | Chi tiết thị giác vòng 2 | Tách shell thành module; chụp Word tham chiếu cố định cho 45 trạng thái; đo chrome/spacing/type/icon/màu/state; titlebar/caption, overflow menu, command palette, độ rộng dialog; tolerance đã duyệt; a11y/contrast pass. |
| P1.10 | Accessibility & reduced motion | Nối preference reduced-motion OS; ma trận state keyboard-first; audit tay screen-reader/high-contrast + test tự động tên/contrast. |
| P2.1–P2.8 | Shell/backstage/options/dialog/status/platform/perf/handoff | Ribbon overflow/collapse/customize đầy đủ; template/recent local phong phú; độ sâu Options; thứ tự/lỗi dialog; loading status trước callback; DPI 100/125/150%/native titlebar/placement (R3 Store); budget perf release; handoff/Window ngoài Linux. |

### 8.4 Quyết định backend và blocker

**Chủ dự án đã ghi nhận quyết định 2026-12-21** ([BACKEND-DECISION.vi.md](BACKEND-DECISION.vi.md),
[en](BACKEND-DECISION.en.md)): **chọn Phương án A** — spike **2–3 ngày làm việc, ưu tiên Linux** đánh giá nâng cấp/vá LOK
hoặc UNO worker allowlist local cho References/Review/contextual/Styles/lề/link/in/phân trang; chỉ nhận nếu qua gate
bảo mật/license/negative test/fixture, nếu không giữ unsupported/disabled (Phương án B dự phòng; Phương án C tự model
không chọn). Không đổi pin/dependency/workflow production trong spike; spike chạy ở branch/worktree riêng
`spike/uno-backend` (không merge, deliverable `docs/BACKEND-SPIKE.en/vi.md` + bằng chứng); mọi thay đổi pin/UNO/R3 sau
này là PR riêng được duyệt. **Loại hẳn khỏi v1:** cloud/account/OneDrive/SharePoint/Copilot, Mail Merge, Macros/VBA,
Add-ins (tương đương local hoặc disabled kèm lý do trung thực, không fake). Native picker, rich clipboard và workflow CI
vẫn là R3 riêng chưa duyệt. Tới khi spike kết luận, LOK pinned 26.8.3.1 vẫn giữ, workflow nâng cao disabled kèm lý do,
blocker pháp lý/TDF P0 vẫn để sau (không claim hoàn thành P0/P5). Thứ tự: đóng băng giao thức tham chiếu + bằng chứng
mới → bộ P0.1 (baseline xong) → spike backend A → canvas nhiều trang → quyết định R3 được duyệt → thị giác vòng 2 →
3 OS/pháp lý → P2.

## 9. Slice UI-first giao diện Office mới (2026-12-21)

**Mục tiêu:** UI/UX Microsoft Word **1:1** (thị giác + tương tác + chi tiết + flow) mọi màn hình, chi tiết nhỏ và flow, clean-room A8 với ngoại lệ đã duyệt Fluent UI System Icons MIT. Tham chiếu (chỉ untracked, không commit/sao chép): ảnh người dùng `office-new-look-2026-12-21.png`, 37 ảnh Microsoft Support + manifest (M01-M12/B01-B06/R01-R02/P01-P04/N01-N03/V01-V03/C01/L01-L06; nhiều ảnh legacy/web/Copilot chỉ tham chiếu bố cục/hành vi, không phải baseline pixel cố định) và independent review pack.

- **Đã làm trong slice:** 5 giao diện Office (Dùng cài đặt hệ thống/Trắng/Xám đậm/Đen/Nhiều màu) lưu bền/áp ngay + repaint; tùy chọn Không bao giờ đổi màu trang tài liệu với biến đổi tile trang tối xác định cho Xám đậm/Đen; Tùy chọn hiển thị dải lệnh (Luôn hiển thị/Chỉ hiển thị thẻ/Tự ẩn) lưu bền; icon Fluent MIT (136 ánh xạ/132 SVG đơn sắc regular/filled, chỉ 8 filled cho toggle active, manifest/commit pin, license/copyright đầy đủ, gate check-icons + self-test, qua craft-ui AppIcons, cộng logo PHO Docs gốc); title/QAT mới (pill AutoSave, QAT, tên/trạng thái, hộp Search bo tròn căn giữa, hồ sơ PHO local, Help, nút caption), thứ tự tab tham chiếu kèm Draw/Design/Mailings/Help với nhóm disabled trung thực, chip Comments/Editing/Catch up/Share (Editing đổi Read/Edit local; cloud disabled trung thực), ribbon card bo góc với Clipboard/Styles card/Voice/Add-ins/Editor placeholder, Backstage/Options/Dialog/Pane/View/Status đồng bộ theme. Giữ i18n vi, AccessKit, bàn phím/tooltip, lý do disabled trung thực, test contrast.
- **Loại khỏi phạm vi:** cloud/Share/account/OneDrive/SharePoint/Copilot, Mail Merge, Macros/VBA, Add-ins vẫn disabled/bỏ trung thực (quyết định v1); backend worker prototype tạm hoãn; không native picker/rich clipboard/đổi CI; blocker pháp lý/TDF P0 vẫn để sau.
- **Gap còn lại (trung thực):** gói tham chiếu 88 ảnh Word 365/Windows 11 cố định đã có untracked (§8.1 DESIGN-POLISH); chín ảnh live PHO đúng 1920×1032 đã commit cho editor/Start White/Black và Options/Find/Replace/Font/Paragraph White, còn chụp lại khớp đầy đủ vẫn follow-up; bo góc cửa sổ OS/Mica và smoke titlebar OS đặc thù ngoài slice này; icon Fluent đơn sắc regular/filled (chỉ 8 filled cho toggle active; không có asset màu); logo PHO Docs gốc thay app mark; command search vẫn panel trên cùng; Backstage/Options/dialog chỉ tập local. §10 DESIGN-POLISH ghi slice Word parity 2 (Options staged, 8 template local, Date modified, dọn status, nhóm Font); không claim pixel-perfect/1:1 hoàn tất.
- **Bằng chứng/test:** 84 test UI (palette/theme/page recolor/contrast AA+AAA/preferences/ribbon display/reveal/icon coverage); `scripts/ui-check.sh` chạy thêm `check-icons.py` + self-test negative; ảnh live 1920×1032 đã commit (xem DESIGN-POLISH §9); chụp đủ 44×2 vẫn follow-up; ảnh baseline P5d light/dark hiện có dưới `docs/images/visual-polish/` (xem README).


**Cập nhật 2026-12-22:** baseline Word Windows thật đã có 88 ảnh (44 trạng thái × White/Black, MANIFEST ở `ChatGPTReview/word-reference/` untracked); đã áp màu White/Black và chiều cao 40/39/98/22 px đo được vào PHO. PR #33 đã merge slice UI-first đầu tiên vào `main` (`d1b9ecc`). Slice Word live-parity bổ sung chụp live 1920×1032 qua `scripts/capture-live-window.py` (XComposite), titlebar tích hợp một thanh với vùng kéo/double-click/resize cạnh và hook review `PHO_DOCS_WINDOW_SIZE`/`PHO_DOCS_CAPTURE_STATE`, Options kiểu Word (dropdown/khối), Search căn giữa, Navigation pane 270 px, ribbon vừa đủ và dọn Start/Backstage; chín ảnh live ở `docs/images/visual-polish/live/`. `DESIGN-POLISH` §8.1/§8.2/§9/§10 ghi khớp/còn khác từng nhóm (icon đơn sắc filled/regular + logo PHO Docs gốc, placeholder local disabled, `Page X` chưa có tổng trang, Options dialog staged, 8 template local gốc/online gap) và follow-up smoke OS/44×2; không claim pixel/1:1.
