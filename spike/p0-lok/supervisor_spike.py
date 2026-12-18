#!/usr/bin/env python3
"""P0 supervisor spike: spawn LOK worker processes in isolated groups, kill them
(SIGKILL, SIGSTOP-kill, graceful quit), restart with fresh session/profile dirs and
assert every result. Exits non-zero if any check fails.

Stdlib only. Usage:
  supervisor_spike.py <worker-bin> <program_dir> <samples_dir> <scratch_dir>
"""
import hashlib
import os
import pathlib
import re
import select
import shutil
import signal
import subprocess
import sys
import tempfile
import time


def sha256(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(65536), b""):
            h.update(chunk)
    return h.hexdigest()


def allowlist_env(home):
    env = {
        "PATH": os.environ.get("PATH", "/usr/bin:/bin"),
        "LANG": "C.UTF-8", "LC_ALL": "C.UTF-8", "LC_CTYPE": "C.UTF-8", "TZ": "UTC",
        "HOME": home, "TMPDIR": home, "TEMP": home, "TMP": home,
    }
    for x in ("XDG_CACHE_HOME", "XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_STATE_HOME"):
        env[x] = os.path.join(home, x.lower())
    return env


class LineReader:
    """Timeout-safe line reader over an unbuffered binary pipe."""
    def __init__(self, fd):
        self.fd = fd
        self.buf = b""

    def readline(self, timeout):
        deadline = time.monotonic() + timeout
        while True:
            idx = self.buf.find(b"\n")
            if idx >= 0:
                line, self.buf = self.buf[:idx], self.buf[idx + 1:]
                return line.decode("utf-8", "replace").strip()
            remaining = deadline - time.monotonic()
            if remaining <= 0:
                return ""
            r, _, _ = select.select([self.fd], [], [], remaining)
            if not r:
                return ""
            chunk = os.read(self.fd, 4096)
            if not chunk:
                line, self.buf = self.buf, b""
                return line.decode("utf-8", "replace").strip()
            self.buf += chunk


def group_procs(pgid):
    out = []
    for name in os.listdir("/proc"):
        if not name.isdigit():
            continue
        try:
            with open(f"/proc/{name}/stat") as f:
                stat = f.read()
            rest = stat[stat.rfind(")") + 2:].split()
            if len(rest) > 2 and int(rest[2]) == pgid:
                out.append((int(name), rest[0]))
        except (OSError, ValueError):
            pass
    return out


def group_pids(pgid):
    # Ignore zombies (Z): a killed child reparented to init may not be reaped yet.
    return [pid for pid, state in group_procs(pgid) if state != "Z"]


def stop_group(inst, sig=signal.SIGKILL):
    try:
        os.killpg(inst["pgid"], sig)
    except ProcessLookupError:
        pass


def parse_nonzero(line):
    m = re.search(r"nonzero=(\d+)", line)
    return int(m.group(1)) if m else None


def start_instance(worker, program, samples, scratch, idx):
    root = tempfile.mkdtemp(prefix=f"inst-{idx}-", dir=scratch)
    sess = os.path.join(root, "session")
    profile = os.path.join(root, "profile")
    os.makedirs(sess)
    shutil.copyfile(os.path.join(samples, "hello.odt"), os.path.join(sess, "source.odt"))
    env = allowlist_env(sess)
    log_path = os.path.join(root, "worker.stderr.log")
    logf = open(log_path, "w")
    t0 = time.monotonic()
    try:
        proc = subprocess.Popen(
            [worker, program, pathlib.Path(profile).as_uri(), sess],
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=logf, bufsize=0,
            env=env, start_new_session=True,
        )
    finally:
        logf.close()
    inst = {
        "proc": proc, "sess": sess, "profile": profile, "root": root,
        "pgid": os.getpgid(proc.pid), "log": log_path,
        "reader": LineReader(proc.stdout.fileno()),
    }
    inst["ready"] = inst["reader"].readline(30)
    inst["t_ready_ms"] = (time.monotonic() - t0) * 1000
    return inst


def paint(inst):
    inst["proc"].stdin.write(b"paint\n")
    inst["proc"].stdin.flush()
    t0 = time.monotonic()
    line = inst["reader"].readline(20)
    return line, (time.monotonic() - t0) * 1000


def wait_or_kill(inst, timeout=10):
    try:
        return inst["proc"].wait(timeout=timeout)
    except subprocess.TimeoutExpired:
        stop_group(inst)
        return inst["proc"].wait(timeout=5)


