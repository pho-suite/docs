# Thư viện nền của PHO Docs

**English:** [LIBRARIES.en.md](LIBRARIES.en.md)

**Cập nhật:** 2026-12-20. **Trạng thái:** dự kiến, chưa ghim. Thư viện dùng gì từ
`storytold/craft-libs`, egui fork, LibreOffice và các thư viện Rust khác; dùng về sau trong điều
kiện nào.

## 1. Dự kiến dùng (ghim trong `Cargo.toml` khi scaffold)

| Thành phần (alias) | Rev / phiên bản | Dùng cho |
|---|---|---|
| `egui`/`eframe` (storytold fork) | cùng rev với PHO Typeset khi scaffold | Nền UI; **không** thêm egui/eframe từ crates.io |
| `winit` (storytold fork) | cùng rev với PHO Typeset | Cửa sổ native |
| `pho-ui` (package `craft-ui`) | craft-libs cùng rev | Runtime, button, badge, `IconButton`, `DialogHost`, `paint_icon`, bộ icon gốc |
| `pho-theme` (package `craft-theme`) | craft-libs cùng rev | Token màu (theme.rs đọc mặc định suite theme) |
| `pho-i18n`, `pho-i18n-build` (package `craft-i18n`, `craft-i18n-build`) | craft-libs cùng rev | Catalog tiếng Anh/tiếng Việt |
| `pho-behavior` (package `craft-behavior`) | craft-libs cùng rev | `IconId` và hành vi UI dùng chung |
| `pho-host` (package `craft-host`), `pho-svg` (package `craft-svg`) | craft-libs cùng rev | Host, icon SVG; `pho-svg` dùng `default-features = false`, feature `draw` |
| `pho-window` (package `craft-window`; feature `ui`; `appkit` trên macOS) | craft-libs cùng rev | A7: chính sách titlebar/khung (`ui`), bookkeeping `WindowList`/`WindowMenu`, khôi phục vị trí, dịch vụ AppKit macOS với `appkit` (con trỏ/chuột/modifier hệ thống, bỏ marked text, đo traffic light, cờ movable, menu native; no-op nơi khác); không tạo cửa sổ (viewport eframe/winit tạo); `restore::Store` của nó không dùng cho `window.json` tới khi upstream được vá (R3) |
| `pho-pdf` (package `craft-pdf`) | craft-libs cùng rev | Xem trước PDF/print preview (hayro); `default-features = false`, features `read`, `interpret`, `raster` |
| `serde`, `serde_json` | phiên bản ghim khi scaffold | Giao thức IPC |
| LibreOffice/LOK | một phiên bản ghim (A3), MPL-2.0 | Lõi xử lý; đóng gói runtime mặc định (A2) |

`pho-window` kéo theo các crate craft-libs `craft-atomic`, `craft-behavior`, `craft-host`,
`craft-settings` (Windows: `craft-win32`; macOS với `appkit`: `craft-appkit`), cùng các crate
bên thứ ba trực tiếp `serde`, `serde_json`, Linux/BSD `wayland-client`/`x11rb`, Windows
`winsafe`/`raw-window-handle`, macOS `muda`/`objc2*`; các crate transit sâu hơn (vd `toml`,
`toml_edit` qua `craft-settings`) vào `Cargo.lock` và audit license lúc scaffold. Các crate
craft-libs trong bảng này là MIT OR Apache-2.0 (mặc định workspace); không phải mọi crate trong
suite đều vậy (vd `craft-http-url` chỉ Apache-2.0) — kiểm từng crate trong SBOM.

