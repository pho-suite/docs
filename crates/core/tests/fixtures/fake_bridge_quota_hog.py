#!/usr/bin/env python3
import json
import os
import struct
import subprocess
import sys
import time
import urllib.parse
from pathlib import Path

root = Path(__file__).resolve().parent
marker = root / "quota-once.marker"
write_quota = not marker.exists()
if write_quota:
    marker.write_text("1", encoding="utf-8")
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

def profile_from_argv():
    for arg in sys.argv[1:]:
        if arg.startswith("-env:UserInstallation=file://"):
            return Path(urllib.parse.unquote(arg[len("-env:UserInstallation=file://"):]))
    return None

while True:
    frame = read_frame()
    if frame is None:
        break
    kind, payload = frame
    if kind != 1:
        break
    message = json.loads(payload)
    if message.get("type") == "hello":
        send({"type": "hello", "protocol": 1, "product": "PHO Docs Core", "version": "0.1.0", "build_id": "quota-hog", "lok_ready": False})
        if write_quota:
            time.sleep(0.15)
            session = Path(os.environ["HOME"])
            for index in range(4):
                (session / f"quota-session-{index}.bin").write_bytes(b"s" * (512 * 1024))
            profile = profile_from_argv()
            if profile is None:
                raise SystemExit(5)
            for index in range(4):
                (profile / f"quota-profile-{index}.bin").write_bytes(b"p" * (512 * 1024))
            write_quota = False
    elif message.get("type") == "shutdown":
        send({"type": "bye"})
        break
