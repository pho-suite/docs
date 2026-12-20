#!/usr/bin/env python3
"""Check non-ASCII glyphs in an exported PDF against an ODT source.
Usage: check_glyphs.py <source.odt> <exported.pdf>
Checks (NFC-normalized): every non-ASCII source character exists in the PDF text layer, each
visible body paragraph's non-ASCII sequence appears in document order, and line-initial bullet
list markers repeat the expected count. Exit 0 on pass, 1 on missing/reordered glyphs, 2 on tool/input errors.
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
    # ponytail: fixture body scope only (content.xml paragraphs, top-level text/list styles);
    # header/footer and list styles in styles.xml are not checked. Upgrade if generic ODT use.
    with zipfile.ZipFile(odt) as z:
        root = ET.fromstring(z.read('content.xml'))
    paragraphs = []
    bullet_chars = []
    styles = {}
    for e in root.iter():
        if e.tag == T + 'list-style':
            name = e.attrib.get('{urn:oasis:names:tc:opendocument:xmlns:style:1.0}name')
            by_level = {}
            for b in e.iter():
                if b.tag == T + 'list-level-style-bullet':
                    ch = b.attrib.get(T + 'bullet-char')
                    if ch:
                        level = int(b.attrib.get(T + 'level', '1'))
                        by_level[level] = norm(ch)
            if name and by_level:
                styles[name] = by_level

    skip_para = {'annotation', 'note', 'tracked-changes', 'deletion'}

    def para_text(e):
        parts = [e.text or '']
        for c in e:
            if c.tag.rsplit('}', 1)[-1] not in skip_para:
                parts.append(para_text(c))
            parts.append(c.tail or '')
        return ''.join(parts)

    def walk(e, list_level=0):
        tag = e.tag.rsplit('}', 1)[-1]
        if tag in ('annotation', 'tracked-changes', 'deletion'):
            return
        if tag == 'section' and e.attrib.get(T + 'display') == 'none':
            return
        if tag in ('p', 'h'):
            text = norm(para_text(e))
            seq = ''.join(c for c in text if ord(c) > 127)
            if seq:
                paragraphs.append(seq)
            return
        if tag == 'list':
            depth = list_level + 1
            by_level = styles.get(e.attrib.get(T + 'style-name'), {})
            for c in e:
                ctag = c.tag.rsplit('}', 1)[-1]
                if ctag == 'list-item':
                    if depth in by_level:
                        bullet_chars.append(by_level[depth])
                walk(c, depth)
            return
        for c in e:
            walk(c, list_level)

    walk(root)
    return paragraphs, bullet_chars

def main():
    if len(sys.argv) != 3:
        print(__doc__, file=sys.stderr)
        return 2
    src, pdf = sys.argv[1], sys.argv[2]
    try:
        paragraphs, bullets = source_expectations(src)
    except (OSError, zipfile.BadZipFile, KeyError, ET.ParseError,
            RuntimeError, NotImplementedError) as exc:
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
    pos = 0
    for seq in paragraphs:
        at = pdf_nonascii.find(seq, pos)
        if at < 0:
            print('CHECK FAIL: paragraph glyph sequence missing/reordered in PDF:', repr(seq))
            return 1
        pos = at + len(seq)
    from collections import Counter
    need_b = Counter(bullets)
    lines = pdf_text.splitlines()
    got_b = Counter()
    for ch in need_b:
        pat = re.compile(r'^\s*' + re.escape(ch) + r'\s')
        got_b[ch] = sum(1 for line in lines if pat.match(line))
    short = {ch: (n, got_b[ch]) for ch, n in need_b.items() if got_b[ch] < n}
    if short:
        print('CHECK FAIL: bullet/list marker count too low:', short)
        return 1
    print(f'CHECK PASS: all {len(expected)} non-ASCII source characters present, '
          f'{len(paragraphs)} paragraph sequences ordered, {len(bullets)} bullet markers')
    return 0

if __name__ == '__main__':
    sys.exit(main())
