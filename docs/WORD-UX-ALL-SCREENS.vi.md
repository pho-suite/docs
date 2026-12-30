# PHO Docs — roadmap toàn bộ màn hình theo Word desktop (PR #68)

Mốc PHO 38fabe7, kế thừa #56–68; bổ sung [roadmap cũ](WORD-UX-ROADMAP.vi.md). Mục tiêu giống Word desktop nhất trên những gì PHO thực sự hỗ trợ, không làm giả chức năng hoặc sao chép tài sản thương mại. Bộ ảnh đối chiếu riêng Word 365 2611 build 20625.20262, Windows 11, 1920×1032/100%, EN, White/Black, fixture hello.docx A4: 44 trạng thái × 2 theme = 88 ảnh, Text Mode không có tương đương. Manifest ở ChatGPTReview/word-reference, không đưa ảnh Word vào repo.

**Bằng chứng thực tại:** [Integrated audit](INTEGRATED-WORD-FIDELITY-AUDIT.md), [File gallery](FILE-TEMPLATE-GALLERY-AUDIT.md), [ảnh native](images/visual-polish/live/) của Home/Layout/Insert/Review/View, File rail/Home/Info, paper/status/zoom, compact tabs. Ví dụ rail 160×40, top bands 40/39/98, status 22, paper top y195; thumbnail centres x294–1722 vs Word ~298–1722; status Focus x1557 vs Word x1563. Start, Find, Font, Paragraph, Options, Replace: chỉ có ảnh PHO cũ, cần chụp lại ở mốc triển khai. Mục chưa đo không coi là đã khớp; mỗi milestone xác minh native trước khi chỉnh.

## Ma trận màn hình

A = UI trên chức năng có thật; B = backend/contract trước UI; R = cần đối chiếu mới; PHO = khác có chủ ý (local-first). 

