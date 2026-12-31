#!/usr/bin/env python3
"""Optional native General Options regression. Requires Xvfb, xdotool and Pillow.

Only a generated private X11 display and byte-copied synthetic sample are used.
This complements the unchanged portable UI/security gate and records real
desktop/compact pointer and keyboard behavior, not headless popup state.
"""
import argparse
import contextlib
import os
import select
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path

from PIL import Image

ROOT = Path(__file__).resolve().parents[1]
FIXTURE = ROOT / "sample/p0/hello.docx"
CAPTURE = ROOT / "scripts/capture-live-window.py"


def require(condition, message):
    if not condition:
        raise RuntimeError(message)


def stop(proc):
    if proc.poll() is None:
        proc.terminate()
        try:
            proc.wait(timeout=5)
        except subprocess.TimeoutExpired:
            proc.kill()
            proc.wait(timeout=5)


@contextlib.contextmanager
def session(args, evidence, theme, language, dpi):
    with tempfile.TemporaryDirectory(prefix="pho-docs-general-native-") as tmp:
        root = Path(tmp)
        source = root / "synthetic.docx"
        shutil.copyfile(FIXTURE, source)
        original = source.read_bytes()
        state = root / "state"
        preference = state / "pho-docs/ui/preferences.txt"
        preference.parent.mkdir(parents=True, mode=0o700)
        state.chmod(0o700)
        (state / "pho-docs").chmod(0o700)
        preference.write_text(f"theme={theme}\nlanguage={language}\nautosave=0\n")
        preference.chmod(0o600)
        original_prefs = preference.read_bytes()
        read_fd, write_fd = os.pipe()
        with (evidence / f"{theme}-{dpi}-xvfb.log").open("wb") as xlog:
            xserver = subprocess.Popen(
                ["Xvfb", "-displayfd", str(write_fd), "-screen", "0", "1920x1080x24", "-dpi", str(dpi), "-nolisten", "tcp"],
                pass_fds=(write_fd,), stdout=xlog, stderr=subprocess.STDOUT,
            )
            os.close(write_fd)
            try:
                require(bool(select.select([read_fd], [], [], 10)[0]), "private Xvfb startup timed out")
                display_number = os.read(read_fd, 32).decode().strip()
                require(display_number.isdigit(), "private Xvfb display unavailable")
                env = os.environ.copy()
                env.pop("WAYLAND_DISPLAY", None)
                env.update(DISPLAY=f":{display_number}", PHO_DOCS_CORE=str(args.bridge),
                           PHO_DOCS_LO_PROGRAM=str(args.lo_program), PHO_DOCS_STATE_DIR=str(state),
                           ASAN_OPTIONS="detect_leaks=0")
                with (evidence / f"{theme}-{dpi}-app.log").open("wb") as alog:
                    app = subprocess.Popen([str(args.app), str(source)], env=env, stdout=alog, stderr=subprocess.STDOUT)
                    try:
                        def xdo(*command, pause=0.3):
                            subprocess.run(["xdotool", *map(str, command)], env=env, check=True,
                                           stdout=subprocess.DEVNULL, timeout=10)
                            time.sleep(pause)

                        deadline = time.monotonic() + 15
                        window = None
                        while time.monotonic() < deadline and app.poll() is None:
                            got = subprocess.run(["xdotool", "search", "--name", source.name], env=env,
                                                 stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True, timeout=5)
                            if got.returncode == 0 and got.stdout.strip():
                                window = got.stdout.strip().splitlines()[-1]
                                break
                            time.sleep(0.2)
                        require(window is not None, "synthetic native document window missing")
                        time.sleep(0.9)
                        def size(w, h):
                            xdo("windowsize", window, w, h, "windowfocus", window, pause=0.7)

                        def capture(name, w, h):
                            path = evidence / f"{name}.png"
                            subprocess.run([sys.executable, str(CAPTURE), "--display", env["DISPLAY"],
                                            "--title", source.name, "--width", str(w), "--height", str(h),
                                            "--out", str(path)], check=True, timeout=15,
                                           stdout=subprocess.DEVNULL)
                            with Image.open(path) as image:
                                return image.convert("RGB")

                        yield xdo, size, capture, preference, original_prefs, source, original
                    finally:
                        stop(app)
            finally:
                os.close(read_fd)
                stop(xserver)


def click(xdo, x, y):
    xdo("mousemove", x, y, "click", 1, pause=0.5)


def open_options(xdo, size, width, height, dpi=96):
    size(width, height)
    click(xdo, round(21 * dpi / 96), round(60 * dpi / 96))
    click(xdo, round(45 * dpi / 96), height - round(27 * dpi / 96))


def changed(before, after, rect):
    a = before.crop(rect).tobytes()
    b = after.crop(rect).tobytes()
    return sum(abs(x - y) > 24 for x, y in zip(a, b))


def visible_footer(image, dpi):
    scale = dpi / 96
    # Both actual 74x24pt footer roles, from the measured 640pt modal.
    for name, box in [("OK", (450, 404, 524, 428)), ("Cancel", (532, 404, 606, 428))]:
        x0, y0, x1, y1 = [round(value * scale) for value in box]
        require(0 <= x0 < x1 <= image.width and 0 <= y0 < y1 <= image.height, f"{name} outside compact client")
        pixels = image.crop((x0, y0, x1, y1)).tobytes()
        bright = sum(max(pixels[i:i + 3]) > 115 for i in range(0, len(pixels), 3))
        require(bright > 50 * scale, f"{name} compact border/text missing")


