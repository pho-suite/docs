#!/usr/bin/env python3
"""Check non-ASCII glyphs in an exported PDF against an ODT source.
Usage: check_glyphs.py <source.odt> <exported.pdf>
Checks (NFC-normalized): every non-ASCII source character exists in the PDF text layer, each
visible body paragraph's non-ASCII sequence appears in order, and bullet-list markers repeat the
expected count. Exit 0 on pass, 1 on missing/reordered glyphs, 2 on tool/input errors.
Requires pdftotext (poppler-utils); standard library only otherwise."""
import re
import subprocess
import sys
import unicodedata
import zipfile
import xml.etree.ElementTree as ET

R = '{http://openoffice.org/2001/registry}'
T = '{urn:oasis:names:tc:opendocument:xmlns:text:1.0}'

def norm(s):
    return unicodedata.normalize('NFC', s)

def source_expectations(odt):
    with zipfile.ZipFile(odt) as z:
        root = ET.fromstring(z.read('content.xml'))
    paragraphs = []
    bullet_chars = []
    bullet_count = {}
    styles = {}
    for e in root.iter():
        tag = e.tag.rsplit('}', 1)[-1]
        if tag == 'list-style':
            name = e.attrib.get('{urn:oasis:names:tc:opendocument:xmlns:style:1.0}name')
            chars = [b.attrib.get(T + 'bullet-char') for b in e.iter()
                     if b.tag == T + 'list-level-style-bullet' and b.attrib.get(T + 'bullet-char')]
            if name and chars:
                styles[name] = chars
    def walk(e, hidden=False):
        tag = e.tag.rsplit('}', 1)[-1]
        if tag in ('annotation', 'tracked-changes', 'deletion'):
            return
        if tag == 'section' and e.attrib.get(T + 'display') == 'none':
            return
        if tag in ('p', 'h'):
            text = norm(''.join(e.itertext()))
            seq = ''.join(c for c in text if ord(c) > 127)
            if seq:
                paragraphs.append(seq)
            return
        if tag == 'list':
            style = e.attrib.get(T + 'style-name')
            if style in styles:
                items = sum(1 for c in e.iter() if c.tag == T + 'list-item')
                for c in e.iter():
                    if c.tag == T + 'list-item':
                        for ch in styles[style]:
                            bullet_chars.append(ch)
            # list items still contain paragraphs checked below
        for c in e:
            walk(c)
    walk(root)
    return paragraphs, bullet_chars

def main():
    if len(sys.argv) != 3:
        print(__doc__, file=sys.stderr)
        return 2
    src, pdf = sys.argv[1], sys.argv[2]
    try:
        paragraphs, bullets = source_expectations(src)
    except (OSError, zipfile.BadZipFile, KeyError, ET.ParseError) as exc:
        print(f'CHECK ERROR: cannot read source ODT: {exc}', file=sys.stderr)
        return 2
    if not paragraphs and not bullets:
        print('CHECK ERROR: no non-ASCII text found in source fixture', file=sys.stderr)
        return 2
    try:
        out = subprocess.run(['pdftotext', '-layout', pdf, '-'], check=True,
                             capture_output=True, text=True, encoding='utf-8', errors='replace').stdout
    except (OSError, subprocess.CalledProcessError) as exc:
        print(f'CHECK ERROR: pdftotext failed: {exc}', file=sys.stderr)
        return 2
    pdf_text = norm(out)
    pdf_nonascii = ''.join(c for c in pdf_text if ord(c) > 127)
    expected = set(''.join(paragraphs) + ''.join(bullets))
    got = set(pdf_nonascii)
    missing = sorted(c for c in expected if c not in got)
    if missing:
        print('CHECK FAIL: missing non-ASCII glyphs in PDF text layer:',
              ' '.join(f'{c} (U+{ord(c):04X})' for c in missing))
        return 1
    reordered = [seq for seq in paragraphs if seq not in pdf_nonascii]
    if reordered:
        print('CHECK FAIL: paragraph glyph sequence missing/reordered in PDF:', repr(reordered[:3]))
        return 1
    from collections import Counter
    need_b = Counter(bullets)
    got_b = Counter(pdf_nonascii)
    short = {ch: (n, got_b[ch]) for ch, n in need_b.items() if got_b[ch] < n}
    if short:
        print('CHECK FAIL: bullet/list marker count too low:', short)
        return 1
    print(f'CHECK PASS: all {len(expected)} non-ASCII source characters present, '
          f'{len(paragraphs)} paragraph sequences ordered, {len(bullets)} bullet markers')
    return 0

if __name__ == '__main__':
    sys.exit(main())
