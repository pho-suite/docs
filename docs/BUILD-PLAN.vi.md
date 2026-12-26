# Kế hoạch xây dựng PHO Docs

**English:** [BUILD-PLAN.en.md](BUILD-PLAN.en.md)

**Ưu tiên hiện tại:** [Lộ trình UI/UX theo Word](WORD-UX-ROADMAP.vi.md) (DUX0–DUX5) trước khi sửa các tính năng tiếp theo.

**Cập nhật:** 2026-12-21. **Trạng thái:** kế hoạch; đã có scaffold P1, P2 slice 1–3c và P3 slice a/b/c (ribbon Home/đồng bộ/key tip/context menu/đếm từ+zoom; chọn bàn phím modifier, fallback AccessKit Text mode, menu Cửa sổ/nhiều đường dẫn; Tìm/Thay thế và handoff chỉ Linux) và P4 slice a (UI-PLAN, command registry/UI trung thực, tài liệu trống mới, pane Điều hướng/Kiểu, Ngắt trang, xem trước PDF) và P4 slice b1 (Chèn bảng/ảnh, Layout Orientation/Size, lỗ hổng Home, Ruler từ geometry trang thật), P4 slice b2 local (command search, lưu bền QAT/recent/pinned/ngôn ngữ/ruler, collapse/cuộn ribbon, slider/preset zoom, gallery/preview mẫu local, Inspect tài liệu, bộ Options đầu tiên) và P4 slice c1 (bằng chứng thăm dò LOK cache, snapshot Version History local, chỉ báo/toggle AutoSave, Options Proofing/Customize Ribbon/Trust Center, view Read/Focus) và P4 slice c2 local (thước dọc, mini toolbar vùng chọn, Paste options text thuần, dialog Word Count, dialog Font/Paragraph cơ bản, blocker trang/GoTo trung thực + checklist parity) và P4 slice c3 đóng parity UI (view Outline/Draft chỉ đọc có giới hạn trung thực; Web Layout/Side-by-Side/Split disabled blocker; memo quyết định R3) đã có; gate P2 được chấp nhận kèm nợ đã ghi; gate P3 có bằng chứng; P4 gate đề xuất chấp nhận kèm blocker/debt đã ghi; P5a (bundle font đã audit, config app-font-only fail-closed, baseline a11y/hiệu năng) và P5b Linux (sandbox lõi Landlock/seccomp, RLIMIT_FSIZE, theo dõi RSS/hạn mức session, chặn input sau dialog recovery) và P5d tinh chỉnh giao diện clean-room (token/icon/ribbon/QAT/status gọn/canvas/Backstage/Options/ảnh chụp) xong; sandbox macOS/Windows chưa triển khai/test ở đây (blocker, không giả) và P5c đóng gói/smoke 3 OS dự kiến.
**Ghi chú P1 (2026-12-20):** công việc scaffold P1 bắt đầu khi P0 tạm gác với các blocker review
cuối còn mở (SBOM/component manifest TDF + ký duyệt pháp lý của người; xem P0-SPIKE §7.1). Không
tuyên bố P0 Go. **Ghi chú P2 (2026-12-20):** slice 1–2 (protocol, supervisor, bridge profile hardening,
allowlist/arg schema `.uno:*`, LOK open/tile/input/save/PDF), slice 3a (Rust engine safe
open/save/SourceChanged/recovery) và slice 3b (shell Office-style clean-room dựng trong
`crates/ui-egui`, Backstage điều hướng File, Quick Access Toolbar + khung ribbon tab, một viewport
mỗi tài liệu qua `WindowList`/`WindowMenu`, tile canvas, relay input/IME, lệnh allowlist, Lưu/Lưu
thành/Xuất PDF, luồng đóng dirty, cảnh báo SourceChanged/recovery/crash) đã làm. Quyết định A8
(2026-12-20): toàn bộ UI theo Microsoft Office desktop clean-room, PHO Docs tự dựng thành phần
bằng primitive craft-ui/theme; không theo Typeset, không asset Microsoft hay copy thành phần.
Slice 3b là vertical slice nguyên mẫu: lưới tối đa 12 tile/nhãn trang 1/1/từ tạm, gọi engine
đồng bộ; lệnh ribbon đầy đủ/đếm từ thật/navigation pane còn ở P3. Slice 3c (2026-12-20) thêm Copy/Cut/Paste text qua clipboard OS (vùng chọn chạm trần
256 KiB bị từ chối; paste cap 1 MiB/NUL; không đọc/nhận HTML/RTF), dialog Recovery Restore/
Discard/Keep, tự restart core với breaker 2 lần, lưu/xuất TXT UTF-8 (BOM) qua filter LOK
`txt`/`UTF8` kiểm lại trong Rust, và cập nhật source session sau khi lưu. Nợ P2 còn lại: lọc
clipboard HTML/RTF cần backend clipboard R3; cap vùng chọn/paste; gọi engine đồng bộ; lưới 12
tile/trang 1/1/từ placeholder; overwrite rename fallback. Blocker cuối P0 vẫn mở (chưa claim
P0 Go). PHO Docs là ứng dụng văn phòng xử lý văn bản cho PHO Suite: lõi xử lý là **LibreOffice**, giao diện (UI/UX) viết bằng
**Rust**, bố cục và hành vi theo **Microsoft Office** (clean-room). Quy trình làm việc ở
[SECURE-SDLC.vi.md](SECURE-SDLC.vi.md); kiến trúc và luồng dữ liệu ở
[ARCHITECTURE.vi.md](ARCHITECTURE.vi.md); threat model và bất biến ở
[SECURITY.vi.md](SECURITY.vi.md). Mọi đường dẫn và công cụ dưới đây là dự kiến, ghi lại khi có
mã nguồn.

## 1. Mục tiêu và phạm vi

- Ứng dụng desktop local-first, đơn người dùng, Linux trước rồi macOS/Windows; tên hiển thị
  **PHO Docs** (id kỹ thuật `pho-docs`).
- Mở, sửa, lưu tài liệu trên lõi LibreOffice: ODT là định dạng gốc; DOCX/RTF/TXT nhập và xuất.
- UI/UX bằng Rust trên egui fork của storytold + `craft-ui`/`craft-theme`/`craft-i18n`: Backstage
  (File), ribbon tab, Quick Access Toolbar, thanh trạng thái, contextual tab, key tips, phím tắt
  như Microsoft Office.
- Dữ liệu local; không tài khoản, không cloud; không dùng mạng khi người dùng chưa xem và xác
  nhận; **macro luôn tắt**; không tự xoá dữ liệu (ghi atomic, recovery draft).
- License: mã PHO Docs là `MIT OR Apache-2.0` (A5).
- **Ngoài phạm vi v1:** cộng tác realtime/cloud, tài khoản, macro/VBA/extension, bản web/mobile,
  Mail Merge, AI (mở lại sau qua `craft-ai-core`), telemetry, auto-update, tự tải external link/
  đối tượng nhúng khi mở tài liệu, nhiều tiến trình UI cùng lúc.

## 2. Kiến trúc

Thành phần, luồng dữ liệu, lưu trữ ở [ARCHITECTURE.vi.md](ARCHITECTURE.vi.md); bất biến và abuse
case ở [SECURITY.vi.md](SECURITY.vi.md); risk class và threat-check ở
[SECURE-SDLC.vi.md](SECURE-SDLC.vi.md); thư viện ở [LIBRARIES.vi.md](LIBRARIES.vi.md).

