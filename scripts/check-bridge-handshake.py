#!/usr/bin/env python3
"""Smoke/integration tests for the C++ LOK bridge against the pinned cache."""
import json
import os
import re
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


ROUNDTRIP_EDIT_PREFIX = "xin chàoPHO Docs P0 sample"


def receipt_callback_kinds(events):
    """Only callback kind names, never document text/selection."""
    return sorted(event.get("kind", "") for event in events if event.get("type") == "callback")


def persisted_roundtrip_edit(path, ext):
    """This synthetic fixture inserts the exact marker before the first line.

    Do not accept a substring of the original greeting ('Xin chào!').
    Inspect the actual saved artifact before testing the independent reopen.
    """
    if ext in ("odt", "docx"):
        member = "content.xml" if ext == "odt" else "word/document.xml"
        with zipfile.ZipFile(path) as archive:
            text = "".join(ET.fromstring(archive.read(member)).itertext())
        return text.startswith(ROUNDTRIP_EDIT_PREFIX)
    if ext == "txt":
        return path.read_text(encoding="utf-8-sig").startswith(ROUNDTRIP_EDIT_PREFIX)
    if ext == "rtf":
        # Pinned Writer serializes à as \u224 with an ANSI fallback. Accept
        # the corresponding single-byte/escaped forms of this exact prefix.
        return re.search(rb"xin ch(?:\\u224(?:\\'[eE]0|\?)|\\'[eE]0|\xe0)oPHO Docs P0 sample", path.read_bytes()) is not None
    raise ValueError(f"unexpected roundtrip format {ext}")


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
            source_bytes = (session / session_name).read_bytes()
            if persisted_roundtrip_edit(session / session_name, ext):
                raise RuntimeError(f"roundtrip {ext} marker is already present in the source fixture")
            edit_callbacks = {}
            # A fresh document has no undo/redo history. Both legitimate no-op commands still
            # complete; a false callback status must not turn them into a core timeout/restart.
            for command in (".uno:Undo", ".uno:Redo"):
                reply, events, _ = bridge.request({"type": "command", "command": command})
                receipts = [json.loads(event["payload"]) for event in events if event.get("kind") == "LOK_CALLBACK_UNO_COMMAND_RESULT"]
                matching = [receipt for receipt in receipts if receipt.get("commandName") == command]
                if reply.get("type") != "accepted" or len(matching) != 1:
                    raise RuntimeError(f"fresh {ext} {command} did not complete before acknowledgement: {reply}, {matching}")
            if (session / session_name).read_bytes() != source_bytes:
                raise RuntimeError(f"fresh {ext} no-op command changed its source")
            reply, events, _ = bridge.request({"type": "ext_text_input", "event": "input", "text": "xin chào"})
            edit_callbacks["input"] = receipt_callback_kinds(events)
            if reply.get("type") != "accepted":
                raise RuntimeError(f"edit failed for {session_name}: {reply}")
            reply, events, _ = bridge.request({"type": "ext_text_input", "event": "end", "text": ""})
            edit_callbacks["end"] = receipt_callback_kinds(events)
            if reply.get("type") != "accepted":
                raise RuntimeError(f"edit end failed for {session_name}: {reply}")
            out_name = f"roundtrip.{ext}"
            reply, events, _ = bridge.request({"type": "save", "name": out_name, "format": ext})
            edit_callbacks["save"] = receipt_callback_kinds(events)
            if reply.get("type") != "saved" or reply.get("bytes", 0) <= 0:
                raise RuntimeError(f"save {ext} failed: {reply}")
            if (session / session_name).read_bytes() != source_bytes:
                raise RuntimeError(f"source {session_name} was modified by bridge edit/save")
            if not persisted_roundtrip_edit(session / out_name, ext):
                raise RuntimeError(f"roundtrip {ext} persisted artifact lost exact edit prefix; save receipt={reply}, callbacks={edit_callbacks}")
            bridge.shutdown()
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
            verify_callbacks = receipt_callback_kinds(events)
            matching = [json.loads(event["payload"]) for event in events if event.get("kind") == "LOK_CALLBACK_UNO_COMMAND_RESULT"]
            matching = [receipt for receipt in matching if receipt.get("commandName") == ".uno:SelectAll"]
            if reply.get("type") != "accepted":
                raise RuntimeError(f"verify select-all {ext} failed: {reply}")
            if len(matching) != 1:
                raise RuntimeError(f"verify select-all {ext} missing matching receipt: {verify_callbacks}")
            reply, _, _ = verify.request({"type": "state"})
            if reply.get("type") != "state" or "in chào" not in reply.get("selection", "").lower():
                raise RuntimeError(f"roundtrip {ext} lost edited text despite persisted marker; select callbacks={verify_callbacks}, state={reply.get('type')}, selection length={len(reply.get('selection', ''))}")
            if not reply.get("selection", "").startswith(ROUNDTRIP_EDIT_PREFIX):
                raise RuntimeError(f"roundtrip {ext} reopened without exact prefix despite persisted marker; select callbacks={verify_callbacks}, selection length={len(reply.get('selection', ''))}")
            verify.shutdown()
        finally:
            verify.close()
        opened += 1
    return opened


