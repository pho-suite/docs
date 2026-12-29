# Đặc tả và audit tinh chỉnh giao diện (P5d)

**English:** [DESIGN-POLISH.en.md](DESIGN-POLISH.en.md)

**Cập nhật:** 2026-12-23. **Trạng thái:** P5d đã triển khai tinh chỉnh giao diện clean-room
cho UI local (đã merge `be2cd6d`) cùng slice UI-first **giao diện Office mới** (5 giao diện Office, tùy chọn
màu trang, tùy chọn hiển thị dải lệnh, icon Fluent MIT, titlebar/ribbon/Backstage/Options mới), đã merge PR #33
(`d1b9ecc`), và slice Word live-parity (ảnh 1920×1032, titlebar tích hợp, Options kiểu Word, component
`office.rs` dùng lại); xem §8, §9, §10, §11 và UI-PLAN §9. Sửa theo review độc lập ở §5, chương trình ngang Word 1:1/giao thức tham chiếu cố định ở §7
và UI-PLAN §8. (token/theme, typography, icon Fluent MIT, ribbon/QAT/tab gọn, canvas trang,
Start/Backstage, Options, pane/view, dialog và thanh trạng thái; cùng slice giao diện Office mới ở §8); ảnh chụp app thật ở
[`docs/images/visual-polish/`](images/visual-polish/README.md). Khoảng trống còn lại ghi ở §5
(không sao chép asset/icon/font của Microsoft).

## 1. Ranh giới clean-room (A8)

Học **nguyên tắc thị giác và bố cục** (mật độ, nhóm lệnh, phân cấp, khoảng cách, phản hồi trạng thái,
elevation, không gian trang giấy) từ gói nghiên cứu Word nội bộ, ảnh tham chiếu Microsoft Support/Office
untracked (chỉ xem làm tham chiếu hành vi/bố cục; một số là ảnh legacy/Word web/Copilot đa nền tảng, không
phải baseline cố định) và quy ước UI công khai. Không sao chép screenshot, logo, avatar, template, font,
thương hiệu hay code Microsoft, và không nhúng/theo dấu screenshot/logo/font Microsoft nào. Typography
dùng Inter từ dependency craft-ui đã ghim; không bundle font Microsoft (kể cả Segoe Fluent Icons/Segoe MDL2
Assets). Ảnh trong `docs/images/visual-polish/` là ảnh app PHO Docs gốc; ảnh tham chiếu để untracked ngoài repo.

**Ngoại lệ icon A8 (duyệt 2026-12-21):** PHO Docs thay icon tự vẽ P5d bằng icon SVG generic từ **Microsoft
Fluent UI System Icons** theo **MIT License**, pin commit `acc9fdaa5aa29883ff9acf9b5c944c18d2eb7331`, không
sao chép logo/thương hiệu/screenshot/font Microsoft. Asset, ánh xạ, SHA-256, `LICENSE-MIT` (Copyright (c)
2020 Microsoft Corporation), `NOTICE.md` và `manifest.json` ở `crates/ui-egui/icons/fluent/`;
`scripts/check-icons.py` (chạy trong `scripts/ui-check.sh`) kiểm commit pin, license MIT/copyright đầy đủ,
hash manifest, tập SVG 24 px thường/filled đơn sắc generic cho phép và không font/file lạ, kèm self-test negative.
`crates/ui-egui/src/icons.rs` ánh xạ mọi `UiIcon`/lệnh/Backstage/status sang bộ craft-ui `AppIcons`
(đăng ký, không thêm dependency, không unsafe).

**Kiểm tra icon 30/12/2026:** Render toàn bộ danh mục phát hiện 15 SVG upstream bị chọn nhầm biến thể Ukraine, Hàn, Trung, kể cả các trạng thái thường/đậm của Bold, Italic, Underline, Strikeout. Thay bằng bản generic đúng commit đã pin; hai icon được thay tiếp bằng hình gốc PHO. Danh mục `icons/pho/` ban đầu gồm 16 pictogram hình học tự vẽ; sau đối chiếu toàn danh mục Fluent đã pin, 11 icon được thay bằng SVG chính thức, chỉ giữ 5 icon PHO vì mẫu Fluent gần nhất đã dùng cho chức năng khác; các icon vẫn tô theo theme, có giấy phép repo và manifest hash riêng. Gate từ chối đường dẫn biến thể ngôn ngữ và SVG PHO chứa nội dung bên ngoài hoặc không đơn sắc. Test Rust kiểm tra ID đăng ký thật và parse mọi SVG qua bộ parser giới hạn của app. Không sao chép ảnh/icon độc quyền Word. Xem [báo cáo kiểm tra](ICON-AUDIT.md).

## 2. Checklist tương đương thị giác đo được

| Khu vực | Quy tắc P5d đo được | Bằng chứng triển khai |
|---|---|---|
| Lưới bố cục / mật độ | Nhịp 4/8 px; cao chrome: title/QAT 40, tab 39, ribbon 98, status 22, ruler 20, nav 270; control cao 28; lề ngoài trang 28 | `theme::spacing`, `theme::size`; test theme |
| Phân cấp typography | Inter Regular/SemiBold (craft-ui): caption 11, label 12, body 13, title 14, heading 20, display token 26; tiêu đề strong; phụ muted; mọi chuỗi người dùng qua i18n + catalog vi | `theme::font`, `shell.rs`, test i18n UI |
| Ribbon | Nhóm kiểu Office gọn: control 1/2 hàng (tối đa 2 hàng; combo + nút icon hoặc tối đa 4 lệnh icon+nhãn xếp dọc), divider 1 px, nhãn nhóm caption 11 ở đáy, padding 4/8; icon có tooltip + tên trợ năng; toggle/underline trạng thái; disabled mờ kèm lý do trung thực; cuộn ngang khi tràn | `render_ribbon`, `render_ribbon_group`, `render_compact_command`, `render_stacked_command`; `editor-*-{light,dark}.png` |
| QAT / titlebar | Thanh 40 px kiểu mới: dấu app, pill AutoSave On/Off, icon QAT gọn (theo QAT đã lưu), tên tài liệu (14 SemiBold) kèm trạng thái Modified/Saved (vẫn hiện ở chrome gọn Read/Focus/Outline/Draft), hộp Search bo tròn căn giữa, pill hồ sơ PHO local, Help, menu Cửa sổ, và nút caption thêm theo right-to-left đúng thứ tự Close→Maximize→Minimize (Close ngoài cùng phải); dải accent cho Nhiều màu | `shell.rs` `show_document`/`caption_buttons`; test titlebar/compact |
| Tab ribbon | Nút File có icon, tab có hover/underline accent khi chọn (không còn pill chữ thô), key tip vẫn nối vào nhãn, tab contextual disabled kèm lý do | panel tab trong `shell.rs`; `editor-*-*.png` |
| Start / Backstage | Rail nav chrome 232 px có icon + trạng thái accent khi chọn; nền sáng với card nổi căn giữa (tối đa 920 px, lề 16 px, padding 24, bo 8, viền + shadow nhẹ); phân cấp heading/body; hành động Start Mở/Mẫu/Trống có icon; các trang Backstage nằm trong cùng card | `page_card`, `nav_button`, `show_root`, `show_backstage`; `start-*`, `backstage-*-*` |
| Options | Nút trang có icon (enabled/disabled trung thực), nền card; General có Office Theme (Dùng cài đặt hệ thống/Trắng/Xám đậm/Đen/Nhiều màu) và Không bao giờ đổi màu trang tài liệu; dialog Options stage thay đổi và lưu/áp khi OK (§10; trang Backstage vẫn áp ngay); Display tóm tắt theme/ruler/zoom; checkbox/nhãn theo theme | `render_options_page`, `render_theme_controls`, preference `state.rs`; `options-*-*` |
| Canvas / trang giấy | Workspace xám từ `surface.canvas`; trang giấy căn giữa (trắng ở light / trắng ấm ở dark) bo 4 px, viền 1 px, shadow mềm nhiều lớp, lề 28 px; raster tile vẽ trên trang; vẫn một trang (không giả page gap); `Page Width`/`Fit Page` trừ 2×`PAGE_MARGIN` nên vừa không scrollbar; ruler dạng dải nổi có divider/tick/mốc lề accent, ruler dọc chiếm width trước ruler ngang, item-spacing 0 + `ruler_layout` canh cả hai biên ruler với mép trang khi fit (không cộng đôi 8 px) | `render_canvas`, `ruler_layout`, `render_ruler`, `preset_zoom`; test `p5d_preset_zoom_accounts_page_margins_and_rulers`, `p5d_ruler_layout_aligns_page_edges_when_fit`; `editor-*-*`, `panes-rulers-*` |
| Thanh trạng thái | Dải chrome 22 px, chữ caption 11; trái status/Page/Words/Proofing/Text Predictions/Accessibility; phải menu `⋯` chứa Text mode, Language, AutoSave và Saved/Modified kèm tooltip/tên trợ năng; icon zoom out/in, slider + ô %, preset (Page Width/Fit Page/100%), cảnh báo tile cap | panel status trong `shell.rs`; `editor-*`, `view-text-mode-*` |
| Icon / trạng thái | 138 ánh xạ `UiIcon` trên 130 SVG canonical Fluent MIT pin và 5 SVG PHO gốc (manifest SHA-256 riêng; 24 px đơn sắc regular/filled; ngoại lệ A8) đăng ký qua craft-ui `AppIcons`/`IconSpec::svg`, tint theo ink/state theme; gate `check-icons.py` + self-test negative; giữ hover/pressed/selected/disabled/focus ring/tooltip/AccessKit; không logo/thương hiệu/font Segoe/screenshot Microsoft | `icons.rs`, `crates/ui-egui/icons/fluent/`, `scripts/check-icons.py`; test phủ icon; ảnh |
| Giao diện Office/token | Mọi màu thô chỉ ở `theme.rs`; palette riêng cho Use system (White/Black theo OS), White, Dark Gray, Black, Colorful (+dải accent), `ThemeDef` craft-ui pin cho component; token trang/shadow/workspace/hover/pressed/selected/disabled/chip; giấy trắng mặc định ở Dark Gray/Black để khớp ảnh Word; bỏ tick Never change mới đổi tile tối/chữ sáng (có test); lưu/áp/repaint; giá trị sai về System | `theme.rs`, test theme tokens/page recolor/contrast AA+AAA, test preference state |
| Elevation / motion | Card, dialog, alert, menu dùng mặt raised + viền + shadow của craft-theme/egui; trang có shadow nhiều lớp; không thêm animation trang trí; motion token giữ mặc định reduced-motion (`reduced_motion: true` tới khi nối tín hiệu OS/preference); thứ tự nút dialog Primary rồi Cancel/Close; nhãn dài wrap/ellipsize trong card cố định | `page_card`, `Dialog`/`Alert`, `theme::resolve_theme`; `dialog-*-*` |

