# Đường cơ sở hiệu năng và accessibility (P5a + giới hạn Linux P5b)

**English:** [PERF.en.md](PERF.en.md)

**Cập nhật:** 2026-12-21. **Trạng thái:** baseline P5a đo trên cached-LO + test UI headless cùng sandbox/giới hạn tài nguyên Linux P5b và audit contrast tinh chỉnh giao diện P5d cùng baseline bộ dữ liệu fidelity P0.1; ngân sách đề xuất chưa được ép trong CI, sandbox macOS/Windows và đo release/3 OS thuộc P5c.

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
| RSS đỉnh harness/bridge (debug ASan + một LO) | 532 MB | dưới cap RSS mặc định 2 GiB của P5b; ép ngân sách ở release/P5c |

Ghi chú: zoom là scale tile/texture phía client, không gọi bridge và chưa được profile frame trực
tiếp ở đây (ngân sách frame-time thủ công đo ở P5c). Startup chỉ gồm spawn bridge + LOK `hello`;
startup đầy đủ app/window eframe cần display nên để smoke thủ công P5c. Chưa nối ngưỡng regression
vào CI trong PR này. P5b thêm giới hạn tài nguyên mặc định (dưới); không tuyên bố baseline thời gian mới.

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

## 5. Sandbox Linux và giới hạn tài nguyên P5b (2026-12-21)

- Đã triển khai sandbox lõi chỉ Linux trước `lok_init_2` (`core/src/sandbox.hpp`):
  `PR_SET_NO_NEW_PRIVS`; allowlist filesystem Landlock (ghi: thư mục session + profile; đọc:
  install root LibreOffice, thư mục/file fontconfig bundled, thư viện/locale và file
  `/etc`/device cụ thể cần cho smoke; đọc/ghi ngoài bị từ chối); bộ lọc seccomp BPF kiểm arch
  chặn mạng (họ socket, connect/bind/listen/send/recv/io_uring → `EPERM`); fail-closed khi setup
  lỗi hoặc thiếu đường dẫn bắt buộc. Sandbox macOS/Windows chưa triển khai/chưa test ở đây
  (blocker, không giả); `PHO_DOCS_SANDBOX=required` fail-closed trên nền tảng khác, P5c vẫn phủ
  đóng gói/smoke release 3 OS.
- Mặc định supervisor (`CoreConfig`): theo dõi RSS Linux 2 GiB (`/proc/<pid>/status` `VmRSS`
  mỗi 50 ms; kill process group lõi, không kill UI), `RLIMIT_FSIZE` 1 GiB mỗi file truyền qua
  `PHO_DOCS_MAX_FILE_BYTES` (mặc định `SIGXFSZ` kết thúc), và hạn ngạch session/profile 2 GiB
  theo dõi file thường trong cả hai thư mục riêng (lỗi quét fail closed; vượt thì kill group và
  dọn file không phải source giữ bản source); giới hạn 0 fail closed. Không dùng cgroup v2
  `memory.max` vì không giả định có delegation không đặc quyền; monitor RSS là cơ chế ban đầu.
- Giữ timeout handshake/request và process-group kill hiện có; phát hiện thoát và terminate giờ
  dọn nốt thành viên process group để tránh orphan. Rà crash recovery UX đã sửa canvas nhận
  input sau dialog recovery (`canvas_input_blocked`) và giữ test Restore/Discard/Keep + breaker
  2 crash.
- Bằng chứng: `pho-docs-sandbox-test` C++ negative/positive và `RLIMIT_FSIZE` `SIGXFSZ` trong
  `scripts/cpp-check.sh`; test Rust supervisor memory/quota/fsize/hang/zero-limit; smoke
  cached-LO pass với `PHO_DOCS_SANDBOX=required`; app smoke thấy lõi `NoNewPrivs: 1` và
  `Seccomp: 2` khi mở mẫu. Chưa có gate thời gian/RSS release/3 OS; đo lại ở P5c.


## 6. Contrast và a11y tinh chỉnh giao diện P5d (2026-12-21)

