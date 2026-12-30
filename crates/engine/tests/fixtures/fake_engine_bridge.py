#!/usr/bin/env python3
import json
import shutil
import struct
import sys
from pathlib import Path

session_dir = None
truncated_state = False
selected_text = "fake"
control_codes = False
fail_insert_graphic = False
document_size = [12808, 16408]
geometry_pages = None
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
            (session_dir / name).write_bytes(b"%PDF-1.4\nfake\n")
        else:
            shutil.copyfile(source, session_dir / name)
        send({"type": "saved", "name": name, "format": fmt, "bytes": (session_dir / name).stat().st_size})
    elif mtype == "page_geometry":
        width, height = document_size
        pages = [{"x": 0, "y": 0, "width": width, "height": height}] if geometry_pages is None else geometry_pages
        geometry = {"width_twips": width, "height_twips": height, "pages": pages} if pages else None
        send({"type": "page_geometry", "geometry": geometry})
    elif mtype == "paint_tile":
        width = int(message.get("width", 0))
        height = int(message.get("height", 0))
        send({"type": "tile", "width": width, "height": height, "tile_mode": 1, "byte_len": width * height * 4})
        sys.stdout.buffer.write(struct.pack(">I", width * height * 4 + 1) + b"\x03" + bytes([7]) * (width * height * 4))
        sys.stdout.buffer.flush()
    elif mtype == "ext_text_input":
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
                selected_text = ""
            else:
                selected_text = "" if "missing" in query.lower() else query
            send({"type": "accepted", "operation": "command"})
            continue
        if command == ".uno:TestCrash":
            raise SystemExit(9)
        if command == ".uno:TestStateTruncated":
            truncated_state = True
        if command == ".uno:ControlCodes":
            control_codes = not control_codes
            send({"type": "callback", "kind": "LOK_CALLBACK_STATE_CHANGED", "payload": f".uno:ControlCodes={'true' if control_codes else 'false'}"}, kind=2)
        if command in (".uno:TestMixedGeometry", ".uno:TestMixedGeometrySameExtent", ".uno:TestMixedGeometryMissing"):
            document_size = [17406, 36854]
            width = 16838 if command == ".uno:TestMixedGeometry" else 8391
            geometry_pages = [{"x": 284, "y": 284, "width": width, "height": 11906}, {"x": 284, "y": 12474, "width": 16838, "height": 11906}, {"x": 284, "y": 24664, "width": 16838, "height": 11906}]
            if command == ".uno:TestMixedGeometryMissing":
                geometry_pages = []
            send({"type": "callback", "kind": "LOK_CALLBACK_INVALIDATE_TILES", "payload": "0, 0, 17406, 36854"}, kind=2)
            send({"type": "callback", "kind": "LOK_CALLBACK_DOCUMENT_SIZE_CHANGED", "payload": "17406, 36854"}, kind=2)
        if command == ".uno:TestMixedGeometryReflow":
            document_size = [17406, 58908]
            geometry_pages = [{"x": 284, "y": 284, "width": 11906, "height": 16838}, {"x": 284, "y": 17406, "width": 11906, "height": 16838}, {"x": 284, "y": 34528, "width": 16838, "height": 11906}, {"x": 284, "y": 46718, "width": 16838, "height": 11906}]
            send({"type": "callback", "kind": "LOK_CALLBACK_INVALIDATE_TILES", "payload": "0, 0, 17406, 58908"}, kind=2)
            send({"type": "callback", "kind": "LOK_CALLBACK_DOCUMENT_SIZE_CHANGED", "payload": "17406, 58908"}, kind=2)
        if command == ".uno:TestDocumentSize":
            document_size = [16408, 12808]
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
        send({"type": "accepted", "operation": "command"})
    elif mtype == "state":
        send({"type": "callback", "kind": "LOK_CALLBACK_STATE_CHANGED", "payload": ".uno:Bold=true"}, kind=2)
        send({"type": "state", "selection": selected_text, "truncated": truncated_state})
    elif mtype == "shutdown":
        send({"type": "bye"})
        break
    else:
        send({"type": "error", "code": "unexpected", "message": mtype or "none"})
