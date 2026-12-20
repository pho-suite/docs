# Yêu cầu thông tin SBOM và license — LibreOffice 26.8.3 (gói 26.8.3.1-1) bộ 6 gói Linux

**English:** [SBOM-REQUEST.en.md](SBOM-REQUEST.en.md)

**Cập nhật:** 2026-12-20. **Trạng thái:** bản nháp yêu cầu gửi TDF; **chưa gửi** bởi repo hay
automation. Đây là yêu cầu thông tin thành phần/license, không phải tư vấn hay ý kiến pháp lý.

## 1. Bối cảnh

Chúng tôi đang chuẩn bị **PHO Docs**, một **prototype độc lập, phi thương mại** (không phải
sản phẩm TDF và chưa phân phối công khai). Để chứng minh khái niệm, chúng tôi đang cân nhắc
bundle một runtime Writer/LibreOfficeKit nhỏ trích từ tarball `.deb` chính thức của LibreOffice
**26.8.3** Linux x86-64 (phiên bản gói Debian **26.8.3.1-1**):

- Tarball nguồn: `LibreOffice_26.8.3_Linux_x86-64_deb.tar.gz`
- SHA-256: `e7cd3538e85818ff9dd9bb65386769fde927011242aace5a144989f4000dcabf`
- BuildId quan sát được: `861effc5289d539f15c4c18d1ba8579ffd78728b`
- Kiến trúc: `amd64`; phiên bản gói: `26.8.3.1-1`
- Cách làm: giải nén tay bằng `dpkg-deb -x` vào thư mục cục bộ (không cài bằng `apt`; tập đã
  giải nén **không dependency-closed** vì một số thư viện host và gói tách riêng từ cùng
  tarball (`libobasis26.8-ooofonts`, `libobasis26.8-images`) được cố ý không bundle).

Sáu gói thực tế đang dùng:

- `libobasis26.8-core_26.8.3.1-1_amd64.deb`
- `libobasis26.8-en-us_26.8.3.1-1_amd64.deb`
- `libobasis26.8-libreofficekit-data_26.8.3.1-1_amd64.deb`
- `libobasis26.8-writer_26.8.3.1-1_amd64.deb`
- `libreoffice26.8_26.8.3.1-1_amd64.deb`
- `libreoffice26.8-ure_26.8.3.1-1_amd64.deb`

## 2. Những gì đã tự kiểm tra và thay đổi cục bộ

Audit kỹ thuật cục bộ **không phải** SBOM tin cậy hay legal review; các thay đổi trong bản thử
nghiệm của chúng tôi:

- Đã bỏ `program/libmysqlclo.so` (MariaDB Connector/C) và đăng ký component/registry MySQL
  SDBC của nó (`services.rdb` và node `sdbc:mysql:mysqlc:*` trong `main.xcd`); loại Connector/C
  khỏi phạm vi draft notice/source.
- Đã bỏ `program/resource/common/fonts/opens___.ttf` (OpenSymbol) và thay bằng 5 font OFL 1.1
  nguyên bản bundle riêng (Noto Sans Symbols 2, Noto Sans Symbols, Noto Sans Math, Noto Sans,
  STIXGeneral) kèm file license; LibreOffice chạy application-font-only với
  `SAL_NON_APPLICATION_FONT_USE=1` và `pho-fonts.conf` cục bộ (font hệ thống không được dùng
  cũng không bị reject ở chế độ này).
- Đã strip asset help JS/CSS bên thứ ba (FlexSearch, PrismJS, normalize.css, Paginathing,
  polyfills), script mẫu BeanShell trong `share/Scripts/beanshell/`, và
  `share/numbertext/{hr,sh,sr}.sor` có header xung đột với mục trong `LICENSE`.
- Gallery/media, asset ảnh JPEG/PNG và phần còn lại của các gói vẫn còn; chúng tôi không giả
  định chúng không có nghĩa vụ notice hay không cần thiết.
- Chúng tôi đã soạn **bản nháp** notice/license/source-offer đã lọc cục bộ từ tập thực tế;
  vẫn cần component manifest tin cậy và legal review. Chúng tôi **không** tự khẳng định gate
  export hay license đã sạch.

## 3. Yêu cầu — vui lòng trả lời từng mục

1. **SBOM / component manifest cho sáu gói này.** TDF có tài liệu CycloneDX hoặc SPDX, hoặc
   bảng tên thành phần/phiên bản, license, source URL, và dạng liên kết động/tĩnh/embed hay
   file dữ liệu/script không? Nếu TDF không công bố SBOM chính thức cho bản phát hành này, vui
   lòng chỉ giúp source tag/build manifest, license inventory hoặc script sinh chính thức để
   chúng tôi tự dựng cho đúng sáu gói này.
