#!/usr/bin/env python3
"""Private synthetic two-command paragraph-spacing discovery, not a package parser.

Exact pinned baseline established ±57 twips for both properties and zero floor.
Each request's next operation is Save, never paint/state/replay. Require one fresh
matching callback before Accepted for every changed/repeat/floor dispatch and
exact persisted values; no product integration until actual capability proof.
"""
import argparse
from decimal import Decimal, ROUND_HALF_UP
import json
import re
import runpy
import time
import traceback
import zipfile
from pathlib import Path
import xml.etree.ElementTree as ET
from xml.sax.saxutils import escape

COMMANDS = ("ParaspaceIncrease", "ParaspaceDecrease")
NONZERO = (240, 360)
FLOOR = (0, 0)
O = "{urn:oasis:names:tc:opendocument:xmlns:office:1.0}"
T = "{urn:oasis:names:tc:opendocument:xmlns:text:1.0}"
S = "{urn:oasis:names:tc:opendocument:xmlns:style:1.0}"
F = "{urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0}"
W = "{http://schemas.openxmlformats.org/wordprocessingml/2006/main}"


def require(ok, msg):
    if not ok:
        raise RuntimeError(msg)


def child(node, name):
    rows = node.findall(name) if node is not None else []
    require(len(rows) <= 1, f"duplicate {name}")
    return rows[0] if rows else None


def replace_once(value, old, new):
    require(value.count(old) == 1, f"fixture source changed: {old}")
    return value.replace(old, new, 1)


def to_inches(twips):
    return f"{Decimal(twips) / Decimal(1440):.8f}in"


def odt_twips(value):
    if value is None:
        return 0
    match = re.fullmatch(r"([+-]?\d+(?:\.\d+)?)(in|cm|mm|pt|pc)", value)
    require(match is not None, f"unsupported ODT spacing length {value!r}")
    n, unit = match.groups()
    units = {"in": Decimal(1440), "cm": Decimal(1440) / Decimal("2.54"),
             "mm": Decimal(1440) / Decimal("25.4"), "pt": Decimal(20), "pc": Decimal(240)}
    return int((Decimal(n) * units[unit]).quantize(Decimal(1), rounding=ROUND_HALF_UP))


def docx_twips(value):
    if value is None:
        return 0
    require(re.fullmatch(r"\d+", value) is not None, f"unsupported DOCX spacing length {value!r}")
    return int(value)


def make_fixture(root, output, ext, values, text):
    before, after = values
    template = root / "fixtures/doc-fidelity" / f"basic-text.{ext}"
    with zipfile.ZipFile(template) as original, zipfile.ZipFile(output, "w") as out:
        for info in original.infolist():
            data = original.read(info.filename)
            if ext == "odt" and info.filename == "content.xml":
                x = data.decode()
                lead, tail = x.split("<office:body><office:text>", 1)
                _, finish = tail.split("</office:text></office:body>", 1)
                direct = (f'<style:style style:name="PhoSpacingDirect" style:family="paragraph" '
                          f'style:parent-style-name="Standard"><style:paragraph-properties '
                          f'fo:margin-top="{to_inches(before)}" fo:margin-bottom="{to_inches(after)}"/>'
                          '</style:style>')
                inherit = ('<style:style style:name="PhoSpacingInherited" style:family="paragraph" '
                           'style:parent-style-name="Standard"/>')
                if "</office:automatic-styles>" in lead:
                    lead = replace_once(lead, "</office:automatic-styles>", direct + inherit + "</office:automatic-styles>")
                else:
                    lead = replace_once(lead, "<office:automatic-styles/>", "<office:automatic-styles>" + direct + inherit + "</office:automatic-styles>")
                body = "".join(f'<text:p text:style-name="{name}">{escape(p)}</text:p>' for name, p in
                               zip(("PhoSpacingDirect", "PhoSpacingInherited", "Standard"), text))
                data = (lead + "<office:body><office:text>" + body + "</office:text></office:body>" + finish).encode()
            elif ext == "odt" and info.filename == "styles.xml":
                x = data.decode()
                marker = '<style:style style:name="Standard" style:family="paragraph"'
                require(x.count(marker) == 1, "ODT Standard not unique")
                lead, tail = x.split(marker, 1)
                block, finish = tail.split("</style:style>", 1)
                block = replace_once(block, 'fo:margin-top="0in"', f'fo:margin-top="{to_inches(before)}"')
                block = replace_once(block, 'fo:margin-bottom="0.0835in"', f'fo:margin-bottom="{to_inches(after)}"')
                data = (lead + marker + block + "</style:style>" + finish).encode()
            elif ext == "docx" and info.filename == "word/styles.xml":
                x = data.decode()
                normal = '<w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/><w:qFormat/></w:style>'
                props = f'<w:pPr><w:spacing w:before="{before}" w:after="{after}"/></w:pPr>'
                inherited = '<w:style w:type="paragraph" w:styleId="PhoSpacingInherited"><w:name w:val="PHO Spacing Inherited"/><w:basedOn w:val="Normal"/></w:style>'
                data = replace_once(x, normal, normal[:-len('</w:style>')] + props + '</w:style>' + inherited).encode()
            elif ext == "docx" and info.filename == "word/document.xml":
                x = data.decode()
                lead, tail = x.split("<w:body>", 1)
                _, finish = tail.split("<w:sectPr>", 1)
                properties = (f'<w:pPr><w:spacing w:before="{before}" w:after="{after}"/></w:pPr>',
                              '<w:pPr><w:pStyle w:val="PhoSpacingInherited"/></w:pPr>', '')
                body = "".join(f'<w:p>{props}<w:r><w:t xml:space="preserve">{escape(p)}</w:t></w:r></w:p>'
                               for props, p in zip(properties, text))
                data = (lead + "<w:body>" + body + "<w:sectPr>" + finish).encode()
            out.writestr(info, data)
    rows = read_spacing(output, ext, text)
    require(values_of(rows) == [values] * 3, f"fixture effective spacing mismatch {rows!r}")
    # At least one explicitly assigned and one inherited per format, with
    # exact provenance rather than merely finding a raw XML declaration.
    require(rows[0]["origin"][0] != rows[1]["origin"][0] and rows[1]["origin"] == rows[2]["origin"],
            f"fixture direct/inherited origin mismatch {rows!r}")