def run_pointer_selection_test(bridge_bin, lo_program, session, tmp):
    # Real pinned-core integration: the bundled DOCX starts on the first line
    # near (1724, 1724) twips. Exercise actual logical-left input, not SelectAll.
    bridge = Bridge(bridge_bin, lo_program, session, tmp / "profile-pointer-selection")
    try:
        reply, _, _ = bridge.request({"type": "hello", "protocol": 1, "client": "pho-docs-pointer-smoke"})
        if reply.get("type") != "hello":
            raise RuntimeError(f"pointer hello failed: {reply}")
        reply, _, _ = bridge.request({"type": "open", "name": "source.docx"})
        if reply.get("type") != "document_opened":
            raise RuntimeError(f"pointer open failed: {reply}")

        def pump():
            return bridge.request({"type": "paint_tile", "width": 64, "height": 64, "x_twips": 0, "y_twips": 0})[1]

        pump()
        seen = set()
        for event, x in (("button_down", 1750), ("move", 2300), ("move", 3600), ("button_up", 3600)):
            reply, events, _ = bridge.request({"type": "mouse", "event": event, "x": x, "y": 1800, "count": 1, "button": 0, "modifiers": 0})
            if reply.get("type") != "accepted":
                raise RuntimeError(f"pointer {event} failed: {reply}")
            seen.update(e.get("kind") for e in events + pump() if e.get("type") == "callback")
        reply, _, _ = bridge.request({"type": "state"})
        if reply.get("selection") != "PHO Docs P0 sample" or "LOK_CALLBACK_TEXT_SELECTION" not in seen:
            raise RuntimeError(f"real pointer drag did not select the expected text: {reply}, callbacks={seen}")
        # The same single logical-index allowlist remains enforced.
        for button in (1, 2):
            reply, _, _ = bridge.request({"type": "mouse", "event": "move", "x": 1750, "y": 1800, "count": 1, "button": button, "modifiers": 0})
            if reply.get("type") != "accepted":
                raise RuntimeError(f"approved logical mouse button {button} rejected: {reply}")
        for bad in (-1, 3, 4):
            expect_error(bridge, {"type": "mouse", "event": "move", "x": 1750, "y": 1800, "count": 1, "button": bad, "modifiers": 0}, "bad_mouse_event")
        bridge.shutdown()
    finally:
        bridge.close()


