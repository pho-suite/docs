# Quy trình Secure SDLC và AgentDLC

**English:** [SECURE-SDLC.en.md](SECURE-SDLC.en.md)

**Cập nhật:** 2026-12-21. **Trạng thái:** quy trình đang áp dụng; scaffold Rust P1, các slice P2 1–3c, P3 slice a/b/c (bridge/engine/UI Office clipboard+recovery+restart/Find-Replace/handoff), P4 slice a (UI-PLAN/command registry/tài liệu mới/pane/ngắt trang/xem trước in), P4 slice b1 (Chèn bảng/ảnh, Layout Orientation/Size, lỗ hổng Home, Ruler geometry trang, mutex callback bridge), P4 slice b2 local (state UI riêng, command search, lưu bền QAT/recent/pinned/ngôn ngữ/ruler, gallery mẫu local, bộ Options đầu tiên), P4 slice c1 local (bằng chứng thăm dò capability, snapshot Version History, toggle/trạng thái AutoSave, trang Options local, view Read/Focus), P4 slice c2 local (thước dọc, mini toolbar vùng chọn, Paste options text thuần, dialog Word Count, dialog Font/Paragraph, checklist parity), P4 slice c3 closure (view Outline/Draft chỉ đọc có giới hạn, blocker Web/Side/Split, memo quyết định R3), P5a (bundle font đã audit, wiring config app-font-only fail-closed, baseline a11y/perf), P5b Linux (sandbox lõi Landlock/seccomp fail-closed, monitor RLIMIT_FSIZE/RSS/hạn mức session, chặn input sau dialog recovery; sandbox macOS/Windows blocked, không giả), P5d tinh chỉnh giao diện clean-room (theme/token, icon tự vẽ, ribbon/QAT/status gọn, ảnh chụp) và gate máy
móc (`scripts/ui-check.sh`, `scripts/security-check.sh`, `cargo deny check`) đã có; gate cầu nối
C++ và lõi tài liệu được thêm ở P2. Cách PHO Docs đảm bảo chất lượng và bảo mật cho mọi thay đổi,
dù do người hay agent viết.

## 1. Nguyên tắc

- Mọi thay đổi đi qua cùng một bộ gate máy móc và ma trận duyệt theo **risk class**.
- Agent là contributor không tin cậy: quyền tối thiểu, không tự duyệt/merge/publish, phải chứng
  minh bằng output lệnh thật.
- Reviewer độc lập: người khác hoặc agent khác với context sạch, nhận diff, không nhận kết luận của
  author.
- Gate fail-closed: thiếu công cụ hoặc thiếu bằng chứng thì dừng, không đoán.

## 2. Risk class

| Class | Phạm vi | Gate thêm |
|---|---|---|
| **R0** | docs, comment, test, UI cosmetic, i18n | gate thường |
| **R1** | logic nội bộ engine/UI không chạm trust boundary | gate thường + 1 review |
| **R2** | biên tin cậy: đọc/ghi file và tài liệu, gọi tiến trình ngoài, tải/giải nén/cài đặt, đóng gói/license bundle, mạng/AI, MCP, lưu store/settings, `scripts/`, `.github/` (trừ `workflows/`) | plan duyệt, threat-check 4 câu, negative/abuse test, review độc lập, human CODEOWNERS |
| **R3** | dependency/rev/SHA-256 manifest, `.github/workflows/` (workflow CI/release), ký/phát hành, quyền mạng/xác nhận hyperlink hoặc tin cậy runtime | chỉ human; PR riêng; không gộp thay đổi thường |

Đường dẫn R2 trong repo này: `crates/protocol/`, `crates/core/`, `crates/engine/`, `core/` (cầu nối C++), `crates/ui-egui/src/document.rs`, `crates/ui-egui/src/shell.rs` (biên engine/đường dẫn/canvas), `crates/ui-egui/src/state.rs` (lưu state UI local/đường dẫn), `crates/ui-egui/src/versions.rs` (snapshot phiên bản local/đường dẫn khôi phục), `scripts/`, `.github/` trừ `workflows/`, và các file biên tin cậy trong `.github/CODEOWNERS` (theo mẫu PHO Typeset). P2 slice 3b/3c (UI Office đa cửa sổ + tile canvas + clipboard/recovery/restart) là R2: threat-check 4 câu và test âm tính/state ghi ở [SECURITY.vi.md](SECURITY.vi.md) §5.

