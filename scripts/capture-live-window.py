#!/usr/bin/env python3
"""Capture a live X11 window at an exact client size, even when the WM places it partly offscreen.

Uses XComposite window pixmaps (no input automation and no screenshot editing). Intended for
fixed-size (1920x1032) review evidence of the running app; requires Pillow.
"""
import argparse
import ctypes
import sys
import time

from PIL import Image


class XImage(ctypes.Structure):
    _fields_ = [
        ("width", ctypes.c_int),
        ("height", ctypes.c_int),
        ("xoffset", ctypes.c_int),
        ("format", ctypes.c_int),
        ("data", ctypes.c_void_p),
        ("byte_order", ctypes.c_int),
        ("bitmap_unit", ctypes.c_int),
        ("bitmap_bit_order", ctypes.c_int),
        ("bitmap_pad", ctypes.c_int),
        ("depth", ctypes.c_int),
        ("bytes_per_line", ctypes.c_int),
        ("bits_per_pixel", ctypes.c_int),
        ("red_mask", ctypes.c_ulong),
        ("green_mask", ctypes.c_ulong),
        ("blue_mask", ctypes.c_ulong),
    ]


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--display", default=":1")
    ap.add_argument("--title", required=True, help="substring of the client window title")
    ap.add_argument("--width", type=int, default=1920)
    ap.add_argument("--height", type=int, default=1032)
    ap.add_argument("--out", required=True)
    ap.add_argument("--wait", type=float, default=0.6)
    args = ap.parse_args()

    x11 = ctypes.CDLL("libX11.so.6")
    xc = ctypes.CDLL("libXcomposite.so.1")
    x11.XOpenDisplay.argtypes = [ctypes.c_char_p]
    x11.XOpenDisplay.restype = ctypes.c_void_p
    x11.XDefaultRootWindow.argtypes = [ctypes.c_void_p]
    x11.XDefaultRootWindow.restype = ctypes.c_ulong
    x11.XFetchName.argtypes = [ctypes.c_void_p, ctypes.c_ulong, ctypes.POINTER(ctypes.c_char_p)]
    x11.XFree.argtypes = [ctypes.c_void_p]
    x11.XResizeWindow.argtypes = [ctypes.c_void_p, ctypes.c_ulong, ctypes.c_uint, ctypes.c_uint]
    x11.XFlush.argtypes = [ctypes.c_void_p]
    x11.XGetImage.argtypes = [ctypes.c_void_p, ctypes.c_ulong, ctypes.c_int, ctypes.c_int, ctypes.c_uint, ctypes.c_uint, ctypes.c_ulong, ctypes.c_int]
    x11.XGetImage.restype = ctypes.c_void_p
    x11.XDestroyImage.argtypes = [ctypes.c_void_p]
    x11.XFreePixmap.argtypes = [ctypes.c_void_p, ctypes.c_ulong]
    x11.XQueryTree.argtypes = [
        ctypes.c_void_p,
        ctypes.c_ulong,
        ctypes.POINTER(ctypes.c_ulong),
        ctypes.POINTER(ctypes.c_ulong),
        ctypes.POINTER(ctypes.POINTER(ctypes.c_ulong)),
        ctypes.POINTER(ctypes.c_uint),
    ]
    xc.XCompositeRedirectWindow.argtypes = [ctypes.c_void_p, ctypes.c_ulong, ctypes.c_int]
    xc.XCompositeNameWindowPixmap.argtypes = [ctypes.c_void_p, ctypes.c_ulong]
    xc.XCompositeNameWindowPixmap.restype = ctypes.c_ulong

    d = x11.XOpenDisplay(args.display.encode())
    if not d:
        sys.exit(f"cannot open display {args.display}")
    root = x11.XDefaultRootWindow(d)

    matches = []

    def walk(window):
        name = ctypes.c_char_p()
        if x11.XFetchName(d, window, ctypes.byref(name)) and name.value:
            title = name.value.decode("utf-8", "replace")
            x11.XFree(name)
            if args.title in title:
                matches.append((window, title))
        rr, rp = ctypes.c_ulong(), ctypes.c_ulong()
        children = ctypes.POINTER(ctypes.c_ulong)()
        count = ctypes.c_uint()
        if x11.XQueryTree(d, window, ctypes.byref(rr), ctypes.byref(rp), ctypes.byref(children), ctypes.byref(count)):
            for i in range(count.value):
                walk(children[i])
            if children:
                x11.XFree(children)

    walk(root)
    if not matches:
        sys.exit(f"no window title contains {args.title!r}")
    # Prefer an exact title match, else the deepest/client match encountered.
    exact = [match for match in matches if match[1] == args.title]
    win, title = (exact or matches)[-1]
    print(f"window {hex(win)} {title!r}")
    x11.XResizeWindow(d, win, args.width, args.height)
    x11.XFlush(d)
    time.sleep(args.wait)
    xc.XCompositeRedirectWindow(d, win, 0)  # Automatic redirect keeps normal rendering.
    x11.XFlush(d)
    time.sleep(0.25)
    pix = xc.XCompositeNameWindowPixmap(d, win)
    imgp = x11.XGetImage(d, pix, 0, 0, args.width, args.height, 0xFFFFFFFFFFFFFFFF, 2)
    if not imgp:
        sys.exit("XGetImage failed on composite pixmap")
    im = ctypes.cast(imgp, ctypes.POINTER(XImage)).contents
    if im.width != args.width or im.height != args.height:
        sys.exit(f"unexpected capture size {im.width}x{im.height}")
    if im.bits_per_pixel != 32:
        sys.exit(f"unexpected depth {im.bits_per_pixel}")
    buf = ctypes.string_at(im.data, im.bytes_per_line * im.height)
    raw = bytearray()
    for y in range(im.height):
        row = buf[y * im.bytes_per_line : y * im.bytes_per_line + im.width * 4]
        raw.extend(row)
    pic = Image.frombuffer("RGBA", (im.width, im.height), bytes(raw), "raw", "BGRA", 0, 1).convert("RGB")
    pic.save(args.out)
    x11.XDestroyImage(imgp)
    x11.XFreePixmap(d, pix)
    x11.XFlush(d)
    print(f"saved {args.out} {pic.size}")


if __name__ == "__main__":
    main()