def main():
    if len(sys.argv) != 5:
        print(__doc__)
        return 2
    worker, program, samples, scratch = map(os.path.abspath, sys.argv[1:5])
    os.makedirs(scratch, exist_ok=True)
    expected_hash = sha256(os.path.join(samples, "hello.odt"))
    failures = []
    instances = []

    def check(name, cond, detail=""):
        print(f"{'PASS' if cond else 'FAIL'} {name}{(': ' + detail) if detail else ''}")
        if not cond:
            failures.append(name)

    try:
        # 1. First instance: ready, paint, SIGKILL the process group.
        i1 = start_instance(worker, program, samples, scratch, 1)
        instances.append(i1)
        print(f"I1 ready={i1['ready']} spawn_to_ready_ms={i1['t_ready_ms']:.0f} pgid={i1['pgid']}")
        check("I1 ready", i1["ready"].startswith("READY") and (parse_nonzero(i1["ready"]) or 0) > 0)
        p1, _ = paint(i1)
        print("I1 paint:", p1)
        check("I1 painted", p1.startswith("PAINTED") and (parse_nonzero(p1) or 0) > 0)
        source = os.path.join(i1["sess"], "source.odt")
        check("I1 source copy pristine", sha256(source) == expected_hash)
        stop_group(i1)
        rc1 = wait_or_kill(i1)
        time.sleep(0.2)
        left1 = group_pids(i1["pgid"])
        print(f"I1 after SIGKILL rc={rc1} group_left={left1}")
        check("I1 killed by SIGKILL", rc1 == -9)
        check("I1 no process left", left1 == [])
        check("I1 source unchanged", sha256(source) == expected_hash)

        # 2. Second instance: simulate a hung worker (SIGSTOP group), supervisor timeout kills it.
        i2 = start_instance(worker, program, samples, scratch, 2)
        instances.append(i2)
        print(f"I2 ready={i2['ready']} spawn_to_ready_ms={i2['t_ready_ms']:.0f} pgid={i2['pgid']}")
        check("I2 ready", i2["ready"].startswith("READY") and (parse_nonzero(i2["ready"]) or 0) > 0)
        stop_group(i2, signal.SIGSTOP)
        time.sleep(0.5)
        stopped = [pid for pid, state in group_procs(i2["pgid"]) if state == "T"]
        check("I2 group stopped (T state)", bool(stopped), str(stopped))
        stop_group(i2, signal.SIGKILL)
        rc2 = wait_or_kill(i2)
        time.sleep(0.2)
        left2 = group_pids(i2["pgid"])
        print(f"I2 after SIGKILL rc={rc2} group_left={left2}")
        check("I2 killed by SIGKILL", rc2 == -9)
        check("I2 no process left", left2 == [])
        check("I2 source unchanged", sha256(os.path.join(i2["sess"], "source.odt")) == expected_hash)

        # 3. Third instance after crash/hang: restart works; then graceful quit.
        i3 = start_instance(worker, program, samples, scratch, 3)
        instances.append(i3)
        print(f"I3 ready={i3['ready']} spawn_to_ready_ms={i3['t_ready_ms']:.0f} pgid={i3['pgid']}")
        check("I3 ready", i3["ready"].startswith("READY") and (parse_nonzero(i3["ready"]) or 0) > 0)
        p3, _ = paint(i3)
        print("I3 paint:", p3)
        check("I3 painted", p3.startswith("PAINTED") and (parse_nonzero(p3) or 0) > 0)
        i3["proc"].stdin.write(b"quit\n")
        i3["proc"].stdin.flush()
        bye = i3["reader"].readline(10)
        rc3 = wait_or_kill(i3)
        left3 = group_pids(i3["pgid"])
        print(f"I3 quit={bye} rc={rc3} group_left={left3}")
        check("I3 graceful quit", bye.startswith("BYE") and rc3 == 0)
        check("I3 no process left", left3 == [])
        check("I3 source unchanged", sha256(os.path.join(i3["sess"], "source.odt")) == expected_hash)
    finally:
        for inst in instances:
            if inst["proc"].poll() is None:
                stop_group(inst)
                try:
                    inst["proc"].wait(timeout=5)
                except subprocess.TimeoutExpired:
                    pass

    if failures:
        print("FAILURES:", ", ".join(failures))
        return 1
    print("ALL CHECKS PASSED")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