def odt_rows(z, text):
    content, named = (ET.fromstring(z.read(n)) for n in ("content.xml", "styles.xml"))
    styles, default = {}, None
    for root in (named, content):
        for n in root.iter(S + "style"):
            if n.get(S + "family") == "paragraph":
                name = n.get(S + "name")
                require(name and name not in styles, f"duplicate paragraph style {name!r}")
                styles[name] = n
        for n in root.iter(S + "default-style"):
            if n.get(S + "family") == "paragraph":
                require(default is None, "duplicate default style")
                default = n
    body = child(child(content, O + "body"), O + "text")
    require(body is not None, "missing ODT body")
    nodes = [n for n in body if n.tag == T + "p"]
    require(len(nodes) == 3 and not any(n.tag in (T + "h", T + "list") for n in body), "ODT body structure changed")
    require(["".join(n.itertext()) for n in nodes] == list(text), "ODT paragraph text/structure changed")
    rows = []
    for p in nodes:
        chain, seen = [], set()
        # ODF style-name is on the text namespace; no guessed suffix matching.
        name = p.get(T + "style-name")
        while name:
            require(name in styles and name not in seen, f"unknown/cyclic ODT paragraph style {name!r}")
            seen.add(name)
            n = styles[name]
            chain.append((name, child(n, S + "paragraph-properties")))
            name = n.get(S + "parent-style-name")
        if default is not None:
            chain.append(("default", child(default, S + "paragraph-properties")))
        values, origin, raw = [], [], []
        for key in ("margin-top", "margin-bottom"):
            found = next(((label, props.get(F + key) if props.get(F + key) is not None else props.get(F + "margin"))
                          for label, props in chain if props is not None and (props.get(F + key) is not None or props.get(F + "margin") is not None)), ("implicit", None))
            origin.append(found[0]); raw.append(found[1]); values.append(odt_twips(found[1]))
        rows.append({"text": "".join(p.itertext()), "twips": values, "origin": origin, "raw": raw, "chain": [label for label, _ in chain]})
    return rows


