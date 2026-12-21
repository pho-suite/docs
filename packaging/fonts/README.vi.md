# Font đã audit đi kèm (A6)

**English:** [README.en.md](README.en.md)

**Cập nhật:** 2026-12-21.

Thư mục này là bundle font chuẩn của P5 và phản chiếu layout cài đặt:
`<install>/share/fonts/pho-fonts.conf` cùng `<install>/share/fonts/truetype/pho/*`.

Chỉ gồm đúng 5 font đã audit theo A6 (SIL Open Font License 1.1), nguyên bản từ release upstream
đã ghim (ngày release, checksum, đường dẫn archive và URL nguồn ở `SOURCE.txt` và `SHA256SUMS`):

- Noto Sans Symbols 2 v2.008 — `truetype/pho/NotoSansSymbols2-Regular.ttf`
- Noto Sans Symbols v2.003 — `truetype/pho/NotoSansSymbols-Regular.ttf`
- Noto Sans Math v3.000 — `truetype/pho/NotoSansMath-Regular.ttf`
- Noto Sans v2.015 — `truetype/pho/NotoSans-Regular.ttf`
- STIXGeneral v1.1.0 — `truetype/pho/STIXGeneral-Regular.otf` (Reserved Font Name STIX Fonts)

License/copyright: `licenses/*-OFL.txt` và `licenses/STIX-Font-License-2010.pdf`.
Không có font Microsoft proprietary hay font GPL/LGPL/AGPL.

`pho-fonts.conf` là cấu hình Fontconfig application-font-only cho core: supervisor đặt
`SAL_NON_APPLICATION_FONT_USE=1` và `FONTCONFIG_FILE=<install>/share/fonts/pho-fonts.conf`,
alias OpenSymbol/serif/sans-serif về font bundled, và fail-closed nếu thiếu config thay vì fallback
sang font hệ thống.

Kiểm tra bằng `python3 -I scripts/check-fonts.py` (chạy trong `scripts/ui-check.sh`).