| Màn hình | Hiện trạng / mục tiêu và phụ thuộc |
|---|---|
| Start | A2/R local blank/template/open/recent, gallery chung với File Home; đo rail/header/recent, root→editor; không cloud. |
| File Home | A2 gallery #68 đã đo, còn Recent/Favorites/search: hàng click đầy đủ, pin, tên/path dài, lọc; Shared with Me disabled. |
| File New | A2/R gallery 8/4/3 cols #68, sample list; local browse; không online templates. |
| File Open / Recent | A2/R Word gộp hai vào Open/Recent, PHO giữ route riêng; local pinned/recent/path, rõ điểm vào; B1 native picker. |
| File Info / History | A2/R #64–65 đã đo rail/props; snapshot/restore-copy; kiểm empty/populated/history; B3 metadata/inspect/protect. |
| File Save | A2 Word Save về editor, không persistent page; kiểm save có đường dẫn, untitled→Save As, failure giữ dirty. |
| File Save As | A2/R hierarchy/path, B1 native OS chooser + cancellation và overwrite; omit OneDrive. |
| File Print | A3/R preview PDF thực; B2 máy in/cài đặt/preview fidelity, chỉ hiển thị số trang khi biết. |
| File Export PDF | A2/R label/action và actual export/failure; B1 picker. |
| File Options / General | A1 đầu tiên: Word Options là dialog; PHO 820-point body cố định/380 min height có thể tràn 640. Rail/body cuộn độc lập, footer luôn thấy, giữ draft OK/Cancel. |
| Options Display, Save, Language | A1 local ruler/autosave/language; B2 page gaps, B4 proofing language; không cloud AutoSave. |
| Options QAT, Customize Ribbon | A1 add/remove QAT/hide tabs, focus + scroll + draft commit/cancel; B5 shortcut/group editor. |
| Options Proofing, Trust Center, Accessibility, Advanced, Add-ins | A1/R lý do không khả dụng; B4 offline dictionary, B5 advanced/AT. No active content/network. |
| Home ribbon | A4 icon role đã đo, refine Paste choices, font/size/color/highlight/line spacing, Styles/Editing menus; B3 Format Painter, No Spacing/advanced fields. |
| Insert ribbon | A4 #62 Pages/Tables/Illustrations and 10×8 grid; actual Page Break/Table/Picture; B1 picture picker, B3 blank/cover page, link, fields, symbols, header/footer. |
| Draw ribbon | B5 ink model/selection/undo/export; R chưa có fixed reference; không bank giả. |
| Design ribbon | B3 styles/theme/page background backend; R chưa có fixed ref. |
| Layout ribbon | A4 #58 orientation/paper size/break actual, menu role; B2 margin/page/paragraph geometry, columns/breaks/Arrange. |
| References ribbon | Word ref có, TOC/Footnote đăng ký nhưng không khả dụng; B3 field/footnote roundtrip trước UI. |
| Mailings ribbon | B5 local merge data/preview/export; R không có ref, không gửi/network. |
| Review ribbon | A3 #63 Word Count; B4 proofing/comments/revisions + accurate counts. |
| View ribbon | A3 #60 real Read/Focus/Outline/Draft/rulers/panes/presets; B2 Web/split/page movement/window/per-page geometry. |
| Help ribbon | A5 local About/shortcut có thật nếu có; B5 network help riêng; R không có fixed ref. |
| Table Design/Layout, Picture Format contextual | B3 registry extension, object selection state/geometry/actual action + undo/roundtrip trước UI; R không có ref riêng. |
| Title/QAT/search/ribbon display | A4 #56–67 compact tab pager and search; long names/dirty/QAT/overflow; search/popup/tooltip exact alignment. |
| Paper/editor/rulers/status | A3 #57–67 native paper/status, re-capture real selection/multipage, ruler ticks and caret mapping; B2 authoritative page geometry and margin drag. |
| Navigation/Styles/Find | A3 width/header/search/tabs/close/scroll + actual style and Find route; bounded read-only outline; B2 heading jump/page thumbnails/match list if accurate. |
| Read, Focus, Outline, Draft | A3 separate native states, Word Focus borderless 1920×1080, keyboard exit/restoration; B2 layout capability. |
| Text fallback PHO | A3 readable recovery/diagnostics; no Word equivalent. |
| Command Search, selection mini toolbar, context menu | A4 real selected text and both themes, menu/focus/clip/one dispatch; B3 unsupported actions. |
| Font dialog (Ctrl+D) | A1/R Word supplied Font not Paragraph, measure title/preview/list/footer, staged supported actions; B3 effects/callback ranges. |
| Paragraph dialog | A1 compact/footer + real supported formatting; R dedicated ref missing; B2 exact indents/spacing. |
| Replace/Find dialog | A1/R Word Ctrl+F Navigation, Replace modal; verify real search/dismiss/undo, no cancel side effects. |
| Insert Picture/Table dialogs | A1 actual table form validation, picture Word ref is native Windows picker; B1 validated chooser. |
| Word Count dialog | A3 #63 measured 256 width, known/missing rows; B4 accurate missing stats. |
| Unsaved, alert, recovery | A1/R Word recovery banner not identical PHO local draft; compare title/footer/order, cancel/discard/restore/overwrite/error with fixture. B4 recovery reliability separate. |
| Overwrite/export progress/open errors/start dialogs/theme menus | A1/R PHO extras, closest Word pattern explicitly; keep local safety and error handling. |

## Button style toàn hệ thống (yêu cầu parity)

Đối chiếu từng role: title/QAT, ribbon large/small, split primary + arrow, dropdown/list, tabs, backstage full rows, template cards/recent, pane tabs/close, status toggles/slider/menu, modal primary/default/secondary/close, icon-only and disabled. Đo radius, border thickness/color, fill, baseline, gap, padding, text/Fluent ink size, hit rectangle; kiểm normal/hover/pressed/disabled/selected/keyboard-focus, không dùng selected như focus. Small16, large24–32 theo ảnh thực; custom chỉ khi Fluent thiếu đúng chức năng, cùng nét. Đảm bảo theme White/Black và theme theo từng ảnh dialog (Options Black thực sự tối; Font/Word Count có đối chiếu riêng), Colorful/System cũng check. Không áp generic radius/toàn bộ button một lúc: token/role riêng và actual state screenshot/geometry, tooltip/AT accessible name, no double dispatch. Button OK/Cancel dùng thứ bậc Word theo đúng semantics; không thêm OK khi thao tác thực tế áp dụng ngay. 