def docx_rows(z, text):
    doc, style_root = (ET.fromstring(z.read(n)) for n in ("word/document.xml", "word/styles.xml"))
    styles, default = {}, None
    for n in style_root.findall(W + "style"):
        if n.get(W + "type") != "paragraph":
            continue
        name = n.get(W + "styleId")
        require(name and name not in styles, f"duplicate DOCX paragraph style {name!r}")
        styles[name] = n
        if n.get(W + "default") in ("1", "true", "on"):
            require(default is None, "multiple DOCX default styles")
            default = name
    defaults = child(child(child(style_root, W + "docDefaults"), W + "pPrDefault"), W + "pPr")
    body = child(doc, W + "body")
    nodes = body.findall(W + "p")
    require(len(nodes) == 3 and len(body.findall(W + "sectPr")) == 1 and len(body) == 4, "DOCX body structure changed")
    def paragraph_text(n):
        require(not any(child.tag in (W + "br", W + "tab", W + "drawing") for child in n.iter()), "DOCX rich run introduced")
        return "".join(t.text or "" for t in n.iter(W + "t"))
    require([paragraph_text(n) for n in nodes] == list(text), "DOCX paragraph text/structure changed")
    rows = []
    for p in nodes:
        props = child(p, W + "pPr")
        assigned = child(props, W + "pStyle")
        name = assigned.get(W + "val") if assigned is not None else default
        chain, seen = [("direct", props)], set()
        while name:
            require(name in styles and name not in seen, f"unknown/cyclic DOCX paragraph style {name!r}")
            seen.add(name)
            n = styles[name]
            chain.append((name, child(n, W + "pPr")))
            parent = child(n, W + "basedOn")
            name = parent.get(W + "val") if parent is not None else None
        chain.append(("default", defaults))
        values, origin, raw = [], [], []
        for key in ("before", "after"):
            found = ("implicit", None)
            for label, props in chain:
                sp = child(props, W + "spacing")
                if sp is None:
                    continue
                require(sp.get(W + key + "Autospacing") not in ("1", "true", "on") and sp.get(W + key + "Lines") is None,
                        f"unsupported DOCX automatic/line spacing {key}")
                v = sp.get(W + key)
                if v is not None:
                    found = (label, v)
                    break
            origin.append(found[0]); raw.append(found[1]); values.append(docx_twips(found[1]))
        rows.append({"text": paragraph_text(p), "twips": values, "origin": origin, "raw": raw, "chain": [label for label, _ in chain]})
    return rows


def read_spacing(path, ext, text):
    with zipfile.ZipFile(path) as z:
        require(z.testzip() is None, "package CRC mismatch")
        return odt_rows(z, text) if ext == "odt" else docx_rows(z, text)


def values_of(rows):
    return [tuple(r["twips"]) for r in rows]