## 3. Màn hình và bằng chứng

Các màn baseline P5d có ảnh sáng + tối từ app thật dùng bridge LibreOfficeKit cache
(45 màn × 2 theme = 90 PNG) trong [`docs/images/visual-polish/`](images/visual-polish/README.md):
Start, tab editor (Home/Insert/Layout/References/Review/View), Backstage (Home/New/Open/Recent/
Info/Info-history/Save/Save As/Print/Export PDF/Options), trang Options (General/Display/Save/
Language/Quick Access Toolbar/Proofing/Customize Ribbon/Trust Center; Advanced/Add-ins vẫn
disabled trung thực), Find/Replace, Command Search, Insert Table/Picture, Word Count,
Font/Paragraph, Alert, đóng chưa lưu, Recovery draft, pane Điều hướng + Kiểu, ruler, view
Read/Focus/Outline/Draft, Text mode fallback, mini toolbar vùng chọn và context menu. 90 PNG này
là baseline P5d có trước slice UI-first giao diện Office mới (§8); slice Word live-parity đã thêm chín
ảnh live đúng 1920×1032 dưới `docs/images/visual-polish/live/` (§9), còn recapture đủ Office theme
45×2 vẫn follow-up.

Kiểm tự động: `./scripts/security-check.sh` (fmt/clippy/85 test UI/i18n/raw-colour/sandbox +
smoke C++/MSRV/cargo-deny); test UI gồm contrast token, phủ icon/khóa ổn định, roundtrip
preference (gồm theme lưu) và các test recovery/dialog recovery/lý do disabled hiện có.

## 4. Cách chụp

App baseline P5d được chạy từ cây mã nguồn trên X11 với program/fontconfig LibreOffice 26.8.3.1
curated trong cache (`PHO_DOCS_CORE`, `PHO_DOCS_LO_PROGRAM`, `PHO_DOCS_FONT_CONFIG`,
`PHO_DOCS_STATE_DIR`); baseline P5d ghi preference legacy `theme=light|dark` vào file state riêng
và từng màn được điều khiển bằng click/phím UI thật qua helper XTest local rồi chụp bằng
`import -window <client>`. Slice UI-first hiện tại dùng Office theme lưu bền (Options → General /
`theme=...`) và có thể chụp ở geometry cố định bằng `scripts/capture-live-window.py` (§9). Cửa sổ Start gốc được chụp trước khi unmap; viewport
tài liệu chụp như cửa sổ client riêng. Không ảnh nào bị chỉnh sửa hay lấy từ bên ngoài.

## 5. Khoảng trống so với Microsoft Word (trung thực)

- Icon dùng SVG generic Fluent UI System Icons theo MIT (ngoại lệ A8); §10 thêm biến thể monochrome filled cho toggle định dạng active (không dùng asset Fluent màu) và logo PHO Docs gốc; metric ribbon chính xác, bo góc cửa sổ OS/Mica, motion/elevation Fluent và font
  độc quyền (Segoe) cố ý không sao chép. Mật độ/palette gần cấu trúc, không giống từng pixel.
- Tràn ribbon dùng cuộn ngang thay vì menu overflow thu gọn kiểu Word; tab contextual vẫn
  disabled kèm lý do; chưa có Touch/keytip overlay cho mọi lệnh.
- Page gaps/multi-page, bố cục trang liên tục thật và điều hướng tổng số trang vẫn là blocker
  tính năng từ P4 (disabled kèm lý do trung thực); P5d chỉ tinh chỉnh trang đơn và workspace hiện có.
- Command Search là panel trên cùng chứ không phải palette nổi có chọn hàng bằng bàn phím;
  context menu/mini toolbar dùng menu craft-ui/egui với surface theme, chưa phải elevation Office riêng.
- Titlebar/caption button bản địa Windows/macOS vẫn dùng decoration OS
  (`PHO_DOCS_TITLEBAR` app frame là việc tiếp theo); contrast mới test unit cho token chữ, chưa
  audit tự động mọi trạng thái/theme OS; preference reduced-motion riêng (hiện motion token giữ
  mặc định reduced-motion), rà screen-reader/bàn phím thủ công và QA thị giác release/3 OS vẫn thuộc
  P5c/tiếp theo.
- Không tuyên bố giống Microsoft Word từng pixel hay được Microsoft bảo trợ; không chứa
  screenshot, logo, avatar, font độc quyền (gồm Segoe Fluent Icons/MDL2) hay thương hiệu Microsoft;
  asset gốc Microsoft duy nhất là SVG generic Fluent UI System Icons theo MIT có license/copyright/
  manifest/check đầy đủ (ngoại lệ A8).
- Xấp xỉ icon Fluent được ghi rõ: `SpacingIncrease` dùng `text_add_space_before` và
  `SpacingDecrease` dùng `text_add_space_after` (manifest pin không có glyph giảm/xoá khoảng cách);
  `FirstLineIndent`/`RightIndent` dùng chung `HangingIndent`; lệnh dự kiến Draw/Design/Mailings/Help
  mượn Edit/ThemeLight/File/Help. Glyph chính xác cần pin commit, notice/manifest/hash và cập nhật
  `check-icons.py`.

**Sửa theo review độc lập (2026-12-21):** gói ảnh handoff review độc lập dùng đến từ `5c38f69` (lần chụp P5d đầu),
trong khi nguồn P5d đã merge là `be2cd6d` với 90 ảnh chụp lại và sửa review; finding dựa trên ảnh cũ phải
kiểm lại bằng ảnh mới. Sáu ảnh Word tham chiếu của review độc lập khác ngôn ngữ/độ phân giải (không phải baseline cố định),
danh mục 89 mục là taxonomy hành vi (không phải 89 ảnh Word khớp), và nhận định cũ Recent/Pinned thiếu đã lỗi thời
(source có danh sách local lưu bền). Smoke 4 định dạng DOCX/ODT/RTF/TXT cơ bản đã chứng minh, nhưng fidelity/phân trang
DOCX phức tạp vẫn chưa chứng minh (bộ P0.1 hiện chỉ phủ text/style/list/table/section cơ bản; cấu trúc chưa hỗ trợ vẫn liệt kê rõ).
Việc thiếu Draw/Mailings/Help/Developer/cloud là quyết định phạm vi đã ghi, không phải tất cả đều lỗi; thiếu References/Review/
contextual là blocker backend LOK pinned (xem BACKEND-DECISION). Baseline Word 365 Windows 11 cố định đã có untracked (§8.1); PHO đã có ảnh live 1920×1032 cho các trạng thái §9, còn đo cặp đầy đủ vẫn follow-up.

## 6. Audit chi tiết + flow parity (yêu cầu mở rộng P5d)

Mục này ghi audit "detail-level và flow parity" mở rộng sau bộ ảnh P5d đầu tiên. Chỉ so sánh
hành vi/bố cục clean-room: không sao chép asset, icon, logo, screenshot, font, thương hiệu hay
code Microsoft, và không gọi PHO Docs là Word.

### 6.1 Token chi tiết (đo/triển khai)

- **Chiều cao chrome**: title/QAT 40, tab 39, ribbon 98 (1–2 hàng control, caption nhóm dưới),
  status 22, ruler 20, nav 232; control 28; lề workspace 28; gutter card 16 mỗi bên; card tối đa
  920, padding trong 24, bo 8, viền 1, shadow [0,4] blur 14; trang bo 4; status không shadow.
- **Khoảng cách**: thang 4/8 (`XS=4, SM=8, MD=12, XL=24, XXL=32`), micro-gap 2 px trong hàng
  ribbon, `item_spacing = 0` quanh gutter card, offset ruler và frame mini-toolbar để tránh trôi
  8 px (test phủ metrics card/ruler).