P5d ban đầu thêm token theme sáng/tối ngữ nghĩa trong `crates/ui-egui/src/theme.rs`, thang khoảng
cách 4/8 và typography Inter, ánh xạ icon, ribbon/QAT/status/tab gọn, card giấy trên workspace và
bố cục card Start/Backstage/Options. Nay được mở rộng bởi slice UI-first giao diện Office mới (§8):
5 palette Office (Use system/White/Dark Gray/Black/Colorful), tùy chọn màu trang và SVG Fluent UI System
Icons MIT. 90 PNG hiện có là baseline P5d; slice Word live-parity đã thêm chín ảnh live đúng 1920×1032
(`docs/images/visual-polish/live/`, §9), còn recapture đủ Office-theme 44×2 vẫn follow-up.
Test unit `semantic_tokens_meet_wcag_aa_and_primary_aaa_contrast_for_every_theme`
kiểm AA ≥ 4.5 và chữ primary AAA ≥ 7 cho mọi theme (cùng test page-recolor/apply); raw-colour guard
chỉ ở `theme.rs`. 75 test UI pass headless (0.53 s cùng máy baseline P5a). Bằng chứng thị giác:
`docs/images/visual-polish/` là baseline light/dark P5d 90 ảnh cộng chín ảnh live 1920×1032
(editor/Start White/Black, Options/Find/Replace/Font/Paragraph White); chưa commit bộ 45×2 mới hay
Xám đậm/Nhiều màu. Không tuyên bố ngân sách timing/frame/RSS mới; đo lại release/3 OS vẫn thuộc P5c.

## 7. Baseline bộ dữ liệu fidelity P0.1 (2026-12-21)

- Lệnh: `python3 scripts/fidelity-check.py` (bắt buộc Pillow cho cổng pixel golden; thiếu Pillow fail preflight) với runtime LibreOffice 26.8.3.1 cache
  (`861effc5289d539f15c4c18d1ba8579ffd78728b`) và bridge cache debug/ASan; artifact local ở `target/fidelity/`
  + `report.json`; PNG trang golden ở `fixtures/doc-fidelity/golden/`.
- Kết quả: test negative PASS; **12/12 entry fixture pass** (5 nhóm: basic-text DOCX/ODT/RTF/TXT,
  styles DOCX/ODT, lists DOCX/ODT, tables DOCX/ODT, sections-layout DOCX/ODT); 16 trang golden
  (sections-layout 3 trang mỗi định dạng); baseline vs golden mean abs diff 0.0/255, pixel khác 0.0%
  (tolerance harness 2.0/255 và 2.0% cho rà trôi sau này); mở lại khớp số trang/kích thước trang.
- Quan sát chạy local (không phải budget CI): ~18,5 s wall, ~11,3 s user, ~6,9 s sys, RSS tối đa ~500 MB
  cho harness Python + bridge con (build debug/ASan), trên cùng workspace Linux với P5a.
- Chưa phủ/không claim: headers/footers phức tạp, fields/TOC, link/bookmark, note/comment/revision,
  equation/chart/shape, ảnh nổi wrap, phân trang dài/hyphenation và file mã hoá/macro nằm trong
  `unsupported_constructs` của manifest; chụp lại PHO khớp client Word tham chiếu 1920×1032 và budget
  perf release vẫn thuộc P1.9/P2.7. Nối CI là R3 để sau.

## 8. Baseline UI-first giao diện Office mới (2026-12-21)

- Test UI: **75 pass** (thêm palette Office/page recolor/contrast AA+AAA, preference/apply theme, chế độ hiển thị/reveal ribbon, thứ tự caption, mặc định file preference cũ, phủ icon Fluent, titlebar regions/overlay caption/resize blockers/kích thước cửa sổ); `scripts/ui-check.sh` pass cùng `check-icons.py` (120 ánh xạ / 116 SVG, commit pin + MIT license + hash) và self-test negative.
- Dung lượng icon Fluent: ~540 KB cho 116 SVG + manifest/license/notice; không thêm dependency; render SVG dùng stack craft-ui/craft-svg đã pin. Không claim đo hiệu năng startup/tile mới ở đây; đã commit baseline P5d cùng chín ảnh live UI-first đúng 1920×1032 (`docs/images/visual-polish/live/`, qua `scripts/capture-live-window.py` XComposite); recapture đủ 44×2 vẫn follow-up. Trạng thái app smoke/recapture ghi ở DESIGN-POLISH §8/§9/README.
