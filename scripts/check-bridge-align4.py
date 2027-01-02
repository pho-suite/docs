#!/usr/bin/env python3
"""Synthetic Writer ALIGN4 completion and persistence gate, not a general package parser.

Baseline leaves product commands unordered. Future --expect-completion must be
used only with an independently verified candidate bridge mapping these four
commands. No command replay, no sleep/pump/state between dispatch and Save.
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

PARAGRAPHS = (
    "PHO ALIGN ONE",
    "PHO ALIGN TWO — Xin chào",
    "PHO ALIGN THREE 12345",
)
COMMANDS = {"LeftPara": "left", "CenterPara": "center", "RightPara": "right", "JustifyPara": "justify"}
ODF = {
    "office": "{urn:oasis:names:tc:opendocument:xmlns:office:1.0}",
    "text": "{urn:oasis:names:tc:opendocument:xmlns:text:1.0}",
    "style": "{urn:oasis:names:tc:opendocument:xmlns:style:1.0}",
    "fo": "{urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0}",
}
W = "{http://schemas.openxmlformats.org/wordprocessingml/2006/main}"


def require(condition, message):
    if not condition:
        raise RuntimeError(message)


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def log(kind, **fields):
    print(json.dumps({"kind": kind, **fields}, ensure_ascii=False, sort_keys=True), flush=True)


def make_fixture(root, output, ext, start):
    """Derive synthetics from checked-in native basic-text package envelope.
    No user data. Replace only the Writer text body; no rich content retained.
    """
    template = root / "fixtures/doc-fidelity" / f"basic-text.{ext}"
    with zipfile.ZipFile(template) as original, zipfile.ZipFile(output, "w") as out:
        for info in original.infolist():
            data = original.read(info.filename)
            if ext == "odt" and info.filename == "content.xml":
                xml = data.decode("utf-8")
                require(xml.count("<office:body><office:text>") == 1 and xml.count("</office:text></office:body>") == 1, "ODT template body changed")
                lead, tail = xml.split("<office:body><office:text>", 1)
                _, end = tail.split("</office:text></office:body>", 1)
                body = "".join(f'<text:p text:style-name="Standard">{escape(p)}</text:p>' for p in PARAGRAPHS)
                data = (lead + "<office:body><office:text>" + body + "</office:text></office:body>" + end).encode()
            elif ext == "odt" and info.filename == "styles.xml":
                # The exact checked-in Standard style explicitly uses LTR and
                # logical start. Alter only its known text-align attribute.
                xml = data.decode("utf-8")
                start_tag = '<style:style style:name="Standard" style:family="paragraph"'
                require(xml.count(start_tag) == 1, "ODT Standard style not unique")
                lead, tail = xml.split(start_tag, 1)
                block, end = tail.split("</style:style>", 1)
                require(block.count('fo:text-align="start"') == 1 and 'style:writing-mode="lr-tb"' in block, "ODT explicit LTR source style changed")
                block = block.replace('fo:text-align="start"', f'fo:text-align="{start}"')
                data = (lead + start_tag + block + "</style:style>" + end).encode()
            elif ext == "docx" and info.filename == "word/document.xml":
                xml = data.decode("utf-8")
                require(xml.count("<w:body>") == 1 and xml.count("<w:sectPr>") == 1, "DOCX template body changed")
                lead, tail = xml.split("<w:body>", 1)
                _, sect = tail.split("<w:sectPr>", 1)
                body = "".join(
                    f'<w:p><w:pPr><w:bidi w:val="0"/><w:jc w:val="{start}"/></w:pPr>'
                    f'<w:r><w:t xml:space="preserve">{escape(p)}</w:t></w:r></w:p>' for p in PARAGRAPHS
                )
                data = (lead + "<w:body>" + body + "<w:sectPr>" + sect).encode()
            out.writestr(info, data)
    require(read_alignment(output, ext) == [start] * 3, f"synthetic {ext} initial style mismatch")


def unique_prop(node, tag, attr):
    if node is None:
        return None
    children = node.findall(tag)
    require(len(children) <= 1, f"ambiguous property {tag}")
    if not children:
        return None
    value = children[0].get(attr)
    require(value is not None, f"missing property value {tag}")
    return value


def resolve_odt(archive):
    office, text, style, fo = (ODF[k] for k in ("office", "text", "style", "fo"))
    content = ET.fromstring(archive.read("content.xml"))
    named = ET.fromstring(archive.read("styles.xml"))
    styles, default = {}, None
    for root in (named, content):
        for node in root.iter(style + "style"):
            if node.get(style + "family") == "paragraph":
                name = node.get(style + "name")
                require(name and name not in styles, f"ambiguous paragraph style {name!r}")
                styles[name] = node
        for node in root.iter(style + "default-style"):
            if node.get(style + "family") == "paragraph":
                require(default is None, "duplicate paragraph default")
                default = node
    def attr(node, name):
        if node is None:
            return None
        props = node.findall(style + "paragraph-properties")
        require(len(props) <= 1, "ambiguous ODT paragraph properties")
        return props[0].get(name) if props else None
    def effective(name, key):
        seen = set()
        while name:
            require(name in styles and name not in seen, f"unknown/cyclic ODT paragraph style {name!r}")
            seen.add(name)
            node = styles[name]
            value = attr(node, key)
            if value is not None:
                return value
            name = node.get(style + "parent-style-name")
        return attr(default, key)
    body = content.find(office + "body/" + office + "text")
    require(body is not None, "missing Writer body")
    direct = [p for p in body if p.tag == text + "p"]
    all_paras = [p for p in body.iter() if p.tag in (text + "p", text + "h")]
    require(direct == all_paras and len(direct) == 3, "ODT nested/changed paragraph structure")
    require(all(p.tag in (text + "p", text + "sequence-decls") for p in body), "ODT unexpected body object")
    require(tuple("".join(p.itertext()) for p in direct) == PARAGRAPHS, "ODT exact paragraph text changed")
    for p in direct:
        require(all(n is p or n.tag == text + "span" for n in p.iter()), "ODT unexpected run object")
    values = []
    for p in direct:
        name = p.get(text + "style-name")
        writing = effective(name, style + "writing-mode")
        # No direction guessing for this deliberately explicit LTR fixture.
        require(writing == "lr-tb", f"ODT effective direction not explicit LTR: {writing!r}")
        align = effective(name, fo + "text-align")
        align = {"start": "left", "end": "right"}.get(align, align)
        require(align in COMMANDS.values(), f"unsupported/absent ODT alignment {align!r}")
        values.append(align)
    return values


def resolve_docx(archive):
    body = ET.fromstring(archive.read("word/document.xml")).find(W + "body")
    require(body is not None, "missing DOCX body")
    direct = [p for p in body if p.tag == W + "p"]
    require(direct == list(body.iter(W + "p")) and len(direct) == 3, "DOCX nested/changed paragraph structure")
    require(all(p.tag in (W + "p", W + "sectPr") for p in body), "DOCX unexpected body object")
    require(tuple("".join(t.text or "" for t in p.iter(W + "t")) for p in direct) == PARAGRAPHS, "DOCX exact paragraph text changed")
    for p in direct:
        require(not any(n.tag in {W + k for k in ("br", "tab", "drawing", "object", "fldSimple", "instrText", "delText")} for n in p.iter()), "DOCX unexpected run object")
    styles, default_style, defaults = {}, None, None
    if "word/styles.xml" in archive.namelist():
        root = ET.fromstring(archive.read("word/styles.xml"))
        defaults = root.find(W + "docDefaults/" + W + "pPrDefault/" + W + "pPr")
        for node in root.findall(W + "style"):
            if node.get(W + "type") == "paragraph":
                name = node.get(W + "styleId")
                require(name and name not in styles, f"ambiguous DOCX paragraph style {name!r}")
                styles[name] = node
                if node.get(W + "default") in ("1", "true", "on"):
                    require(default_style is None, "duplicate default DOCX paragraph style")
                    default_style = name
    def property_value(props, key):
        if key == "bidi":
            rows = props.findall(W + key) if props is not None else []
            require(len(rows) <= 1, "ambiguous DOCX bidi")
            return rows[0].get(W + "val", "1") if rows else None
        return unique_prop(props, W + key, W + "val")
    def effective(p, key):
        props = p.find(W + "pPr")
        value = property_value(props, key)
        if value is not None:
            return value
        name = unique_prop(props, W + "pStyle", W + "val") or default_style
        seen = set()
        while name:
            require(name in styles and name not in seen, f"unknown/cyclic DOCX style {name!r}")
            seen.add(name)
            node = styles[name]
            value = property_value(node.find(W + "pPr"), key)
            if value is not None:
                return value
            name = unique_prop(node, W + "basedOn", W + "val")
        return property_value(defaults, key)
    values = []
    for p in direct:
        require(effective(p, "bidi") in (None, "0", "false", "off"), "DOCX paragraph not LTR")
        align = effective(p, "jc") or "left"
        align = {"start": "left", "end": "right", "both": "justify"}.get(align, align)
        require(align in COMMANDS.values(), f"unsupported DOCX alignment {align!r}")
        values.append(align)
    return values


def read_alignment(path, ext):
    with zipfile.ZipFile(path) as archive:
        require(archive.testzip() is None, "saved package CRC failure")
        return resolve_odt(archive) if ext == "odt" else resolve_docx(archive)


def accepted(bridge, request):
    reply, events, _ = bridge.request(request)
    require(reply.get("type") == "accepted", f"request refused: {request!r}: {reply!r}")
    return reply, events


def key(bridge, key_code, modifiers=0):
    receipts = []
    for event in ("key_input", "key_up"):
        reply, events = accepted(bridge, {"type": "key", "event": event, "char_code": 0, "key_code": key_code, "modifiers": modifiers})
        require(reply.get("operation") == "key", f"wrong key acknowledgement {reply!r}")
        receipts.append({"edge": event, "events": events})
    return receipts


def selection_with_events(bridge):
    reply, events, _ = bridge.request({"type": "state"})
    require(reply.get("type") == "state" and reply.get("truncated") is False and isinstance(reply.get("selection"), str),
            f"invalid selection state {reply!r}")
    return reply, events


def selection(bridge):
    reply, _ = selection_with_events(bridge)
    return reply["selection"]


def caret_paint(bridge):
    tile, events, pixels = bridge.request({"type": "paint_tile", "width": 64, "height": 64, "x_twips": 0, "y_twips": 0})
    require(tile.get("type") == "tile" and tile.get("width") == 64 and tile.get("height") == 64
            and tile.get("byte_len") == 64 * 64 * 4 and pixels is not None and len(pixels) == tile["byte_len"],
            f"caret precondition paint failed: {tile!r}")
    return events


def observe_left_collapse(bridge, first_line, left_receipts, *, report=True):
    # The exact Left pair has already been posted once. Do not repeat keys,
    # insert text, or issue formatting while observing the native selection.
    # Use only post-Left receipts; earlier Ctrl+Home/Shift+End callbacks cannot
    # establish this collapse. A subsequent non-empty selection retires the
    # earlier empty witness. The first phase always preserves the old single
    # paint+state observation, even if Left itself already emitted the event.
    require([edge["edge"] for edge in left_receipts] == ["key_input", "key_up"], "expected one exact Left pair")
    latest = None
    observations = []

    def update(events):
        nonlocal latest
        for event in events:
            if event.get("kind") == "LOK_CALLBACK_TEXT_SELECTION":
                latest = event.get("payload")

    for edge in left_receipts:
        update(edge["events"])
    for phase in range(3):
        paint_events = caret_paint(bridge)
        state, state_events = selection_with_events(bridge)
        update(paint_events)
        update(state_events)
        actual = state["selection"]
        old_first_pass = actual == "" if phase == 0 else None
        observation = {"phase": phase + 1, "paint_events": paint_events, "state_events": state_events,
                       "state": state, "latest_empty_selection_callback": latest == "", "old_first_pass": old_first_pass}
        observations.append(observation)
        if report:
            log("caret-collapse-observation", left_receipts=left_receipts if phase == 0 else [], **observation)
        require(actual in (first_line, ""), f"unexpected different text after Left: {actual!r}")
        if actual == "" and latest == "":
            return observations
    raise RuntimeError(f"fixture precondition: collapsed first-paragraph selection unconfirmed after three read-only phases: {observations!r}")


def position(bridge, scope):
    accepted(bridge, {"type": "command", "command": ".uno:SelectAll"})
    require(selection(bridge) == "\n".join(PARAGRAPHS), "fixture precondition: exact SelectAll text")
    if scope == "all":
        return
    # A genuine first-line selection is required to prove caret location, not
    # simply an empty state after an asynchronous raw-key pair. Paint only in
    # this pre-dispatch setup; never between alignment and its Save.
    home = key(bridge, 0x0404, 2)  # Ctrl+Home
    home_paint = caret_paint(bridge)
    select_line = key(bridge, 0x0405, 1)  # Shift+End
    select_paint = caret_paint(bridge)
    state, state_events = selection_with_events(bridge)
    log("caret-first-line", home_receipts=home, home_paint_events=home_paint, select_receipts=select_line,
        select_paint_events=select_paint, state_events=state_events, state=state)
    require(state["selection"] == PARAGRAPHS[0], "fixture precondition: exact first-line selection")
    left = key(bridge, 0x0402)  # exactly one Left Down/Up
    observe_left_collapse(bridge, PARAGRAPHS[0], left)


def caret_collapse_selftests():
    empty = {"kind": "LOK_CALLBACK_TEXT_SELECTION", "payload": ""}
    nonempty = {"kind": "LOK_CALLBACK_TEXT_SELECTION", "payload": "10, 10, 30, 10"}
    first = PARAGRAPHS[0]

    class Mock:
        def __init__(self, phases):
            self.phases = phases
            self.requests = []
        def request(self, message):
            self.requests.append(message["type"])
            i = (len(self.requests) - 1) // 2
            require(i < len(self.phases), "unbounded extra read-only phase")
            text, paint_events, state_events = self.phases[i]
            if message["type"] == "paint_tile":
                return {"type": "tile", "width": 64, "height": 64, "byte_len": 16384}, paint_events, bytes(16384)
            require(message["type"] == "state", "unexpected repeated input/command")
            return {"type": "state", "selection": text, "truncated": False}, state_events, None

    def test(phases, key_events, error_prefix, count):
        mock = Mock(phases)
        receipts = [{"edge": "key_input", "events": key_events}, {"edge": "key_up", "events": []}]
        # Synthetic callback rows must never appear as actual native
        # observations in the combined smoke log.
        try:
            rows = observe_left_collapse(mock, first, receipts, report=False)
        except RuntimeError as error:
            require(error_prefix is not None and str(error).startswith(error_prefix),
                    f"unexpected mock failure: {error}")
        else:
            require(error_prefix is None and len(rows) == count, "mock collapse unexpectedly accepted")
        require(mock.requests == ["paint_tile", "state"] * count, "mock phase count/input replay mismatch")

    cap_error = "fixture precondition: collapsed first-paragraph selection unconfirmed after three read-only phases:"
    test([("", [], [empty])], [], None, 1)
    test([(first, [], []), ("", [empty], [])], [], None, 2)
    test([("", [], [])], [empty], None, 1)
    test([("", [], [])] * 3, [], cap_error, 3)  # empty text alone not proof
    test([(first, [], [])] * 3, [empty], cap_error, 3)  # stale nonempty state
    test([("unexpected", [], [empty])], [], "unexpected different text after Left:", 1)
    test([("", [], [nonempty]), ("", [], []), ("", [], [])], [empty], cap_error, 3)  # later nonempty invalidates
    log("caret-collapse-selftests", passed=7, synthetic=True)


def run_case(args, Bridge, ext, scope, name, wanted):
    case = f"{ext}-{scope}-{name}"
    folder = args.output / case
    session, profile = folder / "session", folder / "profile"
    session.mkdir(parents=True, exist_ok=False)
    source = session / ("source." + ext)
    start = "center" if wanted == "left" else "left"
    make_fixture(args.repo, source, ext, start)
    original_hash = digest(source)
    bridge = None
    command = ".uno:" + name
    stage = "open"
    try:
        bridge = Bridge(args.bridge, args.lo_program, session, profile)
        hello, _, _ = bridge.request({"type": "hello", "protocol": 1, "client": "pho-docs-align4-private"})
        require(hello.get("type") == "hello", f"hello refused {hello!r}")
        opened, _, _ = bridge.request({"type": "open", "name": source.name})
        require(opened.get("type") == "document_opened", f"open refused {opened!r}")
        log("opened", case=case, source_sha256=original_hash, hello=hello, opened=opened)
        expected = [wanted] * 3 if scope == "all" else [wanted, start, start]
        last_stamp = -1
        for attempt in ("changed", "repeat"):
            stage = attempt + "-selection-precondition"
            position(bridge, scope)
            last_stamp = max(last_stamp, bridge.last_ordered_stamp)
            stage = attempt + "-command"
            before = time.monotonic_ns() // 1000
            reply, events = accepted(bridge, {"type": "command", "command": command})
            after = time.monotonic_ns() // 1000
            # Save immediately as the next request. Do not inspect state, paint,
            # rerun the command or delay in between.
            stage = attempt + "-save"
            dest = session / (attempt + "." + ext)
            saved, save_events, _ = bridge.request({"type": "save", "name": dest.name, "format": ext})
            receipt_rows = [json.loads(e["payload"]) for e in events if e.get("kind") == "LOK_CALLBACK_UNO_COMMAND_RESULT"]
            matching = [r for r in receipt_rows if r.get("commandName") == command]
            log("receipt", case=case, attempt=attempt, command=command, reply=reply, before=before, after=after,
                receipts=receipt_rows, after_save_receipts=[e for e in save_events if e.get("kind") == "LOK_CALLBACK_UNO_COMMAND_RESULT"], saved=saved)
            require(reply.get("operation") == command, f"accepted operation mismatch {reply!r}")
            if args.expect_completion:
                require(len(matching) == 1, f"exact matching completion count = {len(matching)}")
                stamp = matching[0].get("startUnixTimeMics")
                require(type(stamp) is int and before <= stamp <= after and stamp > last_stamp, f"stale/nonmonotonic receipt {matching[0]!r}")
                require("success" not in matching[0] or type(matching[0]["success"]) is bool, "malformed receipt success field")
                last_stamp = stamp
            require(saved.get("type") == "saved" and saved.get("name") == dest.name and saved.get("format") == ext,
                    f"save receipt mismatch {saved!r}")
            require(dest.is_file() and saved.get("bytes") == dest.stat().st_size > 0, "save receipt size mismatch")
            stage = attempt + "-persisted"
            actual = read_alignment(dest, ext)
            log("persisted", case=case, attempt=attempt, actual=actual, expected=expected, output_sha256=digest(dest))
            require(actual == expected, f"effective alignment {actual!r} != {expected!r}")
            require(digest(source) == original_hash, "source bytes changed")
        stage = "shutdown"
        bridge.shutdown()
        require(digest(source) == original_hash, "source bytes changed after shutdown")
        log("pass", case=case)
        return True
    except Exception as error:
        log("fail", case=case, stage=stage, error=str(error), source_preserved=source.is_file() and digest(source) == original_hash)
        traceback.print_exc()
        return False
    finally:
        if bridge is not None:
            bridge.close()
            # Private synthetic process artifacts only; preserve first stderr.
            (folder / "bridge-stderr.log").write_bytes(b"".join(bridge.stderr_buf))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--repo", type=Path, required=True)
    parser.add_argument("--bridge", type=Path, required=True)
    parser.add_argument("--lo-program", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--expect-completion", action="store_true")
    parser.add_argument("--format", choices=("odt", "docx"), action="append")
    parser.add_argument("--scope", choices=("all", "caret"), action="append")
    parser.add_argument("--command", choices=COMMANDS, action="append")
    args = parser.parse_args()
    caret_collapse_selftests()  # once in this normal ALIGN4 process, never on imports
    args.repo = args.repo.resolve(strict=True)
    args.bridge = args.bridge.resolve(strict=True)
    args.lo_program = args.lo_program.resolve(strict=True)
    args.output = args.output.resolve()
    args.output.mkdir(parents=True, exist_ok=False)  # never overwrite first evidence
    smoke = args.repo / "scripts/check-bridge-handshake.py"
    Bridge = runpy.run_path(str(smoke))["Bridge"]
    log("identity", bridge_sha256=digest(args.bridge), smoke_sha256=digest(smoke),
        lo_program=str(args.lo_program), libmerged_sha256=digest(args.lo_program / "libmergedlo.so"),
        expected_completion=args.expect_completion)
    results = []
    for ext in args.format or ("odt", "docx"):
        for scope in args.scope or ("all", "caret"):
            for name in args.command or COMMANDS:
                results.append(run_case(args, Bridge, ext, scope, name, COMMANDS[name]))
    log("summary", passed=sum(results), total=len(results), failed=len(results) - sum(results))
    return 0 if all(results) else 1


if __name__ == "__main__":
    raise SystemExit(main())