def keyboard_commit(args, evidence):
    with session(args, evidence, "white", "en", 96) as (xdo, size, capture, preference, original_prefs, source, original):
        open_options(xdo, size, 1920, 1032)
        xdo("mousemove", 20, 20)
        before = capture("keyboard-before", 1920, 1032)
        for _ in range(9):
            xdo("key", "Tab", pause=0.18)
        focused = capture("keyboard-theme-focus", 1920, 1032)
        require(changed(before, focused, (850, 642, 977, 664)) > 40, "real Theme Tab focus missing")
        xdo("key", "Return")
        opened = capture("keyboard-theme-open", 1920, 1032)
        require(changed(focused, opened, (850, 665, 1030, 855)) > 500, "Theme Enter popup missing")
        for _ in range(4):
            xdo("key", "Down", pause=0.18)
        xdo("key", "Return")
        staged = capture("keyboard-black-staged", 1920, 1032)
        require(changed(before, staged, (855, 646, 950, 661)) > 25, "keyboard Theme selection not staged")
        require(preference.read_bytes() == original_prefs, "Theme unexpectedly persisted before OK")
        # A keyboard-selected menu can still own its first click-away. Observe
        # the real checkbox state before deciding whether to click its leaf.
        click(xdo, 1002, 653)
        unchecked = capture("keyboard-page-staged", 1920, 1032)
        if changed(before, unchecked, (996, 647, 1009, 660)) < 25:
            click(xdo, 1002, 653)
            unchecked = capture("keyboard-page-staged-after-dismissal", 1920, 1032)
        require(changed(before, unchecked, (996, 647, 1009, 660)) > 25, "actual page checkbox not staged")
        require(preference.read_bytes() == original_prefs, "page preference persisted before OK")
        click(xdo, 1242, 848)
        capture("keyboard-committed", 1920, 1032)
        lines = preference.read_text().splitlines()
        require("theme=black" in lines and "never_change_page_color=0" in lines, "actual OK did not persist both choices")
        require(source.read_bytes() == original, "synthetic document mutated by General settings")
        print("PASS native Theme Tab/Enter/Down selection, staged checkbox, OK and exact source bytes")


def compact_cancel(args, evidence, dpi):
    with session(args, evidence, "black", "vi", dpi) as (xdo, size, capture, preference, original_prefs, source, original):
        scale = dpi / 96
        w, h = round(640 * scale), round(480 * scale)
        if dpi == 96:
            open_options(xdo, size, 1100, 800)
            size(w, h)
        else:
            open_options(xdo, size, w, h, dpi)
        xdo("mousemove", round(450 * scale), round(250 * scale), "click", "--repeat", 3, 5, pause=0.7)
        xdo("mousemove", 10, 40)
        before = capture(f"compact-{dpi}-before", w, h)
        visible_footer(before, dpi)
        if dpi == 96:
            click(xdo, 420, 305)
            opened = capture("compact-pointer-open", w, h)
            require(changed(before, opened, (360, 110, 540, 292)) > 500, "actual compact Theme popup missing")
            click(xdo, 410, 164)  # White in the actual upward VI popup
            click(xdo, 200, 327)
            xdo("mousemove", 10, 40)
            staged = capture("compact-pointer-staged", w, h)
            require(changed(before, staged, (365, 298, 445, 312)) > 20, "actual compact Theme not staged")
            require(changed(before, staged, (194, 321, 207, 334)) > 20, "actual compact page option not staged")
            require(preference.read_bytes() == original_prefs, "compact staged settings persisted before Cancel")
        click(xdo, round(570 * scale), round(415 * scale))
        dismissed = capture(f"compact-{dpi}-cancelled", w, h)
        require(changed(before, dismissed, (round(420 * scale), round(390 * scale), round(609 * scale), round(432 * scale))) > 800,
                "actual Cancel did not dismiss the compact modal")
        require(preference.read_bytes() == original_prefs and source.read_bytes() == original,
                "compact Cancel changed preferences or source")
        print(f"PASS native compact {dpi} DPI full footer, body scroll, Cancel and exact bytes")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--app", type=Path, required=True)
    parser.add_argument("--bridge", type=Path, required=True)
    parser.add_argument("--lo-program", type=Path, required=True)
    parser.add_argument("--evidence", type=Path, required=True, help="new directory for synthetic screenshots and logs")
    args = parser.parse_args()
    args.app, args.bridge, args.lo_program, args.evidence = (path.resolve() for path in (args.app, args.bridge, args.lo_program, args.evidence))
    require(args.app.is_file() and args.bridge.is_file() and args.lo_program.is_dir() and FIXTURE.is_file(), "invalid native runtime paths")
    require(shutil.which("Xvfb") and shutil.which("xdotool"), "Xvfb and xdotool required")
    args.evidence.mkdir(parents=True, exist_ok=False)
    keyboard_commit(args, args.evidence)
    compact_cancel(args, args.evidence, 96)
    compact_cancel(args, args.evidence, 120)
    print("NATIVE GENERAL OPTIONS CHECK PASS")


if __name__ == "__main__":
    main()