Trong `Cargo.toml`, crate upstream `craft-*` được alias `pho-*` như PHO Typeset; tên package gốc
giữ trong `Cargo.lock`, `NOTICE` và `ATTRIBUTION.md` (dự kiến tạo ở scaffold). `[patch.crates-io]` ghim `hayro`,
`hayro-interpret`, `hayro-syntax`, `hayro-jbig2`, `hayro-cmap`, `hayro-postscript`,
`vello_common`, `vello_cpu` vào cùng rev craft-libs (như PHO Typeset). Nguồn: craft-libs
<https://github.com/storytold/craft-libs>, egui fork storytold <https://github.com/storytold/egui>
(fork của <https://github.com/emilk/egui>), winit fork storytold
<https://github.com/storytold/winit>; mã PHO Docs là `MIT OR Apache-2.0`.

## 2. Ứng viên (chưa dùng)

`craft-atomic` và `craft-settings` đến transit cùng `pho-window` (A7); chỉ khai báo trực tiếp ở
cùng rev craft-libs khi lưu trữ của chính PHO Docs (`recent.json`/`settings.json`/recovery) dùng lại.
Lưu trữ `window.json` chờ `pho_window::restore::Store` đã vá (đọc no-follow có giới hạn trên cùng
handle và ghi temp+rename no-follow, kiểm kích thước/mode/chủ sở hữu/DACL) ở rev craft-libs mới — một lần bump pin R3 riêng; tới khi
đó dùng `Store::in_memory()` (flush của runtime không ghi gì) và không lưu vị trí; không gọi
`Store::at` hay dùng `craft-atomic` cho file này.

| Thư viện | Thay / làm gì | Điều kiện |
|---|---|---|
| `craft-keymap`, `craft-menu` | Phím tắt và menu tự viết | Cần command catalog |
| `craft-proof` | Kiểm chính tả (nếu LOK không đủ) | Có từ điển, tích hợp i18n |
| `craft-ai-core` | AI adapter | Ngoài v1; có scope mới |
| `craft-control`, `craft-mcp*` | Tự động hóa/MCP | Mọi hành động UI đã là engine command |

## 3. Không dùng

- Crate cloud (`craft-cloud*`, `craft-suite-account`, `craft-esign`): PHO Docs local-first, đơn
  người dùng; dùng cloud cần quyết định scope mới.
- Mã GPL/LGPL/AGPL trong mã Rust/C++ của dự án; với runtime LibreOffice đóng gói: loại thành phần
  GPL, LGPL link động + notice + nguồn, MPL-2.0 kèm thông báo nguồn; mọi thư viện phải qua audit
  license ở P0.
- `egui`/`eframe` từ crates.io.

## 4. Điều kiện đổi pin

- Mọi thay đổi dependency/rev/SHA-256 manifest/LOK manifest là **R3** (chỉ human, PR riêng).
- Nâng rev craft-libs hoặc phiên bản LibreOffice phải chạy lại toàn bộ gate + test tài liệu mẫu +
  smoke.

## 5. Font (A6, sửa 2026-12-20)

PHO Docs dùng **chỉ font bundle đã audit dưới OFL 1.1 hoặc Apache-2.0**; LibreOffice chạy
application-font-only với `SAL_NON_APPLICATION_FONT_USE=1` + `FONTCONFIG_FILE=<install>/share/fonts/pho-fonts.conf` (không dùng cũng
không reject font hệ thống; opt-in font hệ thống sau này là quyết định riêng). Đã cache cho
baseline spike P0 (cache ngoài repo, chưa ship trong repo); P5 phải bundle: Noto
Sans Symbols 2 v2.008, Noto Sans Symbols v2.003, Noto Sans Math v3.000, Noto Sans v2.015 (bản
chính thức notofonts) và STIXGeneral v1.1.0 (archive STIX) — OFL 1.1, nguyên bản, kèm license
text, copyright notice, tuân thủ reserved name, ghim release + checksum. Font tương thích
Office thêm sau (Selawik OFL 1.1, Carlito OFL 1.1, Liberation 2.x OFL 1.1, Caladea ghim
release và license khớp — OFL 1.1 bản hiện tại, Apache-2.0 trong LO 26.8.3.1) phải OFL
1.1/Apache-2.0 đã audit; không bao giờ font Microsoft proprietary hay GPL/LGPL/AGPL
(`libobasis26.8-ooofonts` vẫn bị loại).