Quyết định đã duyệt (2026-12-17/18, chi tiết ở [ARCHITECTURE.vi.md](ARCHITECTURE.vi.md) §7):

- **A1:** LOK nhúng qua tiến trình cầu nối C++ `pho-docs-core` (MIT OR Apache-2.0, wrap LOK
  MPL-2.0), IPC stdio; Rust không `unsafe`.
- **A2:** đóng gói runtime LibreOffice mặc định; chỉ nhận bản hệ thống khi khớp phiên bản ghim
  (kèm kiểm tra đường dẫn/toàn vẹn binary).
- **A3:** ghim một phiên bản LibreOffice/LOK; handshake từ chối phiên bản lệch.
- **A4 (chốt lựa chọn core 2026-12-20):** mỗi tài liệu một cửa sổ native kiểu Office; một tiến
  trình `pho-docs-core` cho mỗi cửa sổ tài liệu mở (chỉ xem lại pool nếu đo lường biện minh; P0
  thử nhiều tài liệu trong một tiến trình LOK).
- **A5:** mã PHO Docs `MIT OR Apache-2.0`; không link GPL/LGPL/AGPL vào mã dự án; runtime
  LibreOffice đóng gói theo audit P0 (loại thành phần GPL, LGPL link động + notice + nguồn,
  notice/source notice MPL/CPL/CC-BY-SA/BSD/ICU/Apache/OpenLDAP theo P0-SPIKE §7).
- **A6 (sửa 2026-12-20):** chỉ dùng font bundle đã audit dưới OFL 1.1 hoặc Apache-2.0; LibreOffice
  chạy application-font-only với `SAL_NON_APPLICATION_FONT_USE=1` +
  `FONTCONFIG_FILE=<install>/share/fonts/pho-fonts.conf` (không dùng cũng không reject font hệ
  thống; opt-in font hệ thống sau này là quyết định riêng). Bundle kế hoạch (baseline cache P0): Noto Sans Symbols
  2/Symbols/Math, Noto Sans, STIXGeneral; font tương thích Office thêm sau (Selawik, Carlito,
  Liberation 2.x, Caladea ghim release và license khớp) cần license text, copyright notice, tuân
  thủ reserved name, release + checksum; không bao giờ font Microsoft proprietary hay GPL/LGPL/AGPL.
- **A7:** dùng `craft-window` song song với viewport eframe/winit cho một cửa sổ native mỗi tài
  liệu (chính sách khung `ui`, bookkeeping `WindowList`/`WindowMenu`, menu native macOS `appkit`,
  khôi phục vị trí; nó không tạo cửa sổ); dự kiến xuyên P1–P3.

## 3. UI/UX theo phong cách Microsoft Office

- **Bố cục:** Backstage (File: New, Open, Info, Save, Save As, Print, Export PDF, Options, Recent),
  Quick Access Toolbar, ribbon tab **Home, Insert, Layout, References, Mailings (sau), Review,
  View**, contextual tab (Table Design/Layout, Picture Format…), thanh trạng thái (số trang, đếm
  từ, ngôn ngữ, zoom), Navigation pane, Comments/Track changes pane, context menu.
- **Hành vi:** ribbon thu gọn được, key tips (Alt), ScreenTips, phím tắt như Office (`Ctrl+B/I/U`,
  `Ctrl+Z/Y`, `Ctrl+S`, `Ctrl+F/H`, `Ctrl+P`, `F7`…), toggle ribbon đồng bộ hai chiều với trạng
  thái tài liệu.
- **Clean-room:** giống về bố cục và hành vi chức năng, **không** sao chép tài sản/font Microsoft
  proprietary — không icon, logo, font proprietary Microsoft, ảnh, màu hay nhãn đặc trưng
  Microsoft; font OFL 1.1/Apache-2.0 theo A6 (vd Selawik) được phép; icon SVG gốc qua `craft-ui`,
  màu/typography bằng token `craft-theme`; không dùng chữ "Office"/"Microsoft" trong tên sản phẩm
  hay UI. Rà tên/tài sản trong `docs/feature-names.md` (dự kiến ở P1, trước khi đưa chuỗi/icon UI
  vào).
- **Ngôn ngữ:** tiếng Anh + tiếng Việt qua `i18n::t`, catalog `craft-i18n`; chuỗi thiếu dịch trả
  về tiếng Anh.
- **Accessibility:** mọi control có AccessKit name, điều hướng bàn phím toàn bộ Backstage/ribbon/
  hội thoại, contrast đạt ở cả hai theme. Vùng canvas: P0 kiểm tra LOK có trả accessible tree/text
  không; nếu không, chốt hợp đồng fallback chữ tối thiểu (AccessKit text + điều hướng bàn phím)
  trước khi tuyên bố đạt.

## 4. Bảo mật và tuân thủ

Bất biến, bề mặt mối đe dọa và abuse case ở [SECURITY.vi.md](SECURITY.vi.md); risk class và 4 câu
threat-check ở [SECURE-SDLC.vi.md](SECURE-SDLC.vi.md).

- Thay đổi **R2** của dự án: IPC/cầu nối LOK, supervisor/profile, lưu trữ người dùng, đóng gói.
- Thay đổi **R3**: pin dependency/rev/LOK manifest, CI/release (chỉ human, PR riêng).
- Audit license LibreOffice + thành phần đi kèm ở P0; loại thành phần GPL khỏi runtime đóng gói;
  quản lý LGPL (link động + notice + nguồn) và notice/source notice MPL/CPL/CC-BY-SA/BSD/ICU/Apache/OpenLDAP theo P0-SPIKE §7 (A5). Font bundle A6 (sửa 2026-12-20): chỉ font bundle OFL 1.1/Apache-2.0 đã audit kèm license text, copyright notice, tuân thủ reserved name, ghim release + checksum; LibreOffice chạy application-font-only qua `SAL_NON_APPLICATION_FONT_USE=1` + `FONTCONFIG_FILE=<install>/share/fonts/pho-fonts.conf` (không dùng cũng không reject font hệ thống; opt-in sau này là quyết định riêng); không bao giờ font Microsoft proprietary hay GPL/LGPL/AGPL.

