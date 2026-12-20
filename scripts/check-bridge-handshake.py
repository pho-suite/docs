#!/usr/bin/env python3
"""Smoke-test the C++ bridge skeleton handshake against a local LibreOffice program dir."""
import json
import os
import selectors
import struct
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path

DEADLINE_SECONDS = 20.0


def send(proc, obj):
    payload = json.dumps(obj, separators=(",", ":")).encode("utf-8")
    proc.stdin.write(struct.pack(">I", len(payload) + 1) + b"\x01" + payload)
    proc.stdin.flush()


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


def recv(proc, stderr_buf, deadline):
    header = read_exact(proc.stdout.fileno(), 4, deadline)
    length = struct.unpack(">I", header)[0]
    if length == 0 or length > 16 * 1024 * 1024:
        raise RuntimeError(f"invalid frame length {length}")
    body = read_exact(proc.stdout.fileno(), length, deadline)
    if body[0] != 1:
        raise RuntimeError("invalid frame kind")
    return json.loads(body[1:]), b"".join(stderr_buf)


def main():
    if len(sys.argv) != 3:
        sys.stderr.write("usage: check-bridge-handshake.py <bridge> <lo_program_dir>\n")
        return 2
    bridge, lo_program = Path(sys.argv[1]), Path(sys.argv[2])
    prefix = lo_program.parent
    with tempfile.TemporaryDirectory(prefix="pho-docs-bridge-smoke-") as tmp:
        tmp = Path(tmp)
        profile, session = tmp / "profile", tmp / "session"
        profile.mkdir()
        session.mkdir()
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
        proc = subprocess.Popen(
            [str(bridge), "--lo-program", str(lo_program), f"-env:UserInstallation=file://{profile}"],
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            env=env,
        )
        stderr_buf = []
        drain = threading.Thread(target=lambda: stderr_buf.append(proc.stderr.read()), daemon=True)
        drain.start()
        deadline = time.monotonic() + DEADLINE_SECONDS
        try:
            send(proc, {"type": "hello", "protocol": 1, "client": "pho-docs-smoke/0.1.0"})
            reply, stderr = recv(proc, stderr_buf, deadline)
            if reply.get("type") != "hello" or reply.get("protocol") != 1 or reply.get("lok_ready") is not True:
                raise RuntimeError(f"unexpected hello: {reply} stderr={stderr.decode(errors='replace')[:500]}")
            if not reply.get("build_id") or not reply.get("product"):
                raise RuntimeError(f"missing identity fields: {reply}")
            send(proc, {"type": "shutdown"})
            bye, stderr = recv(proc, stderr_buf, deadline)
            if bye.get("type") != "bye":
                raise RuntimeError(f"unexpected bye: {bye}")
            proc.stdin.close()
            rc = proc.wait(timeout=max(1.0, deadline - time.monotonic()))
            if rc != 0:
                raise RuntimeError(f"bridge exited {rc}: {stderr.decode(errors='replace')[:1000]}")
            print(f"BRIDGE HANDSHAKE PASS: {reply['product']} {reply['version']} build={reply['build_id'][:12]}…")
            return 0
        except Exception as error:
            proc.kill()
            proc.wait()
            sys.stderr.write(f"BRIDGE HANDSHAKE FAIL: {error}\n")
            return 1


if __name__ == "__main__":
    sys.exit(main())
