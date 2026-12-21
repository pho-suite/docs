# Memo quyết định backend — năng lực ngang Word (References, Review, contextual, Styles, lề, in)

**English:** [BACKEND-DECISION.en.md](BACKEND-DECISION.en.md)

**Cập nhật:** 2026-12-21. **Trạng thái:** memo quyết định + kế hoạch spike có giới hạn, **chủ dự án đã ghi nhận quyết định 2026-12-21: chọn Phương án A** (spike có giới hạn trước; ưu tiên Linux; không đổi pin/dependency/workflow production trong PR này).

## 1. Vì sao cần quyết định

Bản LibreOfficeKit 26.8.3.1 pinned hiện tại (`861effc5289d539f15c4c18d1ba8579ffd78728b`, cache local) đã phủ lõi soạn thảo,
lưu/phục hồi, tile, xuất PDF, định dạng/bố cục cơ bản và bộ fixture fidelity P0.1. Probe P4c1 và review độc lập
(2026-12-21) cho thấy quy trình chuyên nghiệp kiểu Word bị chặn bởi bề mặt API backend, không chỉ do thiếu nút UI:

| Năng lực | Bằng chứng hiện tại với LOK pinned | Tác động sản phẩm |
|---|---|---|
| References: TOC, footnote/endnote, header/footer, số trang, caption, cross-reference, symbol, equation | Probe P4c1: các lệnh này không có hiệu lực non-interactive | Không thể nhận là ngang References của Word; disabled kèm lý do |
| Review: comments, track changes accept/reject, compare, restrict, spelling | Probe P4c1: không có hiệu lực non-interactive hữu ích (TrackChanges RecordChanges=true chỉ bật ghi); không có callback proofing/selection | Không thể nhận là ngang Review của Word |
| Tab contextual: Table/Picture/Shape/Chart | Bridge chưa có callback/state chọn đối tượng; hook registry có nhưng vẫn disabled | Chỉ chèn một chiều; không sửa đối tượng theo ngữ cảnh |
| Quản lý/tạo Styles | Probe P4c1: lệnh tạo/sửa style không có hiệu lực non-interactive; áp style dựng sẵn chạy | Styles pane chỉ áp dụng |
| Lề trang, Link/Hyperlink, FontHeight tuyệt đối, thụt dòng đầu/phải, khoảng cách trước/sau riêng, At least line spacing | Lề/Link chỉ qua dialog hoặc không có API metadata; probe không hiệu lực | Dialog Layout/Insert/Paragraph có blocker trung thực |
| In ra máy in/trình điều khiển OS | Print chỉ là xem trước/xuất PDF local | Chưa có luồng in native |
| Nhảy heading / tổng số trang / page gaps / thumbnail | Chưa có callback API heading/object/page-count; canvas một trang 12 tile | Outline chỉ đọc có giới hạn; chưa phân trang |

Điểm sửa của review độc lập cũng liên quan: một số nhận định "thiếu" cũ đã lỗi thời (hoặc là quyết định phạm vi), và
DOCX/ODT/RTF/TXT cơ bản sửa/lưu/mở lại đã được chứng minh. Khoảng trống còn lại là **năng lực quy trình chuyên nghiệp
và fidelity tài liệu/bố cục phức tạp**, cần quyết định backend trước khi quyết định UI.

## 2. So sánh phương án

| Phương án | Ý nghĩa | Mở khóa | Chi phí / rủi ro | License / SBOM / bảo mật | Test và bằng chứng cần có | Khuyến nghị |
|---|---|---|---|---|---|---|
| **A. Nâng cấp/vá LOK hoặc thêm UNO worker allowlist** | Đổi build LOK pinned (hoặc thêm worker UNO/LOK local sandbox riêng) cung cấp API References/Review/contextual/Styles/lề/in qua schema chặt | References, Review, contextual, quản lý Styles, lề/thụt/link, hook in native, phân trang/page count | Đổi pin dependency/runtime R3 và build tái lập; mở rộng protocol bridge; hành vi LO profile/headless; package lớn hơn; thời gian kỹ thuật probe/test từng workflow | Phải giữ sandbox/seccomp/Landlock Linux, allowlist env, profile hardening, validate path/size/command fail-closed; thành phần LO/UNO mới cần review license/SBOM (TDF SBOM + chữ ký pháp lý người vẫn mở; chưa claim P0 Go); không mở network/socket UNO ngoài session riêng | Spike từng năng lực có test negative/allowlist; round-trip fixture (comments/revisions/fields/equations/headers/margins) + PDF/page diff; test negative sandbox; kế hoạch 3 OS | **Chạy spike A có giới hạn trước**; chỉ nhận nếu qua review bảo mật/license và test negative |
| **B. Giữ LOK pinned, tối ưu tập con hỗ trợ** | Giữ cache 26.8.3.1, chấp nhận blocker cố định; nâng shell, luồng local, UI disabled trung thực, fidelity cấu trúc hỗ trợ | Prototype local-first an toàn/ổn định; fidelity DOCX/ODT cơ bản; xem trước in; lặp nhanh | Không thể đạt ngang quy trình chuyên nghiệp Word; workflow disabled vẫn hiển thị; rủi ro giống Word nhưng không hành xử như Word | Rủi ro license/bảo mật thấp nhất; không thêm dependency/pin | Gate hiện có + bộ P0.1 + test UX/a11y/perf | **Phương án dự phòng an toàn** nếu spike A thất bại hoặc chi phí license/bảo mật không được duyệt |
| **C. Tự sở hữu model ODT/DOCX/editor** | Xây model tài liệu/layout độc lập (có thể canvas phân trang độc lập) cho năng lực LOK không lộ; có thể chỉ giữ LOK import/export | Kiểm soát dài hạn layout, selection, contextual tab, styles, phân trang, in | Chi phí kỹ thuật và rủi ro rất cao; trùng lặp LibreOffice; viết lại lớn; gánh nặng tương thích/a11y/format | Code mới thuộc dự án nhưng rất lớn; vẫn cần chăm sóc font/format/license; không code/asset Microsoft | Bộ tương thích engine đa năm và test; test crash/security/fuzz; model hiệu năng | **Không khuyến nghị lúc này**; xem lại chỉ nếu A thất bại và chủ dự án yêu cầu parity đầy đủ |