**Ghi chú P4 slice b1 (2026-12-21):** Chèn bảng dialog (hàng×cột 1..20; schema canonical
`.uno:InsertTable` Columns/Rows; smoke kiểm bảng ODT) và Chèn ảnh (đường dẫn local → engine
`Session::import_image` validate regular/không symlink/không FIFO/≤10 MiB PNG/JPEG/GIF/BMP, copy
vào session riêng dạng `image-N.ext`; schema `.uno:InsertGraphic` FileName validate đường dẫn ảnh
session canonical; smoke kiểm ảnh nhúng ODT/PDF). Link/Hyperlink và Cover/Blank Page vẫn disabled
có lý do (LOK chỉ có dialog tương tác / P4c). Layout Orientation Portrait/Landscape (`.uno:Orientation` `isLandscape` boolean strict giữ cỡ
giấy; UI track size/orientation và re-apply orientation sau khi đổi size) và Size
A4/A5/Letter/Legal (`AttributePageSize` PaperFormat 4/5/8/9 schema chặt) kiểm bằng styles ODT và PDF MediaBox; lề/lệnh margin chỉ có dialog tương tác trong LOK
ghim → disabled kèm blocker; Columns/Breaks/Hyphenation disabled P4c. Lỗ hổng Home: RightPara,
Increment/DecrementIndent, HangingIndent, ParaspaceIncrease/Decrease, SpacePara115/2 (1.15/Double;
đã có Single/1.5), SubScript/SuperScript, ResetAttributes xoá định dạng, ControlCodes dấu định dạng
với state callback; cỡ chữ tuyệt đối FontHeight, FirstLineIndent/RightParaMargin, spacing trước/sau
riêng và At least line spacing vẫn disabled kèm blocker. Ruler UI (View toggle) vẽ geometry trang
thật từ `LOK_CALLBACK_DOCUMENT_SIZE_CHANGED` (cập nhật kích thước/tile) và dải lề chỉ từ
`RULER_UPDATE` khác 0; không handle/kéo lề giả. C++ bridge bảo vệ vector callback dùng chung bằng
mutex (sửa race callback/save thấy dưới ASan). Test: schema/ca âm cho mọi lệnh mới/đường dẫn ảnh,
engine import_image symlink/FIFO/quá cỡ/sai đuôi/rỗng/trong state, UI hành động/dialog/layout/ruler/
callback, smoke LOK cache bảng/ảnh/A4/A5/Letter/Legal landscape/portrait roundtrip (gồm
Landscape→Letter/A5/Legal, Portrait→A5→Landscape→A5 giữ size, A5/Legal portrait) kiểm MediaBox
ODT+PDF orientation/kích thước, marker Home/Double spacing/ResetAttributes/ControlCodes, chuyển
tiếp event selection, validate đường dẫn ảnh trước/dọn ảnh khi InsertGraphic lỗi, Ruler clear/
repaint. Blocker/nợ: Link, lề, cỡ chữ tuyệt đối, thụt đầu/phải, spacing trước/
sau riêng, At least line spacing, native picker/Options/Info/Print phong phú/Styles manage P4c,
References/Review/view/pane/dialog P4c, không thêm dependency. **Ghi chú P4 slice b2 local (2026-12-21):** command palette (nhãn registry/nhãn dịch/phím tắt/lý do disabled, tách Ctrl+F), QAT thêm/bỏ/reset lưu 0600 (tối đa 12), ribbon collapse + cuộn ngang, slider zoom và preset từ canvas thật, recent/pinned lưu bền (tối đa 20), gallery/preview mẫu local chỉ từ file thường `sample/p0`, Inspect tài liệu, Properties/Version History disabled trung thực và Options đầu tiên (General/Display/Save/Language/Keyboard+QAT) với trang còn lại disabled; `state.rs` dùng Unix dir 0700/file 0600 atomic temp+rename (nền tảng khác dùng ACL state; cứng hoá ACL Windows để sau), cap 16 KiB, từ chối symlink/quá cỡ + kiểm dev/inode sau mở, đường dẫn tuyệt đối không `./..`/control và giữ khoảng trắng, sentinel QAT rỗng, QAT chỉ hành động được, ngân sách payload, lưu trước commit kèm status/rollback, ứng viên đường dẫn mẫu runtime với fallback build; để P4c: snapshot version, sửa metadata, print/pages sâu hơn, styles manage, cover/blank, format painter, dialog, native picker (không thêm dependency ở đây), đếm vùng chọn/proofing, khoảng trang/multi-page. **Ghi chú P4 slice c1 (2026-12-21):** thăm dò capability LOK cache 26.8.3.1 ghi ở UI-PLAN/ARCHITECTURE (36 lệnh ứng viên kiểm bằng hash nội dung ODT lưu; chỉ TrackChanges RecordChanges=true bật ghi nhận, không có cách tắt phi tương tác; không tác dụng với TOC/footnote/endnote/header/footer/số trang/bookmark/xref/symbol/equation/spell/comments/compare/restrict/GoToPage/Cover/Blank/FormatPainter/Styles; không có callback proofing hay đếm vùng chọn). Version History local dưới `<state>/pho-docs/versions/doc-<hash>/` (Unix 0700/0600, file O_EXCL bất biến, 64 MiB/file, mới nhất 10/tài liệu và tổng 50, chỉ prune snapshot app-owned cũ, từ chối symlink/control/traversal + kiểm dev/inode sau mở; khôi phục thành bản sao create_new cạnh gốc và mở cửa sổ mới, không ghi đè gốc sau SourceChanged) cùng preference chỉ báo/toggle tự lưu khôi phục local và các trang Options local (Proofing disabled trung thực/không mạng, Customize Ribbon ẩn/hiện tab khác Home lưu bền, Trust Center thông tin bảo mật local, Advanced/Add-ins disabled kèm lý do) và view Read/Focus (canvas/chrome chỉ đọc hoặc ẩn chrome vẫn sửa; Outline/Draft sau đó làm ở P4c3 dạng view chỉ đọc có giới hạn; Web/Split vẫn disabled blocker). Test: cap/prune/symlink/restore không ghi đè versions, autosave/ẩn tab state, UI Save snapshot/autosave off-on/Read-Focus/ẩn tab/Options, smoke LOK cache xanh; không thêm dependency.

**Ghi chú P4 slice a (2026-12-21):** Blueprint tương đương clean-room (`docs/UI-PLAN.en.md`/`.vi.md`)
bao phủ đủ bản đồ màn hình/trạng thái tham chiếu (Start/Home ST-01..08, Backstage BK-01..13 +
trang con Options, Editor ED-01..16, toàn bộ tab ribbon/contextual, pane PN-01..14, dialog/menu
§9, view VW-01..09, trạng thái review/quyền, ma trận trạng thái/a11y §12), ma trận tương đương
đủ nhóm lệnh, hành vi UX kiểu Word (Backstage toàn cửa sổ, ribbon group/dialog launcher, QAT, key
tip Alt, command search, context menu/mini toolbar/Paste options, formatting marks, ruler, dock
pane, title/AutoSave/Start), tương đương local-first/disabled trung thực cho cloud/account/add-in/
macro/AI/mạng và lộ trình P4a/b/c + Phase A/B/C đã chia lại. Gói nghiên cứu chỉ dùng hành vi;
không copy screenshot/tài sản/nhãn/thương hiệu. `crates/ui-egui/src/commands.rs` mô hình metadata
tab→group→command, availability + tooltip lý do, metadata/dispatch phím tắt và hook chọn
contextual; QAT/ribbon/Backstage nav render từ đó. Options và lệnh dự kiến (chèn
bảng/ảnh/liên kết, Layout lề/hướng/cỡ, References/Review, Ruler, contextual tab) disabled kèm lý
do, không giả hoạt động. Tài liệu mới trống dùng seed RTF private (`<state>/pho-docs-new/`,
0700/0600, không symlink), untitled tới khi Save As, dọn seed. Navigation Pane đọc chữ giới hạn
≤256 KiB làm dàn ý chỉ đọc (không nhảy tiêu đề LOK), Styles Pane áp kiểu trong allowlist, Insert
Page Break gửi `.uno:InsertPagebreak` (allowlist strict không-args; smoke kiểm
`fo:break-before="page"`), Print preview xuất PDF thật vào state và dọn khi đóng (hộp thoại máy in
OS để sau). Test: registry availability/phím tắt/contextual, quyền seed trống/Save As/dọn, giới
hạn pane/refresh, dọn preview, ngắt trang dirty, smoke bridge RTF trống + ngắt trang + args/
lệnh bị cấm. Nợ/blocker: in OS, chèn bảng/ảnh/liên kết, Layout cơ bản, Ruler, pane/view sâu hơn
P4b/c.

