#!/usr/bin/env python3
import json
import os
import resource
import struct
import subprocess
import sys
import time
from pathlib import Path

root = Path(__file__).resolve().parent
child = subprocess.Popen(["sleep", "60"])
(root / "pid.txt").write_text(str(os.getpid()), encoding="utf-8")
(root / "pids.txt").write_text(f"{os.getpid()} {child.pid}\n", encoding="utf-8")
limit = int(os.environ["PHO_DOCS_MAX_FILE_BYTES"])
resource.setrlimit(resource.RLIMIT_FSIZE, (limit, limit))

def read_frame():
    header = sys.stdin.buffer.read(4)
    if not header:
        return None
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

frame = read_frame()
if frame is not None:
    send({"type": "hello", "protocol": 1, "product": "PHO Docs Core", "version": "0.1.0", "build_id": "fsize-kill", "lok_ready": False})
    time.sleep(0.15)
    with open(Path(os.environ["HOME"]) / "oversize.bin", "wb") as target:
        for _ in range(16):
            target.write(b"x" * 1024)
            target.flush()
    time.sleep(60)
