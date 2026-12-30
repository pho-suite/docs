# Checklist ảnh Word Windows tiếp theo sau A5

**Không cần chụp lại 88 ảnh hiện có.** Sau A1–A5, PHO đã có bằng chứng native cho dialog/Start/File/Ribbon/Panes/QAT/Focus và sửa các workflow có backend thật. Ảnh mới nên giải quyết *trạng thái chưa có* hoặc bước tương tác thật, không chỉ lặp lại màn hình normal. Dùng bản copy fixture `hello.docx`, không tài liệu/account cá nhân.

## Cấu hình (một lần)

Word desktop Windows, File > Account > About Word: ghi version/build/bitness và Windows version. Bộ cũ Word 365 2611 build 20625.20262, Windows 11, màn hình 1920×1080 (client 1920×1032), 100%, EN, Office Theme White và Black, A4, Print Layout, document zoom 100%, page trắng. Giữ nguyên fixture và các thông số khi so normal/hover/pressed/checked/disabled. PNG nguyên pixel, không resize ảnh; ghi actual client kích thước/DPI/zoom/theme/locale và exact thao tác. Nếu popup/dialog nổi không xuất hiện khi chụp client, dùng chụp vùng toàn màn hình thật. Che account/path riêng, không che vùng UI cần đo.

## P0 — 12–18 ảnh có giá trị nhất (làm trước khi polish tiếp)

| Trạng thái | Click/phím chính xác | Ghi chú |
|---|---|---|
| **Paragraph dialog, Indents and Spacing** | Home > Paragraph > launcher nhỏ góc dưới phải; chụp cả preview/OK/Cancel | White và Black. Bộ cũ chưa có ảnh Paragraph riêng |
| Paragraph dialog, Line and Page Breaks | Cùng dialog > tab Line and Page Breaks | White/Black, không đổi tài liệu |
| **Replace Black thật** | Ctrl+H; nhập Find `Hello`, Replace `Hi`, chưa Replace All | Black; ảnh cũ invalid, chỉ có editor mà không có dialog |
| Replace More | Ctrl+H > More >>, hiện match case/whole words/wildcards | White và Black nếu dễ |
| **QAT Customize dropdown** | Mũi tên tùy chỉnh QAT trên titlebar > chụp menu; chọn More Commands để thấy Options QAT | White, Black nếu dễ. Không cần thay đổi setting cá nhân |
| **QAT button states** | Dùng file fixture: Undo/Redo chưa có edit (disabled); gõ một ký tự rồi Undo để có Redo thật; chụp Save/Undo/Redo normal, hover, keyboard focus, và nếu dễ giữ pointer down rồi kéo ra ngoài trước khi thả | Word White 100%; Black thêm state khác rõ. Giữ bố cục ảnh giữa các trạng thái. Cần glyph, fill/radius/border thật; không giả trạng thái Undo/Redo trong PHO khi chưa có engine receipt |
| **Home Editing Find menu** | Home > Editing > dropdown nhỏ cạnh Find (không click phần Find chính) | Chụp menu Advanced Find/Go To thực tế. PHO có Find trực tiếp, không giả submenu |
| **Home Editing Select menu** | Home > Editing > Select dropdown | Chụp các mục thật; PHO hiện chỉ có Select All |
| **Focus center ellipsis** | View > Focus. Chụp hover ellipsis ở giữa thanh đen; click nếu safe và chụp trạng thái toolbar/ribbon thật được mở, chụp lại khi rê ra, cách thoát bằng Esc/restore | 1920×1080 full screen, White + Black nếu khác. Word normal Focus đã có, chỉ cần trạng thái tương tác |
| **Compact dialogs** | Cửa sổ 640×480 hoặc Word minimum thực, mở Paragraph/Replace bằng launcher/Ctrl+H | White; Black nếu dễ. Ghi actual size, không crop để ép 640 |

Nếu chỉ vài phút: Paragraph Indents White+Black (2), Replace Black thật (1), QAT Customize (1), Find/Select dropdown (2), Focus ellipsis opened (1), trạng thái QAT hover/pressed/disabled (3) = **10 ảnh** đủ giải quyết nhiều gap ảnh hiện tại.

## P1 — menu/control và workflow có thật, 20–35 ảnh chọn lọc

- Home: Font family, Size, màu chữ và highlight dropdown, Bullets/Numbering, Line Spacing dropdown (active check), Styles More, Paste split; normal/hover/pressed/keyboard focus/disabled/selected. Font Ctrl+D Advanced tab, Paragraph Alignment/Line spacing popup. Chỉ chụp trạng thái chưa có.
- Insert: Table grid mở và preview cell, Illustrations menu; chọn bảng thật và picture thật để chụp contextual Table Design/Layout/Picture Format, menu mở và hover. Không cần tạo media hay file cá nhân.
- Layout: Margins/Orientation/Size/Columns/Breaks menu và Page Setup launcher; View: Zoom dialog, Page Width/Multiple Pages, status right-click Customize Status Bar, zoom number click, collapsed ribbon/overflow/tab menu.
- Navigation/Styles: Ctrl+F có kết quả `Hello`, Headings có 2 Heading 1 thật, Pages thumbnails, style pane active + hover menu. Selection mini-toolbar/context menu: chọn chữ bằng pointer, menu submenu mở/format checked. Chụp Read/Outline/Draft navigation với fixture 2–3 trang nếu có trạng thái mới.
- Start/File local workflow: Recent có 2–3 fixture và pin, File Home Favorites, Save As > Browse, Open > Browse, Insert Picture native file chooser. Thư mục generic, không hiện path riêng. Print preview actual page/printer settings, không Print. Đây là ảnh tham khảo cho B1/B2 trước khi thêm native chooser/print renderer.

## P2 — compact/high-DPI và feature gaps, sau P0/P1

- Cửa sổ 1100×800 và minimum thật: Home/Ribbon overflow, QAT/Editing menu, File Home/Open, status, Navigation+Styles, Font/Paragraph/Replace/Options. Ghi minimum thực Word cho phép.
- Windows display scale 125% rồi 150/200% nếu dễ, ghi physical/logical screen + Word zoom100% riêng; Home, Focus, QAT, dialog and overflow. White/Black/Colorful, EN/VI nếu có locale package thật. Không cần chụp lại mọi thứ ở mọi scale.
- Draw/Design/Mailings/Help, Contextual tabs, Options Advanced/Accessibility/Trust Center, Review comment/revisions và native printer chỉ khi chuẩn bị B-stage capability thực. Không coi screenshot là lý do để vẽ nút/menu giả.

## Checkpoint backend riêng

B1 native picker + platform window/input; B2 authoritative page/heading/selection geometry, ruler/page move, PDF preview/printing; B3 rich clipboard/Format Painter, contextual table/picture, advanced formatting/fields/links; B4 proofing/comment/revision/statistics; B5 advanced Options/Accessibility/Draw/Mailings/Help. Chỉ tiếp tục khi có real engine contract, tests và dữ liệu tham chiếu; local-first không cần cloud/account giả.