Lộ trình P4 theo UI-PLAN §6: P4a nền tảng + lỗ hổng Phase A; P4b Home/Insert/Layout/Design/Print
cơ bản; P4c References/Review/Options/Help/contextual/pane/dialog/view với tiêu chí parity và ma
trận trạng thái; P5 cứng hoá/đóng gói; P6 phát hành. Cloud/collab thật, add-in, macro/VBA, dịch
mạng và AI vẫn disabled/tương đương local (cần quyết định mở scope riêng).

**Ghi chú P3 slice c (2026-12-21):** Tìm/Thay thế dùng LOK `.uno:ExecuteSearch` với schema chặt
SearchString/Backward/ReplaceString/Command (2 thay current, 3 thay tất cả). Ctrl+F/H mở find bar;
Enter/Shift+Enter tới/lùi, Escape/Close đóng; Replace tự tìm tiếp khi cần; thay thế đánh dấu dirty.
LOK không trả số lượng match nên UI chỉ hiện Match found/No matches/Replaced 1 match/Replaced all
matches (không bịa count). Handoff chỉ Linux (`#[cfg(target_os = "linux")]`, nền tảng khác
biên dịch không có module) tại `<state>/pho-docs/handoff.sock`: dir 0700/socket 0600 kiểm
owner+mode, uid fail-closed qua `/proc/self`, file lock std `handoff.lock` tuần tự hóa bind/dọn stale, poll nonblocking tăng dần, cap 16 KiB trước khi
cấp phát, từ chối frame hỏng/quá trần/sai protocol, path tuyệt đối UTF-8/regular/không symlink
tổ tiên/đuôi hợp lệ/không nằm trong state, dọn socket cũ, tiến trình thứ hai gửi rồi thoát;
handoff ngoài Linux và kiểm peer credential để sau (không libc/unsafe).
Gate P3: UI headless tests, smoke bridge LOK cache (mở, IME tiếng Việt, format Home, tìm/thay
có/không dấu, lưu/mở lại ODT/PDF/TXT), smoke 2 cửa sổ + handoff (tiến trình 2 exit 0, 2 session),
kiểm chéo nền tảng khác (`cargo check --target x86_64-pc-windows-gnu`, handoff Linux bị loại).
Find bar chỉ chặn event chữ/phím khi field đang focus; shortcut/pointer canvas vẫn hoạt động và
Escape đóng find không lọt xuống canvas. Handoff poll nonblocking đọc tăng dần/có deadline, từ
chối symlink tổ tiên và path không UTF-8. Nợ còn lại: placement restore `Store::in_memory()` (R3
upstream), rich HTML/RTF clipboard (R3), callback style/list không phát bởi LOK ghim, ribbon
tab/navigation khác P4, handoff ngoài Linux, smoke 3 OS.

**Ghi chú P3 slice b (2026-12-21):** protocol `Key` thêm cờ Shift/Ctrl/Alt validate 0..=7 và
key_code gốc 0..=0x0FFF; bridge map modifier sang bit VCL KeyCode, smoke kiểm Shift+End và từ
chối modifier/key sai. Canvas có fallback AccessKit Text mode (nhãn dòng chỉ đọc +
Lên/Xuống/Page/Home/End/Escape; SelectAll ≤256 KiB; test cây AccessKit headless). Mỗi cửa sổ có
menu Cửa sổ (WindowMenu/focus), CLI nhận nhiều đường dẫn, test Workspace đóng một cửa sổ không
ảnh hưởng cửa kia. Checklist: bàn phím/key tip/context menu/Text mode; AccessKit name control
mới/dòng; contrast chỉ qua theme token (raw-colour guard); không thêm dependency. Handoff P3c;
placement restore vẫn in-memory.

**Ghi chú P3 slice a (2026-12-20):** ribbon Home nối lệnh qua schema `.uno:*` chặt trong cầu
nối C++ (lệnh không args, toggle boolean, tên font an toàn, màu số, Grow/Shrink), parse state
callback hai chiều + đếm từ/trang, key tip Alt (F/H/I/L/R/E/V), context menu clipboard chuột phải
và zoom reset/in/out. Test: UI headless state/toggle + smoke LOK cache cho Bold/Italic/Underline/
Strikeout, font, màu chữ/nền, căn giữa, giãn dòng 1.5, Grow, style Title/Standard/Heading 1, list bullet/số, lưu ODT/PDF và
ca âm schema/allowlist. Đã làm ở slice b: chọn Shift+mũi tên/Home/End, fallback AccessKit Text mode, menu Cửa sổ và
nhiều đường dẫn; còn để sau: RightPara/SpacePara2/RemoveBullets/SpacePara115/DefaultNumbering/
FontHeight tuyệt đối (LOK crash/không tác dụng trong smoke), bỏ list, placement restore (R3
memory store), handoff ngoài Linux, tab ribbon/navigation khác P4.

## 5. Lộ trình

