#!/usr/bin/env python3
"""Smoke/integration tests for the C++ LOK bridge against the pinned cache."""
import hashlib
import json
import os
import re
import runpy
import selectors
import shutil
import struct
import subprocess
import sys
import tempfile
import threading
import time
import zipfile
import xml.etree.ElementTree as ET
from pathlib import Path

DEADLINE_SECONDS = 25.0
SAMPLE_FILES = {
    "source.odt": "hello.odt",
    "source.docx": "hello.docx",
    "source.rtf": "hello.rtf",
    "source.txt": "hello.txt",
}


ROUNDTRIP_MARKER = "PHO-SMOKE-EDIT xin chào"
ROUNDTRIP_SOURCE_PARAGRAPHS = {
    "odt": ["PHO Docs P0 sample", "Hello LibreOfficeKit — tiếng Việt: Xin chào!", "Second paragraph with numbers 12345 and punctuation."],
    "docx": ["PHO Docs P0 sample", "Hello LibreOfficeKit - tiếng Việt: Xin chào!", "Second paragraph with numbers 12345 and punctuation."],
    "rtf": ["PHO Docs P0 sample", "Hello LibreOfficeKit - tieng Viet: Xin chao!", "Second paragraph with numbers 12345 and punctuation."],
    "txt": ["PHO Docs P0 sample", "", "Hello LibreOfficeKit — tiếng Việt: Xin chào!", "Second paragraph with numbers 12345 and punctuation."],
}
CARET_CALLBACKS = {
    "LOK_CALLBACK_INVALIDATE_VISIBLE_CURSOR",
    "LOK_CALLBACK_TEXT_SELECTION",
    "LOK_CALLBACK_TEXT_SELECTION_START",
    "LOK_CALLBACK_TEXT_SELECTION_END",
}


def callback_kinds_by_request(observations):
    return {label: [event.get("kind") for event in events if event.get("type") == "callback"] for label, events in observations}


def saw_caret_callback(observations):
    return any(kind in CARET_CALLBACKS for kinds in callback_kinds_by_request(observations).values() for kind in kinds)


def roundtrip_expected(ext):
    paragraphs = ROUNDTRIP_SOURCE_PARAGRAPHS[ext]
    if ROUNDTRIP_MARKER in "\n".join(paragraphs):
        raise RuntimeError(f"roundtrip marker is already present in {ext} source expectation")
    return [ROUNDTRIP_MARKER + paragraphs[0], *paragraphs[1:]]


def decoded_package_paragraphs(path, ext):
    # These are the deliberately simple, known synthetic fixtures, not a general
    # document parser. Preserve paragraph boundaries and ODT heading structure.
    with zipfile.ZipFile(path) as archive:
        if ext == "docx":
            ns = "{http://schemas.openxmlformats.org/wordprocessingml/2006/main}"
            body = ET.fromstring(archive.read("word/document.xml")).find(ns + "body")
            paragraphs = [p for p in body if p.tag == ns + "p"]
            texts = ["".join(t.text or "" for t in p.iter(ns + "t")) for p in paragraphs]
            return texts, ["p"] * len(paragraphs), sum(1 for _ in body.iter(ns + "tbl"))
        office = "{urn:oasis:names:tc:opendocument:xmlns:office:1.0}"
        text = "{urn:oasis:names:tc:opendocument:xmlns:text:1.0}"
        table = "{urn:oasis:names:tc:opendocument:xmlns:table:1.0}"
        body = ET.fromstring(archive.read("content.xml")).find(office + "body/" + office + "text")
        paragraphs = [p for p in body if p.tag in (text + "h", text + "p")]
        return ["".join(p.itertext()) for p in paragraphs], [(p.tag, p.get(text + "outline-level")) for p in paragraphs], sum(1 for _ in body.iter(table + "table"))


def has_rtf_roundtrip_marker(data):
    """Fixture-specific independent marker witness, not a general RTF parser."""
    # Writer emits \u224 plus one ANSI fallback byte for à. Accept the
    # equivalent escaped/literal single-byte variants of this exact prefix.
    prefix = rb"PHO-SMOKE-EDIT xin ch(?:\\u224(?:\\'[eE]0|\?)|\\'[eE]0|\xe0)oPHO Docs P0 sample"
    return data.count(b"PHO-SMOKE-EDIT") == 1 and re.search(prefix, data) is not None


def verify_roundtrip_artifact(source, output, ext, source_bytes):
    if ROUNDTRIP_MARKER.encode("utf-8") in source_bytes:
        raise RuntimeError(f"roundtrip marker is already present in {ext} source bytes")
    expected = roundtrip_expected(ext)
    if ext in ("docx", "odt"):
        original, original_structure, original_tables = decoded_package_paragraphs(source, ext)
        if original != ROUNDTRIP_SOURCE_PARAGRAPHS[ext]:
            raise RuntimeError(f"roundtrip {ext} source paragraphs changed: {original!r}")
        actual, actual_structure, actual_tables = decoded_package_paragraphs(output, ext)
        if actual != expected or actual_structure != original_structure or actual_tables != original_tables:
            raise RuntimeError(f"roundtrip {ext} persisted content/structure mismatch: paragraphs={actual!r}, structure={actual_structure!r}, tables={actual_tables}")
    elif ext == "txt":
        if source_bytes.decode("utf-8").splitlines() != ROUNDTRIP_SOURCE_PARAGRAPHS[ext]:
            raise RuntimeError("roundtrip txt source paragraphs changed")
        # The pinned TXT exporter emits one UTF-8 BOM; preserve every other byte,
        # including blank paragraphs and the final newline of this fixture.
        expected_bytes = b"\xef\xbb\xbf" + ROUNDTRIP_MARKER.encode("utf-8") + source_bytes
        if output.read_bytes() != expected_bytes:
            raise RuntimeError("roundtrip txt persisted bytes mismatch")
    else:
        # This encoded fixture prefix is independent of the strict fresh native
        # selection below, which still verifies every decoded paragraph.
        payload = output.read_bytes()
        if not payload.startswith(b"{\\rtf1"):
            raise RuntimeError("roundtrip RTF header missing")
        if b"PHO-SMOKE-EDIT" in source_bytes:
            raise RuntimeError("roundtrip RTF marker already present in source fixture")
        if not has_rtf_roundtrip_marker(payload):
            raise RuntimeError("roundtrip RTF persisted exact marker missing or duplicated")


def verify_roundtrip_selection(reply, ext):
    expected = "\n".join(roundtrip_expected(ext))
    if reply.get("type") != "state" or reply.get("truncated") is not False or reply.get("selection") != expected:
        raise RuntimeError(f"roundtrip {ext} native selection mismatch (persisted artifact checked separately): {reply}")


def observation_self_test():
    # Earlier input replies must not be lost just because a later mouse reply is empty.
    earlier = [{"type": "callback", "kind": "LOK_CALLBACK_TEXT_SELECTION_END"}]
    if not saw_caret_callback([("key", earlier), ("end", []), ("mouse", [])]):
        raise RuntimeError("observer lost an earlier genuine callback")
    if saw_caret_callback([("input", [{"type": "not_callback", "kind": "LOK_CALLBACK_TEXT_SELECTION_END"}]), ("mouse", [])]):
        raise RuntimeError("observer accepted a non-callback event")
    rtf_marker = rb"PHO-SMOKE-EDIT xin ch\u224\'e0oPHO Docs P0 sample"
    for valid in (rtf_marker, rb"PHO-SMOKE-EDIT xin ch\u224?oPHO Docs P0 sample",
                  rb"PHO-SMOKE-EDIT xin ch\'E0oPHO Docs P0 sample",
                  b"PHO-SMOKE-EDIT xin ch\xe0oPHO Docs P0 sample"):
        if not has_rtf_roundtrip_marker(valid):
            raise RuntimeError("observer rejected exact encoded RTF marker")
    for invalid in (b"Xin chao!", b"PHO-SMOKE-EDIT xin chaoPHO Docs P0 sample",
                    rtf_marker + rtf_marker, rtf_marker.replace(b"P0 sample", b"P0")):
        if has_rtf_roundtrip_marker(invalid):
            raise RuntimeError("observer accepted invalid or duplicate encoded RTF marker")
    for ext, paragraphs in ROUNDTRIP_SOURCE_PARAGRAPHS.items():
        expected = "\n".join(roundtrip_expected(ext))
        verify_roundtrip_selection({"type": "state", "selection": expected, "truncated": False}, ext)
        for invalid in ("\n".join(paragraphs), ROUNDTRIP_MARKER, expected + ROUNDTRIP_MARKER):
            try:
                verify_roundtrip_selection({"type": "state", "selection": invalid, "truncated": False}, ext)
            except RuntimeError:
                pass
            else:
                raise RuntimeError(f"observer accepted missing, lost, or duplicate {ext} marker/content")


def read_exact(fd, count, deadline):
    data = b""
    with selectors.DefaultSelector() as selector:
        selector.register(fd, selectors.EVENT_READ)
        while len(data) < count:
            remaining = deadline - time.monotonic()
            if remaining <= 0:
                raise TimeoutError("bridge reply timed out")
            if not selector.select(remaining):
                raise TimeoutError("bridge reply timed out")
            chunk = os.read(fd, count - len(data))
            if not chunk:
                raise RuntimeError("bridge closed before reply")
            data += chunk
    return data


class Bridge:
    def __init__(self, bridge, lo_program, session, profile):
        prefix = lo_program.parent
        env = {
            "PATH": os.environ.get("PATH", ""),
            # LibreOffice's own teardown allocates after destroy; this smoke checks our protocol,
            # so LSan reports on the third-party runtime are disabled for this subprocess only.
            "HOME": str(session),
            "TMPDIR": str(session),
            "SAL_NON_APPLICATION_FONT_USE": "1",
            "FONTCONFIG_FILE": str(prefix / "share/fonts/pho-fonts.conf"),
            "ASAN_OPTIONS": "detect_leaks=0",
        }
        if sys.platform.startswith("linux"):
            env["PHO_DOCS_SANDBOX"] = "required"
            env["PHO_DOCS_MAX_FILE_BYTES"] = str(1024 * 1024 * 1024)
        profile.mkdir(parents=True, exist_ok=True)
        self.bridge = bridge
        self.lo_program = lo_program
        self.profile = profile
        self.proc = subprocess.Popen(
            [str(bridge), "--lo-program", str(lo_program), "--session-dir", str(session), f"-env:UserInstallation={profile.resolve().as_uri()}"],
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            env=env,
        )
        self.stderr_buf = []
        self.last_ordered_stamp = -1
        threading.Thread(target=lambda: self.stderr_buf.append(self.proc.stderr.read()), daemon=True).start()

    def send(self, message):
        payload = json.dumps(message, separators=(",", ":")).encode("utf-8")
        self.proc.stdin.write(struct.pack(">I", len(payload) + 1) + b"\x01" + payload)
        self.proc.stdin.flush()

    def read_frame(self):
        deadline = time.monotonic() + DEADLINE_SECONDS
        header = read_exact(self.proc.stdout.fileno(), 4, deadline)
        length = struct.unpack(">I", header)[0]
        if length == 0 or length > 16 * 1024 * 1024:
            raise RuntimeError(f"invalid frame length {length}")
        body = read_exact(self.proc.stdout.fileno(), length, deadline)
        return body[0], body[1:]

    def request(self, message):
        self.last_request = message
        self.send(message)
        events = []
        while True:
            try:
                kind, body = self.read_frame()
            except Exception as error:
                tail = b"".join(self.stderr_buf).decode(errors="replace")[-800:]
                raise RuntimeError(f"{error} during request {message}; bridge rc={self.proc.poll()} stderr={tail!r}") from error
            if kind == 2:
                events.append(json.loads(body))
                continue
            if kind != 1:
                raise RuntimeError(f"unexpected frame kind {kind}")
            reply = json.loads(body)
            ordered = {".uno:ExecuteSearch", ".uno:SelectAll", ".uno:Undo", ".uno:Redo", ".uno:CharBackColor", ".uno:AttributePageSize", ".uno:Orientation", ".uno:DefaultBullet", ".uno:InsertPagebreak", ".uno:InsertTable", ".uno:SpacePara1", ".uno:SpacePara115", ".uno:SpacePara15", ".uno:SpacePara2", ".uno:LeftPara", ".uno:CenterPara", ".uno:RightPara", ".uno:JustifyPara", ".uno:StyleApply", ".uno:ParaspaceIncrease", ".uno:ParaspaceDecrease"}
            command = message.get("command")
            if message.get("type") == "command" and command in ordered and reply.get("type") == "accepted":
                matching = [json.loads(event["payload"]) for event in events if event.get("kind") == "LOK_CALLBACK_UNO_COMMAND_RESULT"]
                matching = [receipt for receipt in matching if receipt.get("commandName") == command]
                if len(matching) != 1:
                    raise RuntimeError(f"{command} did not complete before its accepted acknowledgement: {matching}")
                if command in (".uno:DefaultBullet", ".uno:InsertPagebreak", ".uno:InsertTable", ".uno:SpacePara1", ".uno:SpacePara115", ".uno:SpacePara15", ".uno:SpacePara2", ".uno:LeftPara", ".uno:CenterPara", ".uno:RightPara", ".uno:JustifyPara", ".uno:StyleApply", ".uno:ParaspaceIncrease", ".uno:ParaspaceDecrease") and reply.get("operation") != command:
                    raise RuntimeError(f"{command} accepted operation did not match its unique completion receipt")
                stamp = matching[0].get("startUnixTimeMics")
                if type(stamp) is not int or stamp <= self.last_ordered_stamp:
                    raise RuntimeError(f"{command} receipt was not unique and increasing")
                self.last_ordered_stamp = stamp
            if reply.get("type") == "tile":
                kind, pixels = self.read_frame()
                if kind != 3:
                    raise RuntimeError("tile bytes frame missing")
                return reply, events, pixels
            return reply, events, None

    def close(self):
        try:
            if self.proc.poll() is None:
                self.proc.kill()
            self.proc.wait(timeout=5)
        except Exception:
            pass

    def shutdown(self):
        self.send({"type": "shutdown"})
        events = []
        while True:
            kind, body = self.read_frame()
            if kind == 2:
                events.append(json.loads(body))
                continue
            reply = json.loads(body)
            if reply.get("type") != "bye":
                raise RuntimeError(f"unexpected shutdown reply: {reply}")
            break
        self.proc.stdin.close()
        # CI's ASan LOK teardown can exceed 30s under load after a large smoke session; still fail on a real hang.
        rc = self.proc.wait(timeout=60.0)
        if rc != 0:
            raise RuntimeError(f"bridge exited {rc}: {b''.join(self.stderr_buf).decode(errors='replace')[:1000]}")


