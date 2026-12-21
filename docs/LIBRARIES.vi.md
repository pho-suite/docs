# Thư viện nền của PHO Docs

**English:** [LIBRARIES.en.md](LIBRARIES.en.md)

**Cập nhật:** 2026-12-20. **Trạng thái:** scaffold P1 và P2 slice 1–3c đã ghim trong `Cargo.toml`/`Cargo.lock`;
UI nguyên mẫu gọi crate engine nội bộ (3b/3c không thêm dependency bên ngoài nào; clipboard handle của craft-ui đã được ghim sẵn). Thư viện dùng gì
từ `storytold/craft-libs`, egui fork, LibreOffice và các thư viện Rust khác; dùng về sau trong
điều kiện nào.

## 1. Ghim trong `Cargo.toml` (scaffold P1)

| Thành phần (alias) | Rev / phiên bản | Dùng cho |
|---|---|---|
| `egui`/`eframe` (storytold fork) | `b9770908e0f304896f9658d239a7b29cf8af1564` (0.37.0) | Nền UI; **không** thêm egui/eframe từ crates.io |
| `winit` (storytold fork) | `a517b3846ee8457d84ee4975110bfda6797c44dc` (0.30.13; patch trong `[patch.crates-io]`) | Cửa sổ native |
| `pho-ui` (package `craft-ui`) | craft-libs `39c7c75c52aca67716e5b4bb46dd1196ae1943cc` | Cài runtime, `Button`, control có AccessKit |
| `pho-theme` (package `craft-theme`) | craft-libs `39c7c75...` | Token màu (theme.rs phân giải mặc định suite theme) |
| `pho-i18n`, `pho-i18n-build` (package `craft-i18n`, `craft-i18n-build`) | craft-libs `39c7c75...` | Catalog tiếng Anh/tiếng Việt |
| `pho-host` (package `craft-host`) | craft-libs `39c7c75...` | `ShellInfo` cho runtime craft-ui |
| `pho-window` (package `craft-window`; feature `ui`) | craft-libs `39c7c75...` | A7: chính sách khung `policy::apply`, `WindowList`/`WindowMenu` cho cửa sổ tài liệu slice 3b, và `Store::in_memory()` cho vị trí (runtime hiện không ghi gì); dịch vụ `appkit` macOS còn ở P3; `restore::Store` đã vá chờ rev craft-libs mới (R3) |
| `pho-behavior` (package `craft-behavior`) | transit qua `pho-ui`/`pho-window` | `IconId` và hành vi UI dùng chung; khai báo trực tiếp khi có icon |
| `pho-svg` (package `craft-svg`), `pho-pdf` (package `craft-pdf`) | dự kiến; chưa phải dependency trực tiếp P1 | Icon UI, xem trước PDF/in sau (cùng rev craft-libs khi thêm) |
| `serde`, `serde_json` | `serde` 1 (derive), `serde_json` 1 (trực tiếp ở P2 `crates/protocol`) | Framing/message JSON IPC |
| LibreOffice/LOK | một phiên bản ghim (A3), MPL-2.0 | Lõi xử lý; đóng gói runtime mặc định (A2) |

`pho-window` kéo theo các crate craft-libs `craft-atomic`, `craft-behavior`, `craft-host`,
`craft-settings` (Windows: `craft-win32`; macOS với `appkit`: `craft-appkit`), cùng các crate
bên thứ ba trực tiếp `serde`, `serde_json`, Linux/BSD `wayland-client`/`x11rb`, Windows
`winsafe`/`raw-window-handle`, macOS `muda`/`objc2*`; các crate transit sâu hơn (vd `toml`,
`toml_edit` qua `craft-settings`) vào `Cargo.lock` và audit license lúc scaffold. Các crate
craft-libs trong bảng này là MIT OR Apache-2.0 (mặc định workspace); không phải mọi crate trong
suite đều vậy (vd `craft-http-url` chỉ Apache-2.0) — kiểm từng crate trong SBOM.

`Cargo.lock` (cập nhật 2026-12-20 cho P2 slice 1–3c) ghi 574 entry package (569 bên ngoài +
năm package workspace); slice 3b chỉ thêm cạnh nội bộ từ `pho-docs-ui-egui` tới
`pho-docs-engine`/`pho-docs-protocol` và slice 3c không thêm dependency (clipboard handle của
craft-ui đã được ghim sẵn); không thêm crate ngoài hay pin mới; `cargo deny check` (advisory, ban, license, source)
đạt với `deny.toml` của scaffold và không thêm ngoại lệ license. `[patch.crates-io]` của workspace
phản chiếu rev egui/winit fork; crate craft-libs dùng ở P1 ghim đúng rev trên. Crate upstream
`craft-*` được alias `pho-*` trong `Cargo.toml`; tên package gốc giữ trong `Cargo.lock`, `NOTICE`
và [`../ATTRIBUTION.md`](../ATTRIBUTION.md). `hayro`/`vello`/`pho-svg` chưa phải dependency trực
tiếp P1; thêm patch cùng rev craft-libs khi bắt đầu PDF/SVG. Nguồn: craft-libs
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
không reject font hệ thống; opt-in font hệ thống sau này là quyết định riêng). **P5a bundle**
nguyên bản trong `packaging/fonts/` (cài tại `<install>/share/fonts/`): Noto Sans Symbols 2
v2.008, Noto Sans Symbols v2.003, Noto Sans Math v3.000, Noto Sans v2.015 (bản chính thức
notofonts) và STIXGeneral v1.1.0 (archive STIX) — OFL 1.1, license text, copyright notice,
tuân thủ reserved name, ghim release + checksum (`SHA256SUMS`, `SOURCE.txt`, kiểm bởi
`scripts/check-fonts.py`). Font tương thích
Office thêm sau (Selawik OFL 1.1, Carlito OFL 1.1, Liberation 2.x OFL 1.1, Caladea ghim
release và license khớp — OFL 1.1 bản hiện tại, Apache-2.0 trong LO 26.8.3.1) phải OFL
1.1/Apache-2.0 đã audit; không bao giờ font Microsoft proprietary hay GPL/LGPL/AGPL
(`libobasis26.8-ooofonts` vẫn bị loại).