| Phase | Nội dung | Gate / xong |
|---|---|---|
| **P0** Nghiên cứu & spike | Trên Linux có display: chọn phiên bản LibreOffice/LOK ứng viên (khởi điểm LibreOffice 26.8.3, ghi số + checksum) và tài liệu mẫu gốc ODT/DOCX/RTF/TXT có checksum; chứng minh load, `getTileMode()` + `paintTile` (đúng BGRA/RGBA), `postKeyEvent` + `postWindowExtTextInputEvent` với IME tiếng Việt (Telex/VNI) + callback caret/surrounding-text, `postUnoCommand` + allowlist `.uno:*`, state callback, lưu vào thư mục session + xuất PDF, clipboard, accessible tree (hoặc chốt fallback chữ); thử nhiều tài liệu trong một tiến trình LOK; đo latency; kiểm kê license/third-party; khảo sát đóng gói 3 OS, sandbox có chặn mạng, lọc env, cơ chế sandbox Windows (Job Object + AppContainer/Restricted Token), nhận dạng file cho `SourceChanged` trên Windows. | Go nếu: load đủ 4 định dạng mẫu, tile đúng định dạng, gõ tiếng Việt qua IME, lưu–mở–xuất PDF không mất dữ liệu, kill/restart lõi được, SBOM/legal review cuối sạch theo font policy A6 (bundle font mã nguồn mở tương thích Office đã audit dưới OFL 1.1/Apache-2.0, không font Microsoft proprietary hay GPL/LGPL/AGPL) cho tập LibreOffice tối thiểu Linux tạm thời (không có GPL/AGPL trong bundle; LGPL dynamic-link + notice + source, bỏ connector MariaDB theo 1A (không relink; P0-SPIKE §7.2); notice MPL/MPL-1.1/CPL/CC-BY-SA 3.0/BSD/ICU/MIT-style/OpenLDAP và thông báo nguồn, Apache-2.0 NOTICE); thiếu điểm chặn → xem lại UNO hoặc giảm phạm vi. Báo cáo spike + ghi quyết định vào ARCHITECTURE |
| **P1** Scaffold & gate | Workspace Rust theo mẫu Typeset (egui fork storytold + craft-libs rev ghim, `cargo-deny`); `scripts/ui-check.sh`, `scripts/security-check.sh`; CI; `.github/pull_request_template.md`, CODEOWNERS; cập nhật `CLAUDE.md`, docs map; `docs/feature-names.md` cho tên/tài sản clean-room; launcher truyền `SAL_NON_APPLICATION_FONT_USE=1` + `FONTCONFIG_FILE=<install>/share/fonts/pho-fonts.conf` (A6 application-font-only); UI shell: shell eframe với `craft-window` (A7 chính sách khung); lưu vị trí và test âm tính của nó qua `pho_window::restore::Store` đã vá từ rev craft-libs mới (điều kiện tiên quyết R3; `Store::in_memory()` tới lúc đó; test: symlink/FIFO/reparse, chủ sở hữu/mode, trần đọc/ghi, dọn temp cũ, key mờ, DACL), Backstage, ribbon khung, thanh trạng thái, theme, i18n. | R2/R3 qua PR riêng, gate xanh; mở app thấy shell; tích hợp Store đã vá và test âm tính `window.json` xanh |
| **P2** Lõi tài liệu | Framing + protocol IPC; supervisor/tìm LibreOffice (kiểm toàn vẹn bản hệ thống) + profile theo instance `<state>/pho-docs/lo-profile/<id>/`; allowlist `.uno:*` + schema args trong cầu nối; spawn với env allowlist (ARCHITECTURE §5) + pin `TMPDIR`/`TEMP`/`TMP`/`HOME`/`XDG_*` vào session, truyền `SAL_NON_APPLICATION_FONT_USE=1` + `FONTCONFIG_FILE=<install>/share/fonts/pho-fonts.conf` (A6 application-font-only; không dùng/reject font hệ thống); build C++ + clang-tidy/clang-format + gate ASan/UBSan trong `security-check.sh`/CI; mở/lưu ODT/DOCX/RTF/TXT theo [ARCHITECTURE.vi.md](ARCHITECTURE.vi.md) §3.1/§3.3 (mở đường dẫn trước, copy session, file tạm `O_EXCL` 0600 + `fsync`, publish có điều kiện, `SourceChanged`); A4 đã duyệt 2026-12-20: một core mỗi tài liệu; một cửa sổ native mỗi tài liệu qua viewport eframe/winit, ghi vào `WindowList` của `craft-window` (A7); tile theo `getTileMode()`; phím/chuột + `postWindowExtTextInputEvent`; undo/redo, clipboard (theo SECURITY §4), dirty; autosave + recovery theo ARCHITECTURE §3.3/§4 (cầu dao crash, trần tổng; tắt autosave chỉ ngừng tạo draft mới; draft chỉ xoá sau lưu thành công/xác nhận bỏ; vượt trần từ chối draft mới + cảnh báo, không tự đuổi); test dương/âm: IPC hỏng/quá trần, pipe deadlock, crash giữa lưu, core hang, clipboard HTML/RTF, zip/XML bomb, `SourceChanged` TOCTOU, swap đích sau bước kiểm tra/trong lúc ghi temp, file tạm dựng sẵn/symlink, env allowlist, hạn mức session/recovery. | Roundtrip mở–sửa–lưu không mất dữ liệu; tài liệu mở trong cửa sổ native riêng; test âm tính xanh; macro/Java-Python scripting/`file://`/DDE/OLE/hyperlink không tự chạy; gate C++ xanh |
| **P3** UX soạn thảo kiểu Office (slice a/b/c xong; gate P3 xanh kèm nợ) | Home ribbon chạy thật (font, cỡ, B/I/U/S, màu, highlight, căn lề, list, styles gallery, line spacing, toggle đồng bộ trạng thái); chọn/caret; IME tiếng Việt; tìm/thay thế; zoom, đếm trang/từ; phím tắt + key tips; context menu; hoàn thiện phiên đa cửa sổ (mỗi tài liệu một cửa sổ qua viewport eframe/winit, `WindowList`/`WindowMenu`/khôi phục của `craft-window` (A7), chuyển file cho tiến trình UI đang chạy) + test kênh handoff (quyền socket/DACL, khung quá trần, đường dẫn traversal/symlink); fallback chữ cho canvas (AccessKit text + điều hướng bàn phím). | Checklist keyboard/AccessKit/contrast đạt; UI test headless; smoke test đa cửa sổ (cửa sổ thứ hai, Window menu, khôi phục); demo soạn văn bản |
| **P4** Ribbon đầy đủ (P4a nền tảng + P4a + P4b1 Chèn bảng/ảnh/Layout Orientation/Size/lỗ hổng Home/Ruler xong; P4b2 local shell/Start/Options xong; P4c1 thăm dò/snapshot local/autosave/options/Read-Focus xong; P4c2 local thước dọc/mini toolbar/paste text thuần/WordCount/dialog Font-Paragraph xong; P4c3 view Outline/Draft chỉ đọc xong và Web/Side/Split disabled blocker; Link/lề/properties/References-Review/Styles/Cover-Blank-FormatPainter/page-gaps-GoTo blocked từ thăm dò; memo R3 native picker/rich clipboard) | Insert (bảng, ảnh, link, ngắt trang, đầu/chân trang, ký hiệu), Layout (lề, hướng, cỡ, cột), References (TOC, footnote/endnote), Review (spelling, track changes, comments), View (ruler, navigation, views); contextual tabs; in qua PDF + luồng in OS/Rust, xuất PDF. | Mỗi tab có test + đối chiếu hành vi; preview/xuất PDF đúng; blocker in OS ghi rõ |
| **P5a** Bundle font + nối app-font-only + baseline a11y/perf (xong) | Bundle 5 font A6 OFL nguyên bản dưới `packaging/fonts/` kèm license/copyright/reserved/SHA256SUMS và `scripts/check-fonts.py`; resolve launcher+core install/dev-cache, `SAL_NON_APPLICATION_FONT_USE=1` + `FONTCONFIG_FILE` tường minh, fail-closed khi thiếu/symlink config; audit AccessKit/focus/keyboard/contrast + Escape thoát view phụ; đo baseline cached-LO/UI headless và ngân sách đề xuất trong PERF. | Gate hash font + test âm đường dẫn/config + smoke cached-LO; blocker pháp lý P0/TDF vẫn để sau |
| **P5b** Sandbox + resource caps (Linux xong; OS khác blocked) | Sandbox lõi Linux fail-closed (`core/src/sandbox.hpp`: Landlock allowlist filesystem, seccomp BPF chặn mạng, `PR_SET_NO_NEW_PRIVS`) trước `lok_init_2`; supervisor mặc định theo dõi RSS 2 GiB (`VmRSS`, 50 ms; không dùng cgroup `memory.max` vì không giả định delegation không đặc quyền), `RLIMIT_FSIZE` 1 GiB mỗi file qua `PHO_DOCS_MAX_FILE_BYTES`, hạn mức session/profile 2 GiB (kill process group lõi, không kill UI; giới hạn 0 fail closed); timeout/dọn nhóm và chặn canvas sau dialog recovery; test âm/dương. Sandbox macOS seatbelt `deny network` và Windows Job Object + AppContainer/Restricted Token chưa triển khai/test ở đây (blocker, không giả). | Test C++ sandbox negative/positive + RLIMIT_FSIZE, test Rust supervisor memory/quota/fsize/hang/zero-limit, smoke cached-LO với env sandbox, app smoke thật (`NoNewPrivs: 1`/`Seccomp: 2`); ngân sách RSS/frame release + kiểm tay 3 OS vẫn thuộc P5c |
| **P5d** Tinh chỉnh giao diện (xong) | Đặc tả/audit thị giác clean-room ở `docs/DESIGN-POLISH.en/vi.md`; token sáng/tối ngữ nghĩa + test contrast WCAG AA, typography/khoảng cách Inter, icon vector tự vẽ cho mọi lệnh/Backstage/status, nhóm ribbon kiểu Office gọn/QAT/titlebar/tab, workspace xám + card trang trắng/shadow/lề/ruler, card Start/Backstage/Options, pane/view/dialog/status có style, lưu Office theme/màu trang/hiển thị dải lệnh, 90 ảnh app gốc P5d sáng/tối. | 85 test UI + kiểm raw-colour/contrast/i18n, `./scripts/security-check.sh`, app smoke cached-LO thật; khoảng trống còn lại (overflow Office, search nổi, page gaps là tính năng, titlebar OS, reduced-motion, audit tay 3 OS/a11y) ghi DESIGN-POLISH §5 |
| **P5c** Đóng gói 3 OS (dự kiến) | Đóng gói 3 OS kèm license/attribution/`THIRD-PARTY-LICENSES.txt`/SHA-256 (loại thành phần GPL, notice LGPL/MPL-2.0), workflow R3 PR riêng, smoke tay 3 OS, audit tương phản/a11y thủ công, gate hiệu năng release. | Release smoke đạt trên 3 OS; người duyệt workflow/packaging R3 |
| **P6** Preview phát hành | Workflow release (R3 riêng), tag `v0.1.0-preview.1`, ghi chú phát hành; vận hành advisory ≤ 72 giờ, bản vá preview ≤ 30 ngày. | Release smoke đạt; human tag/publish |