## 3. Secure SDLC — các giai đoạn

### 3.1. Intake
- Issue/PR ghi risk class và 4 câu threat-check cho R2+:
  1. Đầu vào không tin cậy là gì?
  2. Nó có thể đi ra ngoài file/thư mục/tiến trình/dữ liệu không?
  3. Người dùng có thể mất dữ liệu hoặc bị lộ bí mật không?
  4. Test nào chứng minh chặn được?

### 3.2. Design
- Bất biến bảo mật ở [SECURITY.vi.md](SECURITY.vi.md) §3 là checklist thiết kế.
- Một helper cho mỗi cơ chế: containment cho file/tài liệu, ghi atomic dùng chung, spawn process
  qua một hàm duy nhất, offset có đơn vị (byte/char) rõ ràng.
- Quyết định bảo mật mới ghi vào bảng quyết định của [ARCHITECTURE.vi.md](ARCHITECTURE.vi.md) §7.

### 3.3. Development
- Chuẩn PHO cho mã Rust (khi có): `forbid(unsafe)`, clippy deny `unwrap_used`/`expect_used`, gate
  UI/ratchet, chuỗi qua `i18n::t`. Không thêm `#[allow]` mới để né lint; nếu bắt buộc, ghi lý do
  trong PR và giữ số `#[allow]` không tăng.
- Cầu nối C++ `pho-docs-core` (khi có): build bằng CMake hoặc `cc` với C++20, cảnh báo mức cao
  (`-Wall -Wextra -Werror` hoặc tương đương MSVC), hardening (`-fstack-protector-strong`,
  `-D_FORTIFY_SOURCE=3`, PIE/RELRO khi có), clang-tidy + clang-format, ASan/UBSan trong CI; binary
  tìm qua biến môi trường/cấu hình build để `cargo test` chạy được.
- Bug fix có regression test tái hiện lỗi trước khi sửa. Bug bảo mật/biên thêm test âm tính.
- Không trộn trong cùng PR: đổi pin dependency, sửa CI/release, nới trust/sandbox, xoá test.

### 3.4. Verification
- Gate máy móc: `scripts/security-check.sh` gồm `scripts/ui-check.sh` (chặn màu raw, kiểm i18n,
  fmt, clippy `-D warnings`, test), `scripts/cpp-check.sh` (build C++ CMake + ASan/UBSan,
  clang-format, clang-tidy và smoke LOK cầu nối kèm negative case), kiểm MSRV và `cargo deny check`
  (license/advisory/source). CI chạy cùng script đó; việc cấp `clang-tidy`/`clang-format`, header
  LOK và runtime LibreOffice trong workflow CI là thay đổi R3 riêng.
- Đụng lõi tài liệu: chạy smoke mở–sửa–lưu–xuất PDF trên tài liệu mẫu gốc (`sample/*`), ghi rõ
  phiên bản LibreOffice.
- Fuzz/property cho parser và coverage floor cho crate R2 là việc mở rộng, không bật sẵn.
- Release cần smoke thủ công 3 OS (cài → mở → sửa/lưu → xuất PDF → thoát/mở lại), ghi rõ
  OS/package/phiên bản LibreOffice.

### 3.5. Release
- Khi thêm `release.yml`: gate chạy `security-check.sh`; chỉ publish khi mọi job package 3 OS xanh.
- Đóng gói kèm license/attribution/`THIRD-PARTY-LICENSES.txt` và SHA-256; trạng thái code-signing và
  notarization ghi trong release note. Tag không sửa lại.

