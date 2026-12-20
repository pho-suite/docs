#!/usr/bin/env python3
import struct
import sys

header = sys.stdin.buffer.read(4)
if len(header) == 4:
    length = struct.unpack(">I", header)[0]
    sys.stdin.buffer.read(length)
    payload = b"{not-json}"
    sys.stdout.buffer.write(struct.pack(">I", len(payload) + 1) + b"\x01" + payload)
    sys.stdout.buffer.flush()