## Nghiệm thu chung

- Mỗi vùng cùng fixture/locale/theme/scale; đích sai lệch ≤2 điểm logic biên/cao hàng, ≤4 anchor chính nếu hình học tương đương; khác biệt có chủ ý ghi rõ. Native 1920×1032 White/Black EN + 1100×800 và 640×480; rendered regression 640/900/1100/1366/1920 EN/VI White/Black 100/125%, thêm Colorful/System. 150/200%, native Windows/macOS là checkpoint sau, không tuyên bố đã test.
- Actual hit rect non-overlap, label/full path tooltip, scroll focus, Tab/Shift+Tab, Enter/Space, Esc precedence, AccessKit role/name/selected/disabled, IME/caret/selection/undo, no raw input leak. Không giảm font để ép vừa, không ẩn lỗi để khớp ảnh.
- Mỗi PR scoped stacked có native before/after, actual interaction regressions, full scripts/ui-check.sh + security gate theo phạm vi, review; không merge tự động, không sửa checkout gốc.

## Thứ tự

1. **A1 modal/dialog + button baseline, Options trước**: sửa fixed geometry thực, rail/body/OK Cancel thật; tiếp Font, Paragraph, Replace, Insert, Unsaved/Error/Recovery từng lát. Footer luôn truy cập được, draft cancel/commit thật. 
2. **A2 Start/File**: Recent/pin row, headers/path/Save/Save As/export, Info history; fixtures, no new trust boundary.
3. **A3 workspace/pane/view**: Navigation/Styles/Find, status/ruler, Read/Focus/Draft/Outline, print preview, actual selection.
4. **A4 all supported ribbon/popups/buttons/chrome**: Home/Insert/Layout/Review/View as above, QAT/search/mini/context, verify icon role/states.
5. **A5 integrated sweep**: toàn 45 mapped states + contextual/empty/disabled/overlay states, end-to-end Start→type/select→format→save→open/restore/export, native OS and AT; coverage manifest/gap list, không score giả.
6. **B1 native picker**: [R3 design](R3-NATIVE-PICKER.vi.md), actual OS path/cancel/overwrite/security. **B2 layout/print**: page style/per-page geometry/roundtrip, rồi margins/columns/rulers/print. **B3 common editing**: Format Painter, formatting/objects/fields/metadata, actual selection/undo/roundtrip. **B4 review**: dictionary/comments/revisions/stats/recovery correctness. **B5 advanced**: accessibility, shortcuts, Draw/Design/Mailings/Help capability. Tách từng milestone; không thêm giả lập cloud/account.

## Tiến độ A1
- Options: [responsive modal and measured button roles](OPTIONS-RESPONSIVE-AUDIT.md), PR #69.
- Font: [compact modal, list and button role polish](FONT-DIALOG-AUDIT.md), milestone tiếp #69. Giữ immediate apply/Close, không giả OK/Cancel; Paragraph/Replace độc lập tiếp theo.
- Paragraph: [compact dialog and common button roles](PARAGRAPH-DIALOG-AUDIT.md). Không có ảnh Word Paragraph riêng; chỉ đối chiếu shared legacy role và PHO before/after. Close và nội dung compact đã sửa; Find/Replace là lát A1 tiếp.
- Find and Replace: [native-reference geometry and keyboard behavior](REPLACE-DIALOG-AUDIT.md). Sửa Cancel clipped + actual Enter không gửi tìm/thay thế vì TextEdit mất focus; giữ empty query disabled và local validator. Dark reference cần user bổ sung. Dependency-security patch tách riêng trước milestone mới.