### 3.6. Vận hành
- Báo lỗi bảo mật theo [`SECURITY.md`](../SECURITY.md): advisory riêng tư qua
  <https://github.com/pho-suite/docs/security/advisories/new>, xác nhận ≤ 72 giờ, bản vá trong
  preview ≤ 30 ngày khi xác nhận; công bố sau khi có bản vá.
- Dependency/advisory: kiểm tra trong CI khi có dependency; nâng rev là PR R3 riêng.

### 3.7. Rà soát định kỳ (hàng quý)
- Kiểm tài liệu khớp code và quy trình, cập nhật [SECURITY.vi.md](SECURITY.vi.md) §5, đo: số
  HIGH/MEDIUM mở, thời gian đóng, số `#[allow]`, phủ test crate R2.

## 4. AgentDLC

### 4.1. Vòng đời 8 bước (0–7)

| Bước | Ai | Việc | Gate |
|---|---|---|---|
| 0. Cấu hình | Human | `CLAUDE.md`; quyền tối thiểu: mạng khi cần, không đọc/echo secret, không tự publish/tag | session xanh |
| 1. Nhận task | Human/agent | Issue/PR nêu mục tiêu, risk class, acceptance, file dự kiến, điều cấm | risk class được gán |
| 2. Kế hoạch | Agent | Invariant liên quan, test thêm (positive + negative), rollback; R2+ kèm 4 câu threat-check | human duyệt cho R2+ |
| 3. Thực thi | Agent | Diff nhỏ, tái dùng helper, regression-first, không scope creep, không đổi dep/CI | chỉ chạm phạm vi |
| 4. Tự kiểm | Agent | Chạy `./scripts/security-check.sh` (khi có) + smoke mở–sửa–lưu–xuất PDF khi đụng lõi; dán output thật vào PR | toàn bộ xanh + evidence |
| 5. Review đối kháng | Agent khác (context sạch) hoặc human | Săn: byte/char offset, containment/TOCTOU/symlink/FIFO, atomic, kill process tree, cap, i18n, docs sync, `#[allow]` mới | 0 finding HIGH/MEDIUM |
| 6. Duyệt & merge | Human | CODEOWNERS cho R2/R3; PR template đủ risk/evidence; commit attribution; squash merge; không auto-merge | R0: gate thường; R1: 1 review; R2: human + review độc lập; R3: chỉ human |
| 7. Sau merge | Human/agent | Cập nhật docs cùng thay đổi hành vi, release note, ghi `docs/reviews/` nếu phát hiện lỗi quy trình | checklist đóng |

### 4.2. Điều cấm với agent

- Tự merge, tag, publish, đổi pin dependency/rev/CI khi chưa được duyệt R3.
- Sửa/xoá test để pass, thêm `#[allow]` để né lint, tắt ratchet/màu/i18n guard.
- Tắt xác nhận hyperlink/mạng, allowlist `.uno:*` của cầu nối, sandbox hoặc giới hạn kích thước.
- Ghi key/secret vào file, log, commit hoặc prompt gửi dịch vụ ngoài.
- Chạy script tải từ mạng (`curl | sh`) hoặc bật macro/script trong tài liệu không tin cậy.
- Tuyên bố đã kiểm chứng khi không có output lệnh trong PR.

### 4.3. Vai trò

- **Author agent**: làm task, chạy gate.
- **Reviewer agent**: chỉ đọc diff + mô tả, không sửa file; trả finding có file:line và kịch bản.
- **Human maintainer**: duyệt R2/R3, giữ quyền merge/tag/advisory, chạy release smoke.

### 4.4. Mẫu PR

Dùng `.github/pull_request_template.md` (thêm cùng CODEOWNERS, PR R2): risk class, threat-check, mô
tả, bằng chứng lệnh, tài liệu cập nhật, rollback/theo dõi.


**UI-first giao diện Office mới (2026-12-21):** thay đổi R2 (asset SVG MIT + script kiểm + UI/preferences). Asset lấy từ commit pin kèm license/copyright/manifest hash gate (`check-icons.py`), không font/logo/mạng; không đổi dependency/pin/workflow, không mở backend/R3. Vẫn bắt buộc test + security gate.