- **Typography**: Inter Regular/SemiBold từ craft-ui; caption 11, label 12, body 13, title 14,
  heading 20, display token 26; tiêu đề strong; phụ muted; wrap/ellipsis cho copy card và nhãn lệnh.
- **Icon**: SVG generic Fluent UI System Icons MIT 24 px (tint một màu theo ink/state theme, ngoại lệ
  A8) cùng xấp xỉ spacing/indent/lệnh dự kiến đã ghi ở trên; tooltip + nhãn AccessKit cho nút icon
  (gồm zoom out/in).
- **Trạng thái**: Variant craft-ui hover/pressed/selected/disabled, widget theme
  noninteractive/inactive/hovered/active/open, focus ring `line.focus`, lý do disabled vẫn hiện
  trong tooltip (thẻ Styles disabled dùng nền frame + chữ phụ + lý do trung thực); đổi theme gọi
  repaint.
- **Viền/bo/elevation**: card/popup/dialog 8 px, trang 4 px, control 4 px; shadow trang nhiều lớp;
  mặt card/dialog/menu nổi; không màu thô ngoài `theme.rs`.
- **Token/dữ liệu**: token Office theme đạt AA ≥4.5 và chữ primary AAA ≥7 bằng test unit; preference
  `theme` sai quay về System; file preference cũ thiếu `never_change_page_color` mặc định tick (giấy
  trắng); `ThemeDef` được cache `LazyLock<Arc<_>>` theo theme (không clone mỗi frame); nhóm
  zoom/autosave/text-mode/language trên status là icon-only có nhãn/tooltip.

### 6.2 Flow parity (đã có / tồn tại / blocker)

| Luồng kiểu Word | Trạng thái PHO Docs | Bằng chứng / blocker |
|---|---|---|
| Start → Backstage toàn cửa sổ → editor | Cửa sổ Start/Home với rail File; Backstage tài liệu thay chrome bằng Back; editor quay lại qua Back/Back to document | `start-*`, `backstage-*`, `editor-*` |
| Thứ tự tab/nhóm/lệnh ribbon | Home (Clipboard/Font/Paragraph/Styles/Editing/History/Zoom), Insert (Pages/Tables/Illustrations/Links), Layout, References, Review, View theo thứ tự registry; nhóm icon gọn + placeholder disabled trung thực | `editor-*`; test registry |
| Tùy chọn hiển thị dải lệnh, QAT/contextual | Menu ChevronDown Fluent với Always/Show tabs only/Auto-hide lưu bền; Show tabs only mở ribbon khi click tab tới khi bấm canvas, Auto-hide theo con trỏ ở vùng trên/ribbon; QAT icon lưu bền; tab contextual disabled tới khi pinned LOK phát selection đối tượng | `editor-*`, options keyboard, test registry |
| Thứ tự nav File Backstage | Home, New, Open, Recent, Info, Save, Save As, Print, Export PDF, Options; Print preview PDF + panel đường dẫn Save As/Export | `backstage-*`, `backstage-info-history-*` |
| Trang Options | General (Office Theme 5 lựa chọn, Never change document page color), Display (tóm tắt theme/ruler/zoom), Save, Language, Quick Access Toolbar, Proofing, Customize Ribbon, Trust Center; Advanced/Add-ins disabled trung thực | `options-*-*` |
| Mini toolbar/context menu/Paste options | Hiện khi LOK có selection khác rỗng + caret; lệnh icon+nhãn; vùng chặn pointer dùng rect Area thật (gồm nhãn tiếng Việt); Paste options text thuần, rich HTML/RTF blocked R3 | `selection-mini-toolbar-*`, `context-menu-*`; test mini-toolbar p5d |
| Find/Replace, Command Search | Thanh Ctrl+F/H, panel tìm Ctrl/Alt+Q có icon, lý do disabled và metadata phím tắt | `dialog-find-*`, `dialog-replace-*`, `command-search-*`; test |
| Font/Paragraph, Word Count, Insert Table/Picture | Dialog craft-ui với control đã kiểm, hàng icon gọn, blocker trung thực; Insert Table 1..20; ảnh local ≤10 MiB | `dialog-*`; test UI/engine |
| Save / Save As / Print preview / Export PDF | Lưu/Save As rõ ràng local, từ chối SourceChanged, PDF preview/export trong state area, dialog máy in OS vẫn blocker | `backstage-save*`, `backstage-print-*`, `backstage-export-pdf-*`; test engine/UI |
| Read/Focus/Outline/Draft/Text mode + Escape | Escape thoát view phụ chỉ khi không có Find/palette/modal/action panel; Text mode điều hướng dòng; compact chrome | `view-*-*`; test `p4c2`/`p4c3` |
| Phím tắt/key tip/Alt | Phím tắt registry (Ctrl+S/Shift+S, Z/Y, F/H, B/I/U, N/P…), key tip Alt F/H/I/L/R/E/V, Escape huỷ key tip | test `commands`/`shell` |
| Close/unsaved/recovery/SourceChanged | Dialog đóng dirty Save/Discard/Cancel, recovery Restore/Discard/Keep, breaker 2 crash, cảnh báo từ chối SourceChanged | `dialog-unsaved-*`, `dialog-recovery-*`, `dialog-alert-*`; test UI/engine |
| Đa cửa sổ / menu Window / empty-dirty-error | Một viewport/cửa sổ mỗi tài liệu, menu Window focus, Start recent/pinned, empty/gallery, alert | `start-*`, test; handoff chỉ Linux |
| Không giả / blocker | Page gaps/multi-page thật, Go To trang thật, contextual selection, dialog máy in OS, opt-in font hệ thống, clipboard rich, preference reduced-motion | Disabled kèm lý do hoặc ghi DESIGN-POLISH §5/P4/P5c; không fake |

Bộ ảnh `docs/images/visual-polish/` vẫn là baseline light/dark P5d 90 ảnh; slice Word live-parity thêm chín ảnh live đúng 1920×1032 dưới `live/` (§9), còn recapture đủ Office theme 44×2 là follow-up. Sửa review cũng thêm test fit-page margins, gutter card/
màn hẹp, canh biên ruler và biên pointer mini-toolbar đo thật (gồm nhãn tiếng Việt).

## 7. Giao thức môi trường tham chiếu cố định (mục tiêu ngang Word 1:1, clean-room)

Giao thức này chi phối mọi tuyên bố PHO Docs khớp shell/layout/tương tác/chi tiết/flow desktop của Microsoft Word.
Đây là **giao thức đo lường**; không sao chép asset hay font Word vào sản phẩm. Review độc lập ngày 2026-12-21
ghi nhận chưa có baseline Word cố định trực tiếp trong workspace Linux này; gói tham chiếu cố định và ảnh live PHO 1920×1032 hiện có (§8.1, §9), nhưng so sánh pixel/overlay đầy đủ theo cặp vẫn chờ. Gói ảnh handoff lấy từ `5c38f69` (trước sửa review P5d); nguồn P5d đã merge là `be2cd6d`
(90 ảnh chụp lại) và phải là nguồn so sánh.

### 7.1 Môi trường tham chiếu bắt buộc

| Tham số | Giá trị bắt buộc |
|---|---|
| Sản phẩm | Microsoft Word cho Microsoft 365, desktop Windows (chỉ tham chiếu, không bao giờ ship) |
| OS / scale | Windows 11; màn hình 1920×1080 scale 100% (ghi thực tế nếu khác) |
| Ngôn ngữ/locale UI | English (United States) |
| Theme | Light trước, rồi Dark (thiết lập Office theme), ghi cả hai |
| Cửa sổ | Maximize; ghi kích thước client; chỉ chụp vùng client |
| View | Print Layout; A4 lề mặc định; cùng text fixture/seed với PHO; ghi font tài liệu (fallback ghi rõ) |
| Ribbon | Mở rộng, tab Home active mặc định; ghi ribbon display options |
| Tài khoản/riêng tư | Ẩn tên/account cá nhân; đóng thông báo/cửa sổ khác |
| Ghi mỗi lần chụp | Kênh/version/build Word từ File → Account → About Word; OS build `winver`; scale/độ phân giải; theme; locale; ngày giờ; công cụ chụp |
| Ghi phía PHO | Commit SHA đóng băng, build LO cache (`861effc5289d539f15c4c18d1ba8579ffd78728b`), hash font config bundled, OS/locale, display scale, kích thước viewport, SHA-256 manifest ảnh |

### 7.2 Ánh xạ 45 trạng thái chụp (PHO Docs ↔ trạng thái tham chiếu Word)

Chụp đúng 45 trạng thái logic này (cùng tên như `docs/images/visual-polish/README.md`) ở Light và Dark,
cùng kích thước viewport/cửa sổ và cùng text tài liệu:

| Nhóm | Tên trạng thái PHO (tổng 45) | Đích tham chiếu Word / ghi chú |
|---|---|---|
| Start (1) | `start` | Start/Home backstage Word với recent blank/seed local; account/cloud bỏ hoặc ngoài phạm vi |
| Ribbon editor (6) | `editor-home`, `editor-insert`, `editor-layout`, `editor-references`, `editor-review`, `editor-view` | Editor với ribbon mở rộng từng tab; tab/tính năng ngoài phạm vi giữ disabled/bỏ trung thực; không fake control active |
| Backstage (11) | `backstage-home`, `backstage-new`, `backstage-open`, `backstage-recent`, `backstage-info`, `backstage-info-history`, `backstage-save`, `backstage-saveas`, `backstage-print`, `backstage-export-pdf`, `backstage-options` | Trang File/Backstage toàn cửa sổ; mục cloud/account ngoài phạm vi; Print tham chiếu chỉ có PDF preview tới khi có in native |
| Options (8) | `options-general`, `options-display`, `options-save`, `options-language`, `options-keyboard`, `options-proofing`, `options-customize-ribbon`, `options-trust-center` | Trang Options Word cho tập local đã làm; trang disabled/bỏ ghi là blocker phạm vi/backend |
| Overlay/tìm (3) | `command-search`, `context-menu`, `selection-mini-toolbar` | Search/Tell Me, context menu chuột phải, mini toolbar vùng chọn; ghi rõ thay thế local-first |
| Dialog (9) | `dialog-alert`, `dialog-find`, `dialog-font-paragraph`, `dialog-insert-picture`, `dialog-insert-table`, `dialog-recovery`, `dialog-replace`, `dialog-unsaved`, `dialog-word-count` | Dialog/bar tương ứng; field bị chặn backend/phạm vi vẫn disabled kèm lý do |
| Pane (2) | `panes-navigation-styles`, `panes-rulers` | Pane Navigation/Styles và cả hai ruler hiển thị |
| View (5) | `view-read`, `view-focus`, `view-outline`, `view-draft`, `view-text-mode` | Word Read Mode, Focus, Outline, Draft và fallback text AccessKit local của PHO (Word không có text-mode y hệt; ghi là PHO-specific) |

Ảnh tham chiếu ở vùng review/evidence untracked, không vào asset sản phẩm. Các mục Word chưa có tương đương
(References/Review nâng cao, contextual tab, in native) ghi thành blocker/phạm vi, không mô phỏng.

### 7.3 Quy trình chụp và so sánh

1. Đóng băng commit PHO và chụp lại đủ 45×2 ảnh từ build đó; ghi commit, build LO, hash font config,
   OS/locale/scale và SHA-256 từng file vào manifest.
2. Trên máy tham chiếu Windows, áp dụng §7.1; ghi version/build/scale/theme/locale; đóng thông báo;
   điều khiển Word thủ công (hoặc UI automation đã review) tới từng trạng thái ánh xạ.
3. Chỉ chụp vùng client Word bằng `scripts/capture-word-reference.ps1 -OutDir <dir> -Name <state>-<theme>`
   (chỉ dùng trên máy tham chiếu; không ship ảnh Word). Script lấy gốc vùng client qua `GetClientRect` + `ClientToScreen`
   và yêu cầu Word đang là cửa sổ foreground đã kiểm (`SetForegroundWindow`/`GetForegroundWindow`), từ chối chụp cửa sổ khác
   hoặc biên frame.
4. Lưu `word-<state>-<theme>.png` cạnh ảnh PHO trong thư mục review-only; kiểm kích thước/hash; không resize trừ khi ghi là qualitative.
5. Chạy `python3 scripts/compare-word-screenshots.py --pho docs/images/visual-polish --word <word-dir> --out-dir <diffs> --metrics <jsonl>`.
   Để so sánh khớp kích thước, chụp lại PHO ở đúng kích thước client của Word (vd 1920×1080 client). Ảnh PHO hiện có là 1100×684 (tài liệu) / 1280×684 (Start): so trực tiếp với Word 1920×1080 cần truyền rõ `--allow-resize` và chỉ là **qualitative**; thiếu cờ đó script báo `size_mismatch` và exit khác 0 (cặp thiếu hoặc Pillow bị bỏ qua cũng exit khác 0). Báo số đo (chiều cao chrome, spacing, màu, biên icon, metric chữ, diff/overlay) làm bằng chứng; định nghĩa và duyệt tolerance trước khi gọi cặp nào pass.
6. Không claim pixel identity hay 1:1 hoàn tất từ cặp qualitative, ảnh đa ngôn ngữ hoặc commit cũ. Gói tham chiếu cố định 88 ảnh Word 365 / Windows 11 đã có untracked (§8.1), và PHO đã có ảnh live 1920×1032 cho các trạng thái §9, nhưng so sánh cặp đầy đủ vẫn chỉ qualitative.

## 8. Slice UI-first giao diện Office mới (2026-12-21)

Slice này hướng tới **UI/UX Microsoft Word 1:1** (mọi màn hình, chi tiết nhỏ và flow) trong ranh giới
clean-room A8 ở trên; chưa claim hoàn thành pixel/1:1 khi chưa có bản chụp tham chiếu cố định.

- **5 giao diện Office:** Dùng cài đặt hệ thống (mặc định; theo sáng/tối OS → Trắng hoặc Đen), Trắng,
  Xám đậm, Đen, Nhiều màu (Trắng + dải accent chính trên titlebar/ribbon). Palette ngữ nghĩa, token
  trang/workspace/shadow/accent/chip và góc bo chỉ nằm trong `theme.rs`; pixel component
  craft-ui nhận `ThemeDef` pin tương ứng. Lựa chọn giao diện và trạng thái pill được lưu trong
  `preferences.txt` riêng tư (0600), áp dụng ngay + repaint; Options > General có bộ chọn Office Theme
  đúng flow Word; Backstage Info có tóm tắt Office Theme/hồ sơ local (không account/cloud).
- **Không bao giờ đổi màu trang tài liệu:** giấy trắng được giữ mặc định ở Xám đậm/Đen để khớp ảnh
  tham chiếu Word (checkbox đang tick); bỏ tick *Never change the document page color* trong Options >
  General sẽ bật biến đổi tile giấy-tối/chữ-sáng xác định (`recolor_page_bytes` + test). Trắng/Nhiều
  màu không bị ảnh hưởng. Test contrast AA và AAA cho chữ chính ở mọi giao diện và cả hai trạng thái trang.
- **Tùy chọn hiển thị dải lệnh:** lưu local các chế độ **Luôn hiển thị dải lệnh**, **Chỉ hiển thị thẻ**,
  **Tự ẩn dải lệnh** với icon ChevronDown Fluent/nhãn AccessKit/tooltip ở ribbon và hàng thẻ dự phòng.
  Chỉ hiển thị thẻ mở ribbon khi click tab và xoá trạng thái reveal khi bấm con trỏ trên canvas; Tự ẩn
  hiện khi con trỏ ở vùng trên bar/thẻ/ribbon và ẩn trên canvas; không giả trạng thái pin/collapse; cửa
  sổ hẹp giữ cuộn ngang thẻ/chip + tooltip.
- **Fluent UI System Icons (MIT, ngoại lệ A8):** 136 ánh xạ `UiIcon` trên 132 file SVG 24 px đơn sắc regular/filled
  generic (commit pin `acc9fdaa…`, MIT copyright + `LICENSE-MIT` đầy đủ), nạp qua craft-ui
  `register_app_icons`/`IconSpec::svg`, tint theo màu ink/state theme. Không chứa logo/thương hiệu
  Microsoft, font Segoe hay screenshot; gate `scripts/check-icons.py` + self-test negative và
  `ATTRIBUTION.md`/`NOTICE` ghi nguồn. Xấp xỉ được ghi trong `icons.rs` (§5): tăng/giảm khoảng cách
  paragraph mượn glyph before/after vì manifest pin không có glyph remove-space.
- **Chrome Office mới:** thanh title/QAT 40 px (tiêu đề trắng/xám, dải accent khi Nhiều màu) với app
  mark, pill AutoSave On/Off xanh lá, lệnh QAT, tên tài liệu + trạng thái Modified/Saved (vẫn giữ ở
  chrome gọn Read/Focus/Outline/Draft), hộp Search bo tròn căn giữa, pill hồ sơ PHO local, Help, menu
  Cửa sổ, và nút caption thêm right-to-left Close→Maximize→Minimize (Close ngoài cùng phải); hàng tab
  39 px theo thứ tự `File, Home, Insert, Draw, Design, Layout, References, Mailings, Review, View,
  Help` kèm chip `Comments`, `Editing` (đổi Read/Edit local), `Catch up`, `Share` primary đúng vị trí
  tham chiếu với lý do disabled trung thực (cloud/Share ngoài phạm vi v1); ribbon card 98 px bo góc
  viền mảnh, caption/nhóm/divider, nhóm Clipboard Paste lớn, thẻ Styles ngang (Normal/Title/Subtitle/
  Heading 1/2; thẻ disabled dùng nền frame/chữ phụ + lý do trung thực), placeholder Voice/Add-ins/
  Editor disabled, tab gọn khi cửa sổ hẹp. Backstage/Options/Dialog/Pane/View/Status dùng chung
  token/radius/typography/icon Fluent. `ThemeDef` craft-ui được cache `LazyLock<Arc<_>>`, mượn mỗi
  frame.