- Insert Table: [compact number controls and actual insertion route](INSERT-TABLE-DIALOG-AUDIT.md). Word reference có thật; sửa thứ tự cột/hàng, spinner, OK/Cancel; không giả AutoFit/Remember. Tiếp theo Unsaved/Error/Recovery và Windows capture R.

- Unsaved, Recovery, Notice: [modern confirmation roles and safe real flows](CONFIRMATION-DIALOGS-AUDIT.md). Word Unsaved có ref đúng; Recovery banner không tương đương pre-restore; Alert giữ role thật, button bo góc 3 và ở phải, còn heading/icon/backdrop cần upstream. A1 checkpoint; tiếp A2 Start/File, gồm inline overwrite và Save As.

## Tiến độ A2
- Save As/Export: [bounded path and guarded overwrite](BACKSTAGE-DESTINATION-AUDIT.md). Sửa nút bị cắt ở 640; field/outline button thật, Enter, từ chối ghi đè/đi đường dẫn khác; lỗi lặp lại Notice đã sửa bằng binding trạng thái thật, không đổi core. Tiếp Start/File Recent/pinned/search.

- Start/File Recent, Pin, Search, Open: [shared responsive local history and actual open path](RECENT-WORKFLOW-AUDIT.md). Row thật, icon Fluent, đầy đủ path accessible, pin persistence chung qua Workspace, compact Open/sample và search không bị cắt. Tiếp File Info/version metadata và các gap có backend thật.

- File Info / Version History: [local metadata, path copy and actual snapshot identity](INFO-HISTORY-A2-AUDIT.md). Giữ layout #64; properties thật, không lộ seed untitled, action outline Fluent, restore copy theo snapshot ID thật, modal/same-pass guard. A2 checkpoint; tiếp A3 Navigation/Find/Styles panes và các view có backend thật.

- A3 Workspace Navigation/Find/Styles: [native pane and actual input-route audit](WORKSPACE-PANES-A3-AUDIT.md). Compact center editor ≥244pt, desktop 270/200pt pane widths, real Close/Refresh, actual five style rows and real Find forward/backward focus, no raw canvas leak. No fake headings/pages/style options. Next A3 supported views/ruler/selection or actual print preview.

- A3 actual text selection and mini/context toolbar: [pinned-core input and native audit](SELECTION-MINI-A3-AUDIT.md). Sửa logical mouse→LOK button flags và tiled init (giữ allowlist); selection thật từ callback geometry; mini toolbar chỉ pointer-origin, Find/keyboard không tự bật; context action và Escape ownership thật. Tiếp A3 views/ruler/print preview có backend.

- A3 rulers: [actual twip and native ruler scale audit](RULER-SCALE-A3-AUDIT.md). Chia vạch inch thật, số xoay dọc, zoom/cuộn giữ gốc, vạch chỉ đọc, không giả lề/page geometry (pinned callback pageWidth=0); tiếp Print/PDF hoặc supported view chrome.

- A3 Print/PDF: [actual local PDF file workflow](PRINT-PDF-A3-AUDIT.md). Nút khung lớn, trạng thái current/stale/missing, size/time thật, Copy path chính xác, permanent Export và quản lý file tạm có kiểm tra identity. Không giả page preview, printer, page count hoặc settings; dành B2 khi có renderer/native print API.

**A3 checkpoint / B2 dependencies:** chưa có page/margin geometry có thẩm quyền cho draggable ruler, page thumbnails/jump hoặc per-page layout; selected word count và một số thống kê cần callback đáng tin; Read/Focus/Outline/Draft giữ semantics thật đã có, Web/split/page movement chỉ làm khi có engine support. Print cần PDF renderer + native printer discovery/settings/dispatch; không dựng giả các control này.