## 6. Kiểm thử và gate

- Test theo [ARCHITECTURE.vi.md](ARCHITECTURE.vi.md) §6. Tooling dự kiến: `cargo fmt --all
  --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`,
  `cargo deny check` (license/advisory/source); build C++ + ASan/UBSan + clang-tidy/clang-format
  cho `pho-docs-core`.
- `scripts/ui-check.sh`: chặn màu thô ngoài `theme.rs`, ratchet UI, kiểm i18n, fmt, clippy, test.
  `scripts/security-check.sh` gói các bước trên + kiểm license + C++ gate; CI chạy cùng script.
- Tài liệu mẫu gốc ODT/DOCX/RTF/TXT + checksum trong `sample/`; test âm tính bắt buộc cho mọi thay
  đổi R2; release smoke thủ công 3 OS theo [SECURE-SDLC.vi.md](SECURE-SDLC.vi.md) §3.4.

## 7. So sánh phương án

### 7.1. A1 — Cách tích hợp LibreOffice

| Phương án | Ưu | Nhược |
|---|---|---|
| **LOK qua tiến trình cầu nối C++ (đã chọn)** | Bố cục/sửa thật của LibreOffice; tile render cho UI Rust tự vẽ chrome; lõi crash không giết UI; Rust không `unsafe`; IPC stdio hẹp, không mở cổng; chạy offline | Phải viết/bảo trì cầu nối C++ và build theo từng OS; bề mặt API LOK hẹp hơn UNO (comments/track changes/a11y/print có thể phải gọi lệnh `.uno:*`); cần tinh chỉnh latency/bộ nhớ tile; phải bắc cầu IME/clipboard/a11y |
| **LOK nhúng trong tiến trình Rust (FFI)** | Ít tầng IPC, latency thấp nhất, đường dữ liệu đơn giản | Vi phạm `forbid(unsafe)`; LOK crash kéo sập UI; xung đột event loop/thread/signal của LOK; sandbox và đóng gói khó hơn |
| **`soffice --headless` + UNO** | API UNO đầy đủ (style, track changes, filter, in); tách tiến trình sẵn | Không có API render tile/caret → dựng canvas rất khó; gửi phím/chuột vào editor headless không tương đương; vẫn cần UNO client (C++/Python/FFI) nên phải có cầu nối; socket localhost phải bảo vệ; latency cao hơn |
| **Chỉ chuyển đổi bằng CLI (`--convert-to`)** | Đơn giản nhất; không cầu nối | Không sửa tương tác được, không undo/caret/chọn → không làm lõi word processor; chỉ dùng bổ sung cho xuất PDF/preview |

**Đã chọn (2026-12-17):** LOK qua cầu nối C++; P0 xác minh các khoảng trống (IME, a11y,
comments/track changes).

### 7.2. A2 — Runtime LibreOffice

| Phương án | Ưu | Nhược |
|---|---|---|
| **Dùng bản cài sẵn trên máy** | Gói app nhỏ; cập nhật bảo mật qua distro; không phải đóng gói/phát hành lại LibreOffice | Người dùng Windows/macOS có thể không có; distro không phải lúc nào cũng có header/lib LOK; phiên bản lệch → lỗi ABI/hành vi; ma trận test lớn; không kiểm soát bản vá |
| **Đóng gói runtime** | Phiên bản ghim cố định, đã test; cài là chạy, offline; hành vi nhất quán 3 OS | Gói lớn (hàng trăm MB); nghĩa vụ MPL-2.0 + third-party license; phải tự phát hành bản vá bảo mật cho lõi; đóng gói/ký từng OS phức tạp |
| **Hybrid: ưu tiên đóng gói hoặc hệ thống + setup có ghim SHA-256** | Linh hoạt theo máy; mẫu `setup` đã có ở Typeset | Hai nhánh phiên bản phải test; thêm luồng tải mạng cần xác nhận + ghim SHA-256; trải nghiệm không đồng nhất |

**Đã chọn (2026-12-17):** đóng gói runtime làm mặc định; chỉ nhận bản hệ thống khi khớp phiên bản
ghim và kiểm tra đường dẫn/toàn vẹn binary.

### 7.3. A3 — Chính sách phiên bản

| Phương án | Ưu | Nhược |
|---|---|---|
| **Ghim đúng một phiên bản LibreOffice/LOK** | ABI/hành vi ổn định, test một ma trận; nâng cấp là PR R3 riêng | Trễ bản vá bảo mật nếu không chủ động cập nhật; bắt buộc đóng gói runtime hoặc từ chối bản hệ thống khác |
| **Dải phiên bản tối thiểu + dò tính năng lúc chạy** | Tương thích nhiều bản cài sẵn | Ma trận lỗi rộng, API trôi, bug đặc thù phiên bản; khó tái hiện bug người dùng |

**Đã chọn (2026-12-17):** ghim một phiên bản (cùng với A2 đóng gói), kiểm tra phiên bản lúc
handshake và từ chối rõ ràng nếu lệch.

### 7.4. A4 — Mô hình cửa sổ

| Phương án | Ưu | Nhược |
|---|---|---|
| **Một cửa sổ nhiều tab** | Gọn, chuyển nhanh; một tiến trình UI đơn giản; hợp màn hình nhỏ | Khác Office desktop (Word mở cửa sổ riêng); khó đặt song song 2 tài liệu/2 màn hình; ngữ nghĩa đóng tab |
| **Mỗi tài liệu một cửa sổ (kiểu Office)** | Giống Office nhất; đặt cạnh nhau/2 màn hình; alt-tab theo tài liệu | Quản lý nhiều cửa sổ/phiên tài liệu phức tạp; đồng bộ recent/settings; nhiều tài nguyên hơn |
| **Nhiều cửa sổ native, mỗi tài liệu một cửa sổ; core dùng chung hay mỗi tài liệu chốt ở P2 (đã chọn)** | Giống Office; UI đơn giản cho người dùng; core supervisor gọn | Cửa sổ phải quản lý vòng đời tài liệu khi đóng; vài điểm cần đồng bộ state giữa cửa sổ |