def run_right_collapse_safety_test(bridge_bin, lo_program, session, tmp):
    # Actual selection collapse receipt and persisted content, not a mock key
    # event or a selection-text-only claim. All inputs are repository fixtures.
    fixtures = Path(__file__).resolve().parent.parent / "fixtures" / "doc-fidelity"
    markers = ("PHO Docs fidelity basic text", "Second paragraph", "Symbols:")
    def persisted_text(path, extension):
        if extension in ("docx", "odt"):
            with zipfile.ZipFile(path) as archive:
                xml = archive.read("word/document.xml" if extension == "docx" else "content.xml")
            return "".join(ET.fromstring(xml).itertext())
        return path.read_text(encoding="utf-8-sig", errors="replace")

    for extension in ("docx", "odt", "rtf", "txt"):
        name = f"collapse.{extension}"
        source = fixtures / f"basic-text.{extension}"
        shutil.copy(source, session / name)
        bridge = Bridge(bridge_bin, lo_program, session, tmp / f"profile-right-collapse-{extension}")
        try:
            def accepted(request):
                reply, events, _ = bridge.request(request)
                if reply.get("type") != "accepted":
                    raise RuntimeError(f"{extension} collapse operation failed: {request.get('type')}, {reply}")
                return events

            def key(code, event, modifiers=0):
                return accepted({"type": "key", "event": event, "char_code": 0, "key_code": code, "modifiers": modifiers})

            def select_all():
                events = accepted({"type": "command", "command": ".uno:SelectAll"})
                receipts = [json.loads(e["payload"]) for e in events if e.get("kind") == "LOK_CALLBACK_UNO_COMMAND_RESULT"]
                if sum(r.get("commandName") == ".uno:SelectAll" for r in receipts) != 1:
                    raise RuntimeError(f"{extension} collapse SelectAll completion missing")

            def selection():
                return bridge.request({"type": "state"})[0].get("selection", "")

            def text(marker):
                accepted({"type": "ext_text_input", "event": "input", "text": marker})
                accepted({"type": "ext_text_input", "event": "end", "text": ""})

            def save(stem):
                filename = f"{stem}-{extension}.{extension}"
                reply, _, _ = bridge.request({"type": "save", "name": filename, "format": extension})
                if reply.get("type") != "saved":
                    raise RuntimeError(f"{extension} collapse save failed: {reply}")
                return persisted_text(session / filename, extension)

            reply, _, _ = bridge.request({"type": "hello", "protocol": 1, "client": "pho-docs-right-collapse"})
            if reply.get("type") != "hello":
                raise RuntimeError(f"collapse hello failed: {reply}")
            reply, _, _ = bridge.request({"type": "open", "name": name})
            if reply.get("type") != "document_opened":
                raise RuntimeError(f"collapse open failed: {reply}")
            bridge.request({"type": "paint_tile", "width": 128, "height": 128, "x_twips": 0, "y_twips": 0})
            # A caret-only Right must remain an ordinary key pair.
            key(0x0403, "key_input")
            key(0x0403, "key_up")
            if selection():
                raise RuntimeError(f"{extension} caret Right unexpectedly selected text")
            select_all()
            before = selection()
            if not all(marker in before for marker in markers):
                raise RuntimeError(f"{extension} collapse fixture text missing before edit")
            # Exercise the same baseline PDF and second SelectAll sequence as fidelity.
            reply, _, _ = bridge.request({"type": "save", "name": f"collapse-base-{extension}.pdf", "format": "pdf"})
            if reply.get("type") != "saved":
                raise RuntimeError(f"{extension} collapse baseline PDF failed")
            select_all()
            down = key(0x0403, "key_input")
            if not any(e.get("kind") == "LOK_CALLBACK_TEXT_SELECTION" and e.get("payload") == "" for e in down):
                raise RuntimeError(f"{extension} Right down lacked genuine empty selection receipt before up; callbacks={receipt_callback_kinds(down)}")
            key(0x0403, "key_up")
            # No intervening state/pump/sleep between matching key-up and IME.
            text("PHOEDIT")
            select_all()
            after = selection()
            if not all(marker in after for marker in (*markers, "PHOEDIT")):
                raise RuntimeError(f"{extension} collapse edit lost original selection text")
            persisted = save("collapse-preserved")
            if not all(marker in persisted for marker in (*markers, "PHOEDIT")):
                raise RuntimeError(f"{extension} collapse edit lost persisted original text")
            # A genuine Shift navigation selects the final inserted character;
            # intentional replacement must remain available, not be suppressed.
            down = key(0x0403, "key_input")
            if not any(e.get("kind") == "LOK_CALLBACK_TEXT_SELECTION" and e.get("payload") == "" for e in down):
                raise RuntimeError(f"{extension} second collapse receipt missing")
            key(0x0403, "key_up")
            key(0x0402, "key_input", 1)
            key(0x0402, "key_up", 1)
            bridge.request({"type": "paint_tile", "width": 64, "height": 64, "x_twips": 0, "y_twips": 0})
            if selection() != "T":
                raise RuntimeError(f"{extension} Shift+Left did not select last inserted character")
            text("Z")
            select_all()
            partial = selection()
            persisted = save("collapse-shift-replace")
            if not all(marker in partial for marker in (*markers, "PHOEDIZ")):
                raise RuntimeError(f"{extension} intentional partial replacement state mismatch; selection length={len(partial)}, persisted marker={'PHOEDIZ' in persisted}")
            if not all(marker in persisted for marker in (*markers, "PHOEDIZ")):
                raise RuntimeError(f"{extension} intentional partial replacement did not persist")
            # Explicit SelectAll + text is a deliberate whole selection replacement.
            text("USERREPLACE")
            select_all()
            explicit = selection()
            persisted = save("collapse-explicit-replace")
            if explicit.strip() != "USERREPLACE":
                raise RuntimeError(f"{extension} explicit replacement state mismatch; selection length={len(explicit)}, persisted marker={'USERREPLACE' in persisted}, original marker present={any(marker in persisted for marker in markers)}")
            if "USERREPLACE" not in persisted or any(marker in persisted for marker in markers):
                raise RuntimeError(f"{extension} explicit replacement did not persist as requested")
            if (session / name).read_bytes() != source.read_bytes():
                raise RuntimeError(f"{extension} collapse source file changed")
            bridge.shutdown()
        finally:
            bridge.close()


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