## Tiến độ A4
- Command Search: [anchored real local command palette](COMMAND-SEARCH-A4-AUDIT.md), popup 368pt tại titlebar giữ paper y195, Fluent result rows, keyboard/AT/focus/click-away ownership và disabled đúng thực tế. Find in Document chuyển đúng query tới local Find và thực thi tìm thật; không giả Help hoặc document match count; Ctrl+F giữ hành vi cũ.

- Core reliability prerequisite (sau A4 Search): [command completion ordering](CORE-COMMAND-ORDER-AUDIT.md). SelectAll/Undo/Redo/ExecuteSearch phải có receipt khớp trước state/save; không suy luận mutation success từ callback flag, không giảm golden/integrity. Các UNO/key/text khác cần audit riêng trước khi tuyên bố toàn bộ edit-order ổn định.

- A4 Home Line Spacing: [actual Fluent icon dropdown](LINE-SPACING-A4-AUDIT.md), 86→38pt, glyph/chevron và 4 lựa chọn có thật, current check + AT value, giữ ownership/pager. Word bottom-row arrangement đã được xử lý ở lát tiếp bên dưới; chưa có ảnh Word mở menu chính xác.
- A4 Home Paragraph: [two-row order](PARAGRAPH-ROWS-A4-AUDIT.md), actual Word reading order trên cả desktop/pager; caption giữa, một dialog launcher, 218pt đo thực tế, giữ hit/Fluent và ownership. Split menu/list variants chưa hỗ trợ, không giả thêm mũi tên.
- A4 Home Font: [actual color/highlight/field control roles](FONT-CONTROLS-A4-AUDIT.md), family 120/size 44pt, glyph+chevron targets 42pt thay composite 60pt với glyph chết, swatch/current check/AT thật, caption giữa. Chỉ các lựa chọn thật; Font Size vẫn disabled, không giả Word split/recent/theme palette.
- A4 selection/context roles: [actual contextual tools and menu rows](CONTEXT-TOOLS-A4-AUDIT.md), popup 222pt/rows 212×28, Fluent 18pt và hit24, 8 format actions thật, Font/Paragraph dialog thật, Cut/Copy theo selection và Read Mode đúng. Một Paste text-only, không duplicate/fake submenu; separate two-row/nested Word mini còn gap cần owner-safe design.

## A5 integrated checkpoint

See [all-screen fresh inventory](A5-INTEGRATED-STATE-COVERAGE.vi.md) and [measured Styles gallery](STYLE-GALLERY-A5-AUDIT.md). 39/44 reference routes freshly captured across 1920/1100/640 (not parity claim); five use earlier native audit evidence. Next: real File Save route, then existing QAT persistence UI; backend and missing reference requirements remain explicitly tracked.

A5 follow-up: [File Save direct](FILE-SAVE-DIRECT-A5-AUDIT.md) now returns to editor on actual successful save, routes untitled directly to real Save As, and preserves original page+notice on actual failure. Next: Options QAT two-list customization.

A5 follow-up: [Options QAT](QAT-OPTIONS-A5-AUDIT.md) implements real two-list transfer/reorder/reset and compact visible OK/Cancel. Native 640/1100/1920 evidence and persisted order; next Clipboard selection authority and Focus viewport restore, no fake backend.

A5 Clipboard safety: [actual native graphic loss and native Ctrl+C/X routing guard](CLIPBOARD-SAFETY-A5-AUDIT.md). Empty/non-text-only selection and failed/fenced clipboard offer cannot issue UNO Cut/Copy; actual text clipboard preserved. Visual Cut/Copy enabled state remains a separate measured milestone.

A5 Clipboard visual [actual selection availability](CLIPBOARD-SELECTION-A5-AUDIT.md): caret/graphic disabled, confirmed text enabled in Ribbon/QAT/context across native widths, authoritative guard retained. Next: Focus viewport restore, with actual platform capability and safe exit.