**Đã chọn (2026-12-17):** nhiều cửa sổ native, mỗi tài liệu một cửa sổ (giống Office); một core
dùng chung hay một core mỗi tài liệu chốt khi làm P2; P0 thử nhiều tài liệu trong một tiến trình
LOK.

### 7.5. A5 — License mã nguồn

| Phương án | Ưu | Nhược |
|---|---|---|
| **MIT OR Apache-2.0 (đã chọn)** | Chuẩn hệ sinh thái Rust, khớp PHO Typeset/craft-libs/egui fork; Apache-2.0 có điều khoản patent; ghép được với runtime LibreOffice MPL-2.0 và thư viện LGPL; giữ linh hoạt license | Không ngăn được fork đóng hoàn toàn |
| **MPL-2.0** | Copyleft theo file như LibreOffice, chặn fork đóng; tương thích dependency MIT/Apache | Không đồng nhất với PHO Typeset; phức tạp hơn MIT/Apache cho người dùng lại |
| **GPL-3.0** | Có thể link thành phần GPL; buộc mọi bản phân phối mở | Cả app thành copyleft mạnh, hạn chế tái sử dụng; khác suite |
| **LGPL / AGPL** | LGPL hợp thư viện; AGPL thêm nghĩa vụ mạng | Không phù hợp app desktop local-first |

**Đã chọn (2026-12-17):** MIT OR Apache-2.0; runtime LibreOffice đóng gói tuân thủ audit P0
(loại thành phần GPL, LGPL link động + notice + nguồn, notice/source notice MPL/CPL/CC-BY-SA/BSD/ICU/Apache/OpenLDAP theo P0-SPIKE §7).

### 7.6. A6 — Font

| Phương án | Ưu | Nhược |
|---|---|---|
| **Chỉ font hệ thống** | Không phải bundle file font, không gánh license/dung lượng | Typography khác nhau theo OS; thiếu font Microsoft trên Linux/macOS; kém giống Office |
| **Bundle font Microsoft proprietary** | Typography Office chính xác | Không được phân phối lại; license cấm bundle; bị loại |
| **Bundle font OFL 1.1/Apache-2.0 đã audit, application-font-only (đã chọn 2026-12-18; sửa 2026-12-20)** | Typography deterministic trên mọi OS không phụ thuộc font hệ thống; phân phối hợp pháp; kiểm soát license text/notice/reserved name | Tăng dung lượng và nghĩa vụ license/notice/nguồn; ghim release + checksum từng font; không dùng cũng không reject font hệ thống (opt-in sau là quyết định riêng); loại font Microsoft proprietary và GPL/LGPL/AGPL |
| **Bundle font với font hệ thống làm fallback (2026-12-18, bị thay)** | Có thể tận dụng font hệ thống | Fallback LibreOffice 26.8.3.1 khi font hệ thống cạnh tranh làm mất/đảo glyph (P0-SPIKE §7.2); không deterministic giữa các OS |

**Đã chọn (2026-12-18; sửa 2026-12-20):** PHO Docs dùng chỉ font bundle đã audit dưới OFL 1.1
hoặc Apache-2.0 (hiện có Noto Sans Symbols 2/Symbols/Math, Noto Sans, STIXGeneral; font tương
thích Office thêm sau Selawik, Carlito, Liberation 2.x, Caladea ghim release và license khớp).
`SAL_NON_APPLICATION_FONT_USE=1` + `FONTCONFIG_FILE=<install>/share/fonts/pho-fonts.conf` làm
LibreOffice application-font-only: không dùng cũng không reject font hệ thống; opt-in font hệ
thống sau này là quyết định riêng. Không bao giờ font Microsoft proprietary hay GPL/LGPL/AGPL.

### 7.7. A7 — Bookkeeping đa cửa sổ và chính sách khung

| Phương án | Ưu | Nhược |
|---|---|---|
| **Chỉ viewport eframe/winit, tự viết roster/menu/khôi phục** | Không thêm crate; toàn quyền kiểm soát; cửa sổ native qua eframe | Phải tự viết bookkeeping từng cửa sổ, Window/View menu, khôi phục vị trí và chính sách titlebar/menu native từng OS; dễ lệch với app PHO khác |
| **`craft-window` song song với viewport eframe/winit (đã chọn)** | Cùng chính sách khung/titlebar với PHO Typeset; bookkeeping `WindowList`/`WindowMenu`, khôi phục vị trí và menu native macOS trong một crate đã audit; không `unsafe`; không cần API tạo cửa sổ | Thêm dependency craft-libs (`craft-atomic`, `craft-settings`, `craft-win32` trên Windows, `craft-appkit` trên macOS) và crate bên thứ ba (`wayland-client`/`x11rb` trên Linux/BSD, `winsafe`/`raw-window-handle` trên Windows, `muda`/`objc2*` với `appkit`); cần `ui` và trên macOS `appkit` cho dịch vụ AppKit (con trỏ/chuột/modifier hệ thống, bỏ marked text, đo traffic light, cờ movable, menu native; no-op nơi khác); lưu trữ của `Store` (và test âm tính `window.json`) chờ upstream vá ở rev craft-libs mới (điều kiện tiên quyết R3); tới lúc đó `Store::in_memory()` không ghi gì |
| **Toolkit đa cửa sổ native riêng** | Có thể tự quản việc tạo cửa sổ | Trùng chức năng eframe/winit; dependency và license review mới; không cần thiết cho v1 |

**Đã chọn (2026-12-18):** viewport eframe/winit tạo một cửa sổ native mỗi tài liệu;
`craft-window` cung cấp chính sách titlebar/khung (`ui`), bookkeeping `WindowList`/`WindowMenu`,
khôi phục vị trí và menu native macOS (`appkit`). Nó không phải API tạo cửa sổ và không thay thế
viewport eframe.

## 8. Rủi ro

- **LOK API coverage:** IME, accessible tree, track changes/comments, clipboard, print có thể thiếu
  hoặc khác phiên bản; P0 có tiêu chí go/no-go, thiếu thì xem lại UNO hoặc giảm phạm vi.
- **Mục tiêu ngang Word 1:1:** chỉ ngang bố cục/tương tác/chi tiết/flow clean-room; không copy asset/icon/logo/
  screenshot/font/thương hiệu/code Microsoft, không gọi sản phẩm là Word. Shell P5d chưa ngang 1:1; cần môi
  trường tham chiếu cố định + duyệt tolerance mới được claim pixel/flow (DESIGN-POLISH §7, UI-PLAN §8). Lựa chọn
  năng lực backend vẫn là quyết định của chủ dự án (BACKEND-DECISION).
- **Đóng gói LibreOffice (A2):** dung lượng (vài trăm MB), MPL-2.0/third-party license, phiên bản
  ghim và cập nhật — vẫn cần khảo sát/kiểm kê license ở P0.
