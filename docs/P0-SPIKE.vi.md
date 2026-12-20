# Báo cáo P0 spike — LibreOfficeKit

**English:** [P0-SPIKE.en.md](P0-SPIKE.en.md)

**Cập nhật:** 2026-12-20. **Trạng thái:** P0 đã chạy trên Linux x86-64; chưa mã nguồn sản phẩm.
Báo cáo này ghi kết quả spike cho [BUILD-PLAN.vi.md](BUILD-PLAN.vi.md) P0: LOK có đáp ứng lõi xử
lý của PHO Docs không, đo hiệu năng ban đầu và các phát hiện cần đưa vào kế hoạch/kiến trúc.

## 1. Kết luận

**Conditional go** cho hướng A1 (LOK qua tiến trình cầu nối riêng): LibreOffice 26.8.3.1 chạy
được ở chế độ nhúng qua `libreofficekit_hook_2`, với bốn định dạng mẫu ODT/DOCX/RTF/TXT, render
tile, sửa văn bản (kể cả chữ Việt qua `ExtTextInput`), chọn/copy/paste, lưu ODT và xuất PDF, nhiều
tài liệu trong một tiến trình. **Chưa phải Go đầy đủ:** các gate P0 còn mở — SBOM/legal review
cuối (chỉ còn chặn bởi SBOM/component manifest TDF + ký duyệt pháp lý của người; các blocker
notice help/BeanShell/numbertext đã xử lý cục bộ bằng cách strip và soạn nháp notice; blocker
glyph 2B đã giải quyết bằng A6 sửa 2026-12-20: chỉ font bundle, application-font-only qua
`SAL_NON_APPLICATION_FONT_USE=1` + `FONTCONFIG_FILE=<install>/share/fonts/pho-fonts.conf`, không dùng hay reject font hệ thống;
MariaDB connector, OpenSymbol và các asset notice đã bỏ ở baseline curated) cho tập 6 gói Linux
tạm thời (mục 7; A6 sửa 2026-12-20: chỉ font bundle đã audit OFL 1.1/Apache-2.0, không bao giờ
font Microsoft proprietary hay GPL/LGPL/AGPL),
kill/restart cầu nối core sản phẩm
(worker LOK spike độc lập đã kiểm ở mục 8), ghép Telex/VNI đầy đủ ở UI (mapping Unicode
`postKeyEvent` đã kiểm ở mục 9), và khảo sát 3 OS chưa chạy. A7 đã quyết (`craft-window` cho
chính sách khung/bookkeeping/khôi phục, cùng viewport eframe/winit), dự kiến cho P1–P3 và không kiểm
ở spike này. Sandbox mạng seccomp trên Linux đã kiểm ở mục 10; kiểm Landlock/filesystem và sandbox
macOS/Windows để P5.

## 2. Môi trường và cách chạy

- Linux x86-64, có display (`DISPLAY=:1`, Wayland); không cài LibreOffice hệ thống.
- Gói chính thức **LibreOffice 26.8.3** (build 26.8.3.1, `BuildId`
  `861effc5289d539f15c4c18d1ba8579ffd78728b`), tarball deb x86-64 từ
  `download.documentfoundation.org`, SHA-256 chính thức
  `e7cd3538e85818ff9dd9bb65386769fde927011242aace5a144989f4000dcabf` — đã kiểm tra khớp.
- Giải nén 42 gói `.deb` vào prefix cục bộ `/tmp/pho-docs-p0/lo/root` (`dpkg-deb -x`), không cài
  hệ thống; `ldd libmergedlo.so` không thiếu thư viện trên host này: ~67 thư viện hệ thống lấy từ host, không bundle (mục 7).
- Header LibreOfficeKit lấy từ tag `libreoffice-26.8.3.1` (`include/LibreOfficeKit/*.h`), biên
  dịch với `-DLOK_USE_UNSTABLE_API`; mã spike ở `spike/p0-lok/` (`lok_spike.cpp`, `probe2.cpp`,
  `probe3.cpp`, `lok_worker.cpp`, `supervisor_spike.py`, `probe_keys.cpp`, `probe_sandbox.cpp`,
  `probe_glyphs.cpp` cùng `check_glyphs.py` và `glyphs.odt`/`glyphs-focused.odt`).
- Tiến trình chạy với env rút gọn: `PATH`, `LANG`/`LC_ALL`/`LC_CTYPE`, `TZ`; `HOME`, `TMPDIR`,
  `TEMP`, `TMP`, `XDG_CACHE_HOME`/`XDG_CONFIG_HOME`/`XDG_DATA_HOME`/`XDG_STATE_HOME` trỏ vào thư
  mục session; profile truyền tường minh bằng URL file `file:///tmp/pho-docs-p0/session/run1/profile/run1`.
- Kết nối LOK: `lok_init_2(<prefix>/program, <profile file URL>)`; `lok_init_2` cần thư mục
  `program` (truyền thư mục cài đặt gốc thì nó tìm `libmergedlo.so` sai chỗ).
- Tài liệu mẫu gốc ở [`sample/p0/`](../sample/p0/README.vi.md) với `SHA256SUMS`.

## 3. Kết quả đo

Số dưới đây đo trên bản giải nén đầy đủ 42 gói (baseline); lần chạy tập 6 gói tối thiểu ở mục 7.

| Định dạng | Load (ms) | Tile mode | Paint 512×512 (ms) | Pixel khác 0 (trên 262144) | Lưu ODT (ms) | Xuất PDF (ms) |
|---|---|---|---|---|---|---|
| ODT | 111 | 1 = `LOK_TILEMODE_BGRA` | 10 | 246344 | 166 | 5 |
| DOCX | 21 | 1 = BGRA | 5 | 247131 | 158 | 4 |
| RTF | 18 | 1 = BGRA | 3 | 247120 | 159 | 3 |
| TXT | 8 | 1 = BGRA | 3 | 247428 | 151 | 3 |

- `lok_init_2` lần đầu: **1291 ms**. Kích thước trang `getDocumentSize`: 12808×16408 (twips, A4).
- Số pixel khác 0 chỉ chứng minh tile có render (không rỗng), **không** chứng minh đúng thứ tự
  kênh BGRA/RGBA hay glyph đúng — cần so bitmap tham chiếu ở P2; chưa kiểm trong spike này.
