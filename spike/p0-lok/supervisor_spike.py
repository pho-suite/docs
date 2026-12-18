#!/usr/bin/env python3
"""P0 supervisor spike: spawn LOK worker processes in isolated groups, kill them
(SIGKILL, SIGSTOP-kill, graceful quit) and restart with fresh session/profile dirs.

Stdlib only. Usage:
  supervisor_spike.py <worker-bin> <program_dir> <samples_dir> <scratch_dir>
"""
import hashlib
import os
import select
import shutil
import subprocess
import sys
import time


import signal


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


def read_line_timeout(proc, timeout_s):
    deadline = time.monotonic() + timeout_s
    while time.monotonic() < deadline:
        r, _, _ = select.select([proc.stdout], [], [], 0.1)
        if r:
            return proc.stdout.readline().strip()
    return ""


def group_pids(pgid):
    out = []
    for name in os.listdir("/proc"):
        if not name.isdigit():
            continue
        try:
            with open(f"/proc/{name}/stat") as f:
                stat = f.read()
            rest = stat[stat.rfind(")") + 2:].split()
            if len(rest) > 2 and int(rest[2]) == pgid:
                out.append(int(name))
        except (OSError, ValueError):
            pass
    return out


def start_instance(worker, program, samples, scratch, idx):
    sess = os.path.join(scratch, f"session-{idx}")
    profile = os.path.join(scratch, f"profile-{idx}")
    os.makedirs(sess, exist_ok=True)
    shutil.copyfile(os.path.join(samples, "hello.odt"), os.path.join(sess, "source.odt"))
    env = allowlist_env(sess)
    t0 = time.monotonic()
    proc = subprocess.Popen(
        [worker, program, "file://" + profile, sess],
        stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
        text=True, env=env, start_new_session=True,
    )
    ready = read_line_timeout(proc, 30)
    t_ready = (time.monotonic() - t0) * 1000
    pgid = os.getpgid(proc.pid)
    return {"proc": proc, "sess": sess, "pgid": pgid, "ready": ready, "t_ready_ms": t_ready}


def paint(inst):
    inst["proc"].stdin.write("paint\n")
    inst["proc"].stdin.flush()
    t0 = time.monotonic()
    line = read_line_timeout(inst["proc"], 20)
    return line, (time.monotonic() - t0) * 1000


def stop_group(inst, sig=signal.SIGKILL):
    pgid = inst["pgid"]
    try:
        os.killpg(pgid, sig)
    except ProcessLookupError:
        pass


def main():
    if len(sys.argv) != 5:
        print(__doc__)
        return 2
    worker, program, samples, scratch = map(os.path.abspath, sys.argv[1:5])
    os.makedirs(scratch, exist_ok=True)

    # 1. First instance: ready, paint, SIGKILL the process group.
    i1 = start_instance(worker, program, samples, scratch, 1)
    print(f"I1 ready={i1['ready']} spawn_to_ready_ms={i1['t_ready_ms']:.0f} pgid={i1['pgid']}")
    print("I1 paint:", paint(i1)[0])
    source = os.path.join(i1["sess"], "source.odt")
    src_hash = sha256(source)
    stop_group(i1)
    i1["proc"].wait(timeout=10)
    time.sleep(0.2)
    print(f"I1 after SIGKILL rc={i1['proc'].returncode} group_left={group_pids(i1['pgid'])}")
    print(f"I1 source_sha256_unchanged={sha256(source) == src_hash}")

    # 2. Second instance: simulate a hung worker (SIGSTOP group), supervisor timeout kills it.
    i2 = start_instance(worker, program, samples, scratch, 2)
    print(f"I2 ready={i2['ready']} spawn_to_ready_ms={i2['t_ready_ms']:.0f} pgid={i2['pgid']}")
    os.killpg(i2["pgid"], signal.SIGSTOP)
    time.sleep(0.5)
    stopped_alive = bool(group_pids(i2["pgid"]))
    stop_group(i2, signal.SIGKILL)
    i2["proc"].wait(timeout=10)
    time.sleep(0.2)
    print(f"I2 stopped_alive={stopped_alive} after_kill rc={i2['proc'].returncode} group_left={group_pids(i2['pgid'])}")

    # 3. Third instance after crash/hang: restart works; then graceful quit.
    i3 = start_instance(worker, program, samples, scratch, 3)
    print(f"I3 ready={i3['ready']} spawn_to_ready_ms={i3['t_ready_ms']:.0f} pgid={i3['pgid']}")
    print("I3 paint:", paint(i3)[0])
    i3["proc"].stdin.write("quit\n")
    i3["proc"].stdin.flush()
    bye = read_line_timeout(i3["proc"], 10)
    i3["proc"].wait(timeout=10)
    print(f"I3 quit={bye} rc={i3['proc'].returncode} group_left={group_pids(i3['pgid'])}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