def expect_error(bridge, request, expected_code):
    reply, events, _ = bridge.request(request)
    if reply.get("type") != "error" or reply.get("code") != expected_code:
        raise RuntimeError(f"expected error {expected_code}, got {reply}")
    return events


def run_handshake_and_open(bridge_bin, lo_program, session, tmp):
    opened = 0
    for index, session_name in enumerate(SAMPLE_FILES):
        if not (session / session_name).is_file():
            raise RuntimeError(f"missing sample file {session_name}")
        bridge = Bridge(bridge_bin, lo_program, session, tmp / f"profile-open-{index}")
        try:
            reply, _, _ = bridge.request({"type": "hello", "protocol": 1, "client": "pho-docs-smoke/0.1.0"})
            if reply.get("type") != "hello" or reply.get("protocol") != 1 or reply.get("lok_ready") is not True:
                raise RuntimeError(f"unexpected hello: {reply}")
            if not reply.get("build_id") or not reply.get("product"):
                raise RuntimeError(f"missing identity fields: {reply}")
            reply, _, _ = bridge.request({"type": "open", "name": session_name})
            if reply.get("type") != "document_opened" or reply.get("width_twips", 0) <= 0 or reply.get("height_twips", 0) <= 0:
                raise RuntimeError(f"open failed for {session_name}: {reply}")
            if reply.get("tile_mode") not in (0, 1):
                raise RuntimeError(f"unexpected tile mode: {reply}")
            tile, _, pixels = bridge.request({"type": "paint_tile", "width": 128, "height": 128, "x_twips": 0, "y_twips": 0})
            if tile.get("type") != "tile" or len(pixels or b"") != tile.get("byte_len", -1) or not any(pixels or b""):
                raise RuntimeError(f"tile failed for {session_name}: {tile}")
            ext = session_name.rsplit(".", 1)[1]
            source = session / session_name
            source_bytes = source.read_bytes()
            if ROUNDTRIP_MARKER.encode("utf-8") in source_bytes:
                raise RuntimeError(f"roundtrip marker is already present in {ext} source bytes")
            roundtrip_expected(ext)
            # Native no-history Undo/Redo legitimately report success:false.
            # Their completion receipt orders state without treating the flag as proof.
            for command in (".uno:Undo", ".uno:Redo"):
                reply, _, _ = bridge.request({"type": "command", "command": command})
                if reply.get("type") != "accepted":
                    raise RuntimeError(f"fresh {ext} {command} was not accepted: {reply}")
            if (session / session_name).read_bytes() != source_bytes:
                raise RuntimeError(f"fresh {ext} no-history commands modified the source")
            edit_observations = []
            reply, events, _ = bridge.request({"type": "ext_text_input", "event": "input", "text": ROUNDTRIP_MARKER})
            edit_observations.append(("input", events))
            if reply.get("type") != "accepted":
                raise RuntimeError(f"edit failed for {session_name}: {reply}")
            reply, events, _ = bridge.request({"type": "ext_text_input", "event": "end", "text": ""})
            edit_observations.append(("end", events))
            if reply.get("type") != "accepted":
                raise RuntimeError(f"edit end failed for {session_name}: {reply}")
            out_name = f"roundtrip.{ext}"
            reply, events, _ = bridge.request({"type": "save", "name": out_name, "format": ext})
            edit_observations.append(("save", events))
            if reply.get("type") != "saved" or reply.get("bytes", 0) <= 0:
                raise RuntimeError(f"save {ext} failed: {reply}")
            if source.read_bytes() != source_bytes:
                raise RuntimeError(f"source {session_name} was modified by bridge edit/save")
            bridge.shutdown()
            output = session / out_name
            try:
                verify_roundtrip_artifact(source, output, ext, source_bytes)
            except RuntimeError as error:
                raise RuntimeError(f"{error}; edit callbacks={callback_kinds_by_request(edit_observations)}") from error
            output_digest = hashlib.sha256(output.read_bytes()).digest()
        finally:
            bridge.close()

        verify = Bridge(bridge_bin, lo_program, session, tmp / f"profile-verify-{index}")
        try:
            reply, _, _ = verify.request({"type": "hello", "protocol": 1, "client": "pho-docs-smoke/0.1.0"})
            if reply.get("type") != "hello":
                raise RuntimeError(f"verify hello failed: {reply}")
            reply, _, _ = verify.request({"type": "open", "name": f"roundtrip.{ext}"})
            if reply.get("type") != "document_opened":
                raise RuntimeError(f"reopen {ext} failed: {reply}")
            reply, events, _ = verify.request({"type": "command", "command": ".uno:SelectAll"})
            verify_observations = [("select-all", events)]
            if reply.get("type") != "accepted" or reply.get("operation") != ".uno:SelectAll":
                raise RuntimeError(f"verify select-all {ext} failed: {reply}")
            reply, events, _ = verify.request({"type": "state"})
            verify_observations.append(("state", events))
            try:
                verify_roundtrip_selection(reply, ext)
            except RuntimeError as error:
                raise RuntimeError(f"{error}; reopen callbacks={callback_kinds_by_request(verify_observations)}") from error
            verify.shutdown()
            if source.read_bytes() != source_bytes or hashlib.sha256(output.read_bytes()).digest() != output_digest:
                raise RuntimeError(f"roundtrip {ext} source/output modified during reopen")
        finally:
            verify.close()
        opened += 1
    return opened


def run_pointer_selection_test(bridge_bin, lo_program, session, tmp):
    # Logical primary pointer, not SelectAll, on the known bundled DOCX.
    source = session / "source.docx"
    original = source.read_bytes()
    bridge = Bridge(bridge_bin, lo_program, session, tmp / "profile-pointer-selection")
    try:
        reply, _, _ = bridge.request({"type": "hello", "protocol": 1, "client": "pho-docs-pointer-smoke"})
        if reply.get("type") != "hello":
            raise RuntimeError(f"pointer hello failed: {reply}")
        reply, _, _ = bridge.request({"type": "open", "name": source.name})
        if reply.get("type") != "document_opened":
            raise RuntimeError(f"pointer open failed: {reply}")

        def pump():
            return bridge.request({"type": "paint_tile", "width": 64, "height": 64, "x_twips": 0, "y_twips": 0})[1]

        def primary(event, x):
            reply, events, _ = bridge.request({"type": "mouse", "event": event, "x": x, "y": 1800, "count": 1, "button": 0, "modifiers": 0})
            if reply.get("type") != "accepted":
                raise RuntimeError(f"pointer {event} failed: {reply}")
            return events + pump()

        pump()
        seen = set()
        for event, x in (("button_down", 1750), ("move", 2300), ("move", 3600), ("button_up", 3600)):
            seen.update(e.get("kind") for e in primary(event, x) if e.get("type") == "callback")
        reply, events, _ = bridge.request({"type": "state"})
        seen.update(e.get("kind") for e in events)
        if reply.get("selection") != "PHO Docs P0 sample" or "LOK_CALLBACK_TEXT_SELECTION" not in seen:
            raise RuntimeError(f"real pointer drag did not select the expected sample text; callbacks={seen}")
        primary("button_down", 1750)
        primary("button_up", 1750)
        reply, _, _ = bridge.request({"type": "state"})
        if reply.get("type") != "state" or reply.get("selection") != "":
            raise RuntimeError("real pointer caret did not clear the sample text selection")
        # The same logical-index allowlist remains enforced.
        for button in (1, 2):
            reply, _, _ = bridge.request({"type": "mouse", "event": "move", "x": 1750, "y": 1800, "count": 1, "button": button, "modifiers": 0})
            if reply.get("type") != "accepted":
                raise RuntimeError(f"approved logical mouse button {button} rejected: {reply}")
        for bad in (-1, 3, 4):
            expect_error(bridge, {"type": "mouse", "event": "move", "x": 1750, "y": 1800, "count": 1, "button": bad, "modifiers": 0}, "bad_mouse_event")
        bridge.shutdown()
    finally:
        bridge.close()
    if source.read_bytes() != original:
        raise RuntimeError("pointer-only selection modified original sample")