- **Khoảng trống thực tế:** bo góc cửa sổ OS/Mica chưa làm; titlebar tích hợp và caption plan đã có cho
  các frame đã chụp (§9), còn frame native macOS inset/tiling do nền tảng cung cấp; chưa dùng biến thể
  mọi icon Fluent vẫn đơn sắc (tint theo ink/state; không dùng asset màu/fixed-layer), logo PHO Docs gốc là artwork màu; account/avatar/Copilot, cloud Share/Comments/Catch up,
  Mail Merge, Macros, Add-ins và từ điển cloud vẫn bỏ/disabled trung thực; Backstage/Options/dialog chỉ
  tập local; baseline tham chiếu 88 ảnh Word 365/Windows 11 đã có untracked (§8.1); ảnh live PHO đúng
  1920×1032 đã commit cho các trạng thái §9, còn recapture đủ 44×2 vẫn follow-up. Không claim
  pixel-perfect/1:1 hoàn tất.
- **Trạng thái bằng chứng:** thay đổi theme/màu trang/icon/ribbon/titlebar được phủ bởi 85 test UI
  headless (gồm assert preference cũ thiếu khoá màu trang, thứ tự caption, reveal Show tabs only/xoá
  khi bấm canvas, titlebar regions, caption overlay modal và blocker resize); chín ảnh live đúng
  1920×1032 đã commit cho editor/Start White/Black và Options/Find/Replace/Font/Paragraph White (§9);
  chụp lại đủ 44 trạng thái White/Black vẫn follow-up. Ảnh `docs/images/visual-polish/*-light.png`/
  `*-dark.png` hiện có là baseline P5d, không phải theme mới; không commit/ghép ảnh tham chiếu vào
  screenshot.

### 8.1 Baseline Word thật đã có (2026-12-22)

Gói tham chiếu Windows untracked `ChatGPTReview/word-reference/` + `MANIFEST.md` cung cấp **88 ảnh Word**
(44 trạng thái PHO ánh xạ × White/Black; Word 365 build 2611/20625.20262, Windows 11 26H2, client
1920×1032, scale 100%, English, maximize, A4 lề 1in; `view-text-mode` không có tương đương Word). Ảnh tham
chiếu chỉ ở review, không copy. Đo trực tiếp `word-editor-home-{light,dark}.png`: Light/White chrome+
workspace `#F0F0F0`, ribbon `#FFFFFF` y≈79–176 (~98 px), search `#FAFAFA`, status `#F5F5F5` ~22 px,
trang trắng x≈556–1346 (~792 px) từ y≈196, accent `#185ABD`; Dark/Black chrome+workspace `#0A0A0A`,
ribbon `#292929`, search `#1F1F1F`, status `#141414`, trang **vẫn trắng**, accent `#598FEC` (PHO dùng
`#2F6FD6` để đạt AA với chữ trắng trên nút primary — ghi rõ lệch). PHO đã cập nhật `TOP_BAR=40`,
`TAB_BAR=39`, `RIBBON=98`, `STATUS_BAR=22`, màu White/Black đo được và giấy trắng mặc định ở Black (bỏ
tick *Never change document page color* mới đổi trang tối; mặc định giữ giấy trắng khớp ảnh tham chiếu).
Ghi rõ các lệch/tương đương mapping MANIFEST: `backstage-open`≈`backstage-recent`, `backstage-save`=editor
sau lưu, Options nay là dialog modal trên editor gần ảnh Word, Options Quick Access Toolbar ≈ trang QAT Word,
`dialog-font-paragraph` ứng với hai dialog Font và Paragraph riêng (Font khớp dialog trong ảnh; Paragraph là
flow riêng của Word), Find = Navigation pane dock bên trái, Replace = dialog Find and Replace modal, native
picture picker/recovery banner/unsaved prompt/mini toolbar có tương đương local.

**Gap còn lại so baseline 88 ảnh (không claim giống hệt, cập nhật 2026-12-22):** Options áp preference ngay
và OK/Cancel đều đóng, chưa có rollback tạm; Find Navigation pane là hướng dẫn Results/Headings/Pages local
(chưa có danh sách từng kết quả hay hình học trang); Replace dialog có More >> và tab Go To disabled trung
thực (blocker tùy chọn nâng cao/GoTo); Font dialog có tab Advanced và hiệu ứng/kiểu chưa hỗ trợ disabled,
cỡ tuyệt đối bị chặn; Paragraph dialog để first-line/right indent, before/after chính xác và At least line
spacing disabled kèm hành động local được hỗ trợ; Start/Backstage dùng template card local, file mẫu, chip
Recent/Favorites, tìm file local và bảng local (không có template online, Shared cloud, file picker hay tài
khoản); status bar hiển thị `Page X` (không có callback tổng số trang), proofing/Accessibility/Text
Predictions là placeholder trung thực, có Focus/Read Mode/Print Layout/Web Layout (disabled) và zoom; frame
mặc định nay là titlebar tích hợp app với vùng kéo/double-click/resize cạnh (giữ policy Inset macOS/native
tiling; chỉ còn smoke kéo/resize đặc thù OS), và ảnh live 1920×1032 đã commit trong
`docs/images/visual-polish/live/` qua `scripts/capture-live-window.py` XComposite; Home ribbon dùng SVG
Fluent một màu và cuộn ngang thay vì overflow dock kiểu Word; native Windows picker/printer/cloud
Share/Account/Copilot/Mailings/sensitivity bị disabled/bỏ trung thực. Chụp đủ 44×2 và smoke Windows/macOS
vẫn follow-up; không claim pixel-perfect/1:1.

### 8.2 Component Office dùng lại và slice parity đã kiểm live (2026-12-22)

- **Component dùng chung:** `crates/ui-egui/src/office.rs` là UI không phụ thuộc document (chỉ tokens,
  icon, i18n): nút caption, pill AutoSave, hộp search titlebar, placeholder hồ sơ local, ribbon surface/
  group/launcher/tab, helper Start/Backstage search/chip/template-card/rail/table, `dialog_shell`/
  `options_dialog` modal dùng lại, và status label. Sheets/Presentations có thể dùng cùng module crate
  hoặc tách shared craft crate sau.
- **Gap đã đóng khi kiểm live:** Options là modal căn giữa trên editor với rail danh mục, nội dung cuộn,
  nút đóng titlebar và OK/Cancel; Find (Ctrl+F) là Navigation pane dock trái với ô tìm, tab Headings/
  Pages/Results, gợi ý và Previous/Next; Replace (Ctrl+H) là modal riêng với tab Find/Replace/Go To, ô
  Find what/Replace with và Replace/Replace All/Find Next/Cancel; Font và Paragraph là hai dialog riêng
  (Font: font local, kiểu, màu/underline, hiệu ứng hỗ trợ, preview; Paragraph: căn lề, hành động thụt lề,
  giãn dòng/đoạn, blocker trung thực); Home ribbon render các nhóm Clipboard/Font/Paragraph/Styles/
  Editing cùng Voice/Sensitivity/Editor/Add-ins có launcher, sáu card Styles (gồm No Spacing disabled
  trung thực), mũi tên more-styles và đủ nhóm lệnh; status bar xếp lại Page/Words/proofing/Text
  Predictions/Accessibility bên trái và Focus/Read Mode/Print Layout/Web Layout/zoom bên phải; Start/
  Backstage dùng rail hẹp hơn, hàng template card, chip Recent/Favorites/Shared, tìm file local hoạt động
  và bảng Open; ribbon không còn dải đen/gap hay scrollbar strip, mũi tên launcher vẽ bằng painter (không
  lỗi glyph thiếu).
- **Kiểm live (mở có kiểm soát, chụp XComposite đúng kích thước, đóng process sau):** app chạy với `DISPLAY=:1`,
  `env -u WAYLAND_DISPLAY`, state dir riêng và LibreOffice cache; ảnh live 1920×1032 White/Black editor/Start và
  Options/Find/Replace/Font/Paragraph đã commit dưới `docs/images/visual-polish/live/` (xem §9); không copy
  ảnh tham chiếu Microsoft vào repo.
- **Sửa theo review đợt 2 (2026-12-22):** Search titlebar bị tắt kèm tooltip trung thực khi
  `document_shortcuts_blocked` (read-only/Outline/Draft/modal) và hành động palette được chặn; phím
  Find/Replace và mục palette không khả dụng ở Focus, vào Focus/compact đóng Find pane đang mở, nhánh
  Headings early-return cập nhật `find_text_focused`; template card trống ở Backstage Home/New mở
  NewBlank thật; ink trang template đạt AA ở cả hai chế độ giấy và chữ fallback dùng `accent_text`
  (test contrast theme phủ ink trang); category Options disabled không click được kèm lý do và ruler
  mặc định ở Display áp cho tài liệu đang mở; Customize Ribbon liệt kê đủ tab ẩn được; Recent ở root
  chỉ còn một bảng (có Pin/Unpin), bỏ danh sách trùng; đổi ribbon display/compact reset Find/reveal
  tạm thời (phím tắt key-tip chuyển tab bật reveal); khoảng cách Font dialog được thu gọn để vừa cửa
  sổ live 684 px; khoá QAT cũ `FontParagraphDialog` map sang `FontDialog`; `check-icons.py` kiểm thứ
  tự `UiIcon`/`GLYPHS`/`FLUENT_ICON_FILES`/manifest (có self-test) và đã có dòng vi hiệu ứng/
  Sensitivity còn thiếu. Ảnh live cuối của Options, Find và Replace nằm ở
  `docs/images/visual-polish/live/`; app đã đóng sau khi chụp.
- **Còn mở:** liệt kê ở §8.1; recapture đủ 44×2 và smoke titlebar/Mica OS vẫn follow-up/ngoài slice này.

