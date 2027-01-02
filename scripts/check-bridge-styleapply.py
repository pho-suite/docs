#!/usr/bin/env python3
"""Synthetic exact six-pair StyleApply completion/persistence gate; no general format parser.

Fresh all/caret cases, changed + repeat, immediate same-format Save. Baseline
records callbacks without expecting notify. Enable --expect-completion only
after an isolated native C++ capability candidate is explicitly approved.
"""
import argparse
import hashlib
import json
import runpy
import time
import traceback
import zipfile
from pathlib import Path
import xml.etree.ElementTree as ET
from xml.sax.saxutils import escape

TEXT = ("PHO STYLE ONE", "PHO STYLE TWO — Xin chào", "PHO STYLE THREE 12345")
PAIRS = {
    "Standard": "ParagraphStyles", "Title": "ParagraphStyles",
    "Subtitle": "ParagraphStyles", "Heading 1": "ParagraphStyles",
    "Heading 2": "ParagraphStyles", "Numbering 123": "NumberingStyles",
}
ODT_NAMES = {"Standard": "Standard", "Title": "Title", "Subtitle": "Subtitle", "Heading 1": "Heading_20_1", "Heading 2": "Heading_20_2"}
DOCX_NAMES = {"Standard": "normal", "Title": "title", "Subtitle": "subtitle", "Heading 1": "heading 1", "Heading 2": "heading 2"}
O = "{urn:oasis:names:tc:opendocument:xmlns:office:1.0}"
T = "{urn:oasis:names:tc:opendocument:xmlns:text:1.0}"
S = "{urn:oasis:names:tc:opendocument:xmlns:style:1.0}"
F = "{urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0}"
W = "{http://schemas.openxmlformats.org/wordprocessingml/2006/main}"


def require(ok, detail):
    if not ok:
        raise RuntimeError(detail)


