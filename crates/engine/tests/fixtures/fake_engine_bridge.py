#!/usr/bin/env python3
import json
import shutil
import struct
import sys
import zipfile
from pathlib import Path

# Deterministic original one-page classic PDF; bytes match fake-simple.pdf.
FAKE_PDF = b'%PDF-1.4\n1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << >> /Contents 4 0 R >>\nendobj\n4 0 obj\n<< /Length 0 >>\nstream\n\nendstream\nendobj\nxref\n0 5\n0000000000 65535 f \n0000000009 00000 n \n0000000058 00000 n \n0000000115 00000 n \n0000000219 00000 n \ntrailer\n<< /Size 5 /Root 1 0 R >>\nstartxref\n268\n%%EOF\n'

session_dir = None
truncated_state = False
selected_text = "fake"
control_codes = False
fail_insert_graphic = False
document_size = [12808, 16408]
geometry_pages = None
geometry_mode = "valid"
geometry_fail_second_input = 0
geometry_fail_replace = False
args = sys.argv[1:]
i = 0
while i < len(args):
    if args[i] == "--session-dir" and i + 1 < len(args):
        session_dir = Path(args[i + 1])
        i += 2
    else:
        i += 1
if session_dir is None:
    raise SystemExit(2)


def read_frame():
    header = sys.stdin.buffer.read(4)
    if not header:
        return None
    if len(header) != 4:
        raise SystemExit(3)
    length = struct.unpack(">I", header)[0]
    body = b""
    while len(body) < length:
        chunk = sys.stdin.buffer.read(length - len(body))
        if not chunk:
            raise SystemExit(4)
        body += chunk
    return body[0], body[1:]


def send(obj, kind=1):
    payload = json.dumps(obj, separators=(",", ":")).encode()
    sys.stdout.buffer.write(struct.pack(">I", len(payload) + 1) + bytes([kind]) + payload)
    sys.stdout.buffer.flush()