- PDF xuất ra hợp lệ (`%PDF-1.7`), 10–23 KB; ODT lưu lại mở được và giữ đủ 3 đoạn gốc (đã kiểm
  `content.xml` của bản lưu; DOCX lưu sang ODT thật, không phải DOCX đổi đuôi).
- `setClipboard` + `getClipboard`: `set=1 get=1 count=1`; `paste("text/plain;charset=utf-8",
  "PASTED-TOKEN")` trả `true` và nội dung đã lưu có token.
- Chọn văn bản: `getTextSelection` trả null trước khi chọn; sau `.uno:SelectAll` trả đủ văn bản
  3 đoạn (123 byte UTF-8, có tiếng Việt) — dùng được làm fallback đọc chữ cho canvas.
- `ExtTextInput`: `postWindowExtTextInputEvent(doc, 0, LOK_EXT_TEXTINPUT, "xin chào")` +
  `LOK_EXT_TEXTINPUT_END` chèn đúng "xin chào" vào tài liệu đã lưu.
- `.uno:SelectAll` + `.uno:Bold` với JSON args `{"Bold":{"type":"boolean","value":"true"}}` tạo
  đúng span chữ đậm trong ODT đã lưu; callback `LOK_CALLBACK_STATE_CHANGED` bắn
  `.uno:SelectionMode`, `.uno:StateWordCount` ("17 words, 114 characters"),
  `.uno:StateAccessibilityCheck`. Không thấy callback trạng thái `.uno:Bold` trong lần chạy này.
- Nhiều tài liệu trong một tiến trình: ODT + DOCX cùng load, cùng `paintTile` (256×256) thành
  công trong cùng `lok_init`.
- Lockfile: khi load, LOK tạo `.~lock.source.odt#` trong thư mục session cạnh bản sao (không
  phải thư mục người dùng); destroy tài liệu xoá nó. SIGKILL/SIGSTOP-kill để lại lock/profile
  trong session của instance đó cho startup dọn; profile thật đặt `UseLocking=false`.
- Profile: cây profile được tạo đúng tại URL tường minh (`<…>/profile/run1/...`); `HOME` chỉ có
  `.config` rỗng, không có profile LibreOffice.

## 4. Phát hiện kỹ thuật

- **Tên API IME:** header 26.8.3.1 không có `postExtTextInputEvent`; API là
  **`postWindowExtTextInputEvent(doc, windowId, eventType, text)`** với `eventType` là một trong
  `LOK_EXT_TEXTINPUT`, `LOK_EXT_TEXTINPUT_POS`, `LOK_EXT_TEXTINPUT_END` (mỗi lần gọi truyền đúng
  một giá trị — các giá trị tuần tự 0/1/2, không phải bitmask). Đã sửa tên trong
  `docs/ARCHITECTURE.*` và `docs/BUILD-PLAN.*`.
- **`getTileMode()` trả 1 = `LOK_TILEMODE_BGRA`** trên Linux; cầu nối phải truyền định dạng này
  cho UI, không mặc định RGBX/RGBA.
- **`getCommandValues` trả null** cho các thử nghiệm `.uno:Selection`, `.uno:StateBold`,
  `.uno:WordCount`, `.uno:StateWordCount`, `.uno:StatePageNumber`, `.uno:CurrentPage` trong
  Writer. Trạng thái/đếm từ đi qua callback `LOK_CALLBACK_STATE_CHANGED`; UI cần đọc payload
  callback làm nguồn cho toggle/word count.
- **Accessibility:** LOK có API một phần: `setAccessibilityState(viewId, true)`,
  `getA11yFocusedParagraph()` (JSON `content`, `position`, `start`, `end`,
  `listPrefixLength`), `getA11yCaretPosition()`, và callback `LOK_CALLBACK_A11Y_*`; không có API
  dump toàn bộ cây accessible. Kế hoạch fallback chữ (SelectAll/getTextSelection + AccessKit
  text) là cần thiết; `getSelectionTypeAndText` trả 0/null trong lần thử này.
- **Mapping `postKeyEvent` đã kiểm (§9):** chữ được chèn từ codepoint Unicode khác 0 trong
  `nCharCode` (`'X'`=88, `'à'`=U+00E0); `nKeyCode`=0 là giá trị khuyến nghị nhưng không phải
  điều kiện chèn (`'X'` với key code 88 cũng chèn `XXX`), còn `nCharCode`=0 với VCL key code
  thật (`KEY_X`=535) không chèn gì. Sự kiện bất đồng bộ (`SfxLokHelper::postKeyEventAsync`) nên
  phải pump hàng đợi (`paintTile`/event loop hoặc `runLoop` unipoll) trước khi đọc lại. Codepoint
  tiếng Việt dựng sẵn chèn đúng ("Xin chào " sau khi AutoCorrect viết hoa đầu câu).
  `postWindowKeyEvent` với window id 0 không chèn trong spike này. Ghép Telex/VNI vẫn ở phía
  client/OS IME (hoặc `postWindowExtTextInputEvent`); ghép đầy đủ trên UI là việc P2.
- **Profile tường minh:** `lok_init_2` nhận profile URL file và dùng đúng thư mục đó; trên Linux
  không thấy nó tự tạo profile dưới `HOME`.
