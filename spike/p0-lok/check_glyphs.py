#!/usr/bin/env python3
"""Check that every non-ASCII character from a source ODT text appears in an exported PDF's text layer.
Usage: check_glyphs.py <source.odt> <exported.pdf>
Exit 0 if all non-ASCII source characters are present; exit 1 and list missing codepoints otherwise.
Requires pdftotext (poppler-utils). Standard library only otherwise."""
import subprocess
import sys
import zipfile
import xml.etree.ElementTree as ET

def source_chars(odt):
    with zipfile.ZipFile(odt) as z:
        root = ET.fromstring(z.read('content.xml'))
    chars = set()
    for elem in root.iter():
        if elem.tag.rsplit('}', 1)[-1] in ('p', 'h'):
            chars.update(c for c in ''.join(elem.itertext()) if ord(c) > 127)
    return chars

def main():
    if len(sys.argv) != 3:
        print(__doc__, file=sys.stderr)
        return 2
    src, pdf = sys.argv[1], sys.argv[2]
    expected = source_chars(src)
    try:
        out = subprocess.run(['pdftotext', '-layout', pdf, '-'], check=True, capture_output=True, text=True).stdout
    except (OSError, subprocess.CalledProcessError) as exc:
        print(f'CHECK FAIL: pdftotext failed: {exc}', file=sys.stderr)
        return 2
    got = set(out)
    missing = sorted(c for c in expected if c not in got)
    if missing:
        print('CHECK FAIL: missing non-ASCII glyphs in PDF text layer:',
              ' '.join(f'{c} (U+{ord(c):04X})' for c in missing))
        return 1
    print(f'CHECK PASS: all {len(expected)} non-ASCII source characters present in PDF text layer')
    return 0

if __name__ == '__main__':
    sys.exit(main())