def run_case(args, common, Bridge, ext, scope, name, floor=False):
    case = f"{ext}-{scope}-{name}" + ("-floor" if floor else "")
    folder = args.output / case
    session, profile = folder / "session", folder / "profile"
    session.mkdir(parents=True, exist_ok=False)
    profile.mkdir()
    source = session / ("source." + ext)
    text, digest, log = common["PARAGRAPHS"], common["digest"], common["log"]
    bridge = None
    stage = "fixture"
    original_hash = None
    try:
        start = FLOOR if floor else NONZERO
        make_fixture(args.repo, source, ext, start, text)
        original_hash = digest(source)
        previous = [start] * 3
        log("fixture", case=case, source_sha256=original_hash, rows=read_spacing(source, ext, text))
        if args.prepare_only:
            return True
        stage = "open"
        bridge = Bridge(args.bridge, args.lo_program, session, profile)
        hello, _, _ = bridge.request({"type": "hello", "protocol": 1, "client": "pho-docs-paraspace2-private"})
        require(hello.get("type") == "hello", f"hello refused {hello!r}")
        opened, _, _ = bridge.request({"type": "open", "name": source.name})
        require(opened.get("type") == "document_opened", f"open refused {opened!r}")
        log("opened", case=case, hello=hello, opened=opened)
        last_stamp, command = -1, ".uno:" + name
        # Separate pre-dispatch direct open-save control establishes whether
        # import/export alone normalizes source spacing; no action yet.
        stage = "control-save"
        control = session / ("control." + ext)
        reply, _, _ = bridge.request({"type": "save", "name": control.name, "format": ext})
        require(reply.get("type") == "saved" and reply.get("name") == control.name and reply.get("format") == ext and reply.get("bytes") == control.stat().st_size > 0, f"control Save {reply!r}")
        control_rows = read_spacing(control, ext, text)
        log("control-persisted", case=case, rows=control_rows, output_sha256=digest(control))
        require(values_of(control_rows) == previous, "initial native import/export canonical spacing differs; no command dispatched")
        for attempt in ("changed", "repeat"):
            stage = attempt + "-selection"
            common["position"](bridge, scope)
            last_stamp = max(last_stamp, bridge.last_ordered_stamp)
            stage = attempt + "-command"
            before = time.monotonic_ns() // 1000
            reply, events = common["accepted"](bridge, {"type": "command", "command": command})
            after = time.monotonic_ns() // 1000
            stage = attempt + "-save"
            dest = session / (attempt + "." + ext)
            saved, save_events, _ = bridge.request({"type": "save", "name": dest.name, "format": ext})
            receipts = [json.loads(e["payload"]) for e in events if e.get("kind") == "LOK_CALLBACK_UNO_COMMAND_RESULT"]
            matching = [r for r in receipts if r.get("commandName") == command]
            log("receipt", case=case, attempt=attempt, command=command, reply=reply, receipts=receipts, before=before, after=after,
                after_save_receipts=[e for e in save_events if e.get("kind") == "LOK_CALLBACK_UNO_COMMAND_RESULT"], saved=saved)
            require(reply.get("operation") == command, f"wrong operation {reply!r}")
            if args.expect_completion:
                require(len(receipts) == len(matching) == 1, "missing/duplicate/foreign exact completion")
                require(not any(e.get("kind") == "LOK_CALLBACK_UNO_COMMAND_RESULT" for e in save_events),
                        "unexpected completion after Accepted during immediate Save")
                stamp = matching[0].get("startUnixTimeMics")
                require(type(stamp) is int and before <= stamp <= after and stamp > last_stamp, f"stale completion {matching[0]!r}")
                require("success" not in matching[0] or type(matching[0]["success"]) is bool, "malformed completion success")
                last_stamp = stamp
            require(saved.get("type") == "saved" and saved.get("name") == dest.name and saved.get("format") == ext and saved.get("bytes") == dest.stat().st_size > 0, f"Save {saved!r}")
            stage = attempt + "-persisted"
            rows = read_spacing(dest, ext, text)
            actual = values_of(rows)
            delta = [tuple(a-b for a,b in zip(x,y)) for x,y in zip(actual, previous)]
            log("persisted", case=case, attempt=attempt, previous=previous, rows=rows, delta_twips=delta, output_sha256=digest(dest))
            for i, d in enumerate(delta):
                if floor or (scope == "caret" and i):
                    require(d == (0, 0), f"floor/untouched paragraph {i} changed {d!r}")
                elif name == "ParaspaceIncrease":
                    require(d == (57, 57), f"expected exact measured pinned increase, got {d!r}")
                else:
                    require(d == (-57, -57) and all(x >= 0 for x in actual[i]),
                            f"expected exact measured pinned decrease, got {d!r}")
            require(digest(source) == original_hash, "source bytes changed")
            previous = actual
        bridge.shutdown()
        require(digest(source) == original_hash, "source changed after shutdown")
        log("pass", case=case)
        return True
    except Exception as error:
        log("fail", case=case, stage=stage, error=str(error), source_preserved=original_hash is not None and digest(source) == original_hash)
        traceback.print_exc()
        return False
    finally:
        if bridge is not None:
            bridge.close()
            (folder / "bridge-stderr.log").write_bytes(b"".join(bridge.stderr_buf))


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--repo", required=True, type=Path)
    p.add_argument("--bridge", type=Path)
    p.add_argument("--lo-program", type=Path)
    p.add_argument("--output", required=True, type=Path)
    p.add_argument("--prepare-only", action="store_true")
    p.add_argument("--expect-completion", action="store_true")
    args = p.parse_args()
    args.repo = args.repo.resolve(strict=True)
    args.output = args.output.resolve()
    args.output.mkdir(parents=True, exist_ok=False)
    common = runpy.run_path(str(args.repo / "scripts/check-bridge-align4.py"))
    Bridge = None
    if not args.prepare_only:
        require(args.expect_completion, "capability run requires explicit --expect-completion")
        require(args.bridge is not None and args.lo_program is not None, "bridge+runtime required")
        args.bridge = args.bridge.resolve(strict=True)
        args.lo_program = args.lo_program.resolve(strict=True)
        smoke = args.repo / "scripts/check-bridge-handshake.py"
        Bridge = runpy.run_path(str(smoke))["Bridge"]
        common["log"]("identity", bridge_sha256=common["digest"](args.bridge), smoke_sha256=common["digest"](smoke), libmerged_sha256=common["digest"](args.lo_program / "libmergedlo.so"), expected_completion=args.expect_completion)
    rows = [run_case(args, common, Bridge, ext, scope, name, floor)
            for ext in ("odt", "docx") for scope in ("all", "caret")
            for name, floor in ((COMMANDS[0], False), (COMMANDS[1], False), (COMMANDS[1], True))]
    common["log"]("summary", prepared_only=args.prepare_only, passed=sum(rows), total=len(rows), failed=len(rows)-sum(rows))
    return 0 if all(rows) else 1


if __name__ == "__main__":
    raise SystemExit(main())