def run_graphic_selection_test(bridge_bin, lo_program, session, tmp):
    # Original generated picture, isolated native fixture; no OS clipboard.
    import zlib
    def png_chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data) & 0xffffffff)
    png = b"\x89PNG\r\n\x1a\n" + png_chunk(b"IHDR", struct.pack(">IIBBBBB", 240, 120, 8, 2, 0, 0, 0))
    png += png_chunk(b"IDAT", zlib.compress((b"\x00" + b"\xff\x00\xff" * 240) * 120)) + png_chunk(b"IEND", b"")
    case = tmp / "graphic-selection-session"
    case.mkdir()
    source = case / "source.odt"
    original = (session / "source.odt").read_bytes()
    source.write_bytes(original)
    image = case / "image-1.png"
    image.write_bytes(png)
    profile = tmp / "profile-graphic-create"
    bridge = Bridge(bridge_bin, lo_program, case, profile)
    try:
        reply, _, _ = bridge.request({"type": "hello", "protocol": 1, "client": "pho-docs-graphic-smoke"})
        if reply.get("type") != "hello":
            raise RuntimeError("graphic fixture hello failed")
        reply, _, _ = bridge.request({"type": "open", "name": source.name})
        if reply.get("type") != "document_opened":
            raise RuntimeError("graphic fixture open failed")
        args = json.dumps({"FileName": {"type": "string", "value": str(image)}}, separators=(",", ":"))
        reply, _, _ = bridge.request({"type": "command", "command": ".uno:InsertGraphic", "args": args})
        if reply.get("type") != "accepted":
            raise RuntimeError("graphic fixture insert failed")
        reply, _, _ = bridge.request({"type": "save", "name": "graphic.odt", "format": "odt"})
        if reply.get("type") != "saved":
            raise RuntimeError("graphic fixture save failed")
        bridge.shutdown()
    finally:
        bridge.close()

    fixture = case / "graphic.odt"
    fixture_bytes = fixture.read_bytes()
    with zipfile.ZipFile(fixture) as package:
        pictures = [name for name in package.namelist() if name.startswith("Pictures/") and not name.endswith("/")]
        if package.read("content.xml").count(b"<draw:image") != 1 or len(pictures) != 1:
            raise RuntimeError("graphic fixture must contain one native image")
    bridge = Bridge(bridge_bin, lo_program, case, tmp / "profile-graphic-selection")
    try:
        reply, _, _ = bridge.request({"type": "hello", "protocol": 1, "client": "pho-docs-graphic-select"})
        if reply.get("type") != "hello":
            raise RuntimeError("graphic selection hello failed")
        reply, _, _ = bridge.request({"type": "open", "name": fixture.name})
        if reply.get("type") != "document_opened":
            raise RuntimeError("graphic selection open failed")
        w, h = min((reply["width_twips"] + 14) // 15, 1024), min((reply["height_twips"] + 14) // 15, 1024)
        paint = {"type": "paint_tile", "width": w, "height": h, "x_twips": 0, "y_twips": 0}
        reply, _, pixels = bridge.request(paint)
        if reply.get("type") != "tile" or len(pixels) != w * h * 4:
            raise RuntimeError("graphic selection tile failed")
        # Find actual generated magenta content in native RGBA/BGRA tile.
        points = [(i // 4 % w, i // 4 // w) for i in range(0, len(pixels), 4)
                  if pixels[i] >= 240 and pixels[i+1] <= 20 and pixels[i+2] >= 240 and pixels[i+3] >= 220]
        if len(points) < 1000:
            raise RuntimeError("native generated picture is not visible")
        x = (min(p[0] for p in points) + max(p[0] for p in points)) * 15 // 2
        y = (min(p[1] for p in points) + max(p[1] for p in points)) * 15 // 2
        observed = []
        for event in ("button_down", "button_up"):
            reply, events, _ = bridge.request({"type": "mouse", "event": event, "x": x, "y": y, "count": 1, "button": 0, "modifiers": 0})
            if reply.get("type") != "accepted":
                raise RuntimeError(f"graphic click {event} failed")
            observed.extend(events)
        reply, events, _ = bridge.request({"type": "state"})
        observed.extend(events)
        _, events, _ = bridge.request(paint)
        observed.extend(events)
        reply, events, _ = bridge.request({"type": "state"})
        observed.extend(events)
        graphic_receipts = [e.get("payload", "") for e in observed if e.get("kind") == "LOK_CALLBACK_GRAPHIC_SELECTION"]
        if not graphic_receipts or "isWriterGraphic" not in graphic_receipts[-1] or reply.get("type") != "state" or reply.get("selection") != "":
            raise RuntimeError("real logical picture click must select a native graphic with no plaintext")
        bridge.shutdown()
    finally:
        bridge.close()
    if source.read_bytes() != original or fixture.read_bytes() != fixture_bytes or image.read_bytes() != png:
        raise RuntimeError("pointer-only graphic selection modified a synthetic source")


def run_selected_right_test(bridge_bin, lo_program, session, tmp):
    # Native selected-text Right then immediate committed input. Preserve the
    # original synthetic package, and verify actual saved content plus a fresh
    # reopen, not just the asynchronous raw-key acknowledgement.
    source = session / "source.odt"
    original_bytes = source.read_bytes()
    original, shape, tables = decoded_package_paragraphs(source, "odt")
    marker = "PHO-RIGHT-APPEND-UNIQUE"
    assert marker not in "".join(original)
    expected = [*original[:-1], original[-1] + marker]

    def accepted(bridge, request):
        reply, events, _ = bridge.request(request)
        if reply.get("type") != "accepted":
            raise RuntimeError(f"selected Right operation refused: {request.get('type')}, {reply}")
        return events

    def open_document(bridge, name):
        reply, _, _ = bridge.request({"type": "hello", "protocol": 1, "client": "pho-docs-right-collapse"})
        if reply.get("type") != "hello":
            raise RuntimeError(f"selected Right hello failed: {reply}")
        reply, _, _ = bridge.request({"type": "open", "name": name})
        if reply.get("type") != "document_opened":
            raise RuntimeError(f"selected Right open failed: {reply}")

    def select_all(bridge):
        accepted(bridge, {"type": "command", "command": ".uno:SelectAll"})
        reply, _, _ = bridge.request({"type": "state"})
        if reply.get("type") != "state" or reply.get("truncated") is not False:
            raise RuntimeError(f"selected Right state was not complete text: {reply.get('type')}")
        return reply.get("selection")

    def save(bridge, name):
        reply, _, _ = bridge.request({"type": "save", "name": name, "format": "odt"})
        if reply.get("type") != "saved" or reply.get("bytes", 0) <= 0:
            raise RuntimeError(f"selected Right save failed: {reply}")

    bridge = Bridge(bridge_bin, lo_program, session, tmp / "profile-right-collapse")
    try:
        open_document(bridge, "source.odt")
        if select_all(bridge) != "\n".join(original):
            raise RuntimeError("selected Right fixture text differs")
        key_events = []
        for event in ("key_input", "key_up"):
            key_events.extend(accepted(bridge, {"type": "key", "event": event, "char_code": 0, "key_code": 0x0403, "modifiers": 0}))
        # No additional state query, pump, sleep or retry before committed text.
        input_events = accepted(bridge, {"type": "ext_text_input", "event": "input", "text": marker})
        accepted(bridge, {"type": "ext_text_input", "event": "end", "text": ""})
        if not any(e.get("kind") == "LOK_CALLBACK_TEXT_SELECTION" and e.get("payload") == "" for e in key_events + input_events):
            raise RuntimeError("selected Right native empty selection callback missing")
        save(bridge, "right-appended.odt")
        bridge.shutdown()
    finally:
        bridge.close()
    appended = session / "right-appended.odt"
    if decoded_package_paragraphs(appended, "odt") != (expected, shape, tables):
        raise RuntimeError("selected Right edit did not preserve original paragraphs and structure")

    verify = Bridge(bridge_bin, lo_program, session, tmp / "profile-right-reopen")
    try:
        open_document(verify, "right-appended.odt")
        if select_all(verify) != "\n".join(expected):
            raise RuntimeError("selected Right persisted edit differs on reopen")
        # Explicit whole-document selection replacement is deliberate and
        # must not be globally blocked by a narrow Right guard.
        deliberate = "PHO-DELIBERATE-SELECTION-REPLACE"
        accepted(verify, {"type": "ext_text_input", "event": "input", "text": deliberate})
        accepted(verify, {"type": "ext_text_input", "event": "end", "text": ""})
        save(verify, "right-deliberate.odt")
        verify.shutdown()
    finally:
        verify.close()
    deliberate_text, _, _ = decoded_package_paragraphs(session / "right-deliberate.odt", "odt")
    if deliberate_text != [deliberate] or source.read_bytes() != original_bytes:
        raise RuntimeError("explicit selection replacement failed or original source changed")


def run_page_geometry_test(bridge_bin, lo_program, session, tmp):
    fixtures = Path(__file__).resolve().parent.parent / "fixtures" / "doc-fidelity"
    def page(x, y, width, height):
        return {"x": x, "y": y, "width": width, "height": height}

    portrait = page(284, 284, 11906, 16838)
    landscape = page(284, 17406, 16838, 11906)
    third = page(284, 29596, 16838, 11906)
    baseline = {"width_twips": 17406, "height_twips": 41786, "pages": [portrait, landscape, third]}
    for extension in ("docx", "odt"):
        name = f"geometry.{extension}"
        source = fixtures / f"sections-layout.{extension}"
        shutil.copy(source, session / name)
        bridge = Bridge(bridge_bin, lo_program, session, tmp / f"profile-geometry-{extension}")
        try:
            reply, _, _ = bridge.request({"type": "hello", "protocol": 1, "client": "pho-docs-page-geometry"})
            if reply.get("type") != "hello":
                raise RuntimeError(f"geometry hello failed: {reply}")
            expect_error(bridge, {"type": "page_geometry"}, "no_document")
            reply, _, _ = bridge.request({"type": "open", "name": name})
            if reply.get("type") != "document_opened":
                raise RuntimeError(f"geometry open failed: {reply}")
            expect_error(bridge, {"type": "page_geometry", "untrusted": 1}, "bad_page_geometry_request")

            def assert_geometry(expected):
                tile, _, _ = bridge.request({"type": "paint_tile", "width": 64, "height": 64, "x_twips": 0, "y_twips": 0})
                if tile.get("type") != "tile":
                    raise RuntimeError(f"geometry tile failed: {tile}")
                reply, _, _ = bridge.request({"type": "page_geometry"})
                expected = expected | {"page_count": len(expected["pages"])}
                if reply != {"type": "page_geometry", "geometry": expected}:
                    raise RuntimeError(f"{extension} exact page geometry differs: {reply} expected {expected}")

            def command(cmd, args=None):
                request = {"type": "command", "command": cmd}
                if args is not None:
                    request["args"] = json.dumps(args, separators=(",", ":"))
                reply, _, _ = bridge.request(request)
                if reply.get("type") != "accepted":
                    raise RuntimeError(f"geometry command failed: {reply}")

            assert_geometry(baseline)
            command(".uno:InsertPagebreak")
            assert_geometry({"width_twips": 17406, "height_twips": 58908, "pages": [portrait, page(284, 17406, 11906, 16838), page(284, 34528, 16838, 11906), page(284, 46718, 16838, 11906)]})
            command(".uno:Undo")
            assert_geometry(baseline)
            command(".uno:Orientation", {"isLandscape": {"type": "boolean", "value": "true"}})
            assert_geometry({"width_twips": 17406, "height_twips": 36854, "pages": [page(284, 284, 16838, 11906), page(284, 12474, 16838, 11906), page(284, 24664, 16838, 11906)]})
            command(".uno:Undo")
            assert_geometry(baseline)
            command(".uno:AttributePageSize", {"PaperFormat": {"type": "long", "value": "5"}})
            assert_geometry({"width_twips": 17406, "height_twips": 36854, "pages": [page(284, 284, 8391, 11906), page(284, 12474, 16838, 11906), page(284, 24664, 16838, 11906)]})
            command(".uno:Undo")
            assert_geometry(baseline)
            if (session / name).read_bytes() != source.read_bytes():
                raise RuntimeError(f"{extension} geometry source changed")
            bridge.shutdown()
        finally:
            bridge.close()


def odt_pagebreak_witness(path):
    # The actual synthetic numbered paragraph uses a directly assigned
    # paragraph style. An unused style definition is not page-break evidence.
    office = "{urn:oasis:names:tc:opendocument:xmlns:office:1.0}"
    text = "{urn:oasis:names:tc:opendocument:xmlns:text:1.0}"
    style = "{urn:oasis:names:tc:opendocument:xmlns:style:1.0}"
    fo = "{urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0}"
    with zipfile.ZipFile(path) as archive:
        content = ET.fromstring(archive.read("content.xml"))
        styles = ET.fromstring(archive.read("styles.xml"))
    break_styles = {
        node.get(style + "name")
        for root in (content, styles)
        for node in root.iter(style + "style")
        if node.get(style + "family") == "paragraph"
        and node.get(style + "name")
        and any(child.get(fo + "break-before") == "page" for child in node.findall(style + "paragraph-properties"))
    }
    body = content.find(office + "body/" + office + "text")
    paragraphs = [node for node in body.iter() if node.tag in (text + "p", text + "h")]
    nonempty = [value for node in paragraphs if (value := "".join(node.itertext()))]
    assigned_breaks = sum(node.get(text + "style-name") in break_styles for node in paragraphs)
    return nonempty, assigned_breaks


def run_pagebreak_persistence_test(bridge_bin, lo_program, session, tmp):
    # An independent fresh Writer document per format isolates the PageBreak
    # completion/persistence contract from the long historical formatting
    # prefix. Use the real pinned bridge, save immediately after the receipt,
    # then reopen saved and undone outputs to observe physical layout.
    def open_document(bridge, name):
        reply, _, _ = bridge.request({"type": "hello", "protocol": 1, "client": "pho-docs-pagebreak-persistence"})
        if reply.get("type") != "hello":
            raise RuntimeError(f"pagebreak hello failed: {reply}")
        reply, _, _ = bridge.request({"type": "open", "name": name})
        if reply.get("type") != "document_opened":
            raise RuntimeError(f"pagebreak open {name} failed: {reply}")

    def geometry(bridge):
        reply, _, _ = bridge.request({"type": "paint_tile", "width": 64, "height": 64, "x_twips": 0, "y_twips": 0})
        if reply.get("type") != "tile":
            raise RuntimeError(f"pagebreak geometry paint failed: {reply}")
        reply, _, _ = bridge.request({"type": "page_geometry"})
        snapshot = reply.get("geometry")
        if reply.get("type") != "page_geometry" or not snapshot or snapshot.get("page_count") != len(snapshot.get("pages", [])):
            raise RuntimeError(f"pagebreak geometry snapshot unavailable: {reply}")
        return snapshot

    def command(bridge, name):
        reply, _, _ = bridge.request({"type": "command", "command": name})
        if reply.get("type") != "accepted" or reply.get("operation") != name:
            raise RuntimeError(f"pagebreak command failed: {reply}")

    def save(bridge, name, extension):
        reply, _, _ = bridge.request({"type": "save", "name": name, "format": extension})
        if reply.get("type") != "saved" or reply.get("bytes", 0) <= 0:
            raise RuntimeError(f"pagebreak save {name} failed: {reply}")

    for extension in ("odt", "docx"):
        source = session / f"source.{extension}"
        original = source.read_bytes()
        original_text, original_shape, original_tables = decoded_package_paragraphs(source, extension)
        broken = session / f"ordered-pagebreak.{extension}"
        undone = session / f"ordered-pagebreak-undone.{extension}"
        bridge = Bridge(bridge_bin, lo_program, session, tmp / f"profile-pagebreak-{extension}")
        try:
            open_document(bridge, source.name)
            baseline = geometry(bridge)
            if baseline["page_count"] != 1 or not original_text:
                raise RuntimeError(f"unexpected synthetic pagebreak baseline: {extension}, {baseline}")
            command(bridge, ".uno:InsertPagebreak")
            save(bridge, broken.name, extension)  # no query/pump before immediate save
            command(bridge, ".uno:Undo")
            save(bridge, undone.name, extension)
            bridge.shutdown()
        finally:
            bridge.close()

        actual_text, _, actual_tables = decoded_package_paragraphs(broken, extension)
        undone_text, undone_shape, undone_tables = decoded_package_paragraphs(undone, extension)
        if [value for value in actual_text if value] != [value for value in original_text if value] or actual_tables != original_tables:
            raise RuntimeError(f"pagebreak changed synthetic text/table content: {extension}")
        if (undone_text, undone_shape, undone_tables) != (original_text, original_shape, original_tables):
            raise RuntimeError(f"pagebreak undo changed original synthetic structure: {extension}")
        if extension == "odt":
            before_text, before_breaks = odt_pagebreak_witness(source)
            after_text, after_breaks = odt_pagebreak_witness(broken)
            if before_text != after_text or after_breaks != before_breaks + 1:
                raise RuntimeError("pagebreak saved ODT paragraph style not actually assigned")
        for path, expect_count in ((broken, 2), (undone, 1)):
            digest = hashlib.sha256(path.read_bytes()).digest()
            verify = Bridge(bridge_bin, lo_program, session, tmp / f"profile-reopen-{path.stem}-{extension}")
            try:
                open_document(verify, path.name)
                snapshot = geometry(verify)
                if snapshot["page_count"] != expect_count or (path == undone and snapshot != baseline):
                    raise RuntimeError(f"pagebreak persisted physical geometry mismatch: {path.name}, {snapshot}")
                verify.shutdown()
            finally:
                verify.close()
            if hashlib.sha256(path.read_bytes()).digest() != digest:
                raise RuntimeError("pagebreak verification modified saved artifact")
        if source.read_bytes() != original:
            raise RuntimeError("pagebreak modified original source")


def insert_table_witness(path, extension):
    # Fixture-specific table structure witness; accept repeated ODT rows/cells
    # only by their actual logical counts, never a style declaration alone.
    with zipfile.ZipFile(path) as package:
        if extension == "odt":
            office = "{urn:oasis:names:tc:opendocument:xmlns:office:1.0}"
            text = "{urn:oasis:names:tc:opendocument:xmlns:text:1.0}"
            tab = "{urn:oasis:names:tc:opendocument:xmlns:table:1.0}"
            root = ET.fromstring(package.read("content.xml")).find(office + "body/" + office + "text")
            table_tag = tab + "table"
            paragraph_tags = (text + "p", text + "h")
            tables = list(root.iter(table_tag))
            rows = []
            for table in tables:
                sizes = []
                for row in table.iter(tab + "table-row"):
                    if any(cell.tag == tab + "covered-table-cell" for cell in row):
                        raise RuntimeError("unexpected merged ODT cells in simple synthetic table")
                    cells = list(row.findall(tab + "table-cell"))
                    if any("".join(cell.itertext()).strip() or cell.get(tab + "number-columns-spanned", "1") != "1"
                           or cell.get(tab + "number-rows-spanned", "1") != "1" for cell in cells):
                        raise RuntimeError("synthetic table unexpectedly contains text or spans")
                    size = sum(int(cell.get(tab + "number-columns-repeated", "1")) for cell in cells)
                    repeat = int(row.get(tab + "number-rows-repeated", "1"))
                    if not 0 <= size <= 64 or not 1 <= repeat <= 64:
                        raise RuntimeError("unexpected synthetic table repetition")
                    sizes.extend([size] * repeat)
                rows.append(sizes)
            paragraph_text = lambda node: "".join(node.itertext())
        else:
            word = "{http://schemas.openxmlformats.org/wordprocessingml/2006/main}"
            root = ET.fromstring(package.read("word/document.xml")).find(word + "body")
            table_tag = word + "tbl"
            paragraph_tags = (word + "p",)
            tables = list(root.iter(table_tag))
            rows = []
            for table in tables:
                grid = table.find(word + "tblGrid")
                if grid is None or len(grid.findall(word + "gridCol")) != 3:
                    raise RuntimeError("DOCX persisted table grid is not exactly three columns")
                sizes = []
                for row in table.findall(word + "tr"):
                    cells = row.findall(word + "tc")
                    if any(any((node.text or "") for node in c.iter(word + "t")) or
                           any(node.get(word + "val", "1") != "1" for node in c.iter(word + "gridSpan")) or
                           any(True for _ in c.iter(word + "vMerge")) for c in cells):
                        raise RuntimeError("synthetic DOCX cells unexpectedly contain text/spans")
                    sizes.append(len(cells))
                rows.append(sizes)
            paragraph_text = lambda node: "".join(t.text or "" for t in node.iter(word + "t"))
        if root is None:
            raise RuntimeError("document body missing")
        # No nonempty original text may be lost, duplicated, or moved into
        # the newly inserted blank table. Empty paragraph allocations are
        # implementation details of these two Writer serializers.
        def outside(node):
            if node.tag == table_tag:
                return []
            if node.tag in paragraph_tags:
                value = paragraph_text(node)
                return [(node.tag, value)] if value else []
            return [entry for child in node for entry in outside(child)]
        return {"tables": rows, "outside_nonempty_paragraphs": outside(root)}


def run_insert_table_persistence_test(bridge_bin, lo_program, session, tmp):
    # Independent fresh Writer source per format. The ordered receipt is
    # verified by Bridge.request before any subsequent Save can be sent.
    def open_document(bridge, name):
        reply, _, _ = bridge.request({"type": "hello", "protocol": 1, "client": "pho-docs-insert-table-persistence"})
        if reply.get("type") != "hello":
            raise RuntimeError(f"table hello failed: {reply}")
        reply, _, _ = bridge.request({"type": "open", "name": name})
        if reply.get("type") != "document_opened":
            raise RuntimeError(f"table open {name} failed: {reply}")

    def save(bridge, name, extension):
        reply, _, _ = bridge.request({"type": "save", "name": name, "format": extension})
        if reply.get("type") != "saved" or reply.get("bytes", 0) <= 0:
            raise RuntimeError(f"table save {name} failed: {reply}")

    def compare(path, extension, baseline, tables):
        actual = insert_table_witness(path, extension)
        if actual["tables"] != tables or actual["outside_nonempty_paragraphs"] != baseline["outside_nonempty_paragraphs"]:
            raise RuntimeError(f"table persisted structure/content mismatch: {path.name}, {actual['tables']}, expected {tables}")

    for extension in ("odt", "docx"):
        source = session / f"source.{extension}"
        original = source.read_bytes()
        baseline = insert_table_witness(source, extension)
        if baseline["tables"] or not baseline["outside_nonempty_paragraphs"]:
            raise RuntimeError(f"unexpected synthetic table baseline: {extension}")
        inserted = session / f"ordered-table.{extension}"
        undone = session / f"ordered-table-undone.{extension}"
        bridge = Bridge(bridge_bin, lo_program, session, tmp / f"profile-insert-table-{extension}")
        try:
            open_document(bridge, source.name)
            state, _, _ = bridge.request({"type": "state"})
            if state.get("type") != "state" or state.get("selection") != "" or state.get("truncated") is not False:
                raise RuntimeError("fresh native table source not at an empty-text selection")
            reply, _, _ = bridge.request({"type": "command", "command": ".uno:InsertTable",
                                         "args": '{"Columns":{"type":"long","value":"3"},"Rows":{"type":"long","value":"2"}}'})
            if reply.get("type") != "accepted" or reply.get("operation") != ".uno:InsertTable":
                raise RuntimeError(f"InsertTable refused: {reply}")
            save(bridge, inserted.name, extension)  # no query/pump before immediate save
            compare(inserted, extension, baseline, [[3, 3]])
            reply, _, _ = bridge.request({"type": "command", "command": ".uno:Undo"})
            if reply.get("type") != "accepted" or reply.get("operation") != ".uno:Undo":
                raise RuntimeError(f"table Undo refused: {reply}")
            save(bridge, undone.name, extension)
            compare(undone, extension, baseline, [])
            bridge.shutdown()
        finally:
            bridge.close()
        for path, tables in ((inserted, [[3, 3]]), (undone, [])):
            persisted = path.read_bytes()
            reopened = session / f"reopened-{path.name}"
            verify = Bridge(bridge_bin, lo_program, session, tmp / f"profile-reopen-{path.name}")
            try:
                open_document(verify, path.name)
                reply, _, pixels = verify.request({"type": "paint_tile", "width": 64, "height": 64, "x_twips": 0, "y_twips": 0})
                if reply.get("type") != "tile" or not pixels or len(pixels) != reply.get("byte_len"):
                    raise RuntimeError("actual reopened table/undo tile unavailable")
                save(verify, reopened.name, extension)
                verify.shutdown()
            finally:
                verify.close()
            compare(reopened, extension, baseline, tables)
            if path.read_bytes() != persisted:
                raise RuntimeError("table reopen modified retained persisted artifact")
        if source.read_bytes() != original:
            raise RuntimeError("InsertTable modified original source")


def run_document_and_negative_tests(bridge, session):
    pagebreak_source_bytes = (session / "source.odt").read_bytes()
    reply, _, _ = bridge.request({"type": "hello", "protocol": 1, "client": "pho-docs-smoke/0.1.0"})
    if reply.get("type") != "hello":
        raise RuntimeError(f"hello failed: {reply}")

    expect_error(bridge, {"type": "open", "name": "../source.odt"}, "invalid_name")
    expect_error(bridge, {"type": "open", "name": "missing.odt"}, "file_not_regular")
    if (session / "link.odt").exists() or (session / "link.odt").is_symlink():
        (session / "link.odt").unlink()
    (session / "link.odt").symlink_to(session / "source.odt")
    expect_error(bridge, {"type": "open", "name": "link.odt"}, "file_not_regular")
    fifo = session / "fifo.odt"
    if fifo.exists() or fifo.is_symlink():
        fifo.unlink()
    os.mkfifo(fifo)
    expect_error(bridge, {"type": "open", "name": "fifo.odt"}, "file_not_regular")
    (session / "bad.odt").write_text("not a zip document", encoding="utf-8")
    expect_error(bridge, {"type": "open", "name": "bad.odt"}, "malformed_document")

    reply, _, _ = bridge.request({"type": "open", "name": "source.odt"})
    if reply.get("type") != "document_opened":
        raise RuntimeError(f"open source.odt failed: {reply}")

    # Find/Replace via .uno:ExecuteSearch: exact Vietnamese + case-insensitive ASCII, missing, replace current/all.
    # Keep the unmodified original and compare complete heading/paragraph text.
    # Receipt orders the operation; it is NOT the independent effect assertion.
    source_before = (session / "source.odt").read_bytes()
    def search_structure(path):
        with zipfile.ZipFile(path) as archive:
            root = ET.fromstring(archive.read("content.xml"))
        ns = {"office": "urn:oasis:names:tc:opendocument:xmlns:office:1.0",
              "text": "urn:oasis:names:tc:opendocument:xmlns:text:1.0"}
        body = root.find("office:body/office:text", ns)
        if body is None:
            raise RuntimeError("search fixture is not ODF text")
        tags = {"{" + ns["text"] + "}" + tag for tag in ("h", "p", "list")}
        return [(element.tag, "".join(element.itertext())) for element in body if element.tag in tags]
    original_structure = search_structure(session / "source.odt")
    prior_receipt = -1
    def find(q, backward=False, replace=None, command=None):
        args = {"SearchItem.SearchString": {"type": "string", "value": q}, "SearchItem.Backward": {"type": "boolean", "value": "true" if backward else "false"}}
        if replace is not None:
            args["SearchItem.ReplaceString"] = {"type": "string", "value": replace}
            args["SearchItem.Command"] = {"type": "long", "value": str(command)}
        nonlocal prior_receipt
        reply, events, _ = bridge.request(
            {"type": "command", "command": ".uno:ExecuteSearch", "args": json.dumps(args, separators=(",", ":"), ensure_ascii=False)}
        )
        receipts = [json.loads(event["payload"]) for event in events if event.get("kind") == "LOK_CALLBACK_UNO_COMMAND_RESULT"]
        matching = [receipt for receipt in receipts if receipt.get("commandName") == ".uno:ExecuteSearch"]
        if reply.get("type") != "accepted" or len(matching) != 1:
            raise RuntimeError(f"find {q!r} failed or was not completed before acknowledgement: {reply}, {matching}")
        stamp = matching[0].get("startUnixTimeMics")
        if type(stamp) is not int or stamp <= prior_receipt:
            raise RuntimeError("search receipt timestamp was not unique and increasing")
        prior_receipt = stamp
        reply, _, _ = bridge.request({"type": "state"})
        return reply.get("selection", "") if reply.get("type") == "state" else ""

    if find("Hello") != "Hello":
        raise RuntimeError("find ASCII Hello failed")
    if find("tiếng Việt") != "tiếng Việt":
        raise RuntimeError("find Vietnamese diacritics failed")
    if find("xin chào").lower() != "xin chào":
        raise RuntimeError("find case-insensitive Vietnamese failed")
    if find("khong-co-chuoi-nay") != "":
        raise RuntimeError("missing find should select nothing")
    find("Hello")
    find("Hello", replace="Hi", command=2)
    find("paragraph", replace="section", command=3)
    reply, _, _ = bridge.request({"type": "save", "name": "find.odt", "format": "odt"})
    if reply.get("type") != "saved":
        raise RuntimeError(f"save find.odt failed: {reply}")
    with zipfile.ZipFile(session / "find.odt") as odt:
        found_xml = odt.read("content.xml").decode("utf-8")
    if "Hello" in found_xml or "Hi" not in found_xml:
        raise RuntimeError("replace current Hello -> Hi was not saved")
    if "Second section" not in found_xml:
        raise RuntimeError("replace all paragraph -> section was not saved")
    expected_structure = [(tag, text.replace("Hello", "Hi").replace("paragraph", "section")) for tag, text in original_structure]
    if search_structure(session / "find.odt") != expected_structure or (session / "source.odt").read_bytes() != source_before:
        raise RuntimeError("Find/Replace modified unrelated original text/structure or source bytes")

    expect_error(bridge, {"type": "paint_tile", "width": 2048, "height": 128, "x_twips": 0, "y_twips": 0}, "tile_too_large")
    expect_error(bridge, {"type": "paint_tile", "width": 0, "height": 128, "x_twips": 0, "y_twips": 0}, "tile_too_large")
    expect_error(bridge, {"type": "paint_tile", "width": 64, "height": 64, "x_twips": -1, "y_twips": 0}, "bad_tile_request")
    expect_error(bridge, {"type": "save", "name": "report.odt", "format": "pdf"}, "bad_save_request")
    expect_error(bridge, {"type": "save", "name": "out.txt", "format": "pdf"}, "bad_save_request")
    expect_error(bridge, {"type": "command", "command": ".uno:Evil"}, "command_not_allowed")
    expect_error(
        bridge,
        {"type": "command", "command": ".uno:Bold", "args": '{"Bold":{"type":"boolean","value":1}}'},
        "invalid_args",
    )
    expect_error(bridge, {"type": "command", "command": ".uno:Bold", "args": "x" * 5000}, "invalid_args")
    expect_error(bridge, {"type": "command", "command": ".uno:SelectAll", "args": "{}"}, "invalid_args")
    expect_error(bridge, {"type": "command", "command": ".uno:DefaultBullet", "args": "{}"}, "invalid_args")
    expect_error(bridge, {"type": "command", "command": ".uno:RemoveBullets"}, "command_not_allowed")
    expect_error(bridge, {"type": "command", "command": ".uno:DefaultNumbering"}, "command_not_allowed")
    expect_error(bridge, {"type": "command", "command": ".uno:Heading1ParaStyle"}, "command_not_allowed")
    expect_error(
        bridge,
        {"type": "command", "command": ".uno:StyleApply", "args": '{"Style":{"type":"string","value":"Title"}}'},
        "invalid_args",
    )
    expect_error(
        bridge,
        {"type": "command", "command": ".uno:StyleApply", "args": '{"Style":{"type":"string","value":"User Style"},"FamilyName":{"type":"string","value":"ParagraphStyles"}}'},
        "invalid_args",
    )
    expect_error(
        bridge,
        {"type": "command", "command": ".uno:CharBackColor", "args": '{"CharBackColor":{"type":"long","value":"-2"}}'},
        "invalid_args",
    )
    expect_error(bridge, {"type": "command", "command": ".uno:Grow", "args": "{}"}, "invalid_args")
    expect_error(bridge, {"type": "command", "command": ".uno:Strikeout"}, "invalid_args")
    expect_error(
        bridge,
        {"type": "command", "command": ".uno:CharFontName", "args": '{"CharFontName.FamilyName":{"type":"string","value":"bad\"name"}}'},
        "invalid_args",
    )
    expect_error(
        bridge,
        {"type": "command", "command": ".uno:CharFontName", "args": '{"CharFontName":{"type":"long","value":"12"}}'},
        "invalid_args",
    )
    expect_error(
        bridge,
        {"type": "command", "command": ".uno:FontColor", "args": '{"FontColor":{"type":"long","value":"16777216"}}'},
        "invalid_args",
    )
    expect_error(
        bridge,
        {"type": "command", "command": ".uno:CharBackColor", "args": '{"CharBackColor":{"type":"string","value":"yellow"}}'},
        "invalid_args",
    )
    for no_arg in (".uno:RightPara", ".uno:ControlCodes", ".uno:IncrementIndent", ".uno:DecrementIndent", ".uno:HangingIndent",
                   ".uno:ParaspaceIncrease", ".uno:ParaspaceDecrease", ".uno:SpacePara1", ".uno:SpacePara115", ".uno:SpacePara15", ".uno:SpacePara2", ".uno:SubScript",
                   ".uno:SuperScript", ".uno:ResetAttributes"):
        expect_error(bridge, {"type": "command", "command": no_arg, "args": "{}"}, "invalid_args")
    expect_error(bridge, {"type": "command", "command": ".uno:FontHeight", "args": "{}"}, "command_not_allowed")
    for blocked in (".uno:InsertHyperlink", ".uno:HyperlinkDialog", ".uno:PageMargin", ".uno:PageDialog", ".uno:InsertCoverPage"):
        expect_error(bridge, {"type": "command", "command": blocked, "args": "{}"}, "command_not_allowed")
    expect_error(bridge, {"type": "command"}, "invalid_command")

    expect_error(bridge, {"type": "key", "event": "key_input", "char_code": 0, "key_code": 0x0405, "modifiers": 8}, "bad_key_event")
    expect_error(bridge, {"type": "key", "event": "key_input", "char_code": 0, "key_code": 0x1000, "modifiers": 0}, "bad_key_event")
    expect_error(bridge, {"type": "key", "event": "key_input", "char_code": 0, "key_code": 0x0405, "modifiers": "shift"}, "bad_key_event")
    expect_error(bridge, {"type": "command", "command": ".uno:ExecuteSearch"}, "invalid_args")
    expect_error(
        bridge,
        {"type": "command", "command": ".uno:ExecuteSearch", "args": '{"SearchItem.SearchString":{"type":"string","value":"x"}}'},
        "invalid_args",
    )
    expect_error(
        bridge,
        {
            "type": "command",
            "command": ".uno:ExecuteSearch",
            "args": '{"SearchItem.SearchString":{"type":"string","value":"x"},"SearchItem.Backward":{"type":"boolean","value":"maybe"}}',
        },
        "invalid_args",
    )
    expect_error(
        bridge,
        {
            "type": "command",
            "command": ".uno:ExecuteSearch",
            "args": '{"SearchItem.SearchString":{"type":"string","value":"x\"y"},"SearchItem.Backward":{"type":"boolean","value":"false"}}',
        },
        "invalid_args",
    )
    expect_error(
        bridge,
        {
            "type": "command",
            "command": ".uno:ExecuteSearch",
            "args": '{"SearchItem.SearchString":{"type":"string","value":"x"},"SearchItem.Backward":{"type":"boolean","value":"false"},"SearchItem.ReplaceString":{"type":"string","value":"y"},"SearchItem.Command":{"type":"long","value":"9"}}',
        },
        "invalid_args",
    )
    expect_error(
        bridge,
        {
            "type": "command",
            "command": ".uno:ExecuteSearch",
            "args": '{"SearchItem.SearchString":{"type":"string","value":"x"},"SearchItem.Backward":{"type":"boolean","value":"atrue"}}',
        },
        "invalid_args",
    )
    for control in ("\x7f", "\u0080", "\u009f", "\t", "\n", "\\"):
        expect_error(
            bridge,
            {
                "type": "command",
                "command": ".uno:ExecuteSearch",
                "args": f'{{"SearchItem.SearchString":{{"type":"string","value":"x{control}y"}},"SearchItem.Backward":{{"type":"boolean","value":"false"}}}}',
            },
            "invalid_args",
        )
    expect_error(bridge, {"type": "command", "command": ".uno:FindText", "args": "{}"}, "command_not_allowed")
    expect_error(bridge, {"type": "command", "command": ".uno:InsertPagebreak", "args": "{}"}, "invalid_args")
    for bad_table in ("{}", '{"Columns":{"type":"long","value":"0"},"Rows":{"type":"long","value":"2"}}',
                      '{"Columns":{"type":"long","value":"3"},"Rows":{"type":"long","value":"21"}}',
                      '{"Columns":{"type":"long","value":"-1"},"Rows":{"type":"long","value":"2"}}',
                      '{"Rows":{"type":"long","value":"2"},"Columns":{"type":"long","value":"3"}}',
                      '{"Columns":{"type":"long","value":"3"},"Rows":{"type":"long","value":"2"},"Width":{"type":"long","value":"1"}}'):
        expect_error(bridge, {"type": "command", "command": ".uno:InsertTable", "args": bad_table}, "invalid_args")
    for bad_size in ("{}", '{"PaperFormat":{"type":"long","value":"0"}}', '{"PaperFormat":{"type":"long","value":"99"}}',
                     '{"PaperFormat":{"type":"string","value":"4"}}', '{"PaperFormat":{"type":"long","value":"4"},"Extra":{"type":"long","value":"1"}}'):
        expect_error(bridge, {"type": "command", "command": ".uno:AttributePageSize", "args": bad_size}, "invalid_args")
    for bad_page_style in ("Portrait", "Landscape", "Standard"):
        expect_error(
            bridge,
            {"type": "command", "command": ".uno:StyleApply", "args": f'{{"Style":{{"type":"string","value":"{bad_page_style}"}},"FamilyName":{{"type":"string","value":"PageStyles"}}}}'},
            "invalid_args",
        )
    for bad_orientation in ("{}", '{"isLandscape":{"type":"boolean","value":"maybe"}}', '{"isLandscape":{"type":"string","value":"true"}}',
                            '{"IsLandscape":{"type":"boolean","value":"true"}}', '{"isLandscape":{"type":"boolean","value":"true"},"Extra":{"type":"long","value":"1"}}'):
        expect_error(bridge, {"type": "command", "command": ".uno:Orientation", "args": bad_orientation}, "invalid_args")
    expect_error(bridge, {"type": "command", "command": ".uno:Orientation"}, "invalid_args")
    # Invalid graphic arguments: missing, outside session, symlink, wrong name/extension, empty/oversized.
    (session / "image-bad.png").write_bytes(b"x")
    (session / "image-abc.png").write_bytes(b"x")
    (session / "image-9.png").write_bytes(b"x")
    (session / "image-2.png").symlink_to(session / "source.odt")
    with open(session / "image-4.png", "wb") as oversized:
        oversized.truncate(10 * 1024 * 1024 + 1)
    (session / "image-5.png").write_bytes(b"")
    for bad_graphic in ("{}", f'{{"FileName":{{"type":"string","value":"{session / "image-1.png"}"}}}}',
                        '{"FileName":{"type":"string","value":"relative.png"}}',
                        f'{{"FileName":{{"type":"string","value":"{session / "source.odt"}"}}}}',
                        f'{{"FileName":{{"type":"string","value":"{session / "image-bad.png"}"}}}}',
                        f'{{"FileName":{{"type":"string","value":"{session / "image-abc.png"}"}}}}',
                        f'{{"FileName":{{"type":"string","value":"{session / "image-2.png"}"}}}}',
                        f'{{"FileName":{{"type":"string","value":"{session / "image-4.png"}"}}}}',
                        f'{{"FileName":{{"type":"string","value":"{session / "image-5.png"}"}}}}',
                        f'{{"FileName":{{"type":"string","value":"{session / "image-9.png"}"}},"Extra":{{"type":"string","value":"x"}}}}'):
        expect_error(bridge, {"type": "command", "command": ".uno:InsertGraphic", "args": bad_graphic}, "invalid_args")

    # malformed JSON request frame is rejected without killing the bridge
    bad = b"{not-json}"
    bridge.proc.stdin.write(struct.pack(">I", len(bad) + 1) + b"\x01" + bad)
    bridge.proc.stdin.flush()
    kind, body = bridge.read_frame()
    if kind != 1 or json.loads(body).get("code") != "bad_json":
        raise RuntimeError("malformed JSON was not rejected")

    reply, events, _ = bridge.request({"type": "command", "command": ".uno:SelectAll"})
    state_observations = [("select-all", events)]
    if reply.get("type") != "accepted":
        raise RuntimeError(f"SelectAll failed: {reply}")
    reply, events, _ = bridge.request(
        {"type": "command", "command": ".uno:Bold", "args": '{"Bold":{"type":"boolean","value":"true"}}'}
    )
    state_observations.append(("bold", events))
    if reply.get("type") != "accepted":
        raise RuntimeError(f"Bold failed: {reply}")
    callback_kinds = {event.get("kind") for event in events if event.get("type") == "callback"}
    if "LOK_CALLBACK_STATE_CHANGED" not in callback_kinds:
        _, pump_events, _ = bridge.request({"type": "paint_tile", "width": 64, "height": 64, "x_twips": 0, "y_twips": 0})
        state_observations.append(("paint", pump_events))
        callback_kinds |= {event.get("kind") for event in pump_events if event.get("type") == "callback"}
    if "LOK_CALLBACK_STATE_CHANGED" not in callback_kinds:
        raise RuntimeError(f"expected state callback, got {callback_kinds}; callbacks={callback_kinds_by_request(state_observations)}")

    input_observations = []
    reply, events, _ = bridge.request({"type": "key", "event": "key_input", "char_code": 88, "key_code": 0})
    if reply.get("type") != "accepted":
        raise RuntimeError(f"key failed: {reply}")
    input_observations.append(("key", events))
    reply, events, _ = bridge.request({"type": "ext_text_input", "event": "input", "text": "xin chào"})
    if reply.get("type") != "accepted":
        raise RuntimeError(f"ext text input failed: {reply}")
    input_observations.append(("input", events))
    reply, events, _ = bridge.request({"type": "ext_text_input", "event": "end", "text": ""})
    if reply.get("type") != "accepted":
        raise RuntimeError(f"ext text input end failed: {reply}")
    input_observations.append(("end", events))
    reply, events, _ = bridge.request({"type": "mouse", "event": "move", "x": 10, "y": 10, "count": 1, "button": 0, "modifiers": 0})
    if reply.get("type") != "accepted":
        raise RuntimeError(f"mouse failed: {reply}")
    input_observations.append(("mouse", events))
    if not saw_caret_callback(input_observations):
        _, pump_events, _ = bridge.request({"type": "paint_tile", "width": 64, "height": 64, "x_twips": 0, "y_twips": 0})
        input_observations.append(("paint", pump_events))
    if not saw_caret_callback(input_observations):
        raise RuntimeError(f"expected caret/selection callback, got {callback_kinds_by_request(input_observations)}")
    reply, _, _ = bridge.request({"type": "state"})
    if reply.get("type") != "state" or reply.get("truncated") is not False or reply.get("selection") != "":
        raise RuntimeError(f"expected collapsed caret state after input: {reply}; callbacks={callback_kinds_by_request(input_observations)}")

    reply, _, _ = bridge.request({"type": "save", "name": "edited.odt", "format": "odt"})
    if reply.get("type") != "saved" or reply.get("bytes", 0) <= 0:
        raise RuntimeError(f"save odt failed: {reply}")
    reply, _, _ = bridge.request({"type": "save", "name": "edited.pdf", "format": "pdf"})
    if reply.get("type") != "saved" or reply.get("bytes", 0) <= 0:
        raise RuntimeError(f"save pdf failed: {reply}")
    reply, _, _ = bridge.request({"type": "save", "name": "edited.txt", "format": "txt"})
    if reply.get("type") != "saved" or reply.get("bytes", 0) <= 0:
        raise RuntimeError(f"save txt failed: {reply}")
    with zipfile.ZipFile(session / "edited.odt") as odt:
        content = odt.read("content.xml").decode("utf-8")
    if "xin chào" not in content:
        raise RuntimeError("saved ODT does not contain the IME text")
    if (session / "edited.pdf").read_bytes()[:5] != b"%PDF-":
        raise RuntimeError("saved PDF has no %PDF- header")
    txt_bytes = (session / "edited.txt").read_bytes()
    txt = txt_bytes.decode("utf-8")
    if "xin chào" not in txt:
        raise RuntimeError(f"saved TXT missing IME text: {txt[:120]!r}")

    def cmd(command, args=None):
        req = {"type": "command", "command": command}
        if args is not None:
            req["args"] = args
        reply, events, _ = bridge.request(req)
        if reply.get("type") != "accepted":
            raise RuntimeError(f"format command {command} failed: {reply}; callbacks={callback_kinds_by_request([(command, events)])}")
        return events

    with zipfile.ZipFile(session / "source.odt") as baseline_odt:
        baseline = baseline_odt.read("content.xml").decode("utf-8").lower()
    cmd(".uno:SelectAll")
    cmd(".uno:Bold", '{"Bold":{"type":"boolean","value":"true"}}')
    cmd(".uno:Italic", '{"Italic":{"type":"boolean","value":"true"}}')
    cmd(".uno:Underline", '{"Underline":{"type":"boolean","value":"true"}}')
    cmd(".uno:Strikeout", '{"Strikeout":{"type":"boolean","value":"true"}}')
    cmd(".uno:CharFontName", '{"CharFontName.FamilyName":{"type":"string","value":"STIXGeneral"}}')
    cmd(".uno:FontColor", '{"FontColor":{"type":"long","value":"16711680"}}')
    cmd(".uno:CharBackColor", '{"CharBackColor":{"type":"long","value":"16776960"}}')
    cmd(".uno:CenterPara")
    cmd(".uno:SpacePara15")
    cmd(".uno:Grow")
    reply, _, _ = bridge.request({"type": "save", "name": "formatted.odt", "format": "odt"})
    if reply.get("type") != "saved" or reply.get("bytes", 0) <= 0:
        raise RuntimeError(f"save formatted.odt failed: {reply}")
    reply, _, _ = bridge.request({"type": "save", "name": "formatted.pdf", "format": "pdf"})
    if reply.get("type") != "saved" or reply.get("bytes", 0) <= 0:
        raise RuntimeError(f"save formatted.pdf failed: {reply}")
    with zipfile.ZipFile(session / "formatted.odt") as odt:
        xml = odt.read("content.xml").decode("utf-8")
    lowered = xml.lower()
    for marker in ("font-weight", "font-style", "underline", "line-through", 'style:font-name="stixgeneral', "#ff0000", "#ffff00", "center", 'line-height="150%"'):
        before = baseline.count(marker)
        after = lowered.count(marker)
        if after <= before:
            raise RuntimeError(f"formatted ODT did not add {marker!r}: baseline={before} formatted={after}")
    import re as _re
    sizes = sorted(set(_re.findall(r'font-size="([^"]+)"', xml)))
    if not sizes or any(f'font-size="{size}"' in baseline for size in sizes):
        raise RuntimeError(f"Grow did not produce a new font size vs baseline: {sizes}")
    if (session / "formatted.pdf").read_bytes()[:5] != b"%PDF-":
        raise RuntimeError("formatted PDF has no %PDF- header")

    # Clearing highlight must remove yellow, not paint white.
    cmd(".uno:CharBackColor", '{"CharBackColor":{"type":"long","value":"-1"}}')
    reply, _, _ = bridge.request({"type": "save", "name": "cleared.odt", "format": "odt"})
    if reply.get("type") != "saved":
        raise RuntimeError(f"save cleared.odt failed: {reply}")
    with zipfile.ZipFile(session / "cleared.odt") as odt:
        cleared = odt.read("content.xml").decode("utf-8").lower()
    if "#ffff00" in cleared or 'background-color="#' in cleared:
        raise RuntimeError("highlight clear left a painted background")
    if 'background-color="transparent"' not in cleared:
        raise RuntimeError("highlight clear did not mark background transparent")

    # StyleApply ParagraphStyles: Title really changes style-name; Standard changes it back.
    cmd(".uno:SelectAll")
    cmd(".uno:StyleApply", '{"Style":{"type":"string","value":"Title"},"FamilyName":{"type":"string","value":"ParagraphStyles"}}')
    reply, _, _ = bridge.request({"type": "save", "name": "styled.odt", "format": "odt"})
    with zipfile.ZipFile(session / "styled.odt") as odt:
        styled = odt.read("content.xml").decode("utf-8").lower()
    if 'style-name="title"' not in styled or 'style-name="title"' in baseline:
        raise RuntimeError("Title style was not applied to content")
    cmd(".uno:StyleApply", '{"Style":{"type":"string","value":"Standard"},"FamilyName":{"type":"string","value":"ParagraphStyles"}}')
    reply, _, _ = bridge.request({"type": "save", "name": "normal.odt", "format": "odt"})
    with zipfile.ZipFile(session / "normal.odt") as odt:
        normal = odt.read("content.xml").decode("utf-8").lower()
    if "title" in normal or 'style-name="standard"' not in normal:
        raise RuntimeError("Normal/Standard style did not replace Title")

    # Bullet list and numbered list must create real text:list content.
    list_observations = [("select_all", cmd(".uno:SelectAll")), ("bullet", cmd(".uno:DefaultBullet"))]
    reply, events, _ = bridge.request({"type": "save", "name": "bullet.odt", "format": "odt"})
    list_observations.append(("bullet_save", events))
    if reply.get("type") != "saved" or reply.get("bytes", 0) <= 0:
        raise RuntimeError(f"save bullet.odt failed: {reply}; callbacks={callback_kinds_by_request(list_observations)}")
    with zipfile.ZipFile(session / "bullet.odt") as odt:
        if "<text:list" not in odt.read("content.xml").decode("utf-8"):
            raise RuntimeError(f"DefaultBullet did not create a text:list; save={reply.get('type')}; callbacks={callback_kinds_by_request(list_observations)}")
    list_observations.append(("numbering_style", cmd(".uno:StyleApply", '{"Style":{"type":"string","value":"Numbering 123"},"FamilyName":{"type":"string","value":"NumberingStyles"}}')))
    reply, events, _ = bridge.request({"type": "save", "name": "numbered.odt", "format": "odt"})
    list_observations.append(("numbered_save", events))
    if reply.get("type") != "saved" or reply.get("bytes", 0) <= 0:
        raise RuntimeError(f"save numbered.odt failed: {reply}; callbacks={callback_kinds_by_request(list_observations)}")
    with zipfile.ZipFile(session / "numbered.odt") as odt:
        numbered = odt.read("content.xml").decode("utf-8")
        numbered_styles = odt.read("styles.xml").decode("utf-8")
    # A style definition alone is not evidence that the command applied it.
    text_ns = "urn:oasis:names:tc:opendocument:xmlns:text:1.0"
    list_styles = [node.get(f"{{{text_ns}}}style-name") for node in ET.fromstring(numbered).iter(f"{{{text_ns}}}list")]
    if ("<text:list" not in numbered or "Numbering_20_123" not in (numbered + numbered_styles)
            or "Numbering_20_123" not in list_styles):
        raise RuntimeError(f"Numbering 123 style did not create a numbered text:list; save={reply.get('type')}; actual list styles={list_styles}; callbacks={callback_kinds_by_request(list_observations)}")

    # Modifier flags map to VCL KeyCode: collapse a SelectAll then Shift+End extends a real selection.
    def key(name, code, mods=0):
        for event in ("key_input", "key_up"):
            reply, _, _ = bridge.request({"type": "key", "event": event, "char_code": 0, "key_code": code, "modifiers": mods})
            if reply.get("type") != "accepted":
                raise RuntimeError(f"key {name}/{event} failed: {reply}")

    cmd(".uno:SelectAll")
    key("left", 0x0402)
    key("home", 0x0404)
    reply, _, _ = bridge.request({"type": "paint_tile", "width": 64, "height": 64, "x_twips": 0, "y_twips": 0})
    key("shift-end", 0x0405, 1)
    reply, _, _ = bridge.request({"type": "paint_tile", "width": 64, "height": 64, "x_twips": 0, "y_twips": 0})
    reply, _, _ = bridge.request({"type": "state"})
    selected = reply.get("selection", "") if reply.get("type") == "state" else ""
    if not selected.strip() or len(selected) > 200 or "Second paragraph" in selected:
        raise RuntimeError(f"Shift+End did not extend a line-sized selection: {reply}")

    # Direction check: Ctrl+Home then Shift+Down extends downward from the document start.
    cmd(".uno:SelectAll")
    key("ctrl-home", 0x0404, 2)
    reply, _, _ = bridge.request({"type": "paint_tile", "width": 64, "height": 64, "x_twips": 0, "y_twips": 0})
    key("shift-down", 0x0400, 1)
    reply, _, _ = bridge.request({"type": "paint_tile", "width": 64, "height": 64, "x_twips": 0, "y_twips": 0})
    reply, _, _ = bridge.request({"type": "state"})
    selected_down = reply.get("selection", "") if reply.get("type") == "state" else ""
    if not selected_down.strip() or "xin chào" not in selected_down.lower() or "second paragraph" in selected_down.lower():
        raise RuntimeError(f"Shift+Down did not extend forward from Ctrl+Home: {reply}")

    # Insert Page Break must add a real fo:break-before="page" property vs baseline.
    cmd(".uno:SelectAll")
    key("right", 0x0403)
    cmd(".uno:InsertPagebreak")
    reply, _, _ = bridge.request({"type": "save", "name": "pagebreak.odt", "format": "odt"})
    if reply.get("type") != "saved":
        raise RuntimeError(f"save pagebreak.odt failed: {reply}")
    with zipfile.ZipFile(session / "source.odt") as odt:
        baseline_break = (odt.read("content.xml") + odt.read("styles.xml")).decode("utf-8").lower().count('break-before="page"')
    with zipfile.ZipFile(session / "pagebreak.odt") as odt:
        added_break = (odt.read("content.xml") + odt.read("styles.xml")).decode("utf-8").lower().count('break-before="page"')
    if added_break <= baseline_break:
        raise RuntimeError(f"InsertPagebreak did not add a page break: baseline={baseline_break} after={added_break}")
    # The prefix intentionally edits/formats the fixture. Preserve the actual
    # numbered pre-break text, not an unrelated original-live-text expectation.
    before_text, before_assigned = odt_pagebreak_witness(session / "numbered.odt")
    after_text, after_assigned = odt_pagebreak_witness(session / "pagebreak.odt")
    if not before_text or after_text != before_text or after_assigned != before_assigned + 1:
        raise RuntimeError(f"InsertPagebreak changed pre-break text or lacked an assigned paragraph break: before={before_assigned} after={after_assigned}")
    if (session / "source.odt").read_bytes() != pagebreak_source_bytes:
        raise RuntimeError("pagebreak formatting prefix modified original source")
    bridge.shutdown()


def run_blank_document_test(bridge_bin, lo_program, session, tmp):
    """New blank seed (minimal RTF) opens, edits, saves ODT/PDF and reopens."""
    seed = "{\\rtf1\\ansi\\deff0{\\fonttbl{\\f0 Noto Sans;}}\\f0\\fs24 }".encode("utf-8")
    (session / "blank.rtf").write_bytes(seed)
    bridge = Bridge(bridge_bin, lo_program, session, tmp / "profile-blank")
    observations = []
    try:
        reply, _, _ = bridge.request({"type": "hello", "protocol": 1, "client": "pho-docs-smoke/0.1.0"})
        if reply.get("type") != "hello":
            raise RuntimeError(f"blank hello failed: {reply}")
        reply, _, _ = bridge.request({"type": "open", "name": "blank.rtf"})
        if reply.get("type") != "document_opened" or reply.get("width_twips", 0) <= 0:
            raise RuntimeError(f"open blank.rtf failed: {reply}")
        for kind, text in (("input", "Blank page text"), ("end", "")):
            reply, events, _ = bridge.request({"type": "ext_text_input", "event": kind, "text": text})
            observations.append((f"edit-{kind}", events))
            if reply.get("type") != "accepted":
                raise RuntimeError(f"blank edit failed: {reply}")
        for name, fmt in (("blank.odt", "odt"), ("blank.pdf", "pdf")):
            reply, events, _ = bridge.request({"type": "save", "name": name, "format": fmt})
            observations.append((f"save-{fmt}", events))
            if reply.get("type") != "saved" or reply.get("bytes", 0) <= 0:
                raise RuntimeError(f"blank save {name} failed: {reply}")
            if not (session / name).is_file():
                raise RuntimeError(f"blank save {name} missing")
        if (session / "blank.pdf").read_bytes()[:5] != b"%PDF-":
            raise RuntimeError("blank PDF has no %PDF- header")
        paragraphs, _, tables = decoded_package_paragraphs(session / "blank.odt", "odt")
        if paragraphs != ["Blank page text"] or tables != 0:
            raise RuntimeError(f"blank ODT persisted marker/content mismatch before reopen; callbacks={callback_kinds_by_request(observations)}")
        if (session / "blank.rtf").read_bytes() != seed:
            raise RuntimeError("blank source seed was modified")
        bridge.shutdown()
    finally:
        bridge.close()
    verify = Bridge(bridge_bin, lo_program, session, tmp / "profile-blank-verify")
    try:
        reply, _, _ = verify.request({"type": "hello", "protocol": 1, "client": "pho-docs-smoke/0.1.0"})
        if reply.get("type") != "hello":
            raise RuntimeError(f"blank verify hello failed: {reply}")
        reply, _, _ = verify.request({"type": "open", "name": "blank.odt"})
        if reply.get("type") != "document_opened":
            raise RuntimeError(f"reopen blank.odt failed: {reply}")
        reply, events, _ = verify.request({"type": "command", "command": ".uno:SelectAll"})
        # Bridge.request already requires the unique matching ordered receipt
        # and increasing timestamp for SelectAll; also validate accepted operation.
        reopen_observations = [("select-all", events)]
        if reply.get("type") != "accepted" or reply.get("operation") != ".uno:SelectAll":
            raise RuntimeError(f"blank reopen select-all failed: {reply}")
        reply, events, _ = verify.request({"type": "state"})
        reopen_observations.append(("state", events))
        if reply.get("type") != "state" or "blank page text" not in reply.get("selection", "").lower():
            raise RuntimeError(f"blank document lost edited text after persisted ODT marker verified; state={reply.get('type')}, selection length={len(reply.get('selection', ''))}, callbacks={callback_kinds_by_request(reopen_observations)}")
        verify.shutdown()
    finally:
        verify.close()


P4B1_PNG = bytes([
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 6, 0, 0, 0, 31, 21, 196, 137, 0, 0, 0,
    13, 73, 68, 65, 84, 120, 218, 99, 252, 207, 192, 80, 15, 0, 5, 131, 2, 127, 149, 9, 252, 89, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66,
    96, 130,
])

def verify_p4b1_paragraph_spacing(path, paragraphs, wanted, expected_tags):
    """Resolve the assigned paragraph style (not unused XML markers) in this text-only fixture."""
    office = "{urn:oasis:names:tc:opendocument:xmlns:office:1.0}"
    text = "{urn:oasis:names:tc:opendocument:xmlns:text:1.0}"
    style = "{urn:oasis:names:tc:opendocument:xmlns:style:1.0}"
    fo = "{urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0}"
    table = "{urn:oasis:names:tc:opendocument:xmlns:table:1.0}"
    draw = "{urn:oasis:names:tc:opendocument:xmlns:drawing:1.0}"
    with zipfile.ZipFile(path) as odt:
        if odt.testzip() is not None:
            raise RuntimeError(f"{path.name}: invalid ZIP payload")
        content = ET.fromstring(odt.read("content.xml"))
        named = ET.fromstring(odt.read("styles.xml"))
    styles = {}
    default = None
    for root in (named, content):
        for node in root.iter(style + "style"):
            if node.get(style + "family") == "paragraph":
                name = node.get(style + "name")
                if not name or name in styles:
                    raise RuntimeError(f"{path.name}: ambiguous paragraph style {name!r}")
                styles[name] = node
        for node in root.iter(style + "default-style"):
            if node.get(style + "family") == "paragraph":
                if default is not None:
                    raise RuntimeError(f"{path.name}: duplicate default paragraph style")
                default = node

    def line_height(node):
        props = node.find(style + "paragraph-properties") if node is not None else None
        if props is None:
            return None
        # This fixture uses percentage line height, not fixed/minimum spacing.
        if props.get(style + "line-height-at-least") is not None or props.get(style + "line-spacing") is not None:
            raise RuntimeError(f"{path.name}: unexpected alternate paragraph spacing")
        return props.get(fo + "line-height")

    def effective(name):
        seen = set()
        while name:
            if name in seen or name not in styles:
                raise RuntimeError(f"{path.name}: unknown or cyclic paragraph style {name!r}")
            seen.add(name)
            node = styles[name]
            value = line_height(node)
            if value is not None:
                return value
            name = node.get(style + "parent-style-name")
        return line_height(default)

    body = content.find(office + "body/" + office + "text")
    if body is None:
        raise RuntimeError(f"{path.name}: missing Writer body")
    # P4b1 has not inserted its table or image yet. Keep exact paragraph
    # text, order and structure, excluding style metadata outside this body.
    if body.findall(".//" + table + "table") or body.findall(".//" + draw + "image"):
        raise RuntimeError(f"{path.name}: unexpected table/image in spacing fixture")
    direct = [node for node in body if node.tag in (text + "p", text + "h")]
    all_paragraphs = [node for node in body.iter() if node.tag in (text + "p", text + "h")]
    if direct != all_paragraphs or [node.tag for node in direct] != [text + tag for tag in expected_tags]:
        raise RuntimeError(f"{path.name}: paragraph structure changed")
    actual = ["".join(node.itertext()) for node in direct]
    if actual != paragraphs:
        raise RuntimeError(f"{path.name}: paragraph text/order changed: {actual!r}")
    spacing = [effective(node.get(text + "style-name")) for node in direct]
    if not spacing or any(value != wanted for value in spacing):
        raise RuntimeError(f"{path.name}: effective paragraph spacing {spacing!r}, expected {wanted}")


def run_p4b1_tests(bridge_bin, lo_program, session, tmp):
    """Insert table/picture, Layout size/orientation, Home gaps and callbacks against cached LO."""
    session = session.resolve()
    (session / "image-1.png").write_bytes(P4B1_PNG)
    bridge = Bridge(bridge_bin, lo_program, session, tmp / "profile-p4b1")
    try:
        reply, _, _ = bridge.request({"type": "hello", "protocol": 1, "client": "pho-docs-smoke/0.1.0"})
        if reply.get("type") != "hello":
            raise RuntimeError(f"p4b1 hello failed: {reply}")
        reply, _, _ = bridge.request({"type": "open", "name": "source.odt"})
        if reply.get("type") != "document_opened":
            raise RuntimeError(f"p4b1 open failed: {reply}")

        def cmd(command, args=None):
            req = {"type": "command", "command": command}
            if args is not None:
                req["args"] = args
            reply, events, _ = bridge.request(req)
            if reply.get("type") != "accepted":
                raise RuntimeError(f"p4b1 command {command} failed: {reply}")
            return events

        def save(name, fmt):
            reply, _, _ = bridge.request({"type": "save", "name": name, "format": fmt})
            if reply.get("type") != "saved" or reply.get("bytes", 0) <= 0:
                raise RuntimeError(f"p4b1 save {name} failed: {reply}")
            return (session / name).read_bytes()

        def odt_text(name):
            with zipfile.ZipFile(session / name) as odt:
                return odt.read("content.xml").decode("utf-8", "replace") + odt.read("styles.xml").decode("utf-8", "replace")

        def media_box(pdf_bytes):
            m = re.search(rb"/MediaBox\s*\[0 0 ([0-9.]+) ([0-9.]+)\]", pdf_bytes)
            if not m:
                raise RuntimeError("PDF missing MediaBox")
            return float(m.group(1)), float(m.group(2))

        # Layout: paper size + strict .uno:Orientation isLandscape, preserving size across orientation.
        def orientation(landscape):
            cmd(".uno:Orientation", json.dumps({"isLandscape": {"type": "boolean", "value": "true" if landscape else "false"}}, separators=(",", ":")))

        def set_size(code):
            cmd(".uno:AttributePageSize", json.dumps({"PaperFormat": {"type": "long", "value": str(code)}}, separators=(",", ":")))

        def expect_geometry(stem, landscape, width_in, height_in, pdf_w, pdf_h):
            cmd_title = f"{stem}: "
            save(stem + ".odt", "odt")
            save(stem + ".pdf", "pdf")
            xml = odt_text(stem + ".odt")
            if f'fo:page-width="{width_in}"' not in xml or f'fo:page-height="{height_in}"' not in xml:
                raise RuntimeError(cmd_title + f"ODT page size mismatch (want {width_in} x {height_in})")
            wanted_orientation = 'style:print-orientation="landscape"' if landscape else 'style:print-orientation="portrait"'
            # Both page layouts (if any) must agree with print-orientation entries; current layout uses requested orientation.
            if wanted_orientation not in xml:
                raise RuntimeError(cmd_title + f"ODT orientation mismatch: {wanted_orientation}")
            w, h = media_box((session / (stem + ".pdf")).read_bytes())
            if abs(w - pdf_w) > 1.5 or abs(h - pdf_h) > 1.5 or (w > h) != landscape:
                raise RuntimeError(cmd_title + f"PDF MediaBox mismatch: got {w}x{h}, want {pdf_w}x{pdf_h} landscape={landscape}")

        # A4 portrait -> A4 landscape -> change size while landscape -> A5/Legal -> back portrait.
        set_size(4)
        expect_geometry("p4b1-a4", False, "8.2681in", "11.6929in", 595.3, 841.9)
        orientation(True)
        expect_geometry("p4b1-a4-landscape", True, "11.6929in", "8.2681in", 841.9, 595.3)
        set_size(8)
        orientation(True)
        expect_geometry("p4b1-letter-landscape", True, "11in", "8.5in", 792, 612)
        set_size(5)
        orientation(True)
        expect_geometry("p4b1-a5-landscape", True, "8.2681in", "5.8272in", 595.3, 419.6)
        set_size(9)
        orientation(True)
        expect_geometry("p4b1-legal-landscape", True, "14in", "8.5in", 1008, 612)
        # Landscape -> portrait must keep Legal size; A5 size must persist across orientation toggles.
        orientation(False)
        expect_geometry("p4b1-legal-portrait", False, "8.5in", "14in", 612, 1008)
        set_size(5)
        orientation(False)
        expect_geometry("p4b1-a5-portrait", False, "5.8272in", "8.2681in", 419.6, 595.3)
        orientation(True)
        expect_geometry("p4b1-a5-landscape-again", True, "8.2681in", "5.8272in", 595.3, 419.6)
        orientation(False)
        expect_geometry("p4b1-a5-portrait-again", False, "5.8272in", "8.2681in", 419.6, 595.3)

        # Home gaps: right align, indent, paragraph spacing, subscript, Double spacing, clear formatting, marks.
        cmd(".uno:SelectAll")
        for c in (".uno:RightPara", ".uno:IncrementIndent", ".uno:ParaspaceIncrease", ".uno:SubScript"):
            cmd(c)
        save("p4b1-home.odt", "odt")
        home = odt_text("p4b1-home.odt").lower()
        for marker in ('fo:text-align="right"', 'fo:margin-left="0.7874in"', 'fo:margin-top="0.0398in"', 'fo:margin-bottom="0.0398in"', 'text-position="sub 58%"'):
            if marker not in home:
                raise RuntimeError(f"Home gap marker missing: {marker}")
        cmd(".uno:SelectAll")
        cmd(".uno:SpacePara2")
        save("p4b1-double.odt", "odt")
        if 'fo:line-height="200%"' not in odt_text("p4b1-double.odt").lower():
            raise RuntimeError("Double line spacing was not applied")
        paragraphs = ROUNDTRIP_SOURCE_PARAGRAPHS["odt"]
        verify_p4b1_paragraph_spacing(session / "p4b1-double.odt", paragraphs, "200%", ("h", "p", "p"))
        cmd(".uno:SelectAll")
        cmd(".uno:SpacePara1")
        save("p4b1-single.odt", "odt")
        verify_p4b1_paragraph_spacing(session / "p4b1-single.odt", paragraphs, "100%", ("h", "p", "p"))
        cmd(".uno:SelectAll")
        cmd(".uno:SpacePara115")
        save("p4b1-spacing115.odt", "odt")
        verify_p4b1_paragraph_spacing(session / "p4b1-spacing115.odt", paragraphs, "115%", ("h", "p", "p"))
        # Reapply the same value: unchanged formatting still needs an exact
        # ordered completion before the immediately following independent save.
        cmd(".uno:SelectAll")
        cmd(".uno:SpacePara115")
        save("p4b1-spacing115-again.odt", "odt")
        verify_p4b1_paragraph_spacing(session / "p4b1-spacing115-again.odt", paragraphs, "115%", ("h", "p", "p"))
        cmd(".uno:SelectAll")
        cmd(".uno:SpacePara15")
        save("p4b1-spacing150.odt", "odt")
        verify_p4b1_paragraph_spacing(session / "p4b1-spacing150.odt", paragraphs, "150%", ("h", "p", "p"))
        cmd(".uno:SelectAll")
        cmd(".uno:ResetAttributes")
        save("p4b1-reset.odt", "odt")
        reset = odt_text("p4b1-reset.odt").lower()
        for marker in ('fo:text-align="right"', 'text-position="sub', 'fo:margin-top="0.0398in"'):
            if marker in reset:
                raise RuntimeError(f"Clear formatting left direct formatting: {marker}")
        cmd(".uno:ControlCodes")
        _, pump, _ = bridge.request({"type": "paint_tile", "width": 32, "height": 32, "x_twips": 0, "y_twips": 0})
        if not any(ev.get("kind") == "LOK_CALLBACK_STATE_CHANGED" and ev.get("payload") == ".uno:ControlCodes=true" for ev in pump):
            # callback may arrive on a later tile pump
            _, pump2, _ = bridge.request({"type": "paint_tile", "width": 32, "height": 32, "x_twips": 0, "y_twips": 0})
            if not any(ev.get("kind") == "LOK_CALLBACK_STATE_CHANGED" and ev.get("payload") == ".uno:ControlCodes=true" for ev in pump + pump2):
                raise RuntimeError("ControlCodes state callback not observed")
        # Insert table + picture on a fresh selection-free state.
        cmd(".uno:SelectAll")
        cmd(".uno:LeftPara")
        cmd(".uno:IncrementIndent")
        cmd(".uno:InsertTable", '{"Columns":{"type":"long","value":"3"},"Rows":{"type":"long","value":"2"}}')
        save("p4b1-table.odt", "odt")
        table_xml = odt_text("p4b1-table.odt")
        if "<table:table" not in table_xml or 'table:number-columns-repeated="3"' not in table_xml or table_xml.count("<table:table-row") < 2:
            raise RuntimeError("InsertTable did not create a 3x2 table")
        cmd(".uno:InsertGraphic", json.dumps({"FileName": {"type": "string", "value": str(session / "image-1.png")}}, separators=(",", ":")))
        save("p4b1-picture.odt", "odt")
        picture_xml = odt_text("p4b1-picture.odt")
        with zipfile.ZipFile(session / "p4b1-picture.odt") as odt:
            if "<draw:image" not in picture_xml or not any(name.startswith("Pictures/") for name in odt.namelist()):
                raise RuntimeError("InsertGraphic did not embed the image")
        if save("p4b1-picture.pdf", "pdf")[:5] != b"%PDF-":
            raise RuntimeError("picture PDF missing header")
        bridge.shutdown()
    finally:
        bridge.close()


def main():
    if len(sys.argv) != 3:
        sys.stderr.write("usage: check-bridge-handshake.py <bridge> <lo_program_dir>\n")
        return 2
    observation_self_test()
    bridge_bin, lo_program = Path(sys.argv[1]), Path(sys.argv[2])
    samples = Path(__file__).resolve().parent.parent / "sample" / "p0"
    with tempfile.TemporaryDirectory(prefix="pho-docs-bridge-smoke-") as tmp:
        tmp = Path(tmp)
        session = tmp / "session"
        profile = tmp / "profile"
        session.mkdir()
        profile.mkdir()
        for target, source in SAMPLE_FILES.items():
            shutil.copy(samples / source, session / target)
        try:
            opened = run_handshake_and_open(bridge_bin, lo_program, session, tmp)
            run_pointer_selection_test(bridge_bin, lo_program, session, tmp)
            run_graphic_selection_test(bridge_bin, lo_program, session, tmp)
            runpy.run_path(str(Path(__file__).with_name("check-bridge-read-mode.py")))["run_native_read_mode_test"](Bridge, bridge_bin, lo_program, tmp)
            run_selected_right_test(bridge_bin, lo_program, session, tmp)
            run_page_geometry_test(bridge_bin, lo_program, session, tmp)
            run_pagebreak_persistence_test(bridge_bin, lo_program, session, tmp)
            run_insert_table_persistence_test(bridge_bin, lo_program, session, tmp)
            other = Bridge(bridge_bin, lo_program, session, tmp / "profile-edit")
            try:
                run_document_and_negative_tests(other, session)
            finally:
                other.close()
            verify = Bridge(bridge_bin, lo_program, session, tmp / "profile-find-reopen")
            try:
                reply, _, _ = verify.request({"type": "hello", "protocol": 1, "client": "pho-docs-smoke/0.1.0"})
                if reply.get("type") != "hello":
                    raise RuntimeError(f"find reopen hello failed: {reply}")
                reply, _, _ = verify.request({"type": "open", "name": "find.odt"})
                if reply.get("type") != "document_opened":
                    raise RuntimeError(f"find reopen failed: {reply}")
                verify.request({"type": "command", "command": ".uno:SelectAll"})
                reply, _, _ = verify.request({"type": "state"})
                reopened_text = reply.get("selection", "") if reply.get("type") == "state" else ""
                if "Hi" not in reopened_text or "section" not in reopened_text or "Hello" in reopened_text:
                    raise RuntimeError(f"find/replace content not reopened: {reply}")
                verify.shutdown()
            finally:
                verify.close()
            run_blank_document_test(bridge_bin, lo_program, session, tmp)
            run_p4b1_tests(bridge_bin, lo_program, session, tmp)
            # All four paragraph alignments: real changed/repeated native completion and
            # independent assigned-property verification in same-format ODT/DOCX.
            repo = Path(__file__).resolve().parent.parent
            subprocess.run([sys.executable, "-I", str(repo / "scripts/check-bridge-align4.py"),
                            "--repo", str(repo), "--bridge", str(bridge_bin.resolve()),
                            "--lo-program", str(lo_program.resolve()), "--output", str(tmp / "align4"),
                            "--expect-completion"], check=True)
            # All six exact typed pairs, including repeated numbered selection.
            subprocess.run([sys.executable, "-I", str(repo / "scripts/check-bridge-styleapply.py"),
                            "--repo", str(repo), "--bridge", str(bridge_bin.resolve()),
                            "--lo-program", str(lo_program.resolve()), "--output", str(tmp / "styleapply"),
                            "--expect-completion"], check=True)
            # Pinned native callback success may be false; exact identity/time
            # proves completion only. Separately verify assigned spacing after
            # each immediate same-format save, including zero-floor repeats.
            subprocess.run([sys.executable, "-I", str(repo / "scripts/check-bridge-paraspace2.py"),
                            "--repo", str(repo), "--bridge", str(bridge_bin.resolve()),
                            "--lo-program", str(lo_program.resolve()), "--output", str(tmp / "paraspace2"),
                            "--expect-completion"], check=True)
            print(
                f"BRIDGE LOK SMOKE PASS: opened/edited/saved/reopened {opened} formats + actual pointer text/caret/graphic + selected Right and explicit selection replacement + find/replace + authoritative mixed page geometry + blank seed/page break + P4b1 table/picture/layout/home gaps + ALIGN4 + StyleApply + Paraspace2 exact completion/persistence, tile/command/input/save-negative checks passed"
            )
            return 0
        except Exception as error:
            sys.stderr.write(f"BRIDGE LOK SMOKE FAIL: {error}\n")
            return 1


if __name__ == "__main__":
    sys.exit(main())
