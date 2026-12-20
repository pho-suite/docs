#!/usr/bin/env python3
import json
import os
import struct
import sys
from pathlib import Path

root = Path(__file__).resolve().parent
(root / "env.json").write_text(json.dumps({"env": dict(os.environ), "argv": sys.argv[1:], "pid": os.getpid()}), encoding="utf-8")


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


def send(obj):
    payload = json.dumps(obj, separators=(",", ":")).encode("utf-8")
    sys.stdout.buffer.write(struct.pack(">I", len(payload) + 1) + b"\x01" + payload)
    sys.stdout.buffer.flush()


while True:
    frame = read_frame()
    if frame is None:
        break
    kind, payload = frame
    if kind != 1:
        send({"type": "error", "code": "bad_kind", "message": "expected json"})
        break
    try:
        message = json.loads(payload)
    except Exception:
        send({"type": "error", "code": "bad_json", "message": "malformed json"})
        continue
    if message.get("type") == "hello":
        send({"type": "hello", "protocol": 1, "product": "PHO Docs Core", "version": "0.1.0", "build_id": "fake-build", "lok_ready": False})
    elif message.get("type") == "shutdown":
        send({"type": "bye"})
        break
    else:
        send({"type": "error", "code": "unknown", "message": "unknown request"})