def run_document_and_negative_tests(bridge, session):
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
    def find(q, backward=False, replace=None, command=None):
        args = {"SearchItem.SearchString": {"type": "string", "value": q}, "SearchItem.Backward": {"type": "boolean", "value": "true" if backward else "false"}}
        if replace is not None:
            args["SearchItem.ReplaceString"] = {"type": "string", "value": replace}
            args["SearchItem.Command"] = {"type": "long", "value": str(command)}
        reply, events, _ = bridge.request(
            {"type": "command", "command": ".uno:ExecuteSearch", "args": json.dumps(args, separators=(",", ":"), ensure_ascii=False)}
        )
        receipts = [json.loads(event["payload"]) for event in events if event.get("kind") == "LOK_CALLBACK_UNO_COMMAND_RESULT"]
        matching = [receipt for receipt in receipts if receipt.get("commandName") == ".uno:ExecuteSearch"]
        if reply.get("type") != "accepted" or len(matching) != 1:
            raise RuntimeError(f"find {q!r} did not complete before acknowledgement: {reply}, {matching}")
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
                   ".uno:ParaspaceIncrease", ".uno:ParaspaceDecrease", ".uno:SpacePara2", ".uno:SpacePara115", ".uno:SubScript",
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
    state_callbacks = {"select_all": receipt_callback_kinds(events)}
    if reply.get("type") != "accepted":
        raise RuntimeError(f"SelectAll failed: {reply}")
    reply, events, _ = bridge.request(
        {"type": "command", "command": ".uno:Bold", "args": '{"Bold":{"type":"boolean","value":"true"}}'}
    )
    state_callbacks["bold"] = receipt_callback_kinds(events)
    if reply.get("type") != "accepted":
        raise RuntimeError(f"Bold failed: {reply}")
    callback_kinds = {event.get("kind") for event in events if event.get("type") == "callback"}
    if "LOK_CALLBACK_STATE_CHANGED" not in callback_kinds:
        _, pump_events, _ = bridge.request({"type": "paint_tile", "width": 64, "height": 64, "x_twips": 0, "y_twips": 0})
        state_callbacks["paint"] = receipt_callback_kinds(pump_events)
        callback_kinds |= {event.get("kind") for event in pump_events if event.get("type") == "callback"}
    if "LOK_CALLBACK_STATE_CHANGED" not in callback_kinds:
        raise RuntimeError(f"expected state callback, got {callback_kinds}; command-stage callbacks={state_callbacks}")

    input_callbacks = {}
    reply, events, _ = bridge.request({"type": "key", "event": "key_input", "char_code": 88, "key_code": 0})
    input_callbacks["key"] = receipt_callback_kinds(events)
    if reply.get("type") != "accepted":
        raise RuntimeError(f"key failed: {reply}")
    reply, events, _ = bridge.request({"type": "ext_text_input", "event": "input", "text": "xin chào"})
    input_callbacks["ime_input"] = receipt_callback_kinds(events)
    if reply.get("type") != "accepted":
        raise RuntimeError(f"ext text input failed: {reply}")
    reply, events, _ = bridge.request({"type": "ext_text_input", "event": "end", "text": ""})
    input_callbacks["ime_end"] = receipt_callback_kinds(events)
    if reply.get("type") != "accepted":
        raise RuntimeError(f"ext text input end failed: {reply}")
    reply, events, _ = bridge.request({"type": "mouse", "event": "move", "x": 10, "y": 10, "count": 1, "button": 0, "modifiers": 0})
    input_callbacks["mouse_move"] = receipt_callback_kinds(events)
    if reply.get("type") != "accepted":
        raise RuntimeError(f"mouse failed: {reply}")
    seen = {event.get("kind") for event in events if event.get("type") == "callback"}
    if not any(kind in seen for kind in ("LOK_CALLBACK_INVALIDATE_VISIBLE_CURSOR", "LOK_CALLBACK_TEXT_SELECTION", "LOK_CALLBACK_TEXT_SELECTION_START", "LOK_CALLBACK_TEXT_SELECTION_END")):
        _, pump_events, _ = bridge.request({"type": "paint_tile", "width": 64, "height": 64, "x_twips": 0, "y_twips": 0})
        input_callbacks["paint"] = receipt_callback_kinds(pump_events)
        events.extend(pump_events)
        seen |= {event.get("kind") for event in pump_events if event.get("type") == "callback"}
    if not any(kind in seen for kind in ("LOK_CALLBACK_INVALIDATE_VISIBLE_CURSOR", "LOK_CALLBACK_TEXT_SELECTION", "LOK_CALLBACK_TEXT_SELECTION_START", "LOK_CALLBACK_TEXT_SELECTION_END")):
        raise RuntimeError(f"expected caret/selection callback, got {seen}; input-stage callbacks={input_callbacks}")
    reply, _, _ = bridge.request({"type": "state"})
    if reply.get("type") != "state" or "truncated" not in reply:
        raise RuntimeError(f"state failed: {reply}")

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
            raise RuntimeError(f"format command {command} failed: {reply}")
        if command == ".uno:DefaultBullet":
            receipts = [json.loads(event["payload"]) for event in events if event.get("kind") == "LOK_CALLBACK_UNO_COMMAND_RESULT"]
            matching = [receipt for receipt in receipts if receipt.get("commandName") == command]
            if reply.get("operation") != command or len(matching) != 1:
                raise RuntimeError(f"DefaultBullet accepted before its unique completion receipt; matching={len(matching)}")
            # Completion and persisted effect are independent: the existing
            # text:list gate below still verifies the actual edit, rather
            # than treating any callback success flag as authoritative.
        return receipt_callback_kinds(events)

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
    list_callbacks = {"select_all": cmd(".uno:SelectAll"), "bullet": cmd(".uno:DefaultBullet")}
    reply, events, _ = bridge.request({"type": "save", "name": "bullet.odt", "format": "odt"})
    list_callbacks["bullet_save"] = receipt_callback_kinds(events)
    with zipfile.ZipFile(session / "bullet.odt") as odt:
        if "<text:list" not in odt.read("content.xml").decode("utf-8"):
            raise RuntimeError(f"DefaultBullet did not create a text:list; save={reply.get('type')}; callbacks={list_callbacks}")
    list_callbacks["numbering_style"] = cmd(".uno:StyleApply", '{"Style":{"type":"string","value":"Numbering 123"},"FamilyName":{"type":"string","value":"NumberingStyles"}}')
    reply, events, _ = bridge.request({"type": "save", "name": "numbered.odt", "format": "odt"})
    list_callbacks["numbered_save"] = receipt_callback_kinds(events)
    with zipfile.ZipFile(session / "numbered.odt") as odt:
        numbered = odt.read("content.xml").decode("utf-8")
        numbered_styles = odt.read("styles.xml").decode("utf-8")
    # A style definition alone is not evidence that the command applied it.
    text_ns = "urn:oasis:names:tc:opendocument:xmlns:text:1.0"
    list_styles = [node.get(f"{{{text_ns}}}style-name") for node in ET.fromstring(numbered).iter(f"{{{text_ns}}}list")]
    if ("<text:list" not in numbered or "Numbering_20_123" not in (numbered + numbered_styles)
            or "Numbering_20_123" not in list_styles):
        raise RuntimeError(f"Numbering 123 style did not create a numbered text:list; save={reply.get('type')}; actual list styles={list_styles}; callbacks={list_callbacks}")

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
    bridge.shutdown()