2. **Xác nhận thành phần tĩnh/embed.** Chúng tôi không suy ra chắc được mọi thành phần nhúng
   tĩnh từ binary đã strip. Ví dụ chúng tôi quan sát hoặc nghi ngờ (như libjpeg-turbo, libpng,
   libtiff, expat, libeot, Zstd, Hyphen, MyThes, Numbertext, OpenSSL 3.5.9, libcmis, và
   connector đã bỏ) chỉ là ví dụ cần xác nhận — chúng tôi **không** khẳng định TDF thiếu sót
   notice pháp lý. Vui lòng xác nhận danh sách thành phần embed, phiên bản và nguồn chính xác
   cho sáu gói này, kể cả thành phần chúng tôi chưa nêu tên.
3. **Hướng dẫn NOTICE và license/source-offer đã lọc cho tập thực tế.** Chúng tôi có bản nháp
   `NOTICE`, bộ license bên thứ ba và checklist source-offer cho các nhóm còn lại (LGPL, MPL,
   CPL, BSD, ICU, Apache, OpenLDAP…; CC-BY-SA đã bị loại cùng `hr.sor`/`sh.sor`/`sr.sor` nếu
   đúng như vậy). Vui lòng cung cấp NOTICE/license text và wording/địa điểm source-offer chính
   thức đã lọc cho bộ sáu gói, hoặc xác nhận cách ghi attribution/notice/source-offer phù hợp
   khi redistribute bản preview phi thương mại. Đây là yêu cầu thông tin/kỹ thuật về license,
   không phải yêu cầu tư vấn pháp lý.
4. **Kênh liên hệ và định dạng phản hồi.** Địa chỉ, issue tracker hay quy trình chính thức nào
   của TDF nên nhận yêu cầu này, và TDF muốn phản hồi theo định dạng nào (email, đính kèm
   SPDX/CycloneDX, trả lời công khai trên issue/mailing list)? Liên hệ dùng:
   `[TDF official contact channel — verify before sending]`. Chúng tôi sẽ xác minh kênh chính
   thức trước khi gửi; bản nháp này chưa được gửi đi đâu.

## 4. Bản dịch email (bản tiếng Anh ở SBOM-REQUEST.en.md là bản gửi)

```text
To: [TDF official contact channel — verify before sending]
From: [Tên người gửi / reply-to]
Date: [Ngày]
Subject: Request: SBOM / licence-completeness info for LibreOffice 26.8.3 Linux deb packages

Xin chào đội TDF,

Tôi đang làm PHO Docs, một prototype độc lập phi thương mại (không phải sản phẩm TDF
và chưa phân phối công khai). Chúng tôi đang đánh giá một runtime Writer/LibreOfficeKit
nhỏ trích từ LibreOffice 26.8.3 Linux x86-64 (phiên bản gói deb 26.8.3.1-1):
LibreOffice_26.8.3_Linux_x86-64_deb.tar.gz
SHA-256 e7cd3538e85818ff9dd9bb65386769fde927011242aace5a144989f4000dcabf.

Chúng tôi dùng sáu gói giải nén bằng dpkg-deb -x (không cài apt):
libobasis26.8-core, libobasis26.8-en-us, libobasis26.8-libreofficekit-data,
libobasis26.8-writer, libreoffice26.8, libreoffice26.8-ure, tất cả bản 26.8.3.1-1,
kiến trúc amd64.

Cục bộ chúng tôi đã bỏ libmysqlclo.so (MariaDB Connector/C) + đăng ký MySQL SDBC,
bỏ opens___.ttf (OpenSymbol) và bundle 5 font OFL 1.1 với config cục bộ, và strip
help JS/CSS, script mẫu BeanShell, và ba file numbertext .sor. Chúng tôi không tự
khẳng định gate license đã sạch.

Nhờ TDF giúp các câu hỏi thông tin thực tế sau:
1. Có SBOM/component manifest (CycloneDX/SPDX hoặc bảng thành phần, phiên bản, license,
   source URL, dynamic/static/file) cho sáu gói này không? Nếu không có SBOM chính thức,
   chúng tôi nên dùng source manifest hoặc script sinh chính thức nào để tự dựng?
2. TDF xác nhận giúp thành phần embed tĩnh và phiên bản (ví dụ libjpeg-turbo, libpng,
   libtiff, expat, libeot, Zstd, Hyphen, MyThes, Numbertext, OpenSSL 3.5.9, libcmis,
   connector, và thành phần chúng tôi bỏ sót)? Chúng tôi không cho rằng TDF thiếu notice.
3. NOTICE đã lọc, license text bên thứ ba, và wording/địa điểm source-offer nào nên dùng
   cho đúng bộ sáu gói khi redistribute bản preview phi thương mại?
4. Kênh và định dạng chính thức nào TDF muốn dùng cho yêu cầu và phản hồi này? Vui lòng
   xác minh/chuyển bản nháp tới đúng kênh công khai nếu cần.

Đây là yêu cầu thông tin, không phải tư vấn pháp lý hay ý kiến pháp lý. Xin cảm ơn.
[Tên người gửi / ngày]
```
