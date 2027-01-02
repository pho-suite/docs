#!/usr/bin/env python3
"""Generate original deterministic Noto Sans/fallback-candidate paragraphs."""
import argparse
from pathlib import Path
import runpy
from xml.sax.saxutils import escape

FID = "unicode-font-fallback"
TEXT = [
    "Latin/Việt: Ắ. Greek: Ω. Cyrillic: Ж.",
    "Symbols: Gear ⚙, Arrow ➔, Circled ten ⑩.",
    "End marker.",
]
PRIMARY = "Noto Sans"
# Audited bundle cmap evidence: the three symbol characters are absent
# from Noto Sans, and each is present in exactly one bundled font.
PDF_GLYPH_FONTS = {
    "Ắ": "NotoSans-Regular",
    "Ω": "NotoSans-Regular",
    "Ж": "NotoSans-Regular",
    "⚙": "NotoSansSymbols-Regular",
    "➔": "NotoSansSymbols2-Regular",
    "⑩": "NotoSansSymbols-Regular",
}
_shared = runpy.run_path(str(Path(__file__).with_name("build-fidelity-vi-fixtures.py")))
xml, write_zip = _shared["xml"], _shared["write_zip"]


def docx(path):
    w = "http://schemas.openxmlformats.org/wordprocessingml/2006/main"
    rel = "http://schemas.openxmlformats.org/package/2006/relationships"
    office = "http://schemas.openxmlformats.org/officeDocument/2006/relationships"
    fonts = f'<w:rFonts w:ascii="{PRIMARY}" w:hAnsi="{PRIMARY}" w:cs="{PRIMARY}" w:eastAsia="{PRIMARY}"/>'
    rpr = f"<w:rPr>{fonts}<w:sz w:val=\"24\"/></w:rPr>"
    # Explicit primary font in every run, no fallback family in the source.
    paragraphs = [f'<w:p><w:r>{rpr}<w:t xml:space="preserve">{escape(text)}</w:t></w:r></w:p>' for text in TEXT]
    document = xml(f'<w:document xmlns:w="{w}"><w:body>' + "".join(paragraphs)
                   + '<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr></w:body></w:document>')
    styles = xml(f'<w:styles xmlns:w="{w}"><w:docDefaults><w:rPrDefault>{rpr}</w:rPrDefault></w:docDefaults><w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/><w:pPr><w:jc w:val="left"/></w:pPr></w:style></w:styles>')
    types = xml('<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/></Types>')
    rootrels = xml(f'<Relationships xmlns="{rel}"><Relationship Id="rId1" Type="{office}/officeDocument" Target="word/document.xml"/></Relationships>')
    docrels = xml(f'<Relationships xmlns="{rel}"><Relationship Id="rId1" Type="{office}/styles" Target="styles.xml"/></Relationships>')
    write_zip(path, [("[Content_Types].xml", types), ("_rels/.rels", rootrels), ("word/document.xml", document), ("word/_rels/document.xml.rels", docrels), ("word/styles.xml", styles)])


def odt(path):
    ns = 'xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" office:version="1.3"'
    face = f'<office:font-face-decls><style:font-face style:name="{PRIMARY}" svg:font-family="{PRIMARY}"/></office:font-face-decls>'
    props = f'<style:text-properties style:font-name="{PRIMARY}" style:font-name-asian="{PRIMARY}" style:font-name-complex="{PRIMARY}" fo:font-size="12pt"/>'
    paragraphs = [f'<text:p text:style-name="PHOPrimary">{escape(text)}</text:p>' for text in TEXT]
    content = xml(f'<office:document-content {ns}>{face}<office:automatic-styles><style:style style:name="PHOPrimary" style:family="paragraph">{props}</style:style></office:automatic-styles><office:body><office:text>' + "".join(paragraphs) + '</office:text></office:body></office:document-content>')
    styles = xml(f'<office:document-styles {ns}>{face}<office:styles><style:default-style style:family="paragraph"><style:paragraph-properties fo:text-align="start"/>{props}</style:default-style></office:styles><office:automatic-styles><style:page-layout style:name="PHOPage"><style:page-layout-properties fo:page-width="21cm" fo:page-height="29.7cm" fo:margin="2.54cm"/></style:page-layout></office:automatic-styles><office:master-styles><style:master-page style:name="Standard" style:page-layout-name="PHOPage"/></office:master-styles></office:document-styles>')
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
