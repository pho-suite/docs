#!/usr/bin/env python3
"""Generate only PHO's original Unicode Vietnamese fixture pair, byte-reproducibly."""
import argparse
from pathlib import Path
from xml.sax.saxutils import escape
import zipfile

FID = "unicode-vi-paragraph"
TEXT = [
    "Tiếng Việt: Ắ ằ ẵ ẳ ặ ỗ ộ ự Đ đ.",
    "Dấu tổ hợp: Tie\u0302\u0301ng Vie\u0323\u0302t — a\u0306\u0301 e\u0302\u0323.",
    "Mốc cách:\t12  34\nDòng tiếp: 56 — ?",
    "Kiểu con: Căn giữa và giãn dòng.",
    "Kiểu ghi đè: Căn phải.",
    "Đoạn cuối.",
]

def xml(body):
    return ('<?xml version="1.0" encoding="UTF-8"?>' + body).encode("utf-8")

def write_zip(path, entries):
    # Fixed times, modes, order, and stored data, independent of zlib version.
    with zipfile.ZipFile(path, "x") as archive:
        for name, data in entries:
            item = zipfile.ZipInfo(name, (2027, 1, 2, 0, 0, 0))
            item.create_system = 3
            item.external_attr = 0o100644 << 16
            archive.writestr(item, data, compress_type=zipfile.ZIP_STORED)

def docx(path):
    w = "http://schemas.openxmlformats.org/wordprocessingml/2006/main"
    rel = "http://schemas.openxmlformats.org/package/2006/relationships"
    office = "http://schemas.openxmlformats.org/officeDocument/2006/relationships"
    paragraphs = []
    for i, text in enumerate(TEXT):
        props = '<w:pPr><w:pStyle w:val="PHOChild"/>' + ('<w:jc w:val="right"/>' if i == 4 else '') + '</w:pPr>' if i in (3, 4) else ''
        runs = '<w:r><w:t xml:space="preserve">' + escape(text).replace("\t", '</w:t><w:tab/><w:t xml:space="preserve">').replace("\n", '</w:t><w:br/><w:t xml:space="preserve">') + '</w:t></w:r>'
        paragraphs.append('<w:p>' + props + runs + '</w:p>')
    document = xml(f'<w:document xmlns:w="{w}"><w:body>' + "".join(paragraphs) + '<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr></w:body></w:document>')
    styles = xml(f'<w:styles xmlns:w="{w}"><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="Noto Sans" w:hAnsi="Noto Sans" w:cs="Noto Sans"/><w:sz w:val="24"/></w:rPr></w:rPrDefault></w:docDefaults><w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/><w:pPr><w:jc w:val="left"/></w:pPr></w:style><w:style w:type="paragraph" w:styleId="PHOParent"><w:name w:val="PHO Parent"/><w:basedOn w:val="Normal"/><w:pPr><w:jc w:val="center"/></w:pPr></w:style><w:style w:type="paragraph" w:styleId="PHOChild"><w:name w:val="PHO Child"/><w:basedOn w:val="PHOParent"/><w:pPr><w:spacing w:line="276" w:lineRule="auto"/><w:ind w:left="360"/></w:pPr></w:style></w:styles>')
    types = xml('<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/></Types>')
    rootrels = xml(f'<Relationships xmlns="{rel}"><Relationship Id="rId1" Type="{office}/officeDocument" Target="word/document.xml"/></Relationships>')
    docrels = xml(f'<Relationships xmlns="{rel}"><Relationship Id="rId1" Type="{office}/styles" Target="styles.xml"/></Relationships>')
    write_zip(path, [("[Content_Types].xml", types), ("_rels/.rels", rootrels), ("word/document.xml", document), ("word/_rels/document.xml.rels", docrels), ("word/styles.xml", styles)])

def odt(path):
    ns = 'xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" office:version="1.3"'
    paragraphs = []
    for i, text in enumerate(TEXT):
        attr = ' text:style-name="PHOChild"' if i == 3 else ' text:style-name="PHODirect"' if i == 4 else ''
        content = escape(text).replace("\t", "<text:tab/>").replace("\n", "<text:line-break/>").replace("  ", '<text:s text:c="2"/>')
        paragraphs.append(f'<text:p{attr}>{content}</text:p>')
    content = xml(f'<office:document-content {ns}><office:automatic-styles><style:style style:name="PHODirect" style:family="paragraph" style:parent-style-name="PHOChild"><style:paragraph-properties fo:text-align="end"/></style:style></office:automatic-styles><office:body><office:text>' + "".join(paragraphs) + '</office:text></office:body></office:document-content>')
    styles = xml(f'<office:document-styles {ns}><office:font-face-decls><style:font-face style:name="Noto Sans" svg:font-family="Noto Sans"/></office:font-face-decls><office:styles><style:default-style style:family="paragraph"><style:paragraph-properties fo:text-align="start"/><style:text-properties style:font-name="Noto Sans" fo:font-size="12pt"/></style:default-style><style:style style:name="PHOParent" style:family="paragraph"><style:paragraph-properties fo:text-align="center"/></style:style><style:style style:name="PHOChild" style:family="paragraph" style:parent-style-name="PHOParent"><style:paragraph-properties fo:margin-left="0.25in" fo:line-height="115%"/></style:style></office:styles><office:automatic-styles><style:page-layout style:name="PHOPage"><style:page-layout-properties fo:page-width="21cm" fo:page-height="29.7cm" fo:margin="2.54cm"/></style:page-layout></office:automatic-styles><office:master-styles><style:master-page style:name="Standard" style:page-layout-name="PHOPage"/></office:master-styles></office:document-styles>')
    manifest = xml('<manifest:manifest xmlns:manifest="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0" manifest:version="1.3"><manifest:file-entry manifest:full-path="/" manifest:media-type="application/vnd.oasis.opendocument.text"/><manifest:file-entry manifest:full-path="content.xml" manifest:media-type="text/xml"/><manifest:file-entry manifest:full-path="styles.xml" manifest:media-type="text/xml"/></manifest:manifest>')
    write_zip(path, [("mimetype", b"application/vnd.oasis.opendocument.text"), ("content.xml", content), ("styles.xml", styles), ("META-INF/manifest.xml", manifest)])

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    docx(args.output / f"{FID}.docx")
    odt(args.output / f"{FID}.odt")

if __name__ == "__main__":
    main()
