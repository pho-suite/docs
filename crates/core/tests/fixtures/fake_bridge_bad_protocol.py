#!/usr/bin/env python3
import json
import struct
import os
import sys
from pathlib import Path

Path(__file__).resolve().parent.joinpath("pid.txt").write_text(str(os.getpid()), encoding="utf-8")

header = sys.stdin.buffer.read(4)
if len(header) == 4:
    length = struct.unpack(">I", header)[0]
    sys.stdin.buffer.read(length)
    payload = json.dumps({"type": "hello", "protocol": 99, "product": "PHO Docs Core", "version": "0.1.0", "build_id": "bad", "lok_ready": False}).encode()
    sys.stdout.buffer.write(struct.pack(">I", len(payload) + 1) + b"\x01" + payload)
    sys.stdout.buffer.flush()