## 3. Kế hoạch spike có giới hạn (không triển khai trong PR này)

Memo này không thêm máy mới, tải mạng, dependency hay đổi pin. Nếu chủ dự án duyệt spike A, giới hạn thời gian
(đề xuất 2–3 ngày làm việc) và ghi kết quả trước khi đổi pin:

1. **Baseline (xong, P0.1):** `fixtures/doc-fidelity/` + `scripts/fidelity-check.py` chứng minh baseline LOK cache
   hiện tại cho 12 file fixture (5 nhóm fixture) với golden page PNG và test negative. Đây là oracle hồi quy khi đổi backend.
2. **Probe ma trận năng lực (không code production):** trên branch/worktree thử nghiệm local, probe API LOK/UNO chính xác
   cho từng workflow trong bảng: mở fixture, đọc state, thực hiện một thao tác xác định (vd chèn TOC/comment/revision/style/margin),
   lưu, mở lại, kiểm cấu trúc và PDF. Ghi API nào có, có headless/non-interactive an toàn không, cần callback/state nào.
   Không đưa nút UI lên tới khi probe qua.
3. **Đánh giá cô lập/bảo mật:** so sánh giữ bridge C++ hiện tại với UNO worker local riêng: ranh giới tiến trình, allowlist
   Landlock/seccomp, không socket network, validate path, cap frame, crash/timeout/restart/cleanup, profile hardening,
   không macro/script, log redaction. Mọi thay đổi dependency/pin/workflow là PR R3 riêng có người duyệt.
4. **Kiểm license/SBOM:** xác định thành phần LO/UNO thay đổi và license, cập nhật bằng chứng SBOM/attribution;
   blocker pháp lý/TDF P0 vẫn deferred và phải xử lý trước P0 Go.
5. **Tiêu chí thoát:** spike chỉ qua nếu tập workflow chọn chạy được dưới sandbox với test negative + bằng chứng fixture +
   review license/bảo mật; nếu không, ghi năng lực unsupported và quay về B (UI disabled trung thực, không fake control active).
   Không tự mở rộng phạm vi âm thầm.

## 4. Quyết định của chủ dự án (ghi nhận 2026-12-21) và ranh giới R3

**Chủ dự án quyết định (2026-12-21), theo đề xuất của memo:**

- **Chọn Phương án A:** chạy spike backend có giới hạn **2–3 ngày làm việc**, **ưu tiên Linux**, đánh giá nâng cấp/vá
  LibreOffice/LOK hoặc UNO worker allowlist local để mở References, Review, contextual tab, quản lý Styles,
  lề/link/thụt lề/FontHeight, in và phân trang/page count. Chỉ nhận năng lực nếu qua gate bảo mật/sandbox,
  license/SBOM, test negative và bằng chứng fixture; nếu không thì giữ unsupported/disabled kèm lý do trung thực.
  **Phương án B là dự phòng; Phương án C (tự model tài liệu) không được chọn.**
- **Không đổi pin/dependency/workflow production trong spike.** Spike chạy ở branch/worktree riêng
  (`spike/uno-backend`), không merge vào main, dùng runtime cache local (hoặc artifact thử nghiệm ngoài repo có ghi
  nguồn/hash/license). Mọi lần đổi pin LO, dependency, thành phần UNO worker hay workflow/CI sau này là **PR R3 riêng
  có người duyệt**.
- **Loại hẳn khỏi v1:** cloud/account/OneDrive/SharePoint/Copilot, Mail Merge, Macros/VBA và Add-ins (giữ tương đương
  local hoặc disabled kèm lý do trung thực; không fake control active).
- **Vẫn là R3 riêng chưa duyệt trong quyết định này:** native file picker, rich HTML/RTF clipboard và nối workflow/CI
  (gồm fidelity harness).
- **Deliverable spike:** `docs/BACKEND-SPIKE.en.md` / `.vi.md` với ma trận probe năng lực thật (từng workflow: API,
  kết quả headless/non-interactive, bằng chứng fixture ODT/DOCX/PDF đã lưu, PASS/FAIL/UNKNOWN), đánh giá sandbox/cô lập,
  chênh lệch license/SBOM, chi phí 3 OS, và đề xuất adopt/not-adopt + kế hoạch R3 rõ ràng; log/code probe chỉ nằm trong
  branch spike. Nếu mạng/công cụ bị chặn, ghi rõ và probe những gì runtime cache làm được. Không claim hoàn thành parity
  Word và không mở việc P5c.

**Baseline giữ tới khi spike kết luận:** LOK pinned 26.8.3.1 (build
`861effc5289d539f15c4c18d1ba8579ffd78728b`), lý do disabled trung thực và kết quả harness P0.1 (12/12 pass).
