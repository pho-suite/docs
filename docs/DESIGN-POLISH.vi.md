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
| Canvas / trang giấy | Workspace xám từ `surface.canvas`; trang giấy căn giữa (trắng ở light / trắng ấm ở dark) bo 4 px, viền 1 px, shadow mềm nhiều lớp, lề 28 px; raster tile vẽ trên trang; vẫn một trang (không giả page gap); `Page Width`/`Fit Page` trừ 2×`PAGE_MARGIN` nên vừa không scrollbar; ruler dạng dải nổi có divider/tick/mốc lề accent, ruler dọc chiếm width trước ruler ngang, item-spacing 0 + `ruler_layout` canh cả hai biên ruler với mép trang khi fit (không cộng đôi 8 px) | `render_canvas`, `ruler_layout`, `render_ruler`, `preset_zoom`; test `p5d_preset_zoom_accounts_page_margins_and_rulers`, `p5d_ruler_layout_aligns_page_edges_when_fit`; `editor-*-*`, `panes-rulers-*` |
| Thanh trạng thái | Dải chrome 28 px, chữ caption 11, icon zoom out/in, slider + ô %, preset icon (Page Width/Fit Page/100%) có tooltip/tên trợ năng, Text mode, Language, AutoSave, trạng thái Saved/Modified kèm tooltip chi tiết, cảnh báo tile cap | panel status trong `shell.rs`; `editor-*`, `view-text-mode-*` |
| Icon / trạng thái | Glyph tự vẽ lưới 24 cho mọi lệnh trong registry (nhánh `for_command` exhaustive), trang Backstage, dấu app và hành động status; glyph chữ fit trong 21/24 ô icon (Spelling/WordCount/ZoomReset co theo galley đo; Bold chỉ vẽ một B rõ); hover/pressed/selected/disabled theo Variant craft-ui + visuals theme; focus ring dùng `line.focus`; tooltip cho mọi nút icon gồm zoom out/in; giữ tên keyboard/AccessKit | `icons.rs`, `theme::install`; test phủ icon; toàn bộ ảnh |
| Token sáng/tối | Mọi màu thô chỉ ở `theme.rs`; token ngữ nghĩa suy từ `craft.artcraft` light/dark của craft-theme (frame, chrome, raised, workspace, page, page shadow, divider, border, hover/pressed/selected, accent, accent border/text, disabled); page shadow/giấy là token riêng; không màu thô trong shell/icons; đổi theme áp ngay và request repaint; giá trị lưu sai quay về System | `theme.rs`, raw-colour guard; test contrast; test preference state |
| Elevation / motion | Card, dialog, alert, menu dùng mặt raised + viền + shadow của craft-theme/egui; trang có shadow nhiều lớp; không thêm animation trang trí; motion token giữ mặc định reduced-motion (`reduced_motion: true` tới khi nối tín hiệu OS/preference); thứ tự nút dialog Primary rồi Cancel/Close; nhãn dài wrap/ellipsize trong card cố định | `page_card`, `Dialog`/`Alert`, `theme::resolve_theme`; `dialog-*-*` |

## 3. Màn hình và bằng chứng

Mọi màn trong checklist P5d có ảnh sáng + tối từ app thật dùng bridge LibreOfficeKit cache
(45 màn × 2 theme = 90 PNG) trong [`docs/images/visual-polish/`](images/visual-polish/README.md):
Start, tab editor (Home/Insert/Layout/References/Review/View), Backstage (Home/New/Open/Recent/
Info/Info-history/Save/Save As/Print/Export PDF/Options), trang Options (General/Display/Save/
Language/Keyboard and QAT/Proofing/Customize Ribbon/Trust Center; Advanced/Add-ins vẫn
disabled trung thực), Find/Replace, Command Search, Insert Table/Picture, Word Count,
Font/Paragraph, Alert, đóng chưa lưu, Recovery draft, pane Điều hướng + Kiểu, ruler, view
Read/Focus/Outline/Draft, Text mode fallback, mini toolbar vùng chọn và context menu.

