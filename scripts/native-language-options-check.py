#!/usr/bin/env python3
"""Optional native Language Options regression on private X11, synthetic input only."""
import argparse
import runpy
from pathlib import Path

HELPERS = runpy.run_path(str(Path(__file__).with_name("native-general-options-check.py")))
session = HELPERS["session"]
open_options = HELPERS["open_options"]
click = HELPERS["click"]
require = HELPERS["require"]
changed = HELPERS["changed"]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--app", type=Path, required=True)
    parser.add_argument("--bridge", type=Path, required=True)
    parser.add_argument("--lo-program", type=Path, required=True)
    parser.add_argument("--evidence", type=Path, required=True)
    args = parser.parse_args()
    args.evidence.mkdir(parents=True, exist_ok=False)
    with session(args, args.evidence, "white", "en", 96) as (xdo, size, capture, prefs, original_prefs, source, original):
        open_options(xdo, size, 1920, 1032)
        click(xdo, 600, 347)
        before = capture("white-en-before", 1920, 1032)
        click(xdo, 900, 351)
        xdo("mousemove", 1300, 650)
        after = capture("white-vi-pointer", 1920, 1032)
        require(before.getpixel((900, 327)) != after.getpixel((900, 327)), "native English row did not deselect")
        require(before.getpixel((900, 351)) != after.getpixel((900, 351)), "native Vietnamese row did not select")
        require(prefs.read_bytes() == original_prefs and source.read_bytes() == original, "pointer selection was not staged")
        xdo("key", "Up")
        up = capture("white-en-keyboard", 1920, 1032)
        require(up.getpixel((900, 327)) != after.getpixel((900, 327)), "native Up after pointer focus did not select English")
        xdo("key", "Down", "Return")
        down = capture("white-vi-keyboard", 1920, 1032)
        require(down.getpixel((900, 351)) != up.getpixel((900, 351)), "native Down/Enter did not retain Vietnamese")
        require(prefs.read_bytes() == original_prefs and source.read_bytes() == original, "keyboard selection was not staged")
        click(xdo, 1242, 848)
        result = capture("white-vi-committed", 1920, 1032)
        require(b"language=vi" in prefs.read_bytes() and source.read_bytes() == original, "native OK did not safely persist Vietnamese")
        require(changed(before, result, (25, 40, 200, 75)) > 100, "committed locale did not repaint native ribbon")
        print("PASS native pointer/Up/Down/Enter, staged exact prefs, OK applies Vietnamese, source exact")
    with session(args, args.evidence, "black", "vi", 120) as (xdo, size, capture, prefs, original_prefs, source, original):
        open_options(xdo, size, 800, 600, 120)
        click(xdo, 115, 280)
        before = capture("black-vi-compact-before", 800, 600)
        click(xdo, 470, 255)
        xdo("mousemove", 755, 550)
        after = capture("black-en-compact-staged", 800, 600)
        require(before.getpixel((470, 285)) != after.getpixel((470, 285)), "native compact English selection did not stage")
        require(prefs.read_bytes() == original_prefs and source.read_bytes() == original, "compact selection was not staged")
        click(xdo, 710, 519)
        capture("black-vi-compact-cancelled", 800, 600)
        require(prefs.read_bytes() == original_prefs and source.read_bytes() == original, "compact Cancel changed prefs or source")
        print("PASS native compact 120 DPI actual pointer staging and Cancel exact bytes")
    print("NATIVE LANGUAGE OPTIONS CHECK PASS")


if __name__ == "__main__":
    main()
