# Đặc tả và audit tinh chỉnh giao diện (P5d)

**English:** [DESIGN-POLISH.en.md](DESIGN-POLISH.en.md)

**Cập nhật:** 2026-12-21. **Trạng thái:** P5d đã triển khai tinh chỉnh giao diện clean-room
cho UI local (token/theme, typography, icon vector tự vẽ, ribbon/QAT/tab gọn, canvas trang,
Start/Backstage, Options, pane/view, dialog và thanh trạng thái); ảnh chụp app thật ở
[`docs/images/visual-polish/`](images/visual-polish/README.md). Khoảng trống còn lại ghi ở §5
(không sao chép asset/icon/font của Microsoft).

## 1. Ranh giới clean-room (A8)

Học **nguyên tắc thị giác và bố cục** (mật độ, nhóm lệnh, phân cấp, khoảng cách, phản hồi
trạng thái, elevation, không gian trang giấy) từ gói nghiên cứu Word nội bộ và quy ước UI
desktop phổ biến. **Không** sao chép asset, icon, logo, screenshot, font, template hay
thương hiệu Microsoft; không file Microsoft nào được bundle hay trace. Toàn bộ icon P5d là
hình vector hình học tự vẽ trong [`crates/ui-egui/src/icons.rs`](../crates/ui-egui/src/icons.rs),
được code vẽ bằng màu control của craft-ui (không thêm file ảnh/SVG). Typography dùng face
Inter đã có sẵn trong dependency craft-ui ghim; P5d không thêm font. Font render vẫn là bộ A6
đã audit trong `packaging/fonts/`. Screenshot trong `docs/images/visual-polish/` là ảnh chụp
gốc của app PHO Docs đang chạy (không copy screenshot nghiên cứu); xem README ảnh để biết cách
chụp.

## 2. Checklist tương đương thị giác đo được

| Khu vực | Quy tắc P5d đo được | Bằng chứng triển khai |
|---|---|---|
| Lưới bố cục / mật độ | Nhịp 4/8 px; cao chrome: title/QAT 40, tab 34, ribbon 112, status 28, ruler 20, nav 232; control cao 28; lề ngoài trang 28 | `theme::spacing`, `theme::size`; bộ ảnh sáng/tối |
| Phân cấp typography | Inter Regular/SemiBold (craft-ui): caption 11, label 12, body 13, title 14, heading 20, display token 26; tiêu đề strong; phụ muted; mọi chuỗi người dùng qua i18n + catalog vi | `theme::font`, `shell.rs`, test i18n UI |
| Ribbon | Nhóm kiểu Office gọn: control 1/2 hàng (tối đa 2 hàng; combo + nút icon hoặc tối đa 4 lệnh icon+nhãn xếp dọc), divider 1 px, nhãn nhóm caption 11 ở đáy, padding 4/8; icon có tooltip + tên trợ năng; toggle/underline trạng thái; disabled mờ kèm lý do trung thực; cuộn ngang khi tràn | `render_ribbon`, `render_ribbon_group`, `render_compact_command`, `render_stacked_command`; `editor-*-{light,dark}.png` |
| QAT / titlebar | Thanh chrome 40 px có dấu app, tên tài liệu (14 SemiBold), caption Modified, nút icon gọn (lưu/undo/redo theo QAT đã lưu), icon command search, chevron thu/mở ribbon, menu Cửa sổ căn phải; divider dưới | panel QAT trong `shell.rs`; `editor-home-*.png` |
| Tab ribbon | Nút File có icon, tab có hover/underline accent khi chọn (không còn pill chữ thô), key tip vẫn nối vào nhãn, tab contextual disabled kèm lý do | panel tab trong `shell.rs`; `editor-*-*.png` |
| Start / Backstage | Rail nav chrome 232 px có icon + trạng thái accent khi chọn; nền sáng với card nổi căn giữa (tối đa 920 px, lề 16 px, padding 24, bo 8, viền + shadow nhẹ); phân cấp heading/body; hành động Start Mở/Mẫu/Trống có icon; các trang Backstage nằm trong cùng card | `page_card`, `nav_button`, `show_root`, `show_backstage`; `start-*`, `backstage-*-*` |
| Options | Hai hàng nút trang có icon (enabled/disabled trung thực), nền card; Display thêm preference System/Light/Dark lưu cục bộ và áp ngay; checkbox/nhãn theo theme | `render_options_page`, preference theme trong `state.rs`; `options-*-*` |
| Canvas / trang giấy | Workspace xám từ `surface.canvas`; trang giấy căn giữa (trắng ở light / trắng ấm ở dark) bo 4 px, viền 1 px, shadow mềm nhiều lớp, lề 28 px; raster tile vẽ trên trang; vẫn một trang (không giả page gap); ruler dạng dải nổi có divider/tick/mốc lề accent và căn theo bề rộng trang | `render_canvas`, `render_ruler`, `render_vertical_ruler`; `editor-*-*`, `panes-rulers-*` |
| Thanh trạng thái | Dải chrome 28 px, chữ caption 11, icon zoom out/in, slider + ô %, preset icon (Page Width/Fit Page/100%) có tooltip/tên trợ năng, Text mode, Language, AutoSave, trạng thái Saved/Modified kèm tooltip chi tiết, cảnh báo tile cap | panel status trong `shell.rs`; `editor-*`, `view-text-mode-*` |
| Icon / trạng thái | Glyph tự vẽ cho mọi lệnh trong registry (nhánh `for_command` exhaustive), trang Backstage, dấu app và hành động status; hover/pressed/selected/disabled theo Variant craft-ui + visuals theme; focus ring dùng `line.focus`; tooltip cho nút icon; giữ tên keyboard/AccessKit | `icons.rs`, `theme::install`; test phủ icon; toàn bộ ảnh |
| Token sáng/tối | Mọi màu thô chỉ ở `theme.rs`; token ngữ nghĩa suy từ `craft.artcraft` light/dark của craft-theme (frame, chrome, raised, workspace, page, page shadow, divider, border, hover/pressed/selected, accent, accent border/text, disabled); page shadow/giấy là token riêng; không màu thô trong shell/icons | `theme.rs`, raw-colour guard; `theme::tests::semantic_tokens_meet_wcag_aa_text_contrast` (WCAG AA ≥ 4.5 cho cặp chữ primary/secondary/accent ở cả hai mode) |
| Elevation / motion | Card, dialog, alert, menu dùng mặt raised + viền + shadow của craft-theme/egui; trang có shadow nhiều lớp; không thêm animation trang trí; đổi trạng thái dùng transition ngắn mặc định egui/craft-ui (chưa có preference reduced-motion riêng — xem §5) | `page_card`, `Dialog`/`Alert` craft-ui; `dialog-*-*` |