def run_blank_document_test(bridge_bin, lo_program, session, tmp):
    """New blank seed (minimal RTF) opens, edits, saves ODT/PDF and reopens."""
    seed = "{\\rtf1\\ansi\\deff0{\\fonttbl{\\f0 Noto Sans;}}\\f0\\fs24 }".encode("utf-8")
    (session / "blank.rtf").write_bytes(seed)
    bridge = Bridge(bridge_bin, lo_program, session, tmp / "profile-blank")
    phases = []
    try:
        reply, _, _ = bridge.request({"type": "hello", "protocol": 1, "client": "pho-docs-smoke/0.1.0"})
        if reply.get("type") != "hello":
            raise RuntimeError(f"blank hello failed: {reply}")
        reply, _, _ = bridge.request({"type": "open", "name": "blank.rtf"})
        if reply.get("type") != "document_opened" or reply.get("width_twips", 0) <= 0:
            raise RuntimeError(f"open blank.rtf failed: {reply}")
        for kind, text in (("input", "Blank page text"), ("end", "")):
            reply, events, _ = bridge.request({"type": "ext_text_input", "event": kind, "text": text})
            phases.append((f"edit-{kind}", reply.get("type"), sorted({event.get("kind", "") for event in events})))
            if reply.get("type") != "accepted":
                raise RuntimeError(f"blank edit failed: {reply}")
        for name, fmt in (("blank.odt", "odt"), ("blank.pdf", "pdf")):
            reply, events, _ = bridge.request({"type": "save", "name": name, "format": fmt})
            phases.append((f"save-{fmt}", reply.get("type"), sorted({event.get("kind", "") for event in events})))
            if reply.get("type") != "saved" or reply.get("bytes", 0) <= 0:
                raise RuntimeError(f"blank save {name} failed: {reply}")
            if not (session / name).is_file():
                raise RuntimeError(f"blank save {name} missing")
        if (session / "blank.pdf").read_bytes()[:5] != b"%PDF-":
            raise RuntimeError("blank PDF has no %PDF- header")
        # Distinguish a persisted write loss from a fresh reopen/selection
        # read failure. This is the same synthetic marker as the original
        # round-trip assertion; no document text is emitted in diagnostics.
        with zipfile.ZipFile(session / "blank.odt") as odt:
            persisted = "".join(ET.fromstring(odt.read("content.xml")).itertext())
        if "blank page text" not in persisted.lower():
            raise RuntimeError(f"blank saved ODT missing edited marker before reopen; phase receipts: {phases}")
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
        receipts = [
            json.loads(event["payload"]) for event in events
            if event.get("kind") == "LOK_CALLBACK_UNO_COMMAND_RESULT"
        ]
        matching = [receipt for receipt in receipts if receipt.get("commandName") == ".uno:SelectAll"]
        if reply.get("type") != "accepted" or reply.get("operation") != ".uno:SelectAll" or len(matching) != 1:
            raise RuntimeError(f"blank reopen SelectAll missing unique completion receipt; response={reply.get('type')}, matching={len(matching)}")
        reply, state_events, _ = verify.request({"type": "state"})
        if reply.get("type") != "state" or "blank page text" not in reply.get("selection", "").lower():
            raise RuntimeError(
                "blank document lost edited text after persisted ODT marker verified; "
                f"state={reply.get('type')}, selection length={len(reply.get('selection', ''))}, "
                f"SelectAll receipt status={matching[0].get('success')}, "
                f"state callbacks={sorted({event.get('kind', '') for event in state_events})}"
            )
        verify.shutdown()
    finally:
        verify.close()


P4B1_PNG = bytes([
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 6, 0, 0, 0, 31, 21, 196, 137, 0, 0, 0,
    13, 73, 68, 65, 84, 120, 218, 99, 252, 207, 192, 80, 15, 0, 5, 131, 2, 127, 149, 9, 252, 89, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66,
    96, 130,
])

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
            run_right_collapse_safety_test(bridge_bin, lo_program, session, tmp)
            run_page_geometry_test(bridge_bin, lo_program, session, tmp)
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
            print(
                f"BRIDGE LOK SMOKE PASS: opened/edited/saved/reopened {opened} formats + actual pointer selection + selected-text Right collapse and intentional replacement + authoritative mixed page geometry + find/replace + blank seed/page break + P4b1 table/picture/layout/home gaps, tile/command/input/save-negative checks passed"
            )
            return 0
        except Exception as error:
            sys.stderr.write(f"BRIDGE LOK SMOKE FAIL: {error}\n")
            return 1


if __name__ == "__main__":
    sys.exit(main())
