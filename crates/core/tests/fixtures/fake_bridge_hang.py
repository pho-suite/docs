#!/usr/bin/env python3
import os
import subprocess
import time
from pathlib import Path

root = Path(__file__).resolve().parent
child = subprocess.Popen(["sleep", "60"])
root.joinpath("pid.txt").write_text(str(os.getpid()), encoding="utf-8")
root.joinpath("pids.txt").write_text(f"{os.getpid()} {child.pid}\n", encoding="utf-8")
time.sleep(60)
