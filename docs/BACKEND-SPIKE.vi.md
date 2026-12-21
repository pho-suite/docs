# Spike backend A — thăm dò năng lực UNO/LOK local (2026-12-21)

**English:** [BACKEND-SPIKE.en.md](BACKEND-SPIKE.en.md)

**Cập nhật:** 2026-12-21. **Branch:** `spike/uno-backend` (worktree riêng; **không merge** vào `main` hay PR #32). **Trạng thái:** spike có giới hạn đã chạy trên runtime cache local; không đổi code production/Cargo/pin LO/workflow; chưa có R3 duyệt và chưa claim hoàn thành parity Word. Quyết định cha: chủ dự án chọn **Phương án A** ngày 2026-12-21 trong [BACKEND-DECISION.vi.md](BACKEND-DECISION.vi.md).

## 1. Đã chạy gì và giới hạn

- LibreOffice **26.8.3.1** cache `minimal-root-curated` (`buildid=861effc5289d539f15c4c18d1ba8579ffd78728b`), font config A6 (`SAL_NON_APPLICATION_FONT_USE=1`, `FONTCONFIG_FILE=.../pho-fonts.conf`), `soffice` headless với profile tạm riêng.
- Runtime curated không có pyuno, nên gói trong cây deb đầy đủ cache `LibreOffice_26.8.3.1_Linux_x86-64_deb/DEBS/libobasis26.8-pyuno_26.8.3.1-1_amd64.deb` (SHA-256 `23c81ddb67571c43f7a542a7e13bb57a8a11b33bfd2b91d1b5ab43ef067b8a45`, thành phần runtime LibreOffice MPL-2.0) được giải nén **ngoài repo/cache** dưới `/tmp` cho trình phiên dịch probe (Python 3.13.18 + pyuno/libpython3.13 đi kèm). Không tải gì (không mạng); không thêm package vào `Cargo.toml`/`Cargo.lock`; không đổi dependency/pin/workflow sản phẩm.
- Truyền tải: named pipe UNO local (`--accept=pipe,name=...;urp;StarOffice.ServiceManager`), không dùng TCP socket/listen URL. Code probe: `spike/uno-backend/probe_uno_capabilities.py` (SHA-256 `3031f56cdee3e1f86b41e1fbcd2b63fc7a12a12d04b1db55752d75a3f836035c`). Bằng chứng: `spike/uno-backend/evidence/results.json` (SHA-256 `dd2cadb6e90556fecb9e41de694592894c9adff7e6c52c9428171f50847fe690`), `run.log`, `artifacts.sha256` và 29 artifact ODT/DOCX/PDF đã lưu; `soffice.err` rỗng.
- **Giới hạn:** không có header SDK C++ UNO local (`lok-headers` chỉ có header LibreOfficeKit); không tải mạng; chưa có runtime Windows/macOS; tiến trình soffice spike **không** chạy trong sandbox Landlock/seccomp production; probe dùng API tài liệu UNO trực tiếp, chưa có bridge/protocol production; chưa claim UI workflow hay đa OS. Kết quả là bằng chứng năng lực trên runtime Linux cache này, không phải tính năng hoàn chỉnh.

## 2. Ma trận năng lực (19 workflow; 15 PASS, 4 FAIL)

| Workflow | Cách/ API | Kết quả | Tóm tắt bằng chứng |
|---|---|---|---|
| Mở định dạng baseline | `Desktop.loadComponentFromURL` trên DOCX/ODT/RTF/TXT + fixture styles/lists/tables/sections | **PASS** | Tất cả mở hidden; đọc độ dài text và `PageCount` |
| Phân trang / page count | `XTextView.PageCount` + xuất PDF | **PASS** | Tài liệu cơ bản 1 → 5 trang sau 80 dòng dài, PDF cũng 5; `sections-layout` PageCount 3 và PDF 3 |
| References: TOC | `com.sun.star.text.ContentIndex` + `insertTextContent` + `index.update()`; lưu ODT/DOCX/PDF | **PASS** | Index count 1; ODT có `text:table-of-content`; PDF có "Contents Probe"; DOCX 5932 byte. No-arg LOK dispatch `.uno:InsertTableOfContents` trên doc mới để index count **0** |
| References: footnote/endnote | `com.sun.star.text.Footnote` / `Endnote` + `insertTextContent` | **PASS** | Footnote 1, endnote 1; ODT có `text:note`/`text:note-body`; ODT/DOCX đã lưu |
| References: header/footer/số trang | PageStyle `HeaderIsOn`/`FooterIsOn`/`HeaderText`/`FooterText` + `TextField.PageNumber` | **PASS** | ODT có `style:header`/`style:footer`/`text:page-number`; PDF chứa cả header và footer; DOCX đã lưu |
| References: hyperlink | thuộc tính `HyperLinkURL` của paragraph cursor | **PASS** | ODT có hyperlink; PDF chứa nhãn; ghi chú Writer từ chối `TextField.URL` ("use HyperLinkURL text property") — dùng cursor API |
| References: bookmark/cross-reference | `Bookmark` qua `createInstanceWithArguments` + `TextField.GetReference` | **PASS** | ODT có bookmark + `text:bookmark-ref`/reference field; không cần DOCX cho pass này |
| References: symbol/equation | dispatch `.uno:InsertSymbol`/`InsertMath`/`InsertObjectStarMath`/`InsertFormula` | **FAIL** | Lệnh dispatch nhưng embedded object 0, draw page 0, không có `math:math`/`draw:object` trong ODT lưu; chưa chứng minh API/UI headless |
| Review: comments | `com.sun.star.text.textfield.Annotation` + `insertTextContent` | **PASS** | ODT `office:annotation` chứa nội dung probe; ODT/DOCX đã lưu |
| Review: track changes accept/reject | `RecordChanges=true` + sửa + `Redlines` + dispatch `.uno:AcceptAllTrackedChanges` / `.uno:RejectAllTrackedChanges` | **PASS** | Redline 1 trước; accept-all 0, reject-all 0; text probe bị reject đã xoá; ODT tracked-changes + DOCX đã lưu |
| Review: spelling/proofing | `LinguServiceManager`/`SpellChecker` + `.uno:SpellCheck` | **FAIL** | Service tồn tại, liệt kê 68 locale gồm en-US, nhưng `isValid`/`spell` ném `CannotConvertException: Type 17 is not supported!`; runtime curated không có từ điển Hunspell `.aff/.dic`; tích hợp proofing/callback UI chưa chứng minh |
| Review: compare/restrict | dispatch `.uno:CompareDocuments`/`Protect`/`EditDoc`/`SetDocumentReadOnly` | **FAIL** | Lệnh trả dispatch event nhưng không có kết quả bảo vệ/so sánh kiểm chứng được; ngữ nghĩa dialog/quyền tương tác chưa giải quyết headless |
| Contextual: tạo/định dạng bảng | `TextTable.initialize(3,3)` + text/BackColor/CharWeight ô + `TableColumnSeparators` | **PASS (một phần)** | 1 bảng, ODT `table:table` + shading + độ rộng cột; selection controller là `TextRanges`; ODT/DOCX đã lưu. API gộp ô chưa chứng minh (lỗi method) — ribbon contextual vẫn cần callback selection |
| Contextual: chèn/định dạng ảnh | `GraphicProvider` + `TextGraphicObject` width/height/AS_CHARACTER | **PASS** | 1 graphic object; ODT `draw:image`; ODT/DOCX đã lưu; chọn đối tượng/UI contextual cần callback bridge |
| Styles: tạo/sửa/áp dụng | ParagraphStyles `insertByName` + `ParagraphStyle` CharWeight/Height/Color + `ParaStyleName` | **PASS** | Style tùy chỉnh có và áp dụng trong ODT/DOCX (`PHO_20_Spy_20_Style`/`PHO Spy Style`) |
| Layout: lề/paragraph/FontHeight | PageStyle margins + cursor `CharHeight`, `ParaFirstLineIndent`, `ParaRightMargin`, `ParaTopMargin`, `ParaBottomMargin` | **PASS** | Cả 8 check đúng trong ODT (biên 0.3937/0.3543/0.472/0.4331 in, 14pt, text-indent 0.1965 in, phải 0.1181 in, biên đoạn 0.0783 in); ODT/DOCX đã lưu |
| Xuất/render PDF | `storeToURL` `writer_pdf_Export` trên fixture sections | **PASS** | `%PDF-`, 3 trang, PDF text có "Portrait section"; interface `XRenderable` có |
| Dialog/in native | `.uno:Print` + kiểm XPrintable | **FAIL** | Dispatch trả về nhưng headless không chứng minh workflow máy in/driver; tích hợp in OS là việc riêng |
| Sandbox/cô lập: pipe local | soffice profile riêng trên named pipe local, không URL TCP | **PASS (chỉ transport)** | Kết nối chạy; probe chạy **không sandbox**; production cần review Landlock/seccomp/allowlist/profile/crash/timeout/cap |

Chi tiết JSON đầy đủ và artifact từng check ở `spike/uno-backend/evidence/results.json`, `run.log`, `environment.txt`, `artifacts.sha256`.

## 3. Đánh giá cô lập, license/SBOM, chi phí và 3 OS

- **Cô lập/sandbox:** pipe local tránh TCP listen socket, nhưng UNO worker production phải chạy cùng mô hình fail-closed như bridge C++: allowlist filesystem Landlock, seccomp chặn mạng với ngoại lệ tối thiểu cho transport local đã chọn (named pipe/AF_UNIX hoặc tốt hơn là IPC stdio riêng để không lộ UNO), profile hardening, không macro/script/external link, cap frame/args, allowlist operation có kiểu (không bao giờ cho câu lệnh/script/URL UNO tùy ý), kill process group/timeout/restart/cleanup và kiểm orphan. Seccomp hiện chặn rộng syscall socket; mở riêng transport cần thay đổi bảo mật R3 được review và test negative. Profile/temp phải riêng tư; copy session và an toàn save/`SourceChanged` vẫn ở engine, không ở worker.
- **Chênh lệch license/SBOM:** spike dùng `libobasis26.8-pyuno` + Python đi kèm trong runtime cache ngoài repo; worker production dùng pyuno/libpython thêm Python runtime/pyuno vào bundle (MPL-2.0 và notice bên thứ ba đi kèm; SBOM P0/TDF + ký pháp lý người vẫn mở). Worker C++ UNO sẽ cần SDK/header UNO làm dependency build-time/R3 (không có local). Không đổi dependency/pin trong spike này; blocker pháp lý/SBOM P0 vẫn để sau.
- **Chi phí/3 OS:** probe headless Linux chạy với artifact cache; macOS/Windows cần đóng gói UNO/pyuno, sandbox tương đương (seatbelt/Job Object), dialog in native, từ điển và ký riêng + smoke tay. Worker Python thêm kích thước/attack surface runtime; worker C++ UNO có thể gọn hơn nhưng thêm SDK/build/license. Spell checking còn cần dữ liệu từ điển đã audit (license/kích thước) và đường gọi linguistic chạy được; symbol/equation cần probe object/API riêng; compare/restrict và in native cần thiết kế tương tác/OS.

## 4. Khuyến nghị (kết luận spike — chưa áp dụng production)

**Áp dụng có điều kiện Phương án A qua prototype UNO worker local có sandbox/allowlist** cho các workflow đã chứng minh ở trên (TOC, footnote/endnote, header/footer/số trang, hyperlink, bookmark/cross-reference, comments, track changes accept/reject, chèn/định dạng bảng/ảnh cơ bản, tạo/sửa/áp Styles, lề/thụt/FontHeight, page count/phân trang, xuất PDF). Dùng **schema operation tài liệu có kiểu** trong protocol worker (API tài liệu UNO trực tiếp), không dispatch `.uno` tùy ý: lệnh no-arg LOK thất bại với TOC, và UNO không giới hạn là rủi ro bảo mật. **Không** enable symbol/equation, spelling/proofing, compare/restrict hay in native lúc này; giữ disabled kèm lý do trung thực tới khi probe riêng (và quyết định từ điển/license, in OS/bảo mật) pass. Đồng tồn với bridge LOK pinned phải giữ save/`SourceChanged`/recovery/an toàn engine ở Rust và qua gate fixture/negative/sandbox. Không claim hoàn thành parity Word.

**Kế hoạch R3 tiếp theo (cần duyệt riêng trước mọi thay đổi production):**
1. Chọn implementation worker (C++ UNO SDK vs pyuno/Python bundle) kèm tác động dependency/pin/bundle/SBOM/pháp lý; cập nhật xử lý SBOM/pháp lý P0.
2. Viết schema/allowlist protocol worker + test negative; thêm fixture comments/revisions/TOC/notes/headers/styles/margins/pagination và mở rộng harness P0.1 tương ứng.
3. Thiết kế/test policy sandbox/Landlock/seccomp cho transport local, profile hardening, cap, crash/timeout/kill/restart và dọn orphan; xác nhận worker không chạy macro/script/external link/mạng.
4. Chỉ enable UI sau khi operation backend qua test fixture + negative + sandbox; khi đó mới bỏ lý do disabled; giữ i18n/AccessKit/blocker trung thực.
5. Công việc nền tảng: Linux trước, rồi macOS/Windows đóng gói/sandbox/in/từ điển; đổi workflow CI là PR R3 riêng.

**Trạng thái branch spike:** code probe, log/artifact bằng chứng và báo cáo này chỉ nằm trên `spike/uno-backend` (không merge). Main/PR #32 giữ LOK pinned 26.8.3.1 và UI disabled trung thực. Không âm thầm đổi quyết định backend của chủ dự án; quyết định Phương án A đã ghi được tôn trọng và không R3 nào được tự duyệt.