Kiểm tự động: `./scripts/security-check.sh` (fmt/clippy/61 test UI/i18n/raw-colour/sandbox +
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
  audit tự động mọi trạng thái/theme OS; preference reduced-motion riêng (hiện motion token giữ
  mặc định reduced-motion), rà screen-reader/bàn phím thủ công và QA thị giác release/3 OS vẫn thuộc
  P5c/tiếp theo.
- Không tuyên bố giống Microsoft Word từng pixel hay được Microsoft bảo trợ; không chứa asset,
  icon, font, screenshot hay thương hiệu Microsoft.

## 6. Audit chi tiết + flow parity (yêu cầu mở rộng P5d)

Mục này ghi audit "detail-level và flow parity" mở rộng sau bộ ảnh P5d đầu tiên. Chỉ so sánh
hành vi/bố cục clean-room: không sao chép asset, icon, logo, screenshot, font, thương hiệu hay
code Microsoft, và không gọi PHO Docs là Word.

### 6.1 Token chi tiết (đo/triển khai)

- **Chiều cao chrome**: title/QAT 40, tab 34, ribbon 112 (1–2 hàng control, caption nhóm dưới),
  status 28, ruler 20, nav 232; control 28; lề workspace 28; gutter card 16 mỗi bên; card tối đa
  920, padding trong 24, bo 8, viền 1, shadow [0,4] blur 14; trang bo 4; status không shadow.
- **Khoảng cách**: thang 4/8 (`XS=4, SM=8, MD=12, XL=24, XXL=32`), micro-gap 2 px trong hàng
  ribbon, `item_spacing = 0` quanh gutter card, offset ruler và frame mini-toolbar để tránh trôi
  8 px (test phủ metrics card/ruler).
- **Typography**: Inter Regular/SemiBold từ craft-ui; caption 11, label 12, body 13, title 14,
  heading 20, display token 26; tiêu đề strong; phụ muted; wrap/ellipsis cho copy card và nhãn lệnh.
- **Icon**: lưới 24 tự vẽ; stroke 1.1–2 px theo tỷ lệ, line/rect/circle/align; glyph chữ đo và fit
  21/24; trọng lượng quang học đồng nhất giữa lệnh/Backstage/status; tooltip + nhãn AccessKit cho
  nút icon (gồm zoom out/in).
- **Trạng thái**: Variant craft-ui hover/pressed/selected/disabled, widget theme
  noninteractive/inactive/hovered/active/open, focus ring `line.focus`, lý do disabled vẫn hiện
  trong tooltip; đổi theme gọi repaint.
- **Viền/bo/elevation**: card/popup/dialog 8 px, trang 4 px, control 4 px; shadow trang nhiều lớp;
  mặt card/dialog/menu nổi; không màu thô ngoài `theme.rs`.
- **Token/dữ liệu**: token sáng/tối đạt AA ≥4.5 bằng test unit; preference `theme` sai quay về
  System; nhóm zoom/autosave/text-mode/language trên status là icon-only có nhãn/tooltip.

### 6.2 Flow parity (đã có / tồn tại / blocker)

| Luồng kiểu Word | Trạng thái PHO Docs | Bằng chứng / blocker |
|---|---|---|
| Start → Backstage toàn cửa sổ → editor | Cửa sổ Start/Home với rail File; Backstage tài liệu thay chrome bằng Back; editor quay lại qua Back/Back to document | `start-*`, `backstage-*`, `editor-*` |
| Thứ tự tab/nhóm/lệnh ribbon | Home (Clipboard/Font/Paragraph/Styles/Editing/History/Zoom), Insert (Pages/Tables/Illustrations/Links), Layout, References, Review, View theo thứ tự registry; nhóm icon gọn + placeholder disabled trung thực | `editor-*`; test registry |
| Thu/mở ribbon, QAT/contextual | Chevron thu/mở + QAT icon lưu bền; tab contextual disabled tới khi pinned LOK phát selection đối tượng | `editor-*`, options keyboard, test registry |
| Thứ tự nav File Backstage | Home, New, Open, Recent, Info, Save, Save As, Print, Export PDF, Options; Print preview PDF + panel đường dẫn Save As/Export | `backstage-*`, `backstage-info-history-*` |
| Trang Options | General, Display (System/Light/Dark, ruler mặc định), Save, Language, Keyboard and QAT, Proofing, Customize Ribbon, Trust Center; Advanced/Add-ins disabled trung thực | `options-*-*` |
| Mini toolbar/context menu/Paste options | Hiện khi LOK có selection khác rỗng + caret; lệnh icon+nhãn; vùng chặn pointer dùng rect Area thật (gồm nhãn tiếng Việt); Paste options text thuần, rich HTML/RTF blocked R3 | `selection-mini-toolbar-*`, `context-menu-*`; test mini-toolbar p5d |
| Find/Replace, Command Search | Thanh Ctrl+F/H, panel tìm Ctrl/Alt+Q có icon, lý do disabled và metadata phím tắt | `dialog-find-*`, `dialog-replace-*`, `command-search-*`; test |
| Font/Paragraph, Word Count, Insert Table/Picture | Dialog craft-ui với control đã kiểm, hàng icon gọn, blocker trung thực; Insert Table 1..20; ảnh local ≤10 MiB | `dialog-*`; test UI/engine |
| Save / Save As / Print preview / Export PDF | Lưu/Save As rõ ràng local, từ chối SourceChanged, PDF preview/export trong state area, dialog máy in OS vẫn blocker | `backstage-save*`, `backstage-print-*`, `backstage-export-pdf-*`; test engine/UI |
| Read/Focus/Outline/Draft/Text mode + Escape | Escape thoát view phụ chỉ khi không có Find/palette/modal/action panel; Text mode điều hướng dòng; compact chrome | `view-*-*`; test `p4c2`/`p4c3` |
| Phím tắt/key tip/Alt | Phím tắt registry (Ctrl+S/Shift+S, Z/Y, F/H, B/I/U, N/P…), key tip Alt F/H/I/L/R/E/V, Escape huỷ key tip | test `commands`/`shell` |
| Close/unsaved/recovery/SourceChanged | Dialog đóng dirty Save/Discard/Cancel, recovery Restore/Discard/Keep, breaker 2 crash, cảnh báo từ chối SourceChanged | `dialog-unsaved-*`, `dialog-recovery-*`, `dialog-alert-*`; test UI/engine |
| Đa cửa sổ / menu Window / empty-dirty-error | Một viewport/cửa sổ mỗi tài liệu, menu Window focus, Start recent/pinned, empty/gallery, alert | `start-*`, test; handoff chỉ Linux |
| Không giả / blocker | Page gaps/multi-page thật, Go To trang thật, contextual selection, dialog máy in OS, opt-in font hệ thống, clipboard rich, caption titlebar, preference reduced-motion | Disabled kèm lý do hoặc ghi DESIGN-POLISH §5/P4/P5c; không fake |

Bộ ảnh sau sửa review được tạo lại sáng/tối trong `docs/images/visual-polish/` (45 màn × 2);
README ghi cách chụp và mô tả từng màn. Sửa review cũng thêm test fit-page margins, gutter card/
màn hẹp, canh biên ruler và biên pointer mini-toolbar đo thật (gồm nhãn tiếng Việt).