A5 Focus [actual native viewport restore](FOCUS-VIEWPORT-A5-AUDIT.md): native fullscreen 1920×1080 thật, giữ chính xác normal/maximized trên isolated X11 WM, không giả geometry hay chiếm fullscreen đã có. Escape thật (raw hoặc retained Craft Cancel có owner) và Exit Focus giữ unsaved edit; chưa claim Windows/Wayland/multi-monitor native, hoặc Word minimal-strip visual parity. Minimal chrome còn là lát UI riêng nếu có đo đạc và owner-safe design.

A5 Focus [measured native minimal strip](FOCUS-MINIMAL-A5-AUDIT.md): dark strip 21pt (RGB10; 1pt RGB102), workspace black đến đáy; paper y59→40 so với Word y39, 48×21pt caption hit, official pinned Fluent Full Screen Minimize và Dismiss. Chỉ 2 action thật Exit/Close và owner route; không giữ nút/menu ảo, không thay đổi page color/zoom. Local fallback giữ chrome; Word ellipsis/reveal cần đặc tả và screenshot trước khi triển khai workflow thật.

A5 checkpoint tiếp theo: [checklist ảnh Word Windows sau A5](WORD-REFERENCE-NEXT-A5.vi.md), ưu tiên Paragraph/Replace Black, QAT trạng thái/menu, Editing Find/Select dropdown và Focus ellipsis thực, không cần chụp lại 88 ảnh hiện có. B-stage capability tách khỏi UI polish.

A5 Editing/QAT [measured button roles and real input ownership](EDITING-QAT-A5-AUDIT.md): Editing đều 84.7×24pt/pitch26 EN, caption center, actual direct Find/Replace/Select All; QAT actual Fluent ink lớn hơn nhưng hit24 và pitch30 không đổi. Không giả split/control history. Sửa raw companion text leak trên actual focused QAT/Editing leaf và matching key-up khi Replace Escape đã consumed; kiểm owner/real canvas riêng. Kết thúc các lát A5 đã đo, ưu tiên ảnh mới và backend capability theo checklist.

## Tiến độ B2 (backend có kiểm chứng, không giả)
- [Authoritative Writer page geometry và real page fit](PAGE-GEOMETRY-B2-AUDIT.md): pinned LOK trả từng rectangle trang thật trong twip, kể cả mixed portrait/landscape/A5 và reflow sau Page Break/Undo; đúng cả khi tổng extent không đổi. Fit Page/Page Width dùng trang thực đang thấy, zoom status/slider/step 10–300% chung; 640 portrait 20%, landscape 28%. Margin metrics callback vẫn zero; paper/border separate milestone bên dưới. B1 R3 vẫn memo chưa approve; không thêm dependency.

- [B2 paper sheet chrome](PAGE-SHEET-B2-AUDIT.md): mỗi trang portrait/landscape render paper/border theo rectangle LOK thật; vùng gap/side strip là workspace, không trắng một atlas giả. Không clip/đổi tile/selection/caret/input transform; stale geometry không dựng giấy giả. Native 640/1100/1920, 3→4→3 Page Break/Undo, edge image + selection crop pixel-identical; exact gate 309/264, corpus 12/12. Chưa thêm margin drag, page centering mới, Page Gaps toggle, hoặc print backend.

- [B2 physical Pages viewport navigation](PAGE-NAVIGATION-B2-AUDIT.md): Find > Pages và View > Navigation Pane > Pages dùng đúng rectangle/count vật lý LOK, cuộn xem không di chuyển caret; nhiều trang có thể In view, manual zoom giữ nguyên, Fit retarget trang thật. Stale snapshot không dựng hàng giả. Native AT-SPI xác nhận focus pointer/Tab/Space/Enter, persisted text giữ nguyên và quan sát wire thật 121→121→121; fresh canvas vẫn sửa đúng, Page Break/Undo 3→4→3, native Fit 69→98%, exact gate 311/266 + corpus12/12. Caret Go To và thumbnail Word chưa hỗ trợ; không giả.