## 3. Màn hình và bằng chứng

Mọi màn trong checklist P5d có ảnh sáng + tối từ app thật dùng bridge LibreOfficeKit cache
(45 màn × 2 theme = 90 PNG) trong [`docs/images/visual-polish/`](images/visual-polish/README.md):
Start, tab editor (Home/Insert/Layout/References/Review/View), Backstage (Home/New/Open/Recent/
Info/Info-history/Save/Save As/Print/Export PDF/Options), trang Options (General/Display/Save/
Language/Keyboard and QAT/Proofing/Customize Ribbon/Trust Center; Advanced/Add-ins vẫn
disabled trung thực), Find/Replace, Command Search, Insert Table/Picture, Word Count,
Font/Paragraph, Alert, đóng chưa lưu, Recovery draft, pane Điều hướng + Kiểu, ruler, view
Read/Focus/Outline/Draft, Text mode fallback, mini toolbar vùng chọn và context menu.

Kiểm tự động: `./scripts/security-check.sh` (fmt/clippy/57 test UI/i18n/raw-colour/sandbox +
smoke C++/MSRV/cargo-deny); test UI gồm contrast token, phủ icon/khóa ổn định, roundtrip
preference (gồm theme lưu) và các test recovery/dialog recovery/lý do disabled hiện có.

## 4. Cách chụp

App được chạy từ cây mã nguồn trên X11 với program/fontconfig LibreOffice 26.8.3.1 curated
trong cache (`PHO_DOCS_CORE`, `PHO_DOCS_LO_PROGRAM`, `PHO_DOCS_FONT_CONFIG`,
`PHO_DOCS_STATE_DIR`); `theme=light|dark` ghi vào file preference state riêng (hoặc chọn ở
Options → Display) và từng màn được điều khiển bằng click/phím UI thật qua helper XTest local
rồi chụp bằng `import -window <client>`. Cửa sổ Start gốc được chụp trước khi unmap; viewport
tài liệu chụp như cửa sổ client riêng. Không ảnh nào bị chỉnh sửa hay lấy từ bên ngoài.

## 5. Khoảng trống so với Microsoft Word (trung thực)

- Icon là glyph hình học tự vẽ bằng code, không phải bộ icon của Microsoft; nét chính xác,
  metric ribbon, motion/elevation Fluent và font độc quyền cố ý không sao chép (A8). Mật độ/
  bảng màu gần về cấu trúc, không giống từng pixel.
- Tràn ribbon dùng cuộn ngang thay vì menu overflow thu gọn kiểu Word; tab contextual vẫn
  disabled kèm lý do; chưa có Touch/keytip overlay cho mọi lệnh.
- Page gaps/multi-page, bố cục trang liên tục thật và điều hướng tổng số trang vẫn là blocker
  tính năng từ P4 (disabled kèm lý do trung thực); P5d chỉ tinh chỉnh trang đơn và workspace hiện có.
- Command Search là panel trên cùng chứ không phải palette nổi có chọn hàng bằng bàn phím;
  context menu/mini toolbar dùng menu craft-ui/egui với surface theme, chưa phải elevation Office riêng.
- Titlebar/caption button bản địa Windows/macOS vẫn dùng decoration OS
  (`PHO_DOCS_TITLEBAR` app frame là việc tiếp theo); contrast mới test unit cho token chữ, chưa
  audit tự động mọi trạng thái/theme OS; preference reduced-motion riêng, rà screen-reader/
  bàn phím thủ công và QA thị giác release/3 OS vẫn thuộc P5c/tiếp theo.
- Không tuyên bố giống Microsoft Word từng pixel hay được Microsoft bảo trợ; không chứa asset,
  icon, font, screenshot hay thương hiệu Microsoft.