- **License gói chính thức:** tarball đầy đủ có 42 deb, gồm Python core, `access2base.py`,
  `scriptforge.py`, extension…; `LICENSE.html` nhắc nhiều giấy phép GPL/AGPL (đếm thô: 68 "GNU
  General Public License", 4 "GNU Affero General Public License"). Vì A5 cấm thành phần **GPL**
  trong runtime đóng gói (LGPL chỉ được link động kèm notice + nguồn; MPL-2.0 cần thông báo
  nguồn), **không thể đóng gói nguyên tarball**; cần chọn tập gói tối thiểu, loại extension và
  Python core; sau đó đáp ứng A5 trên các script và thư viện còn lại ở mục 7 — LGPL dynamic-link
  + notice + source (quyết định 1A loại connector MariaDB liên kết tĩnh, mục 7.2; không relink),
  notice MPL/MPL-1.1/CPL/BSD/ICU/MIT-style/OpenLDAP và thông báo nguồn MPL/CPL,
  Apache-2.0 NOTICE (CC-BY-SA 3.0 không còn áp dụng sau khi strip ba file numbertext `.sor`,
  mục 7.2) — và hoàn tất
  SBOM/legal review cuối cho tập 6 gói Linux tạm thời làm gate đóng P0. Font policy A6 (sửa
  2026-12-20) chỉ dùng font bundle đã audit OFL 1.1/Apache-2.0 (Noto/STIX symbol đã bundle;
  bổ sung kiểu Office sau này như Selawik/Carlito/Caladea/Liberation) với LibreOffice
  application-font-only — không bao giờ font Microsoft proprietary hay GPL/LGPL/AGPL.
- **Sandbox:** seccomp chặn mạng không cần đặc quyền chạy được trên host Linux này và LOK vẫn
  load, paint, xuất PDF khi filter bật (§10); `unshare -n` không được phép ở đây
  (`Operation not permitted`). Landlock/filesystem và sandbox macOS/Windows vẫn là việc tích hợp
  P5.

## 5. Việc tiếp theo

- **P0 còn mở:** SBOM/legal review cuối (gồm audit font A6/2B; chỉ còn chặn bởi SBOM/component
  manifest TDF + ký duyệt pháp lý của người, mục 7.1–7.2; asset notice đã strip và soạn nháp
  deliverable; blocker glyph 2B đã giải quyết bằng A6 sửa 2026-12-20) cho tập 6 gói Linux tạm
  thời (mục 7; dùng baseline curated ở mục 7.2), kill/restart cầu nối core sản phẩm (worker
  spike đã kiểm ở mục 8), khảo sát 3 OS
  (macOS/Windows chưa chạy). Seccomp mạng Linux đã kiểm (§10); tích hợp Landlock/filesystem
  và sandbox macOS/Windows thuộc P5.
- **P1/P2/P3:** scaffold Rust theo `BUILD-PLAN`; nối `craft-window` (A7: chính sách khung ở P1,
  `WindowList` với cửa sổ tài liệu ở P2, `WindowMenu`/smoke test ở P3; viewport eframe/winit tạo
  cửa sổ) và store vị trí `craft-window` có lưu trữ đã vá ở P1 (điều kiện tiên quyết craft-libs R3;
  `Store::in_memory()` tới lúc đó); import các phát hiện trên vào
  cầu nối C++ (profile `-env:UserInstallation`, `postWindowExtTextInputEvent`, `getTileMode`,
  callback trạng thái, `UseLocking=false`, allowlist `.uno:*`), test âm tính theo SECURITY §4.

## 6. Quyết định license (2026-12-18)

Giữ **`MIT OR Apache-2.0`** (A5) cho mã PHO Docs; không chuyển dự án sang GPL/AGPL. Gói
LibreOffice chính thức đầy đủ không được bundle nguyên trạng; tập 6 gói Linux tạm thời được
thử tạm thời ở mục 7 (chỉ chốt sau SBOM/legal review mục 7 và repackage P5), và gate đóng P0 yêu
cầu SBOM/legal review cuối với các nghĩa vụ ghi ở đó (LGPL dynamic-link + notice + nguồn;
quyết định 1A loại connector MariaDB tĩnh, mục 7.2 — không relink; notice và source notice
MPL/MPL-1.1/CPL/Apache/BSD/ICU; CC-BY-SA không còn sau khi strip numbertext `.sor`). Font policy A6 (sửa 2026-12-20) chỉ dùng font bundle
đã audit dưới OFL 1.1 hoặc Apache-2.0 và không bao giờ font Microsoft proprietary hay
GPL/LGPL/AGPL. Chỉ xem lại quyết định license nếu audit
chứng minh core/writer bắt buộc phải có thành phần GPL/AGPL; khi đó cân nhắc GPL-3.0 cho toàn
bộ tác phẩm kết hợp (AGPL-3.0 chỉ đặt ra nếu sau này có dịch vụ mạng).

## 7. Audit tập gói tối thiểu (2026-12-18)

Đã kiểm tra tarball 42 gói chính thức và thử tập tối thiểu cho Writer + LOK:

| Gói | Deb | Vai trò |
|---|---|---|
| `libreoffice26.8-ure` | 12.4 MiB | URE runtime |
| `libobasis26.8-core` | 88.1 MiB | lõi, `libmergedlo.so`, config chia sẻ |
| `libobasis26.8-writer` | 3.7 MiB | Writer + filter DOCX/RTF/TXT/ODT |
| `libobasis26.8-en-us` | 77 KiB | gói ngôn ngữ tiếng Anh |
| `libreoffice26.8` | 601 KiB | launcher/config/license/notice |
| `libobasis26.8-libreofficekit-data` | 1.9 KiB | dữ liệu LOK |

- Tổng 6 file `.deb`: 104.9 MiB (110.0 MB thập phân); cây giải nén 391 MiB trên đĩa. Loại chính gồm
  Base/Calc/Impress/Math/Draw, extensions (script providers, mediawiki, nlpsolver, pdf-import,
  report-builder), `pyuno`/Python core, dictionaries, images, `libobasis26.8-ooofonts`, cùng các
  gói bị loại khác (`ooolinguistic`, `graphicfilter`, `xsltfilter`, `firebird`, `postgresql-sdbc`,
  `onlineupdate`, `librelogo`, `ogltrans`, `gnome-integration`, `kde-integration`,
  `libreoffice26.8-debian-menus`, `libreoffice26.8-en-us`, `libreoffice26.8-writer`).
- **Chưa dependency-closed / chưa self-contained:** đây là cây giải nén tay (`dpkg-deb -x` không
  kiểm `Depends`). `libobasis26.8-core` khai báo `Depends: libobasis26.8-ooofonts`, còn
  `libreoffice26.8` khai báo `Depends: libobasis26.8-images`: `dpkg -i` thường fail vì thiếu phụ
  thuộc, còn `apt install` sẽ kéo lại cả `ooofonts` (font Culmus GPLv2) và `images` (~50 MiB) đã
  bị loại. `ldd libmergedlo.so` cũng phân giải ~67 thư viện host không có trong cây (NSS/NSPR,
  cairo, glib/dbus, X11, cups, fontconfig/freetype, krb5, …). P5 phải repackage runtime đã chọn;
  theo A6 sửa 2026-12-20 chỉ bundle các file font đã audit OFL 1.1/Apache-2.0 và chạy
  application-font-only (không bundle nguyên gói `ooofonts` có font GPL, và không bao giờ font
  Microsoft proprietary hay GPL/LGPL/AGPL), bundle hoặc khai báo thư viện hệ thống và audit
  tập dependency-closed; đây là baseline Linux tạm thời, chưa phải bundle cuối. Gate P0 chỉ áp cho
  cây giải nén tay này; bộ `.deb`/apt phân phối sẽ không đạt cho tới khi repackage dependency-closed
  qua cùng audit (P5).
- Chạy lại `lok_spike` với tập 6 gói (session/profile mới): exit 0; ODT/DOCX/RTF/TXT load,
  `paintTile` (tile mode BGRA; tile không rỗng, chưa so kênh/glyph — mục 3), lưu ODT giữ nội dung, xuất PDF, clipboard, đa tài liệu đều đạt.
  `lok_init` 1068 ms; load 7–247 ms; paint 3–22 ms; save ODT 155–171 ms; PDF 4–6 ms. Không có
  `ooofonts`, lần chạy sơ bộ 2026-12-18 dùng font hệ thống (vẫn ra tile không rỗng; được thay
  bằng chế độ font bundle A6 sửa 2026-12-20). Chạy thêm `probe2` và `probe3`
  trên cùng tập 6 gói: chọn văn bản (`getTextSelection` sau SelectAll: 123 byte UTF-8), paste
  token, `ExtTextInput` "xin chào", `.uno:Bold` tạo span đậm, callback `STATE_CHANGED` và
  accessibility focused paragraph đều đạt; `postKeyEvent` chỉ key (`nCharCode`=0) vẫn không gõ
  chữ (mapping Unicode ở §9).
- Audit license sơ bộ tập 6 gói:
  - Quét header/licence-entry chưa thấy thành phần GPL-only/AGPL trong tập này (file dual/tri-license chọn nhánh không-GPL ghi dưới đây) (header
    file + `LICENSE`/`LICENSE.html`/`NOTICE`; `LICENSE` và `LICENSE.html` chứa mục của bản đầy
    đủ; deliverable nháp đã lọc được tạo ở bước tiếp theo mục 7.2, loại Apache Lucene,
    BeanShell, OpenSymbol và MariaDB Connector/C; lọc cuối/legal review còn chờ). Đây chỉ là
    quét text sơ bộ, **chưa phải** binary/SBOM legal review; gate không-GPL của P0 vẫn mở cho
    tới review đó.
  - `program/access2base.py`, `program/scriptforge.py`, `program/scriptforge.pyi`,
    `share/Scripts/python/ScriptForgeHelper.py`, `share/basic/Access2Base/_License.xba` và
    `share/basic/ScriptForge/__License.xba` (+ các `__License.xba` SF* khác) là **MPL-2.0 hoặc
    LGPL-3.0+** (chọn nhánh MPL-2.0 khi phân phối). `share/numbertext/hr.sor`, `sh.sor`,
    `sr.sor` từng mang header **CC-BY-SA 3.0 + LGPL-3.0+**, còn `LICENSE` ghi libnumbertext
    theo **BSD-3-Clause**; ba file đó đã bị strip ở bước tiếp theo mục 7.2, xoá xung đột.
  - `program/` bundle thư viện bên thứ ba (không đầy đủ). Nhánh license chọn cho phân phối PHO:
    CLucene và raptor2/rasqal/rdf → **Apache-2.0**;
    libwpd/libwpg/libwps/libmwaw/libstaroffice/librevenge/libodfgen/liblangtag/liborcus/
    libetonyek → **MPL-2.0**; libcmis → **MPL-1.1** (lựa chọn MPL 1.1 / LGPL v2+ / GPL v2+,
    không phải MPL-2.0); vẫn LGPL (thư viện động; notice + source offer): lpsolve, GPGME,
    libassuan, libgpg-error; CoinMP → CPL; PDFium/Skia → BSD; libxml2/libxslt/lcms2/libcurl →
    MIT-style; OpenSSL 3.5.9 → Apache-2.0 (liên kết tĩnh trong `libcurl.so.4`, `libldapbe2lo.so`
    và `libmysqlclo.so`); ICU → ICU licence; OpenLDAP → OpenLDAP licence; HSQLDB → HSQL/BSD-style.
    Liên kết tĩnh trong `libmergedlo.so`: Hyphen (`hnj_hyphen_*`, ba giấy phép GPL-2.0/LGPL-2.1/
    MPL-1.1 → chọn **MPL-1.1**, không GPL/LGPL vì LGPL tĩnh không đạt A5) và MyThes (BSD-3).
    MariaDB Connector/C **được liên kết tĩnh vào `program/libmysqlclo.so`** (không có NEEDED
    `libmariadb`) theo LGPL-2.1, không đạt điều kiện dynamic-link của A5: quyết định 1A
    (2026-12-20) loại connector và đăng ký MySQL SDBC khỏi bundle đã chọn (mục 7.2; không còn
    relink) và loại khỏi notice/source. Tất cả cần notice (gồm MIT-style/OpenLDAP; CC-BY-SA 3.0 cho numbertext chỉ áp cho ba file `.sor` đã strip ở
    mục 7.2), thông báo nguồn MPL/MPL-1.1/CPL, Apache-2.0 NOTICE, source offer LGPL nếu áp
    dụng, deliverable nháp ở mục 7.2 và SBOM/legal review.
  - Các gói bị loại chủ yếu để giảm kích thước/bề mặt tấn công (extensions, `pyuno`/Python
    core, dictionaries) và `ooofonts` (có font Culmus GPLv2 và nhóm Linux Libertine/Biolinum —
    A6 xác nhận gói này vẫn bị loại, không cần kiểm lại). Python core bị loại cũng có file vendor ghi GPL/LGPL, extensions có
    license hỗn hợp riêng, nên audit nếu bao giờ thêm lại.
- **Font policy A6 (sửa 2026-12-20):** PHO Docs dùng **chỉ font bundle đã audit dưới OFL 1.1
  hoặc Apache-2.0**; LibreOffice chạy application-font-only với
  `SAL_NON_APPLICATION_FONT_USE=1` + `FONTCONFIG_FILE=<install>/share/fonts/pho-fonts.conf`,
  nên font hệ thống không được dùng cũng không bị reject; opt-in font hệ thống sau này là quyết
  định riêng. Baseline cache P0: Noto Sans Symbols 2 v2.008, Noto Sans Symbols v2.003, Noto Sans Math
  v3.000, Noto Sans v2.015 và STIXGeneral v1.1.0 (OFL 1.1). Bổ sung kiểu Office sau này (Selawik
  OFL 1.1, Carlito OFL 1.1, Liberation 2.x OFL 1.1, Caladea với release ghim khớp license) cần
  license text/copyright notice/tuân thủ reserved name và release + checksum. Không bao giờ font
  Microsoft proprietary hay GPL/LGPL/AGPL (`libobasis26.8-ooofonts` vẫn bị loại). Test glyph 2B
  PASS dưới chính sách này (mục 7.2).
- Còn lại (bị chặn, mục 7.1–7.2): dùng baseline curated `minimal-root-curated` (mục 7.2) với
  env/config application-font-only A6 sửa; chỉ còn SBOM/component manifest TDF + ký duyệt pháp
  lý của người trước khi chốt danh sách gói + file font và hoàn thiện
  `THIRD-PARTY-LICENSES.txt`/`NOTICE`/source offers từ deliverable nháp (đã bỏ MariaDB
  Connector/C, OpenSymbol, help JS/CSS, BeanShell và 3 file numbertext `.sor`; gồm 5 font
  bundle + license OFL). Legal review là gate đóng P0; tập 6 gói này là baseline Linux tạm
  thời. P5 lặp lại audit thành phần/license cho gói macOS/Windows sau khảo sát 3 OS, và audit
  lại bundle Linux sau repackage (MariaDB connector đã bỏ, thư viện host đã bundle/khai báo,
  font A6/2B đã chọn); audit lại mỗi khi đổi tập gói.

### 7.1. SBOM/legal review — bị chặn (2026-12-20)

Tải lại tarball chính thức (SHA-256 khớp) và giải nén 6 gói. Artifact audit kỹ thuật cục bộ
(không track, ngoài repo) nằm trong cache workspace `../.cache/pho-docs/libreoffice-26.8.3/audit/`
tính từ gốc repo này (`inventory.json`, `elf.json`, `needed-resolution.txt`,
`license-scan-all.json`, `debs-6.sha256`, `key-files.sha256`, `external/`). Inventory: 8.689 file
/ 385.437.129 byte; 154 ELF (144 shared object, 10 executable). Soname `NEEDED` duy nhất: 117 —
62 trong cây, 55 host (không có trong cây). Quét license cả 8.535 file không phải ELF (gồm 22
JAR) cùng kiểm tra chuỗi trong ELF không thấy thành phần chỉ GPL hoặc chỉ AGPL trong tập này;
11 file ScriptForge/Access2Base là MPL-2.0 hoặc LGPL-3.0+ (chọn MPL-2.0).

**Kết quả cổng: vẫn bị chặn — chỉ còn hai đầu vào từ người/đối tác; chưa sạch:** (1) SBOM/
component manifest TDF, (2) ký duyệt pháp lý của người. Các blocker notice cục bộ đã xử lý
bằng strip và deliverable nháp (bước tiếp theo mục 7.2), nhưng hai thứ này không thể tự xác nhận.

- **Không có SBOM/component manifest tin cậy (TDF/đối tác).** Tarball chỉ có 42 `.deb` +
  readme. `LICENSE`/`LICENSE.html` là bản đầy đủ (gồm font, dictionary, extension đã loại);
  `NOTICE` có Apache Lucene (không có trong tập) và BeanShell — engine/extension không có,
  nhưng 17 script mẫu `.bsh` từng có trong baseline 6 gói và đã bị bỏ ở bước curated tiếp
  theo; `LICENSE` không có mục OpenSymbol. Thành phần nhúng tĩnh không thể liệt kê đầy đủ từ binary đã strip (ví dụ xác
  nhận: trong `libmergedlo.so` có libjpeg-turbo 3.1.0, libpng, libtiff, expat, libeot, Zstd,
  Hyphen, MyThes, Numbertext; OpenSSL 3.5.9 trong `libcurl.so.4`/`libldapbe2lo.so`
  (`libmysqlclo.so` đã bỏ ở mục 7.2); libcmis trong `libucpcmis1lo.so`). Cần source
  tag/build manifest của TDF hoặc SBOM thành phần. Bản nháp yêu cầu đã soạn (chưa gửi):
  [SBOM-REQUEST.vi.md](SBOM-REQUEST.vi.md).
- **Chưa có ký duyệt pháp lý của người.** Deliverable nháp
  `THIRD-PARTY-LICENSES.draft.txt`, `NOTICE.draft.txt`, `SOURCE-OFFERS.draft.md` và license
  font nằm trong `../.cache/pho-docs/libreoffice-26.8.3/audit-stripped/deliverables/` (đường dẫn/SHA-256 ở bước tiếp theo mục 7.2).
  `THIRD-PARTY-LICENSES.draft.txt`/`NOTICE.draft.txt` là thân licence/notice nguyên văn được
  lọc từ file gốc thực tế (không bịa); `SOURCE-OFFERS.draft.md` là checklist nháp tự soạn còn
  chờ đầu vào/URL từ TDF. Không file nào là ký duyệt pháp lý; legal review phải đối chiếu
  manifest TDF, chốt text/URL source offer và phạm vi notice.

**Đã xử lý cục bộ ở baseline curated (bước tiếp theo mục 7.2):** strip sáu asset help JS/CSS
(`flexsearch.compact.debug.js`, `prism.js`, `prism.css`, `normalize.css`, `paginathing.js`,
`polyfills.js`), toàn bộ 17 script mẫu BeanShell `.bsh` (và 7 `parcel-descriptor.xml`), và
`share/numbertext/{hr,sh,sr}.sor`; test lại đều PASS. MariaDB Connector/C và OpenSymbol đã bỏ
từ trước bằng 1A/2A; 5 font 2B/OFL notice đã được đưa vào. Help HTML/JS/default CSS còn lại và icon
Colibre CC0 là của LO/CC0 (`COPYING-ICONS`), không phải blocker notice JS/CSS bên thứ ba;
xung đột CC-BY-SA của numbertext `.sor` đã hết. Không asset mục tiêu nào phải giữ.

### 7.2. Quyết định 1A/2A/2B đã duyệt và baseline curated (2026-12-20)

Quyết định đã duyệt 2026-12-20: **1A** bỏ `libmysqlclo.so` (MariaDB Connector/C) khỏi bundle
đã chọn; **2A** bỏ `opens___.ttf` (OpenSymbol); **2B** bundle font symbol OFL 1.1 đã audit;
**A6 sửa 2026-12-20** — PHO Docs dùng **chỉ font bundle đã audit dưới OFL 1.1 hoặc Apache-2.0**;
LibreOffice chạy application-font-only qua `SAL_NON_APPLICATION_FONT_USE=1` +
`FONTCONFIG_FILE=<install>/share/fonts/pho-fonts.conf`, nên font hệ thống không được dùng cũng
không bị reject; opt-in font hệ thống sau này là quyết định riêng. Yêu cầu license bundle không
đổi (không font Microsoft proprietary hay GPL/LGPL/AGPL).

Cây đã chọn: `../.cache/pho-docs/libreoffice-26.8.3/minimal-root-curated/` (baseline P0; tạo
từ `minimal-root-stripped/`, giữ làm bản trước khi strip notice; giữ luôn `minimal-root/` gốc).
Thay đổi 1A/2A/2B dưới đây làm trên stripped rồi mang sang curated; phần strip asset notice ở
bước tiếp theo cuối mục 7.2. Thay đổi:
- bỏ `program/libmysqlclo.so` (6.251.312 byte) và
  `program/resource/common/fonts/opens___.ttf` (207.992 byte);
- bỏ component `libmysqlclo.so`/`MysqlCDriver` khỏi `program/services/services.rdb` và node
  driver MySQL SDBC `sdbc:mysql:mysqlc:*` khỏi `share/registry/main.xcd` (XML hợp lệ; giữ nguyên
  entry JDBC/ODBC);
- thêm 5 font OFL 1.1 vào `share/fonts/truetype/pho/` cùng license trong `licenses/`, và
  `share/fonts/pho-fonts.conf` (`<dir prefix="relative">truetype</dir>`, include
  `/etc/fonts/fonts.conf`, map `OpenSymbol` -> `Noto Sans Symbols 2`, ưu tiên STIXGeneral/Noto;
  không có `rejectfont`; SHA-256
  `36006c3e4fb77725316c50ec37199fa2ee580351ebd26aba26608a617f96ccab`);
- launcher/supervisor P1/P2 phải truyền `SAL_NON_APPLICATION_FONT_USE=1` +
  `FONTCONFIG_FILE=<install>/share/fonts/pho-fonts.conf` (BUILD-PLAN P1/P2);
- phạm vi audit/SBOM/notice loại MariaDB Connector/C, OpenSymbol, sáu asset help JS/CSS,
  script BeanShell và ba file numbertext `.sor` (bước tiếp theo dưới đây), gồm 5 font OFL +
  file license; text notice/license nháp đã soạn ở bước tiếp theo mục 7.2, bản pháp lý cuối
  chờ ký duyệt.

| Font | Phát hành / pin | SHA-256 |
|---|---|---|
| NotoSansSymbols2-Regular.ttf | notofonts/symbols v2.008 (zip `346c930b…688f`) | `3ce38effdb615dd929c8b0f52768dfa2cd21f206e3824bc7df61e4074b41ae52` |
| NotoSansSymbols-Regular.ttf | notofonts/symbols v2.003 (zip `0c113cdc…07f3`) | `0088617baec0e8ac47e022cc1f38695f772301c9ef6d1f24a785abbef1e05d79` |
| NotoSansMath-Regular.ttf | notofonts/math v3.000 (zip `ac351837…8356`) | `7283c396e9b22699bb542d9631030dc804a7e5b954f193d8f8f5b5f1162fbc61` |
| NotoSans-Regular.ttf | notofonts/latin-greek-cyrillic v2.015 (zip `0c34df07…58f5`) | `f5f552c8c5edb61fe6efb824baf4d4de47b1a8689ab4925ff43f7bd6a4ebece5` |
| STIXGeneral-Regular.otf | stipub/stixfonts archive/STIXv1.1.0, commit `ad8621d…9273` | `5add3f3f2bd7fd897d2fa5ccbe468607c52111dc44cdfaaf2d851a574f5357a7` |

Hash đầy đủ của zip phát hành/giấy phép, nguồn, reserved name (`STIX Fonts`, `TM Math`; Noto
không khai báo) ở cache `fonts/SHA256SUMS.zip`, `fonts/SHA256SUMS.fonts`,
`audit-stripped/FONTS-2B.md`.

Audit trước khi strip notice (`audit-stripped/`, `minimal-root-stripped`): 8.698 file /
383.087.558 byte (file hiện tại; snapshot `inventory.json` cũ ghi 383.087.714 byte trước khi
có `pho-fonts.conf` cuối 1.146 byte); 153 ELF (143 shared object, 10 executable); 117 soname `NEEDED` duy nhất (62 trong cây, 55 host). Không còn file
`libmysqlclo.so`, entry `NEEDED`, service hay registry reference; log `readelf`/`ldd`/grep ở
`audit-stripped/stripped-checks.log`. Binary LO chung vẫn còn chuỗi ID driver
`sdbc:mysql:mysqlc` (`libdbalo.so`, `libdbaxmllo.so`, `libmergedlo.so`, `libmysql_jdbclo.so`)
và ba file `share/config/soffice.cfg/dbaccess/ui/*mysql*.ui`/`specialjdbcconnectionpage.ui`
có nhãn MariaDB; `LICENSE`/`LICENSE.html` vẫn nhắc MariaDB (không còn driver/component đăng ký
nạp được).

**Kiểm chứng 1A — đạt trên cây stripped:**
- `lok_spike` exit 0: ODT/DOCX/RTF/TXT load, paint, lưu ODT, xuất PDF, clipboard và đa tài liệu;
  ODT/PDF đã lưu chứa văn bản mẫu.
- `probe2`/`probe3` exit 0 trên session mới: selection sau SelectAll (123 byte), paste token,
  `postWindowExtTextInputEvent` "xin chào" và span `.uno:Bold` trong ODT đã lưu, callback
  `STATE_CHANGED` và a11y focused paragraph. (Input async của `probe2` phụ thuộc timing: một lần
  chạy không pump bỏ sót lưu IME/Bold; lần chạy mới có cả hai.)
- Chạy lại `lok_spike`/`probe2`/`probe3` với env/config A6 cuối
  (`SAL_NON_APPLICATION_FONT_USE=1` + `FONTCONFIG_FILE=<install>/share/fonts/pho-fonts.conf`): đều exit 0, output đã lưu đã kiểm
  (`audit-stripped/apponly2-*.log`, `out-apponly2-*`).

**Kiểm chứng 2A — fail (lịch sử, 2026-12-20):** fallback font hệ thống trên `glyphs.odt` mất
① ② ③, đảo Symbols C và dùng emoji màu/Webdings/Baekmuk; `glyphs-focused.odt` pass 45/45. Từ đó
duyệt font/config 2B và A6 sửa application-font-only.

**Kiểm chứng 2B — PASS dưới A6 sửa (2026-12-20):**
- Config cuối `FONTCONFIG_FILE=<install>/share/fonts/pho-fonts.conf` + `SAL_NON_APPLICATION_FONT_USE=1`: LibreOffice dùng chỉ font
  application/bundle; font hệ thống không được dùng hay reject (`FONTCONFIG_FILE` vẫn include
  `/etc/fonts/fonts.conf`; config không có `rejectfont`). PDF chỉ nhúng STIXGeneral/Noto.
- `glyphs.odt`: `check_glyphs.py` PASS đủ 82 ký tự non-ASCII, 7 chuỗi đoạn đúng thứ tự, 2 dấu
  bullet; tile/PDF visual sạch (`out-final2-glyphs/`, `final2-glyphs.log`).
- `glyphs-focused.odt`: PASS đủ 45 non-ASCII, 6 chuỗi đoạn đúng thứ tự; visual sạch
  (`out-final2-glyphs-focused/`, `final2-glyphs-focused.log`).
- Bằng chứng: `audit-stripped/glyph-check-apponly.log`; giữ artifact lỗi font hệ thống trước đó
  (`out-final-font-test/`, `out-2b-glyphs-focused/`, `out-stix-test/`) để đối chiếu. Không
  bundle thêm Liberation; body dùng STIX/Noto bundle (bổ sung body font sau này phải là font đã
  audit OFL 1.1/Apache-2.0).

**Strip asset notice và deliverable nháp (bước tiếp theo 2026-12-20):**
- Bản curated `../.cache/pho-docs/libreoffice-26.8.3/minimal-root-curated/` (giữ
  `minimal-root-stripped/` trước đó): 8.665 file / 382.880.628 byte; bỏ 33 file / 206.930
  byte: sáu asset help JS/CSS, `share/Scripts/beanshell/` (17 `.bsh` + 7
  `parcel-descriptor.xml`), và `share/numbertext/{hr,sh,sr}.sor`. Manifest hash:
  `audit-stripped/strip-removed.sha256`. Số ELF (153; 117 NEEDED) không đổi. Help còn lại
  (HTML/JS của LO/default CSS, icon CC0) được giữ: không có nghĩa vụ notice JS/CSS bên thứ ba,
  Writer/LOK không cần (search/pagination style help cục bộ có thể giảm chức năng). Không
  asset bị strip nào bắt buộc cho test.
- Test lại cây curated với env/config A6 cuối
  (`SAL_NON_APPLICATION_FONT_USE=1` + `FONTCONFIG_FILE=<install>/share/fonts/pho-fonts.conf`):
  `lok_spike` rc 0 (ODT/DOCX/RTF/TXT load/paint/save/PDF/clipboard/multi; text PDF đã lưu được
  kiểm), `probe2` rc 0 (paste.odt có `PASTED-TOKEN`, ime.odt có `xin chào`, bold.odt có span
  đậm), `probe3` rc 0 (a11y/selection), `probe_glyphs` rc 0 + checker PASS: `glyphs.odt`
  82/82, 7 chuỗi đúng thứ tự, 2 bullet; `glyphs-focused.odt` 45/45, 6 chuỗi đúng thứ tự;
  PNG/PDF visual sạch (đã mở cả hai PDF dạng ảnh kiểm tra). Bằng chứng:
  `audit-stripped/curated-*.log`, `out-curated-*`, `curated-glyphs*.log`,
  `out-curated-glyphs*/pdf-1.png`, `audit-stripped/strip-test.log`.
- Deliverable nháp trong `../.cache/pho-docs/libreoffice-26.8.3/audit-stripped/deliverables/`
  (thân licence/notice sao nguyên văn từ `LICENSE`/`NOTICE`/file bundle gốc;
  `SOURCE-OFFERS.draft.md` là checklist nháp tự soạn còn chờ URL/đầu vào TDF; chưa phải ký
  duyệt pháp lý):
  `THIRD-PARTY-LICENSES.draft.txt` SHA-256
  `7c6608390821c872aa15d2378f97e78d7007d19dd2d4992b6266e49742cc4866`,
  `NOTICE.draft.txt` `956410775095cb8338d50ba195f654f3db6825742d45c5fe664a91b0c71dc807`,
  `SOURCE-OFFERS.draft.md` `b2e96a58e6ee24dae4da06f6f059d0219c86737f04ed67d3ff24a4afc251cbf2`;
  `font-licenses/` sao chép đúng bốn file text OFL Noto và file PDF license STIX;
  `SHA256SUMS` phủ toàn bộ. Bộ lọc bỏ
  Lucene/BeanShell/OpenSymbol/MariaDB và font/dictionary/extension bản đầy đủ không có mặt;
  CC-BY-SA 3.0 không còn sau khi strip `.sor`.
- Blocker còn lại chỉ là SBOM/component manifest TDF + ký duyệt pháp lý của người (§7.1);
  text/URL source offer cuối và phạm vi notice phải được xác nhận với manifest đó. Bản nháp
  yêu cầu TDF (chưa gửi): [SBOM-REQUEST.vi.md](SBOM-REQUEST.vi.md). **Ghi chú P1 (2026-12-20):**
  công việc chuyển sang scaffold Rust P1 khi P0 vẫn tạm gác với các blocker này còn mở; không phải
  tuyên bố P0 Go.

## 8. Kill/restart và supervisor spike (2026-12-18)

Harness: `spike/p0-lok/lok_worker.cpp` (worker sống lâu: `lok_init_2` → load
`session-*/source.odt` → paint → đọc lệnh từ stdin) và `spike/p0-lok/supervisor_spike.py`
(spawn trong session/process group riêng với env allowlist, session/profile mới mỗi instance,
kill và restart). Chạy với tập 6 gói tối thiểu (§7), `sample/p0/hello.odt` được copy vào mỗi
thư mục session.

| Trường hợp | Kết quả |
|---|---|
| I1 spawn → load+paint ready | 1657 ms (`init_ready_ms` 1633), nonzero 241906; lệnh paint 0 ms (cache) |
| I1 SIGKILL process group | rc -9, `group_left=[]`, SHA-256 của ODT nguồn không đổi |
| I2 worker treo (SIGSTOP group, trạng thái T) | group còn sống khi bị dừng; SIGKILL → rc -9, `group_left=[]` |
| I3 restart → ready | 1096 ms (`init_ready_ms` 1094); paint OK (nonzero 241906) |
| I3 thoát êm bằng `quit` | `BYE`, rc 0, `group_left=[]` |

Supervisor assert tiền tố READY/PAINTED, pixel khác 0, mã thoát khi kill, process group rỗng,
trạng thái `T` cho I2 và hash nguồn không đổi; sai là exit non-zero (lần chạy mới nhất:
`ALL CHECKS PASSED`).

- Mỗi instance dùng thư mục tạm mới (`inst-<n>-*/session`, `inst-<n>-*/profile`) với path URL;
  profile cũ của instance bị kill không bị dùng lại.
- Sau SIGKILL/SIGSTOP-kill không còn tiến trình nào trong process group của worker (không sót
  tiến trình con LOK trong thiết lập này), bản sao nguồn trong thư mục session giữ nguyên byte.
- Restart dùng tiến trình worker mới; đo spawn→ready ~1.2 s (sau lần init nguội đầu ~1.8 s).
  Luồng recovery-draft trên UI thuộc P2, chưa chạy ở đây.

## 9. Mapping postKeyEvent (2026-12-18)

Harness: `spike/p0-lok/probe_keys.cpp`, chạy với tập 6 gói (§7), copy `sample/p0/hello.odt`
thành `<session_dir>/source.odt`, profile mới.

| Trường hợp (doc mới mỗi lần, pump bằng paintTile/poll) | Vùng chọn quan sát sau SelectAll |
|---|---|
| `postKeyEvent(KEYINPUT, 'X'=88, 0)` ×3 | `XXXPHO Docs P0 sample` |
| `postKeyEvent(KEYINPUT, 0, KEY_X=535)` ×3 | không đổi `PHO Docs P0 sample` |
| `postKeyEvent(KEYINPUT, 'X'=88, 'X'=88)` ×3 | `XXXPHO Docs P0 sample` (`nKeyCode` không chặn chèn chữ) |
| `postKeyEvent(KEYINPUT, codepoint, 0)` cho `xin chào ` | `Xin chào PHO Docs P0 sample` (AutoCorrect viết hoa ký tự đầu) |
| `postWindowKeyEvent(doc, 0, KEYINPUT, 'X'=88, 0)` ×3 | không đổi `PHO Docs P0 sample` |

- Mapping: chữ lấy từ codepoint Unicode khác 0 trong `nCharCode` (BMP; tiếng Việt dựng sẵn
  `à`=U+00E0 chạy được). `nKeyCode`=0 là khuyến nghị nhưng không chặn chèn chữ; sự kiện chỉ key
  (`nCharCode`=0 với VCL `KEY_X`=535 thật) không chèn gì. Gửi cả `LOK_KEYEVENT_KEYINPUT` +
  `KEYUP`.
- Sự kiện bất đồng bộ (`SfxLokHelper::postKeyEventAsync` → `Application::PostUserEvent`); phải
  pump hàng đợi trước khi đọc lại; `probe_keys.cpp` pump bằng `paintTile` và poll có timeout
  thay vì sleep cố định. SelectAll/đọc ngay lập tức không thấy gì.
- `postWindowKeyEvent(id=0)` không chèn trong spike headless này; dùng `postKeyEvent` cho tài
  liệu Writer, hoặc window/view id thật nếu cần đường window.
- Ghép Telex/VNI là việc client/OS IME: UI ghép ký tự rồi gửi codepoint Unicode qua
  `postKeyEvent` hoặc `postWindowExtTextInputEvent` (đã kiểm, §4); không thấy chế độ IME tiếng
  Việt phía LOK.
- Mỗi case destroy tài liệu; `probe_keys.cpp` destroy office rồi `_exit`. Lượt sạch (destroy doc
  → destroy office → `_exit`) không để lại `.~lock.*` trong thư mục session; còn return bình
  thường ở chế độ non-unipoll sau `postKeyEvent` từng abort trong global destructors của LOK
  (exit 139), nên bridge thật nên chạy event loop/unipoll và kiểm lại thoát sạch ở P2.

## 10. Probe sandbox mạng (2026-12-18)

Harness: `spike/p0-lok/probe_sandbox.cpp`, chạy với tập 6 gói (§7), copy `sample/p0/hello.odt`
thành `<session_dir>/source.odt`.

- Cài seccomp BPF không cần đặc quyền (`PR_SET_NO_NEW_PRIVS` + `PR_SET_SECCOMP`): trước tiên
  yêu cầu `seccomp_data.arch == AUDIT_ARCH_X86_64` (ABI khác như i386 `int 0x80` nhận `EPERM`)
  và chặn bit syscall x32, rồi trả `EPERM` cho socket, socketpair, connect, bind, listen,
  accept, accept4, sendto, recvfrom, sendmsg, recvmsg, sendmmsg, recvmmsg và
  io_uring_setup/enter/register.
- Probe gọi cả 16 syscall bị cấm qua `syscall(nr, -1, 0, …)`; tất cả trả `-1` với `errno`
  `EPERM` (`denied_syscalls=16 eperm=16`), và `socket(AF_INET, SOCK_STREAM, 0)` trả `-1`
  (`Operation not permitted`).
- Khi filter bật, `lok_init_2` load `source.odt`, `paintTile` 512×512 ra 241906 pixel khác 0,
  và `saveAs` ghi PDF có 4 byte đầu `%PDF`; `SANDBOX_PROBE=PASS`, exit 0.
- Giới hạn: `unshare -n` fail với `Operation not permitted` trong môi trường này nên chưa thử
  network namespace; Landlock/filesystem và sandbox macOS/Windows (seatbelt, Job
  Object/AppContainer) vẫn là tích hợp P5; P5 phải bật filter khi spawn `pho-docs-core` thật và
  thêm test âm tính thử gọi mạng.