while True:
    frame = read_frame()
    if frame is None:
        break
    kind, payload = frame
    if kind != 1:
        break
    message = json.loads(payload)
    mtype = message.get("type")
    if mtype == "hello":
        send({"type": "hello", "protocol": 1, "product": "PHO Docs Core", "version": "0.1.0", "build_id": "fake-engine", "lok_ready": False})
    elif mtype == "open":
        name = message.get("name", "")
        if not (session_dir / name).is_file():
            send({"type": "error", "code": "load_failed", "message": "missing source"})
        else:
            send({"type": "document_opened", "width_twips": 12808, "height_twips": 16408, "tile_mode": 1})
    elif mtype == "save":
        name = message.get("name", "")
        fmt = message.get("format", "")
        source = None
        for candidate in ("source.odt", "source.docx", "source.rtf", "source.txt"):
            if (session_dir / candidate).is_file():
                source = session_dir / candidate
                break
        if source is None:
            send({"type": "error", "code": "save_failed", "message": "missing source"})
            continue
        if fmt == "pdf":
            (session_dir / name).write_bytes(FAKE_PDF)
        elif fmt == "docx" and source.suffix != ".docx":
            # Cross-format fake only; keep same-format malformed bytes unchanged.
            with zipfile.ZipFile(session_dir / name, "w") as package:
                package.writestr(zipfile.ZipInfo("[Content_Types].xml"), b'<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>')
                package.writestr(zipfile.ZipInfo("_rels/.rels"), b'<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>')
                package.writestr(zipfile.ZipInfo("word/document.xml"), b'<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:r><w:t>Converted synthetic text</w:t></w:r></w:p></w:body></w:document>')
        elif fmt == "odt" and source.suffix != ".odt":
            # Cross-format fake export; same-format intentionally preserves all input
            # bytes so malformed-input tests are not silently healed.
            mime = b"application/vnd.oasis.opendocument.text"
            with zipfile.ZipFile(session_dir / name, "w") as package:
                package.writestr(zipfile.ZipInfo("mimetype"), mime)
                package.writestr(zipfile.ZipInfo("content.xml"), b'<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0"><office:body><office:text/></office:body></office:document-content>')
                package.writestr(zipfile.ZipInfo("META-INF/manifest.xml"), b'<manifest:manifest xmlns:manifest="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0"><manifest:file-entry manifest:full-path="/" manifest:media-type="application/vnd.oasis.opendocument.text"/><manifest:file-entry manifest:full-path="content.xml" manifest:media-type="text/xml"/></manifest:manifest>')
        elif fmt == "txt" and source.suffix != ".txt":
            (session_dir / name).write_bytes(b"converted synthetic text\n")
        else:
            shutil.copyfile(source, session_dir / name)
        send({"type": "saved", "name": name, "format": fmt, "bytes": (session_dir / name).stat().st_size})
    elif mtype == "page_geometry":
        if geometry_mode == "unsupported":
            send({"type": "error", "code": "unknown_request", "message": "optional geometry unavailable"})
            continue
        if geometry_mode == "missing":
            send({"type": "page_geometry", "geometry": None})
            continue
        width, height = document_size
        pages = [{"x": 0, "y": 0, "width": width, "height": height}] if geometry_pages is None else geometry_pages
        geometry = {"width_twips": width, "height_twips": height, "page_count": len(pages), "pages": pages}
        if geometry_mode == "invalid":
            geometry["page_count"] += 1
        if geometry_mode == "wrong_exact_extent":
            geometry["width_twips"] -= 1
        if geometry_mode == "query_invalidated_once":
            geometry_mode = "valid"
            send({"type": "callback", "kind": "LOK_CALLBACK_INVALIDATE_TILES", "payload": f"0, 0, {width}, {height}"}, kind=2)
        send({"type": "page_geometry", "geometry": geometry})
    elif mtype == "set_view_read_only":
        enabled = message.get("enabled")
        if type(enabled) is not bool or set(message) != {"type", "enabled"}:
            send({"type": "error", "code": "view_mode_bad_request", "message": "invalid view mode"})
        else:
            send({"type": "view_read_only_set", "enabled": enabled, "view_id": 0})
    elif mtype == "paint_tile":
        width = int(message.get("width", 0))
        height = int(message.get("height", 0))
        send({"type": "tile", "width": width, "height": height, "tile_mode": 1, "byte_len": width * height * 4})
        sys.stdout.buffer.write(struct.pack(">I", width * height * 4 + 1) + b"\x03" + bytes([7]) * (width * height * 4))
        sys.stdout.buffer.flush()
    elif mtype == "ext_text_input":
        if geometry_fail_second_input and message.get("event") == "input":
            geometry_fail_second_input -= 1
            if not geometry_fail_second_input:
                send({"type": "error", "code": "input_failed", "message": "forced partial input failure"})
                continue
        send({"type": "accepted", "operation": "ext_text_input"})
    elif mtype == "key":
        send({"type": "accepted", "operation": "key"})
    elif mtype == "mouse":
        try:
            (session_dir / "last_mouse.txt").write_text(f"{message.get('x', 0)},{message.get('y', 0)},{message.get('button', 0)}")
        except OSError:
            pass
        send({"type": "accepted", "operation": "mouse"})
    elif mtype == "command":
        command = message.get("command")
        if command == ".uno:ExecuteSearch":
            try:
                parsed = json.loads(message.get("args", "{}"))
            except Exception:
                parsed = {}
            query = parsed.get("SearchItem.SearchString", {}).get("value", "")
            cmd = parsed.get("SearchItem.Command", {}).get("value", "")
            truncated_state = False
            if cmd in ("2", "3"):
                if geometry_fail_replace:
                    geometry_fail_replace = False
                    send({"type": "error", "code": "replace_failed", "message": "forced replace failure"})
                    continue
                selected_text = ""
            else:
                selected_text = "" if "missing" in query.lower() else query
            send({"type": "accepted", "operation": command})
            continue
        if command == ".uno:TestGeometryFailSecondInput":
            geometry_fail_second_input = 2
        if command == ".uno:TestGeometryFailReplace":
            geometry_fail_replace = True
        if command == ".uno:Orientation" and geometry_pages and document_size == [17406, 36854]:
            # Deliberately no callback; a known layout attempt must withdraw stale geometry.
            geometry_pages[0]["width"] = 8391
        if command == ".uno:TestCrash":
            raise SystemExit(9)
        if command == ".uno:TestStateTruncated":
            truncated_state = True
        if command == ".uno:ControlCodes":
            control_codes = not control_codes
            send({"type": "callback", "kind": "LOK_CALLBACK_STATE_CHANGED", "payload": f".uno:ControlCodes={'true' if control_codes else 'false'}"}, kind=2)
        if command in (".uno:TestMixedGeometry", ".uno:TestMixedGeometrySameExtent", ".uno:TestGeometrySamePixelExtent", ".uno:TestGeometryWrongExactExtent", ".uno:TestGeometryMissing", ".uno:TestGeometryInvalid", ".uno:TestGeometryUnsupported", ".uno:TestGeometryQueryInvalidatesOnce", ".uno:TestLongGeometry"):
            geometry_mode = {".uno:TestGeometryMissing": "missing", ".uno:TestGeometryInvalid": "invalid", ".uno:TestGeometryUnsupported": "unsupported", ".uno:TestGeometryQueryInvalidatesOnce": "query_invalidated_once", ".uno:TestGeometryWrongExactExtent": "wrong_exact_extent"}.get(command, "valid")
            if command == ".uno:TestLongGeometry":
                document_size = [17406, 387270]
                geometry_pages = [{"x": 284, "y": 284 + i * 16000, "width": 16838, "height": 15716} for i in range(24)]
            else:
                document_size = [17407 if command in (".uno:TestGeometrySamePixelExtent", ".uno:TestGeometryWrongExactExtent") else 17406, 36854]
                first_width = 16838 if command == ".uno:TestMixedGeometry" else 8391
                geometry_pages = [{"x": 284, "y": 284, "width": first_width, "height": 11906}, {"x": 284, "y": 12474, "width": 16838, "height": 11906}, {"x": 284, "y": 24664, "width": 16838, "height": 11906}]
            send({"type": "callback", "kind": "LOK_CALLBACK_INVALIDATE_TILES", "payload": f"0, 0, {document_size[0]}, {document_size[1]}"}, kind=2)
            send({"type": "callback", "kind": "LOK_CALLBACK_DOCUMENT_SIZE_CHANGED", "payload": f"{document_size[0]}, {document_size[1]}"}, kind=2)
        if command == ".uno:TestGeometrySelection":
            selected_text = "selected heading"
            send({"type": "callback", "kind": "LOK_CALLBACK_TEXT_SELECTION", "payload": "1000, 1000, 800, 200"}, kind=2)
        if command == ".uno:TestMixedGeometryReflow":
            geometry_mode = "valid"
            document_size = [17406, 58908]
            geometry_pages = [{"x": 284, "y": 284, "width": 11906, "height": 16838}, {"x": 284, "y": 17406, "width": 11906, "height": 16838}, {"x": 284, "y": 34528, "width": 16838, "height": 11906}, {"x": 284, "y": 46718, "width": 16838, "height": 11906}]
            send({"type": "callback", "kind": "LOK_CALLBACK_INVALIDATE_TILES", "payload": "0, 0, 17406, 58908"}, kind=2)
            send({"type": "callback", "kind": "LOK_CALLBACK_DOCUMENT_SIZE_CHANGED", "payload": "17406, 58908"}, kind=2)
        if command == ".uno:TestDocumentSize":
            document_size = [16408, 12808]
            geometry_pages = None
            geometry_mode = "valid"
            send({"type": "callback", "kind": "LOK_CALLBACK_DOCUMENT_SIZE_CHANGED", "payload": "16408, 12808"}, kind=2)
        if command == ".uno:TestRulerUpdate":
            send({"type": "callback", "kind": "LOK_CALLBACK_RULER_UPDATE", "payload": "{ \"margin1\": 1440, \"margin2\": 1440, \"pageWidth\": 12240, \"unit\": \"inch\" }"}, kind=2)
        if command == ".uno:TestRulerUpdateZero":
            send({"type": "callback", "kind": "LOK_CALLBACK_RULER_UPDATE", "payload": "{ \"margin1\": 0, \"margin2\": 0, \"pageWidth\": 0, \"unit\": \"inch\" }"}, kind=2)
        if command == ".uno:TestFailInsertGraphic":
            fail_insert_graphic = True
        if command == ".uno:InsertGraphic" and fail_insert_graphic:
            send({"type": "error", "code": "insert_failed", "message": "forced test failure"})
            continue
        if command in (".uno:SubScript", ".uno:SuperScript"):
            prop = command.split(":", 1)[1]
            send({"type": "callback", "kind": "LOK_CALLBACK_STATE_CHANGED", "payload": f".uno:{prop}=true"}, kind=2)
        if command in (".uno:Bold", ".uno:Italic", ".uno:Underline", ".uno:Strikeout"):
            prop = command.split(":", 1)[1]
            value = "true"
            raw = message.get("args")
            if isinstance(raw, str):
                try:
                    value = json.loads(raw).get(prop, {}).get("value", "true")
                except Exception:
                    value = "true"
            send({"type": "callback", "kind": "LOK_CALLBACK_STATE_CHANGED", "payload": f".uno:{prop}={value}"}, kind=2)
        elif command == ".uno:CharFontName":
            raw = message.get("args")
            value = "Noto Sans"
            if isinstance(raw, str):
                try:
                    value = json.loads(raw).get("CharFontName.FamilyName", {}).get("value", value)
                except Exception:
                    pass
            send({"type": "callback", "kind": "LOK_CALLBACK_STATE_CHANGED", "payload": f".uno:CharFontName={value}"}, kind=2)
        elif command == ".uno:FontColor":
            raw = message.get("args")
            value = "0"
            if isinstance(raw, str):
                try:
                    value = json.loads(raw).get("FontColor", {}).get("value", value)
                except Exception:
                    pass
            send({"type": "callback", "kind": "LOK_CALLBACK_STATE_CHANGED", "payload": f".uno:FontColor={value}"}, kind=2)
        elif command == ".uno:CharBackColor":
            raw = message.get("args")
            value = "-1"
            if isinstance(raw, str):
                try:
                    value = json.loads(raw).get("CharBackColor", {}).get("value", value)
                except Exception:
                    pass
            send({"type": "callback", "kind": "LOK_CALLBACK_STATE_CHANGED", "payload": f".uno:CharBackColor={value}"}, kind=2)
        elif command == ".uno:StyleApply":
            raw = message.get("args")
            value = ""
            if isinstance(raw, str):
                try:
                    value = json.loads(raw).get("Style", {}).get("value", "")
                except Exception:
                    pass
            if value:
                send({"type": "callback", "kind": "LOK_CALLBACK_STATE_CHANGED", "payload": f".uno:StyleApply={value}"}, kind=2)
        elif command in (".uno:SpacePara1", ".uno:SpacePara115", ".uno:SpacePara15", ".uno:SpacePara2"):
            prop = command.split(":", 1)[1]
            send({"type": "callback", "kind": "LOK_CALLBACK_STATE_CHANGED", "payload": f".uno:{prop}=true"}, kind=2)
        elif command in (".uno:LeftPara", ".uno:CenterPara", ".uno:RightPara", ".uno:JustifyPara"):
            prop = command.split(":", 1)[1]
            send({"type": "callback", "kind": "LOK_CALLBACK_STATE_CHANGED", "payload": f".uno:{prop}=true"}, kind=2)
        elif command == ".uno:SelectAll":
            send({"type": "callback", "kind": "LOK_CALLBACK_STATE_CHANGED", "payload": ".uno:StateWordCount=17 words, 114 characters"}, kind=2)
            send({"type": "callback", "kind": "LOK_CALLBACK_STATE_CHANGED", "payload": ".uno:StatePageNumber=1"}, kind=2)
        ordered = (".uno:ExecuteSearch", ".uno:SelectAll", ".uno:Undo", ".uno:Redo", ".uno:CharBackColor",
                   ".uno:AttributePageSize", ".uno:Orientation", ".uno:DefaultBullet", ".uno:InsertPagebreak",
                   ".uno:InsertTable", ".uno:SpacePara1", ".uno:SpacePara115", ".uno:SpacePara15", ".uno:SpacePara2",
                   ".uno:LeftPara", ".uno:CenterPara", ".uno:RightPara", ".uno:JustifyPara", ".uno:StyleApply", ".uno:ParaspaceIncrease", ".uno:ParaspaceDecrease")
        send({"type": "accepted", "operation": command if command in ordered else "command"})
    elif mtype == "state":
        send({"type": "callback", "kind": "LOK_CALLBACK_STATE_CHANGED", "payload": ".uno:Bold=true"}, kind=2)
        send({"type": "state", "selection": selected_text, "truncated": truncated_state})
    elif mtype == "shutdown":
        send({"type": "bye"})
        break
    else:
        send({"type": "error", "code": "unexpected", "message": mtype or "none"})