**Sửa theo review (2026-12-22):** file preference cũ thiếu `never_change_page_color` nay mặc định
tick (giấy trắng), khớp `UiPreferences::default()`/`theme::stored_state`; nút caption xếp Close ngoài
cùng phải; reveal Show tabs only bật khi click tab và xoá khi bấm canvas; topbar gọn vẫn giữ tên tài
liệu + Modified/Saved; thẻ Styles disabled dùng nền/chữ disabled + lý do trung thực; menu hiển thị
ribbon dùng SVG ChevronDown Fluent; helper text Options và dòng vi còn thiếu (Ink/Designer/Start Mail
Merge/Drawing) đã thêm; `theme::root_env` mượn `Arc<ThemeDef>` cache; chữ `PERF`/`DESIGN-POLISH` và
claim ảnh khớp baseline P5d đã commit cùng ảnh live §9 và follow-up recapture đã ghi rõ.

## 9. Slice Word live-parity: bằng chứng 1920×1032, titlebar tích hợp và Options kiểu Word (2026-12-22)

**Hạng rủi ro R2** (chỉ code UI, chính sách viewport/frame và script chụp; không đổi dependency, pin,
workflow, backend hay nguồn asset; không sao chép asset Microsoft).

- **Titlebar tích hợp (chỉ còn một titlebar):** `decide_frame()` mặc định `TitleBarPref::Integrated`
  (`PHO_DOCS_TITLEBAR=system` vẫn là override rõ ràng; policy nền tảng giữ `Frame::Inset` cho đèn macOS và
  frame native cho compositor tiling). Viewport tài liệu áp cùng frame policy. Nút caption app chỉ hiện với
  frame tích hợp và chừa khoảng dẫn cho đèn macOS. Titlebar app là vùng kéo (`ViewportCommand::StartDrag`),
  double-click đổi maximize/restore; vùng điều khiển tương tác được loại trừ qua interactive rects lượt
  trước nên click caption/QAT/search/profile không kéo cửa sổ. Cửa sổ không decoration có vùng chạm ẩn 5 px
  ở cạnh/góc gửi `ViewportCommand::BeginResize`; đóng cửa sổ vẫn qua xác nhận tài liệu bẩn. Áp cho titlebar
  tài liệu, Backstage tài liệu, titlebar text fallback và cửa sổ Start gốc; test unit phủ kéo titlebar,
  double-click, loại trừ control, map cạnh resize, BeginResize và cắt blocker cho scrollbar/status.
  Header thích ứng ellipsize tên tài liệu, ẩn/thu Search căn giữa dưới 1600 px và chừa chỗ bên phải/
  caption; đèn macOS theo phía `lights_room`/full-screen. Khi mở modal craft-ui, overlay titlebar
  `Order::Tooltip` phía trên giữ kéo và caption Close/Minimize/Maximize dùng được (có test). Control
  disabled dùng `on_disabled_hover_text` + mô tả AccessKit; hook capture state chỉ được lấy sau khi
  có cửa sổ tài liệu; `PHO_DOCS_WINDOW_SIZE` được validate theo min từng cửa sổ. Kéo/resize live đặc
  thù macOS/Windows chưa test ở môi trường này (ghi blocker).
- **Chụp live 1920×1032:** `scripts/capture-live-window.py` resize client X11 sống tới đúng kích thước rồi
  đọc toàn bộ cửa sổ qua XComposite (hoạt động cả khi WM ghim cửa sổ lệch màn hình; không sửa ảnh, không tự
  động hóa input, chỉ dùng Pillow). `PHO_DOCS_WINDOW_SIZE` chọn kích thước ban đầu và
  `PHO_DOCS_CAPTURE_STATE` (`options|find|replace|font|paragraph|home|new|open|recent|info`) là hook khởi
  động chỉ dành cho review để mở trạng thái UI hiện có. Mọi ảnh live dưới đây đều 1920×1032 từ app thật,
  đóng process sau mỗi lần chụp; tham chiếu Word untracked không vào commit/asset sản phẩm.
- **Ảnh live (White/Black trừ khi ghi khác):** `docs/images/visual-polish/live/live-white-editor.png`,
  `live-white-start.png`, `live-black-editor.png`, `live-black-start.png`, và các trạng thái hộp thoại White
  `live-white-options.png`, `live-white-find.png`, `live-white-replace.png`, `live-white-font.png`,
  `live-white-paragraph.png`.
- **So sánh từng nhóm với `ChatGPTReview/word-reference/` (khớp / còn khác):**
  1. **Options modal:** khớp modal căn giữa trên editor làm mờ, rail danh mục (gồm Advanced/Add-ins
     disabled), các mục General, dropdown Office Background + Office Theme, trường User name/Initials,
     checkbox disabled, nút Privacy Settings, thứ tự OK/Cancel và thân cao thích ứng. Còn khác: thứ tự/nội
     dung danh mục (chưa có trang Accessibility), nhiều dòng tùy chọn Word là placeholder disabled local,
     preference áp ngay (không có Cancel hoàn tác), chrome/typography craft-ui/Inter khác metric Word.
  2. **Home ribbon:** khớp dải trắng 98 px toàn chiều, thứ tự nhóm Clipboard/Font/Paragraph/Styles/Editing/
     Voice/Sensitivity/Editor/Add-ins ở 1920, sáu thẻ Styles + mũi tên thêm kiểu, launcher nhóm, mọi nhóm
     vừa không bị cắt. Còn khác: SVG Fluent một màu thay icon nhiều màu Word, nhóm Font đặt color/highlight
     dạng combo và Font size bị tắt thay vì combo "12", thẻ Styles/hé nhóm hẹp hơn, chưa có overflow menu
     kiểu Word, vị trí x từng nhóm khác.
  3. **Titlebar/tab row:** khớp Search căn giữa, pill AutoSave trung tính, QAT, tên/trạng thái tài liệu,
     thứ tự/khoảng cách tab, chip Comments/Editing/Catch up/Share, hồ sơ PHO local, Help, menu Cửa sổ, nút
     caption và chỉ một titlebar tích hợp. Còn khác: icon/account và spacing kiểu Word, hành vi kéo/resize
     native macOS/Windows chưa test live ở đây.
  4. **Start/Backstage:** khớp rail icon xếp dọc hẹp, tiêu đề New, hàng template card, chip Recent/Favorites/
     Shared, tìm file local, bảng recent có Pin/Open, không còn danh sách trùng. Còn khác: 8 thumbnail template
     + tìm template online + cột Date modified của Word, mục Account/Options dưới đáy rail, card mẫu local
     chỉ là tờ giấy trơn.
  5. **Status bar:** khớp thanh 22 px, trái Page/Words/proofing/Text Predictions/Accessibility và phải
     Focus/Read Mode/Print Layout/Web Layout disabled/zoom/100%, hiển thị `N từ` khi callback về. Còn khác:
     không có tổng số trang (`Page X`), lúc đầu có thể hiện gạch, proofing/Accessibility/Text Predictions là
     placeholder trung thực, cụm Text mode/Language/AutoSave local vẫn ở bên trái.
  6. **Navigation/Replace/Font/Paragraph:** khớp Navigation pane dock 270 px với ô tìm, tab Headings/Pages/
     Results, gợi ý và Previous/Next; hộp thoại Replace riêng 560 px với trường và Replace/Replace All/Find
     Next/Cancel; Font và Paragraph tách riêng có footer (Font vừa chiều cao live 684 px) và blocker disabled
     trung thực. Còn khác: dòng chữ/danh sách chính xác của Word, hiệu ứng/Advanced/More>>/Go To chưa có
     local, kích thước hộp thoại khác Word.
  7. **Component `office.rs` dùng lại:** helper titlebar/caption/AutoSave/search/account, ribbon surface/
     group/launcher/tab, Start/Backstage rail/chip/template-card/table/search, dialog shell và bố cục
     Options modal, helper kéo/resize titlebar và status label đều không phụ thuộc document. Vẫn nằm trong
     `crates/ui-egui` (chưa tách shared crate có version riêng); test phủ tương tác lõi không phủ từng pixel.
- **Bằng chứng:** `./scripts/ui-check.sh` pass với **85 test UI** và **127 test workspace tổng cộng** (gồm test
  titlebar tích hợp/resize và self-test thứ tự icon); `python3 scripts/fidelity-check.py` pass (12/12 fixture,
  `NEGATIVE PASS`). Live chạy với `DISPLAY=:1`, `env -u WAYLAND_DISPLAY`, state dir riêng và core LibreOffice
  cache; không để lại process app. Chụp lại đủ 44×2 live và smoke Windows/macOS vẫn là follow-up.


> **Cập nhật 2026-12-23:** §10 ghi slice Word parity 2 tiếp theo, thay thế một số gap ở trên: bộ icon Fluent filled đơn sắc và logo PHO Docs gốc, nhóm Font/Styles mở rộng vừa mọi nhóm Home ở 1920, Options staged với thứ tự mục kiểu Word, tám template local gốc cùng Date modified và mục rail đáy, dọn bên trái status bar, làm mới ảnh live White và metric so sánh cùng kích thước; recapture đủ 44×2 và smoke OS vẫn follow-up.

## 10. Slice parity Word 2: icon filled đơn sắc, logo PHO Docs, nhóm Font, Options staged, template local và dọn status (2026-12-23; cập nhật review)

