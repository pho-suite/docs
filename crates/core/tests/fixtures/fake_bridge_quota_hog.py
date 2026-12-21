#!/usr/bin/env python3
import json
import os
import struct
import subprocess
import sys
import time
from pathlib import Path

root = Path(__file__).resolve().parent
child = subprocess.Popen(["sleep", "60"])
(root / "pids.txt").write_text(f"{os.getpid()} {child.pid}\n", encoding="utf-8")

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
    send({"type": "hello", "protocol": 1, "product": "PHO Docs Core", "version": "0.1.0", "build_id": "quota-hog", "lok_ready": False})
    time.sleep(0.15)
    session = Path(os.environ["HOME"])
    for index in range(16):
        (session / f"quota-{index}.bin").write_bytes(b"q" * (512 * 1024))
        time.sleep(0.05)
    time.sleep(60)
