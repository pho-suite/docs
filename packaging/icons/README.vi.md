# Icon đóng gói PHO Docs

**Cập nhật:** 2026-12-23.

[English](README.en.md) | [Tiếng Việt](README.vi.md)

Đóng gói cho Linux/Windows/macOS chưa triển khai ở đây (P5c). Khi triển khai, dùng trực tiếp
artwork thương hiệu PHO Docs gốc trong `assets/brand/`:

- icon gói/desktop: `assets/brand/pho-docs.svg` (SVG tĩnh 512×512) hoặc bản raster
  `assets/brand/pho-docs-256.png` khi cần PNG;
- bề mặt README/splash động: `assets/brand/pho-docs-animated.svg`.

Không sao chép thêm file vector thứ hai vào thư mục này; icon cửa sổ/taskbar của app được tạo từ
cùng SVG/PNG tĩnh trong `crates/ui-egui/src/lib.rs` và `icons.rs`. Xem `ATTRIBUTION.md` và
`NOTICE.md` cho nguồn gốc (bộ logo PHO Suite gốc, 2026-12-21).