**Hạng rủi ro R2** (code UI, SVG MIT đã pin, bản sao logo PHO Suite gốc và seed local gốc; không
đổi dependency, pin, workflow, backend hay asset Microsoft).

- **Icon Fluent (commit pin `acc9fdaa…`, MIT):** 136 ánh xạ `UiIcon` trên 132 file SVG 24 px đơn
  sắc — bộ regular cộng 8 biến thể filled cho toggle đang active (Bold/Italic/Underline/
  Strikeout/căn lề). **Không bundle Fluent SVG màu hay lớp fixed**; mọi icon Fluent được tint theo
  theme/state. Đã bỏ mapping màu và các biến thể filled cho indent/Bullet/Numbering (không có
  state toggle/xoá thật), cập nhật `manifest.json`/`NOTICE.md`/`ATTRIBUTION.md`/`check-icons.py` + self-test.
  Bullet/Numbering là hành động thêm-only ở LOK ghim (không có schema xoá) nên `command_active`
  trả false, không hiển thị pressed/filled kẹt (có test); filled chỉ dùng cho trạng thái active thật. Mapping gần Word hơn tại commit pin: Replace `text_replace`,
  Spelling/Proofing `text_grammar_checkmark`, Editor `pen_sparkle`, Sensitivity `shield`; Borders/
  Shading là placeholder disabled trung thực dùng `border_all`/`paint_bucket`. Xấp xỉ còn ghi rõ:
  paragraph spacing dùng `text_add_space_before/after` (không có glyph remove-spacing trực tiếp),
  FirstLineIndent/RightIndent dùng chung `HangingIndent`, FormattingMarks dùng `text_paragraph`,
  Design/Mailings/Help mượn `ThemeLight`/`File`/`Help`; Borders/Shading không có lệnh backend
  (disabled kèm lý do). Không dùng logo/thương hiệu/font/screenshot Microsoft.
