#!/usr/bin/env python3
"""Compare matched PHO Docs and Word reference screenshots (measurement aid, not pixel identity).

PHO "docs/images/visual-polish/<screen>-<theme>.png" matches Word "word-<screen>-<theme>.png".
Refuses size mismatch unless --allow-resize (qualitative only). Writes diff/overlay PNGs and JSONL.
"""
import argparse
import json
from pathlib import Path

def diff_for(pho_path, word_path, out_dir, allow_resize):
    try:
        from PIL import Image, ImageChops, ImageStat
    except Exception:
        return {"pho": str(pho_path), "word": str(word_path), "status": "skipped_no_pillow"}
    pho = Image.open(pho_path).convert("RGB")
    word = Image.open(word_path).convert("RGB")
    resized = False
    if pho.size != word.size:
        if not allow_resize:
            return {"pho": str(pho_path), "word": str(word_path), "status": "size_mismatch", "pho_size": list(pho.size), "word_size": list(word.size)}
        word = word.resize(pho.size, Image.Resampling.LANCZOS)
        resized = True
    diff = ImageChops.difference(pho, word)
    stat = ImageStat.Stat(diff)
    mean_abs = sum(stat.mean) / 3.0
    r, g, b = diff.split()
    mask = ImageChops.lighter(ImageChops.lighter(r, g), b)
    hist = mask.histogram()
    total = pho.size[0] * pho.size[1]
    differing = sum(hist[1:])
    out_dir.mkdir(parents=True, exist_ok=True)
    stem = pho_path.stem
    diff_path = out_dir / f"{stem}.diff.png"
    mask.point(lambda v: min(255, v * 4)).save(diff_path)
    overlay_path = out_dir / f"{stem}.overlay.png"
    Image.blend(pho, word, 0.5).save(overlay_path)
    return {
        "pho": str(pho_path), "word": str(word_path), "status": "compared",
        "pho_size": list(pho.size), "word_size": list(Image.open(word_path).size),
        "resized_word_for_diff": resized,
        "mean_abs_diff_0_255": round(mean_abs, 3),
        "differing_pixel_percent": round(100.0 * differing / total, 4),
        "diff_png": str(diff_path), "overlay_png": str(overlay_path),
    }

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--pho", required=True)
    ap.add_argument("--word", required=True)
    ap.add_argument("--out-dir", required=True)
    ap.add_argument("--allow-resize", action="store_true")
    ap.add_argument("--metrics")
    args = ap.parse_args()
    pho_dir, word_dir, out_dir = Path(args.pho), Path(args.word), Path(args.out_dir)
    if not pho_dir.is_dir() or not word_dir.is_dir():
        raise SystemExit("--pho and --word must be existing directories")
    results = []
    for p in sorted(pho_dir.glob("*.png")):
        candidates = []
        if p.name.endswith("-white.png"):
            candidates.append("word-" + p.name[:-10] + "-light.png")
        elif p.name.endswith("-black.png"):
            candidates.append("word-" + p.name[:-10] + "-dark.png")
        candidates.append("word-" + p.name)
        w = next((word_dir / candidate for candidate in candidates if (word_dir / candidate).is_file()), word_dir / candidates[0])
        if not w.is_file():
            results.append({"pho": str(p), "expected_word": str(w), "status": "missing_word_capture"})
        else:
            results.append(diff_for(p, w, out_dir, args.allow_resize))
    for r in results:
        print(json.dumps(r, ensure_ascii=False))
    if args.metrics:
        Path(args.metrics).write_text("\n".join(json.dumps(r, ensure_ascii=False) for r in results) + "\n", encoding="utf-8")
    if not results:
        return 1
    return 0 if all(r.get("status") == "compared" for r in results) else 1

if __name__ == "__main__":
    raise SystemExit(main())