- **Bề mặt bảo mật:** LibreOffice là parser lớn; macro/link/`file://`/DDE/OLE/mạng tắt mặc định;
  sandbox core chỉ ở mức tốt nhất từng OS (Linux không chặn mạng chỉ bằng Landlock) — ghi rõ giới
  hạn trong `SECURITY.*` và `PRODUCT.*`.
- **Hiệu năng:** latency gõ/IME/tile và bộ nhớ ảnh lớn — đo ở P0/P2 rồi mới đặt budget số.

## 9. Định nghĩa hoàn thành MVP (hết P4)

- **Tài liệu:** mở/sửa/lưu ODT, nhập/xuất DOCX/RTF/TXT không mất định dạng cơ bản; ghi atomic,
  recovery khi crash, phát hiện file đĩa đổi.
- **UI:** Backstage + ribbon Home/Insert/Layout/References/Review/View + contextual tab giống
  Office về bố cục và hành vi, phím tắt + key tips, i18n vi/en, light/dark, AccessKit (hoặc
  fallback chữ cho canvas), in qua PDF + Export PDF; không tài sản Microsoft.
- **An toàn:** macro không chạy, không mạng ngầm; core là tiến trình riêng, timeout/kill nhóm,
  giới hạn IPC/tài liệu; test âm tính xanh.
- **Gate xanh:** fmt, clippy, test, ui-check, security-check; docs cập nhật cùng hành vi.

## 10. Chương trình ngang Word 1:1 và baseline fidelity P0.1 (2026-12-21)

Mục tiêu của chủ dự án là **ngang Microsoft Word 1:1** clean-room về bố cục, tương tác, chi tiết và
flow (sáng + tối, môi trường tham chiếu cố định), không chỉ shell theo phong cách Office. Kế hoạch
đầy đủ và tiêu chí nghiệm thu ở [UI-PLAN.vi.md](UI-PLAN.vi.md) §8; biên clean-room/A8 và giao thức
chụp tham chiếu cố định ở [DESIGN-POLISH.vi.md](DESIGN-POLISH.vi.md) §7; sửa theo review độc lập và
phương án backend ở [BACKEND-DECISION.vi.md](BACKEND-DECISION.vi.md). Cloud/account/OneDrive/Copilot/
Mail Merge/Macros/Add-ins mặc định ngoài phạm vi; không copy asset/icon/logo/screenshot/font/thương
hiệu/code Microsoft; không fake tính năng active; sản phẩm gọi là PHO Docs.

**P0.1 triển khai trong branch này (script/fixture R2; docs R0):**

- `fixtures/doc-fidelity/` — 12 file fixture gốc thuộc 5 nhóm: `basic-text` (DOCX/ODT/RTF/TXT),
  `styles` (DOCX/ODT), `lists` (DOCX/ODT), `tables` (DOCX/ODT), `sections-layout` (DOCX/ODT), kèm
  `manifest.json` (fixture_id/format/path/constructs/license/sha256/expected + hash golden) và
  `README.md`; license MIT OR Apache-2.0; chuyển ODT/RTF và 16 PNG golden được tạo local bằng
  LibreOffice 26.8.3.1 cache (`861effc5289d539f15c4c18d1ba8579ffd78728b`). Không có template/asset/font Microsoft.
- `scripts/fidelity-check.py` — harness LOK cache local: validate manifest + test negative
  (traversal/symlink/hash/trùng/malformed DOCX/ODT bị từ chối), mở → tile khác rỗng → PDF/header/render
  trang gốc → marker XML/text cấu trúc → sửa cuối → lưu → Undo → Redo → kiểm từng bản lưu → mở lại
  tiến trình mới → kiểm số trang/kích thước trang PDF → diff pixel trang golden (mean abs ≤ 2.0/255,
  khác ≤ 2.0%). Artifact ở `target/fidelity/` + `report.json`. Nhãn trạng thái: `pass`, `known-loss`,
  `unsupported`, `corrupt`/`fail`; cấu trúc chưa hỗ trợ liệt kê rõ (headers/footers, fields/TOC,
  link/bookmark, note/comment/revision, equation/chart/shape, ảnh nổi, phân trang dài/hyphenation,
  file mã hoá/macro).
- **Kết quả thật 2026-12-21:** negative PASS; **12/12 entry pass**; 16 trang golden (sections 3 trang
  mỗi định dạng: portrait rồi landscape); baseline vs golden mean abs diff 0.0 / khác 0.0%; mở lại giữ
  marker/số trang/kích thước trang; workspace test 127 tổng cộng (85 test UI).
- **Gate/phạm vi:** không thêm dependency, không đổi pin/workflow/CI (nối fidelity harness vào CI là R3
  để sau); vẫn bắt buộc và đã chạy `./scripts/security-check.sh`; blocker pháp lý/TDF P0 vẫn để sau,
  không claim P0 Go. **Chủ dự án quyết định 2026-12-21: Phương án A** — spike LOK/UNO 2–3 ngày ưu tiên Linux ở branch
  riêng `spike/uno-backend` (không đổi pin/dependency/workflow production; chỉ nhận sau gate bảo mật/license/fixture/
  negative; B dự phòng, C không chọn) theo BACKEND-DECISION. Cloud/account/OneDrive/SharePoint/Copilot, Mail Merge,
  Macros/VBA và Add-ins bị loại hẳn khỏi v1; native picker/rich clipboard/CI vẫn là R3 riêng chưa duyệt.

**Roadmap nghiệm thu:** P0.1 bộ dữ liệu + harness (baseline xong; cấu trúc phức tạp/OS khác/gate CI còn
sau); P0.2 canvas phân trang; P0.3 pháp lý/SBOM; P0.4 sandbox/package 3 OS; P0.5 an toàn lưu; P1.1 Review;
P1.2 References; P1.3 contextual tab; P1.4 Layout/Paragraph/Link; P1.5 Navigation/Outline/Styles manage;
P1.6 native picker (memo R3, chưa duyệt); P1.7 rich clipboard (memo R3, chưa duyệt); P1.8 in; P1.9 chi
tiết thị giác vòng 2 ở tham chiếu cố định; P1.10 a11y/reduced motion; P2.1–P2.8 tinh chỉnh shell/dialog/
status/platform/perf/handoff (bảng chi tiết UI-PLAN §8.3). P0/P1/P2 **chưa hoàn thành**; không claim P0 Go/P5 xong.

## 11. Slice UI-first giao diện Office mới (2026-12-21)

- **Risk class R2** (asset SVG MIT mới + script kiểm; code UI/preferences; không thêm dependency, không đổi pin/workflow). Triển khai 5 giao diện Office + tùy chọn màu trang + chế độ hiển thị dải lệnh + Fluent UI System Icons (commit pin `acc9fdaa…`, MIT `LICENSE-MIT`/copyright, hash manifest, `scripts/check-icons.py` trong `ui-check`), chrome title/QAT/search/tab/ribbon/Backstage/Options mới. Phạm vi loại trừ giữ nguyên: cloud/Share/account/Copilot/Mail Merge/Macros/Add-ins disabled/bỏ trung thực; backend worker prototype tạm hoãn; pháp lý/TDF P0 để sau. Bằng chứng: test UI (75), `scripts/ui-check.sh` gồm check-icons; chín ảnh live đúng 1920×1032 đã commit, recapture đủ theme và claim khớp Word 1:1 vẫn follow-up (DESIGN-POLISH §8.1/§9, UI-PLAN §9).