- **Logo thương hiệu PHO Docs:** artwork logo PHO Suite gốc (2026-12-21) copy thành
  `assets/brand/pho-docs.svg` (static) và `assets/brand/pho-docs-animated.svg` (đầu README), kèm
  `assets/brand/pho-docs-256.png` raster từ SVG static cho icon cửa sổ/taskbar eframe
  (`ViewportBuilder::with_icon`). App mark trên titlebar/Start/Backstage vẽ SVG static gốc qua bản
  copy fixed-layer runtime của craft-ui (chỉ thêm class CSS; màu #1D4ED8/#93C5FD giữ nguyên).
  README, NOTICE và ATTRIBUTION ghi asset thương hiệu gốc; nối icon đóng gói Windows/macOS còn
  follow-up (chưa có packaging asset).
- **Nhóm Font:** bố cục hai hàng theo registry (`font_group_rows` chia `group.commands`, test kiểm
  mọi lệnh trừ launcher đều được render): combo family, combo size disabled trung thực có nhãn/mô tả
  AccessKit "Font size", Grow/Shrink; hàng hai icon toggle cùng Highlight rồi Font Color. Combo
  size parse callback unit `FontHeight` (fixture `.uno:FontHeight=12 pt`) và `CharHeight`, giữ lẻ
  thập phân, chỉ hiện `Default` khi callback ghi rõ Default/unset, hiện `—` khi mixed/unknown/invalid;
  fixture test phủ 12 pt, 10.5 pt, CharHeight 11.25, Default, mixed, rỗng/xấu/vượt biên. Lượt mở
  cached-LO hiện tại không phát callback size nên live hiện `—`, không giả Default; lệnh FontHeight
  vẫn disabled vì no-op. Thẻ Styles rộng hơn, khoảng cách nhóm thu gọn để mọi nhóm Home kể cả
  Add-ins vừa ở 1920 (ảnh live). Toggle active dùng filled; cuộn ngang/menu hiển thị ribbon giữ cho
  cửa sổ hẹp (chưa có overflow dock riêng). Cỡ tuyệt đối và hiệu ứng/Advanced vẫn blocker trung thực.
- **Options dialog:** stage trong `DocumentWindow.options_draft`, render không ghi state; **OK**
  lưu bản nháp riêng tư, áp theme/ngôn ngữ/ruler/autosave/QAT/tab, giữ status cũ rồi đóng;
  **Cancel**/Escape huỷ (test cancel/commit). OK chỉ merge field đã đổi so với baseline lúc mở vào
  preference hiện tại nên thay đổi AutoSave/theme/QAT đồng thời từ cửa sổ khác không bị ghi đè; lỗi
  lưu giữ ở error của dialog và được xoá khi retry thành công/Cancel, không xoá status tài liệu cũ. Thứ tự mục theo Word: General, Display, Proofing,
  Save, Language, Accessibility (disabled trung thực), Advanced (disabled), Customize Ribbon,
  Quick Access Toolbar, Add-ins (disabled), Trust Center. Thêm dòng trung thực cho tối ưu nhiều
  màn hình, Collapse Search box, Display white-space/highlighter/tooltips và ngôn ngữ soạn thảo/
  proofing. Trang Options Backstage vẫn áp ngay và dùng wording immediate; dialog dùng wording
  accepted. Helper stage/preference nằm ở `shell.rs`; phần dùng lại độc lập document nằm ở
  `office.rs`. Chưa phủ mọi mục/trang của Word.
- **Start/Backstage:** tám card template local gốc (Blank document, Welcome guide, Single spaced,
  Calendar snapshot, Table of contents, Chronicle resume, Chronicle cover letter, Project report)
  vẽ bằng `office::template_card_preview`, không art ngoài; key blank chuẩn hoá về seed trống và
  mỗi mẫu khác blank mở seed RTF gốc qua `pho_docs_engine::create_template_document` ở dạng tài
  liệu untitled. Bảng recent có cột **Date modified** căn phải với thời gian tương đối (`just
  now`, `Nm/Nh/Nd ago`) cache theo path 30 s để không gọi filesystem mỗi frame. Rail Start gồm
  Home/New/Open và đáy Account (placeholder local disabled)/Options; Backstage tài liệu giữ danh
  sách trang và thêm cùng mục đáy. Không dùng template online/remote, account thật hay art Word.
- **Status bar:** bên trái theo thứ tự Word (thông báo status nếu có, Page, Words, Proofing, Text
  Predictions, Accessibility); Text mode, Language, AutoSave và Saved/Modified chuyển vào menu
  `⋯` bên phải có nhãn/tooltip AccessKit "Local status and controls". LOK ghim không có tổng số
  trang nên `Page X` vẫn trung thực (không giả `of Y`). Web/Side-by-Side/Split vẫn disabled.
- **`office.rs` dùng lại:** `TemplatePreview`/`template_card_preview`, `OptionsDialogOutcome`,
  `table_row` có ngày, caption/inset/resize và overlay titlebar modal độc lập document; helper
  stage/commit preference nằm ở `shell.rs` cạnh state DocumentWindow. Vẫn trong `crates/ui-egui`
  cho Sheets/Presentations sau này.
- **Bằng chứng (2026-12-23):** `./scripts/ui-check.sh` (**85 test UI / 127 test workspace tổng cộng**, i18n
  vi, gate icon/font) và `python3 scripts/fidelity-check.py` (12/12 fixture, `NEGATIVE PASS`)
  pass. Chụp live có kiểm soát một launch ở 1920×1032 và 1100×800 (`live-white-blank-autosave-off.png`
  kiểm Start→Blank cùng root viewport và AutoSave Off; `live-white-editor.png`,
  `live-white-editor-1100.png`, `live-black-editor.png` kiểm ribbon Home rộng/hẹp/dark;
  `live-black-font.png`, `live-black-paragraph.png` kiểm dialog light trên chrome Black). Khi mở mẫu cached-LO không
  phát callback FontHeight/CharHeight; fixture payload kiểu callback `.uno:FontHeight=12 pt` được
  parse, giữ 10.5 pt và mixed/default/invalid reset an toàn. So sánh cùng kích thước với Word:
  White editor mean abs diff 4.078/255, khác 11.3666%; Black Font dialog 36.682/255, khác 69.4518%
  (modal sáng trên chrome Black; geometry/nội dung/danh sách font và cỡ vẫn khác). Không có ảnh Word riêng
  cho Paragraph để so theo cặp. Chỉ là số đo; không commit diff/overlay. Không tự động hoá input;
  recapture đủ 44×2/smoke OS vẫn follow-up, không claim pixel-perfect/1:1.
- **Theme tối:** switch AutoSave trung tính và icon đơn sắc theo token áp cho mọi theme; đã có live
  Black editor/Options/Replace/Font/Paragraph. Dialog light trên chrome Black nay khớp hướng modal
  của ảnh Font Word dark; geometry/nội dung vẫn khác. Font dialog PHO khác kích thước/vị trí và danh
  sách font/size Word; reference pack không có ảnh Paragraph riêng để so cặp.
- **Còn mở so với Word:** icon còn đơn sắc theo thiết kế (không dùng asset Microsoft/màu Fluent),
  xấp xỉ glyph đã ghi, metric nhóm Font/ribbon chính xác và overflow dock riêng, đủ trang/control
  Options và preview sống, template/account/online template chính xác của Word, tổng số trang,
  smoke OS và recapture đầy đủ.


## 11. Slice parity Word 3: Start/editor một cửa sổ, AutoSave kiểu Word và audit icon/chi tiết (2026-12-23)

**Hạng rủi ro R2** (hành vi UI/window-host, asset icon MIT đơn sắc và vẽ local; không đổi dependency, pin, workflow, backend hay asset Microsoft).

- **Start → tài liệu cùng một cửa sổ:** viewport root Start giờ là cửa sổ chính kiểu Word và host tài liệu mở ngay trong cùng viewport (`Workspace.root_document`; `DocumentWindow.viewport_id = ViewportId::ROOT`). Start/Blank, cả tám template local, Open/Recent/sample, đường dẫn CLI đầu tiên và handoff khi Start đang hiện đều mở trong root viewport (không tạo cửa sổ thứ hai); cửa sổ/handoff tiếp theo khi đã có tài liệu giữ đường dẫn cửa sổ riêng như cũ. Title root đổi thành title tài liệu và trả về "PHO Docs" khi đóng tài liệu root; đóng tài liệu root quay lại Start thay vì đóng app. Có test cho Blank, Open path và startup path; hook review `PHO_DOCS_CAPTURE_STATE=start-blank` mở Blank từ Start để chụp live chính xác.
- **AutoSave kiểu Word:** bỏ pill gộp màu xanh. `office::auto_save_pill` vẽ nhãn "AutoSave" bên ngoài + pill switch viền kiểu Word có knob và chữ `On`/`Off` dịch ở trong (knob accent xanh dương khi On, trung tính khi Off; không dùng token trạng thái xanh lá cho AutoSave), tooltip truthful local recovery-draft và nhãn AccessKit. Thêm dòng vi cho AutoSave/On/Off.
- **Audit icon/chi tiết (chỉ đơn sắc, không asset Microsoft):** 136 ánh xạ `UiIcon` trên 132 SVG Fluent regular/filled đơn sắc (commit MIT pin; chỉ 8 filled cho toggle định dạng active; không có asset màu/fixed-layer). Thêm glyph/lệnh gần Word hơn: Change Case (`text_change_case`), Text Effects (`text_effects`), Multilevel List (`text_bullet_list_ltr`, dùng chung Outline), Sort (`arrow_sort`), Next (`arrow_right`), Select All (`cursor`); Borders/Shading (`border_all`/`paint_bucket`) vẫn là placeholder disabled trung thực. Nhóm Font theo mô hình 2 hàng Word (hàng 1 family/size/grow/shrink/Change Case/Clear Formatting; hàng 2 Bold/Italic/Underline/Strikeout/Sub/Super/Text Effects/Highlight/Font Color), Highlight/Font Color vẽ icon + thanh màu theme từ `theme::palette_color` kèm nhãn combo AccessKit; combo size parse điểm từ `FontHeight`/`CharHeight` (giữ phần lẻ), chỉ hiện `Default` khi callback ghi rõ `Default`/unset; mixed/unknown/invalid hoặc không có callback hiện `—`; lượt mở mẫu cached-LO hiện tại không phát callback nên live hiện `—`, không giả `Default`; lệnh `FontHeight` vẫn disabled vì no-op. Nhóm Paragraph bỏ mục không có trong Word trên ribbon (vẫn giữ registry/search/dialog) và thêm Multilevel/Sort/Borders/Shading. Lệnh compact/horizontal dùng control size `Md` lớn hơn; `Select All` dùng glyph cursor. Nút Backstage/dialog chung map icon theo nhãn hành động đã dịch (Close/Cancel/OK/Save/Save As/Open/Cut/Copy/Paste/Select All/Refresh/Add/Remove/Previous/Next/Find Next/Replace/Restore/Discard/Text mode), dialog Find/Replace có icon, danh mục/footer Options có icon, menu status dùng icon More; test mới kiểm mọi lệnh ribbon/group và icon status có asset đơn sắc không rỗng.
- **Đối chiếu matched / còn thiếu theo nhóm (tham chiếu Word 1920×1032):**
  1. **Titlebar/QAT/AutoSave/search/account/caption:** khớp app mark PHO Docs, nhãn AutoSave + switch Off/On kiểu Word (trung tính/xanh dương, không xanh lá), QAT save/undo/redo, Search căn giữa, tên + Saved/Modified, profile pill local, Help, menu Cửa sổ, nút caption; còn khác: spacing/font/metric Word chính xác, account/version identity, styling command box Word, thứ tự icon QAT khác đôi chút.
  2. **Tab/chip/ribbon:** khớp tab File + thứ tự tab, chip Comments/Editing/Catch up/Share (cloud disabled trung thực), mọi nhóm Home kể cả Add-ins vừa ở 1920, Clipboard Paste/Cut/Copy/Format Painter, Font 2 hàng với Change Case/Clear Formatting/Text Effects/Highlight/Font Color swatch/combo size trung thực, Paragraph align/bullets/numbering/multilevel/indent/line spacing/sort/show-hide/borders/shading, thẻ Styles rộng/khoảng cách, Editing Find/Replace/Select All, Voice mic, Sensitivity shield, Editor pen, Add-ins, launcher nhóm, chevron hiển thị ribbon; còn khác: vị trí/rộng nhóm và typography Word chính xác, placeholder local disabled (Format Painter, Change Case, Text Effects, Multilevel List, Sort, Borders, Shading), icon đơn sắc thay vì nhiều màu Word (ràng buộc owner), chưa có overflow dock riêng kiểu Word (vẫn cuộn ngang), placeholder Help/Design/Mailings khác Word.
  3. **Trang/ruler/status:** khớp workspace xám + card trang/shadow/lề 25–28 px, canvas một trang, dải ruler ngang/dọc và fit-page, status 22 px trái Page/Words/Proofing/Text Predictions/Accessibility và phải Focus/Read/Print/Web/zoom/100%, điều khiển local trong menu More bên phải; còn khác: chưa có tổng số trang (`Page X` trung thực), proofing/accessibility placeholder, chưa có multi-page/page-gap, glyph icon status Word chính xác.
  4. **Start/Backstage/Options/dialog/Find/Replace/Font/Paragraph:** khớp Start→tài liệu cùng root viewport, tám card template local gốc có track chọn Blank, chip Recent/Favorites/Shared, ô tìm, bảng recent có Date modified, rail đáy Account/Options, Backstage info/save/print/export chỉ local, Options staged theo thứ tự Word với nút OK/Cancel có icon, dialog Find/Replace icon/nút, dialog Font/Paragraph cơ bản có nút đóng icon và blocker trung thực; còn khác: thumbnail template/online template chính xác của Word, account/sign-in Microsoft, thêm trang/dòng Options và kích thước dialog chính xác, vài link/status phụ vẫn chữ không icon.
  5. **Dark theme:** switch AutoSave trung tính và tint icon đơn sắc theo token áp cho mọi theme; đã chụp live Black editor/Options/Replace/Font/Paragraph. Font/Paragraph/Options/Replace dùng modal sáng trên chrome Black, cùng hướng với ảnh Font Word dark; geometry/nội dung vẫn khác. Font dialog PHO khác kích thước/vị trí và danh sách font/size Word; reference pack không có ảnh Paragraph riêng để so cặp.
  6. **`office.rs` dùng lại:** `auto_save_pill`, dialog/card/table/template/caption vẫn độc lập document; còn local trong `crates/ui-egui` (chưa tách shared crate có version).
  7. **Benchmark phụ WordCraft (không phải target sản phẩm):** flow PHO Start→document một root, template local, nhóm Home, icon đơn sắc, Page X trung thực và rail local-only gần pattern public editor/backstage của WordCraft; WordCraft có Navigation tree/ruler mặc định và count trang/từ/ngôn ngữ mà PHO không giả khi LOK không phát. Rail/template/header của WordCraft chỉ tham khảo clean-room phụ; target acceptance vẫn bộ capture Word thật, không phải WordCraft. Nguồn: <https://github.com/storytold/wordcraft>; không copy screenshot/asset.
- **Bằng chứng (2026-12-23):** `./scripts/ui-check.sh` (**85 test UI / 127 test workspace tổng cộng**, gate icon/font/i18n) và `python3 scripts/fidelity-check.py` (12/12 fixture, `NEGATIVE PASS`) pass. Chụp live có kiểm soát một launch tại 1920×1032 và 1100×800 (`live-white-blank-autosave-off.png` kiểm Start→Blank cùng root viewport và AutoSave Off; `live-white-editor.png`, `live-white-editor-1100.png`, `live-black-editor.png` kiểm ribbon Home rộng/hẹp/dark; `live-black-options.png`, `live-black-replace.png`, `live-black-font.png`, `live-black-paragraph.png` kiểm modal sáng trên chrome Black). Cached-LO không phát callback FontHeight/CharHeight; fixture `.uno:FontHeight=12 pt` parse được, giữ 10.5 pt và mixed/default/invalid reset an toàn. So sánh cùng kích thước: White editor 4.078/255, khác 11.3666%; Black Font dialog 36.682/255, 69.4518% (hướng modal sáng-trên-tối đã khớp; geometry/nội dung/list/cỡ Word vẫn khác). Reference pack không có ảnh Paragraph riêng. Chỉ là số đo, không commit diff/overlay. Không tự động hoá input; đủ 44×2/smoke OS follow-up, không claim pixel-perfect/1:1.