def sha(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def log(kind, **fields):
    print(json.dumps({"kind": kind, **fields}, ensure_ascii=False, sort_keys=True), flush=True)


def child(node, tag):
    rows = node.findall(tag) if node is not None else []
    require(len(rows) <= 1, f"duplicate {tag}")
    return rows[0] if rows else None


def attr(node, tag, attribute, default=None):
    n = child(node, tag)
    return n.get(attribute, default) if n is not None else default


def odt_read(archive):
    content, named = [ET.fromstring(archive.read(n)) for n in ("content.xml", "styles.xml")]
    styles, named_ids, lists = {}, set(), {}
    named_section = child(named, O + "styles")
    for n in named_section.findall(S + "style"):
        if n.get(S + "family") == "paragraph":
            named_ids.add(n.get(S + "name"))
    default = None
    for root in (named, content):
        for n in root.iter(S + "style"):
            if n.get(S + "family") == "paragraph":
                name = n.get(S + "name")
                require(name and name not in styles, f"ambiguous paragraph style {name!r}")
                styles[name] = n
        for n in root.iter(S + "default-style"):
            if n.get(S + "family") == "paragraph":
                require(default is None, "duplicate default paragraph style")
                default = n
        for n in root.iter(T + "list-style"):
            name = n.get(S + "name")
            require(name and name not in lists, f"ambiguous list style {name!r}")
            lists[name] = n

    def chain(name):
        seen, rows = set(), []
        while name:
            require(name in styles and name not in seen, f"unknown/cyclic ODT style {name!r}")
            seen.add(name)
            rows.append((name, styles[name]))
            name = styles[name].get(S + "parent-style-name")
        return rows

    def effective(rows, group, key):
        for _, n in rows:
            p = child(n, S + group)
            if p is not None and p.get(key) is not None:
                return p.get(key)
        p = child(default, S + group)
        return p.get(key) if p is not None else None

    def list_info(n):
        name = n.get(T + "style-name")
        require(name in lists, f"unknown assigned ODT list style {name!r}")
        level = [r for r in lists[name] if r.get(T + "level") == "1"]
        require(len(level) == 1 and level[0].tag == T + "list-level-style-number", f"ODT list not assigned number level 1: {name}")
        return {"name": name, "format": level[0].get(S + "num-format"), "start": level[0].get(T + "start-value", "1")}

    body = content.find(O + "body/" + O + "text")
    require(body is not None, "missing Writer text body")
    rows = []
    def paragraph(p, listing=None):
        require(all(n is p or n.tag == T + "span" for n in p.iter()), "unexpected ODT paragraph child")
        name = p.get(T + "style-name") or "Standard"
        ancestry = chain(name)
        assigned = next((k for k, _ in ancestry if k in named_ids), None)
        require(assigned is not None, "ODT paragraph lacks assigned named ancestor")
        keys = [("paragraph-properties", F + "text-align"), ("paragraph-properties", F + "line-height"),
                ("text-properties", F + "font-size"), ("text-properties", F + "font-weight"), ("text-properties", F + "font-style")]
        actual = [effective(ancestry, group, key) for group, key in keys]
        named_props = [effective(chain(assigned), group, key) for group, key in keys]
        require(actual == named_props, f"unintended direct ODT paragraph override: {actual!r}/{named_props!r}")
        rows.append({"text": "".join(p.itertext()), "style": assigned, "chain": [k for k, _ in ancestry],
                     "outline": int(p.get(T + "outline-level", "0")), "tag": p.tag.rsplit("}", 1)[1],
                     "properties": actual, "list": listing})
    for n in body:
        if n.tag == T + "sequence-decls":
            continue
        if n.tag in (T + "p", T + "h"):
            paragraph(n)
        elif n.tag == T + "list":
            listing = list_info(n)
            for item in n:
                require(item.tag == T + "list-item" and len(item) == 1 and item[0].tag == T + "p", "unexpected nested/multi-paragraph ODT list")
                paragraph(item[0], listing)
        else:
            raise RuntimeError(f"unexpected ODT body object {n.tag}")
    require([r["text"] for r in rows] == list(TEXT), "ODT exact paragraph text/structure changed")
    return rows


def docx_read(archive):
    body = ET.fromstring(archive.read("word/document.xml")).find(W + "body")
    require(body is not None, "missing DOCX body")
    paragraphs = [n for n in body if n.tag == W + "p"]
    require(paragraphs == list(body.iter(W + "p")) and len(paragraphs) == len(TEXT), "DOCX paragraph structure changed")
    require(all(n.tag in (W + "p", W + "sectPr") for n in body), "DOCX unexpected body object")
    root = ET.fromstring(archive.read("word/styles.xml"))
    styles, default_style = {}, None
    defaults = root.find(W + "docDefaults")
    for n in root.findall(W + "style"):
        if n.get(W + "type") == "paragraph":
            name = n.get(W + "styleId")
            require(name and name not in styles, f"ambiguous DOCX style {name!r}")
            styles[name] = n
            if n.get(W + "default") in ("1", "true", "on"):
                require(default_style is None, "duplicate DOCX default style")
                default_style = name

    def chain(name):
        seen, rows = set(), []
        while name:
            require(name in styles and name not in seen, f"unknown/cyclic DOCX style {name!r}")
            seen.add(name)
            rows.append((name, styles[name]))
            name = attr(styles[name], W + "basedOn", W + "val")
        return rows

    def prop(n, group, key):
        p = child(n, W + group)
        value = child(p, W + key)
        if value is None:
            return None
        if key in ("b", "i"):
            return value.get(W + "val", "1")
        return value.get(W + "val")

    def effective(p, ancestry, group, key):
        value = prop(p, group, key) if p is not None else None
        if value is not None:
            return value
        for _, n in ancestry:
            value = prop(n, group, key)
            if value is not None:
                return value
        n = child(defaults, W + group + "Default")
        return prop(n, group, key) if n is not None else None

    def numbering(p, ancestry):
        props = [child(p, W + "pPr")] + [child(n, W + "pPr") for _, n in ancestry]
        direct = next((child(n, W + "numPr") for n in props if child(n, W + "numPr") is not None), None)
        if direct is None:
            return None
        num_id = attr(direct, W + "numId", W + "val")
        require(num_id is not None, "DOCX list missing numId")
        if num_id == "0":
            return None
        level = attr(direct, W + "ilvl", W + "val", "0")
        require("word/numbering.xml" in archive.namelist(), "DOCX assigned list lacks numbering")
        nums = ET.fromstring(archive.read("word/numbering.xml"))
        num = [n for n in nums.findall(W + "num") if n.get(W + "numId") == num_id]
        require(len(num) == 1, "ambiguous DOCX numId")
        abst = attr(num[0], W + "abstractNumId", W + "val")
        abstract = [n for n in nums.findall(W + "abstractNum") if n.get(W + "abstractNumId") == abst]
        require(len(abstract) == 1, "ambiguous DOCX abstractNum")
        levels = [n for n in abstract[0].findall(W + "lvl") if n.get(W + "ilvl") == level]
        require(len(levels) == 1, "missing assigned DOCX list level")
        # Respect an actual per-num override of the selected level, if emitted.
        overrides = [n for n in num[0].findall(W + "lvlOverride") if n.get(W + "ilvl") == level]
        require(len(overrides) <= 1, "duplicate numbering level override")
        n = child(overrides[0], W + "lvl") if overrides else None
        n = levels[0] if n is None else n
        start = attr(overrides[0], W + "startOverride", W + "val") if overrides else None
        return {"numId": num_id, "level": level, "format": attr(n, W + "numFmt", W + "val"),
                "text": attr(n, W + "lvlText", W + "val"), "start": start or attr(n, W + "start", W + "val"),
                "name": attr(abstract[0], W + "name", W + "val")}

    rows = []
    for p in paragraphs:
        require(not any(n.tag in {W + k for k in ("br", "tab", "drawing", "object", "fldSimple", "instrText", "delText")} for n in p.iter()), "unexpected DOCX run object")
        style_id = attr(child(p, W + "pPr"), W + "pStyle", W + "val") or default_style
        ancestry = chain(style_id)
        require(ancestry, "missing assigned DOCX paragraph style")
        name = attr(ancestry[0][1], W + "name", W + "val")
        require(name is not None, "DOCX style name missing")
        keys = [("pPr", "jc"), ("pPr", "outlineLvl"), ("rPr", "sz"), ("rPr", "b"), ("rPr", "i")]
        properties = [effective(p, ancestry, group, key) for group, key in keys]
        named_props = [effective(None, ancestry, group, key) for group, key in keys]
        require(properties == named_props, f"unexpected DOCX direct paragraph style override {properties!r}/{named_props!r}")
        rows.append({"text": "".join(n.text or "" for n in p.iter(W + "t")), "style": name.casefold(),
                     "chain": [k for k, _ in ancestry], "outline": int(properties[1]) + 1 if properties[1] is not None and properties[1] != "9" else 0,
                     "tag": "p", "properties": properties, "list": numbering(p, ancestry)})
    require([r["text"] for r in rows] == list(TEXT), "DOCX exact paragraph text changed")
    return rows


def inspect(path, ext):
    with zipfile.ZipFile(path) as z:
        require(z.testzip() is None, "ZIP CRC failure")
        return odt_read(z) if ext == "odt" else docx_read(z)


def expect_rows(rows, ext, scope, name, initial):
    active = 3 if scope == "all" else 1
    numbered = name == "Numbering 123"
    wanted = [initial if numbered or i >= active else name for i in range(3)]
    styles = ODT_NAMES if ext == "odt" else DOCX_NAMES
    require([r["style"] for r in rows] == [styles[x] for x in wanted], f"wrong effective assigned styles: {[r['style'] for r in rows]!r}")
    outline = [int(x[-1]) if x.startswith("Heading ") else 0 for x in wanted]
    require([r["outline"] for r in rows] == outline, "wrong outline levels")
    if ext == "odt":
        require([r["tag"] for r in rows] == ["h" if x else "p" for x in outline], "wrong actual ODT heading structure")
    require([r["list"] is not None for r in rows] == [numbered and i < active for i in range(3)], "wrong assigned list membership")
    if numbered:
        lists = [r["list"] for r in rows[:active]]
        if ext == "odt":
            require(all(x["name"] == "Numbering_20_123" and x["format"] == "1" and x["start"] == "1" for x in lists), f"wrong actual ODT numbering style {lists!r}")
        else:
            require(all(x["level"] == "0" and x["format"] == "decimal" and x["text"] == "%1." and x["start"] == "1" for x in lists), f"wrong actual DOCX numbering semantics {lists!r}")
            require(len({x["numId"] for x in lists}) == 1, "DOCX selected list split into unrelated numbering instances")


def make_fixture(repo, output, ext, initial):
    with zipfile.ZipFile(repo / "fixtures/doc-fidelity" / f"styles.{ext}") as original, zipfile.ZipFile(output, "w") as out:
        for info in original.infolist():
            data = original.read(info.filename)
            if ext == "odt" and info.filename == "content.xml":
                xml = data.decode()
                require(xml.count("<office:body><office:text>") == 1 and xml.count("</office:text></office:body>") == 1, "ODT template shape")
                lead, tail = xml.split("<office:body><office:text>", 1)
                _, end = tail.split("</office:text></office:body>", 1)
                body = "".join(f'<text:p text:style-name="{ODT_NAMES[initial]}">{escape(p)}</text:p>' for p in TEXT)
                data = (lead + "<office:body><office:text>" + body + "</office:text></office:body>" + end).encode()
            elif ext == "docx" and info.filename == "word/document.xml":
                xml = data.decode()
                require(xml.count("<w:body>") == 1 and xml.count("<w:sectPr>") == 1, "DOCX template shape")
                lead, tail = xml.split("<w:body>", 1)
                _, sect = tail.split("<w:sectPr>", 1)
                style_id = "Normal" if initial == "Standard" else "Title"
                body = "".join(f'<w:p><w:pPr><w:pStyle w:val="{style_id}"/></w:pPr><w:r><w:t xml:space="preserve">{escape(p)}</w:t></w:r></w:p>' for p in TEXT)
                data = (lead + "<w:body>" + body + "<w:sectPr>" + sect).encode()
            out.writestr(info, data)
    expect_rows(inspect(output, ext), ext, "all", initial, initial)


def position(bridge, scope, shared, case, attempt, numbered_repeat):
    shared["accepted"](bridge, {"type": "command", "command": ".uno:SelectAll"})
    active = 3 if scope == "all" else 1
    # Exact observed LOK selection representation for the already-assigned
    # decimal Numbering 123 list. Never normalize whitespace or strip labels.
    expected = "\n".join(f"    {i + 1}. {text}" if numbered_repeat and i < active else text for i, text in enumerate(TEXT))
    actual = shared["selection"](bridge)
    log("selection-precondition", case=case, attempt=attempt, phase="select-all", actual=actual, expected=expected)
    require(actual == expected, "exact source/numbered SelectAll text precondition")
    if scope == "all":
        return
    for code, mods in ((0x0404, 2), (0x0405, 1)):
        shared["key"](bridge, code, mods)
        bridge.request({"type": "paint_tile", "width": 64, "height": 64, "x_twips": 0, "y_twips": 0})
    actual = shared["selection"](bridge)
    log("selection-precondition", case=case, attempt=attempt, phase="first-line", actual=actual, expected=TEXT[0])
    require(actual == TEXT[0], "exact first-line selection precondition")
    shared["key"](bridge, 0x0402)
    bridge.request({"type": "paint_tile", "width": 64, "height": 64, "x_twips": 0, "y_twips": 0})
    actual = shared["selection"](bridge)
    log("selection-precondition", case=case, attempt=attempt, phase="collapse", actual=actual, expected="")
    require(actual == "", "collapsed first-line caret precondition")


def run_case(args, Bridge, shared, ext, scope, name):
    case = f"{ext}-{scope}-{name.replace(' ', '-')}"
    folder = args.output / case
    session, profile = folder / "session", folder / "profile"
    session.mkdir(parents=True)
    source = session / f"source.{ext}"
    initial = "Title" if name == "Standard" else "Standard"
    make_fixture(args.repo, source, ext, initial)
    stable = sha(source)
    bridge, stage = None, "open"
    payload = json.dumps({"Style": {"type": "string", "value": name},
                          "FamilyName": {"type": "string", "value": PAIRS[name]}}, separators=(",", ":"))
    try:
        bridge = Bridge(args.bridge, args.lo_program, session, profile)
        hello, _, _ = bridge.request({"type": "hello", "protocol": 1, "client": "pho-docs-styleapply-private"})
        require(hello.get("type") == "hello" and hello.get("lok_ready") is True, f"hello refused {hello!r}")
        opened, _, _ = bridge.request({"type": "open", "name": source.name})
        require(opened.get("type") == "document_opened", f"open refused {opened!r}")
        log("opened", case=case, source_sha256=stable, hello=hello, opened=opened)
        last_stamp = -1
        for attempt in ("changed", "repeat"):
            stage = attempt + "-selection"
            position(bridge, scope, shared, case, attempt, attempt == "repeat" and name == "Numbering 123")
            last_stamp = max(last_stamp, bridge.last_ordered_stamp)
            stage = attempt + "-command"
            before = time.monotonic_ns() // 1000
            reply, events = shared["accepted"](bridge, {"type": "command", "command": ".uno:StyleApply", "args": payload})
            after = time.monotonic_ns() // 1000
            stage = attempt + "-save"
            dest = session / f"{attempt}.{ext}"
            saved, tail, _ = bridge.request({"type": "save", "name": dest.name, "format": ext})
            receipts = [json.loads(e["payload"]) for e in events if e.get("kind") == "LOK_CALLBACK_UNO_COMMAND_RESULT"]
            matches = [r for r in receipts if r.get("commandName") == ".uno:StyleApply"]
            log("receipt", case=case, attempt=attempt, pair=[name, PAIRS[name]], reply=reply, before=before, after=after,
                receipts=receipts, after_save_receipts=[e for e in tail if e.get("kind") == "LOK_CALLBACK_UNO_COMMAND_RESULT"], saved=saved)
            require(reply.get("operation") == ".uno:StyleApply", "wrong accepted operation")
            if args.expect_completion:
                require(len(matches) == 1, "missing/duplicate exact StyleApply receipt")
                stamp = matches[0].get("startUnixTimeMics")
                require(type(stamp) is int and before <= stamp <= after and stamp > last_stamp, "stale StyleApply receipt")
                require("success" not in matches[0] or type(matches[0]["success"]) is bool, "malformed receipt success field")
                last_stamp = stamp
            require(saved.get("type") == "saved" and saved.get("name") == dest.name and saved.get("format") == ext
                    and dest.is_file() and saved.get("bytes") == dest.stat().st_size > 0, "save authority mismatch")
            stage = attempt + "-persisted"
            rows = inspect(dest, ext)
            log("persisted", case=case, attempt=attempt, rows=rows, output_sha256=sha(dest))
            expect_rows(rows, ext, scope, name, initial)
            require(sha(source) == stable, "source bytes changed")
        bridge.shutdown()
        require(sha(source) == stable, "source changed after shutdown")
        log("pass", case=case)
        return True
    except Exception as error:
        log("fail", case=case, stage=stage, error=str(error), source_preserved=source.is_file() and sha(source) == stable)
        traceback.print_exc()
        return False
    finally:
        if bridge is not None:
            bridge.close()
            (folder / "bridge-stderr.log").write_bytes(b"".join(bridge.stderr_buf))


def main():
    p = argparse.ArgumentParser(description=__doc__)
    for key in ("repo", "bridge", "lo-program", "output"):
        p.add_argument("--" + key, type=Path, required=True)
    p.add_argument("--expect-completion", action="store_true")
    p.add_argument("--format", choices=("odt", "docx"), action="append")
    p.add_argument("--scope", choices=("all", "caret"), action="append")
    p.add_argument("--style", choices=PAIRS, action="append")
    args = p.parse_args()
    args.repo = args.repo.resolve(strict=True)
    args.bridge = args.bridge.resolve(strict=True)
    args.lo_program = args.lo_program.resolve(strict=True)
    args.output = args.output.resolve()
    args.output.mkdir(parents=True, exist_ok=False)
    smoke = args.repo / "scripts/check-bridge-handshake.py"
    Bridge = runpy.run_path(str(smoke))["Bridge"]
    shared = runpy.run_path(str(args.repo / "scripts/check-bridge-align4.py"))
    log("identity", bridge_sha256=sha(args.bridge), smoke_sha256=sha(smoke),
        libmerged_sha256=sha(args.lo_program / "libmergedlo.so"), expected_completion=args.expect_completion)
    results = [run_case(args, Bridge, shared, ext, scope, name) for ext in args.format or ("odt", "docx")
               for scope in args.scope or ("all", "caret") for name in args.style or PAIRS]
    log("summary", passed=sum(results), total=len(results), failed=len(results) - sum(results))
    return 0 if all(results) else 1


if __name__ == "__main__":
    raise SystemExit(main())
