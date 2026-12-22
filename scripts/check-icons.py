#!/usr/bin/env python3
"""Verify the pinned Fluent UI System Icons (MIT) asset manifest, licence and hashes.

Checks that only manifest-listed 24 regular SVG icons exist, all hashes and pinned commit match,
the full MIT licence + Microsoft copyright notice are present, no fonts/logos/brand marks are
bundled, and every `UiIcon` enum variant in icons.rs maps to a manifest entry.
"""
import argparse
import hashlib
import json
import re
import shutil
import sys
import tempfile
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
DEFAULT_DIR = REPO / "crates" / "ui-egui" / "icons" / "fluent"
DEFAULT_RS = REPO / "crates" / "ui-egui" / "src" / "icons.rs"
EXPECTED_SOURCE = "https://github.com/microsoft/fluentui-system-icons"
EXPECTED_COMMIT = "acc9fdaa5aa29883ff9acf9b5c944c18d2eb7331"
FILE_RE = re.compile(r"^ic_fluent_[a-z0-9_]+_24_(regular|filled|color)\.svg$")
FORBIDDEN = ("microsoft", "windows", "office", "excel", "powerpoint", "teams", "onedrive", "sharepoint", "copilot", "xbox", "linkedin", "github", "logo")

def sha256(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()

def check_dir(directory, icons_rs):
    errors = []
    manifest_path = directory / "manifest.json"
    if not manifest_path.is_file() or manifest_path.is_symlink():
        return ["manifest.json missing or symlink"]
    try:
        manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    except Exception as error:
        return [f"manifest parse error: {error}"]
    if manifest.get("schema") != "pho-docs-fluent-icons/1":
        errors.append("unexpected manifest schema")
    if manifest.get("source") != EXPECTED_SOURCE:
        errors.append("unexpected source repository")
    if manifest.get("commit") != EXPECTED_COMMIT:
        errors.append("manifest commit is not the pinned Fluent commit")
    if manifest.get("license") != "MIT":
        errors.append("manifest licence must be MIT")
    license_name = manifest.get("license_file")
    if license_name != "LICENSE-MIT":
        errors.append("license_file must be LICENSE-MIT")
    license_path = directory / "LICENSE-MIT"
    if not license_path.is_file() or license_path.is_symlink():
        errors.append("LICENSE-MIT missing")
    else:
        text = license_path.read_text(encoding="utf-8", errors="replace")
        for required in ("MIT License", "Copyright (c) 2020 Microsoft Corporation", "Permission is hereby granted, free of charge"):
            if required not in text:
                errors.append(f"LICENSE-MIT missing required text: {required}")
    notice_path = directory / "NOTICE.md"
    if not notice_path.is_file() or notice_path.is_symlink():
        errors.append("NOTICE.md missing")
    elif EXPECTED_COMMIT not in notice_path.read_text(encoding="utf-8", errors="replace"):
        errors.append("NOTICE.md missing pinned commit")
    icons = manifest.get("icons")
    if not isinstance(icons, dict) or not icons:
        errors.append("manifest icons must be a non-empty object")
        icons = {}
    seen_files = {}
    for variant, entry in icons.items():
        if not isinstance(variant, str) or not re.fullmatch(r"[A-Z][A-Za-z0-9]*", variant):
            errors.append(f"invalid UiIcon variant name {variant!r}")
            continue
        if not isinstance(entry, dict):
            errors.append(f"invalid manifest entry for {variant}")
            continue
        file_name = entry.get("file")
        fluent = entry.get("fluent_name")
        if not isinstance(file_name, str) or not FILE_RE.fullmatch(file_name):
            errors.append(f"invalid file name for {variant}: {file_name!r}")
            continue
        if not isinstance(fluent, str) or not fluent or not re.fullmatch(r"[a-z0-9_]+", fluent):
            errors.append(f"invalid fluent_name for {variant}")
            continue
        if fluent == "word" or fluent.startswith("word_") or any(word in fluent for word in FORBIDDEN):
            errors.append(f"brand/logo icon not allowed: {variant} -> {fluent}")
        path = directory / file_name
        style = entry.get("style")
        if style not in ("regular", "filled", "color"):
            errors.append(f"invalid style for {variant}: {style!r}")
            continue
        if Path(file_name).name != file_name or file_name != f"ic_fluent_{fluent}_24_{style}.svg":
            errors.append(f"file name does not match fluent_name/style for {variant}")
        if style == "color":
            if entry.get("derived") != "fluent-color-fixed-class":
                errors.append(f"color icon {variant} missing derived=fluent-color-fixed-class")
            raw_sha = entry.get("source_sha256")
            if not isinstance(raw_sha, str) or not re.fullmatch(r"[0-9a-f]{64}", raw_sha):
                errors.append(f"color icon {variant} missing source_sha256")
            text = path.read_text(encoding="utf-8", errors="replace") if path.exists() else ""
            if not re.search(r"<svg[^>]*\bclass=\"fixed\"", text):
                errors.append(f"color icon {variant} lacks root class=fixed layer")
        if not path.is_file() or path.is_symlink():
            errors.append(f"missing or symlinked SVG {file_name}")
            continue
        if sha256(path) != entry.get("sha256"):
            errors.append(f"sha256 mismatch for {file_name}")
        if not entry.get("source_path", "").endswith(f"/SVG/{file_name}") or not entry.get("source_path", "").startswith("assets/"):
            errors.append(f"invalid source_path for {variant}")
        if EXPECTED_COMMIT not in entry.get("source_url", "") or not entry.get("source_url", "").startswith("https://raw.githubusercontent.com/microsoft/fluentui-system-icons/"):
            errors.append(f"invalid source_url for {variant}")
        seen_files.setdefault(file_name, variant)
    allowed = set(seen_files) | {"manifest.json", "LICENSE-MIT", "NOTICE.md"}
    for path in directory.iterdir():
        if path.name not in allowed:
            errors.append(f"unexpected file in Fluent icon directory: {path.name}")
        if path.suffix.lower() in {".ttf", ".otf", ".woff", ".woff2", ".eot", ".png", ".jpg", ".jpeg", ".svg"} and path.name not in seen_files and path.suffix.lower() == ".svg":
            errors.append(f"unlisted SVG: {path.name}")
    if icons_rs is not None:
        source = icons_rs.read_text(encoding="utf-8")
        match = re.search(r"pub\(crate\) enum UiIcon \{(.*?)\}", source, re.S)
        if not match:
            errors.append("UiIcon enum not found in icons.rs")
        else:
            variants = [line.strip().rstrip(",") for line in match.group(1).splitlines() if line.strip() and not line.strip().startswith("//")]
            if set(variants) != set(icons):
                missing = sorted(set(variants) - set(icons))
                extra = sorted(set(icons) - set(variants))
                errors.append(f"UiIcon/manifest mismatch: missing={missing} extra={extra}")
        includes = re.findall(r'include_bytes!\("\.\./icons/fluent/([^"]+)"\)', source)
        if set(includes) != set(seen_files):
            errors.append("include_bytes SVG set differs from manifest")
        if match:
            variants = [line.strip().rstrip(",") for line in match.group(1).splitlines() if line.strip() and not line.strip().startswith("//")]
            glyphs_match = re.search(r"static GLYPHS: \[UiIcon; GLYPH_COUNT\] = \[(.*?)\];", source, re.S)
            if not glyphs_match:
                errors.append("GLYPHS table not found in icons.rs")
            else:
                glyphs = re.findall(r"UiIcon::([A-Za-z0-9_]+)", glyphs_match.group(1))
                if glyphs != variants:
                    errors.append("GLYPHS order differs from UiIcon enum order")
            files_match = re.search(r"static FLUENT_ICON_FILES: &\[\(&str, &\[u8\]\)\] = &\[(.*?)\];", source, re.S)
            if not files_match:
                errors.append("FLUENT_ICON_FILES table not found in icons.rs")
            else:
                entries = re.findall(r'\("([^"]+)", include_bytes!\("\.\./icons/fluent/([^"]+)"\)\)', files_match.group(1))
                if len(entries) != len(variants):
                    errors.append(f"FLUENT_ICON_FILES/entry count mismatch: {len(entries)} vs {len(variants)}")
                for index, (variant, (asset_name, file_name)) in enumerate(zip(variants, entries)):
                    entry = icons.get(variant)
                    expected = entry.get("file") if isinstance(entry, dict) else None
                    if expected != file_name:
                        errors.append(
                            f"positional icon mismatch at index {index} ({variant}): UiIcon -> {asset_name} -> {file_name}, manifest expects {expected}"
                        )
    return errors

def self_test(directory, icons_rs):
    with tempfile.TemporaryDirectory(prefix="pho-icons-selftest-") as tmp:
        copy = Path(tmp) / "fluent"
        shutil.copytree(directory, copy)
        manifest_path = copy / "manifest.json"
        original = manifest_path.read_text(encoding="utf-8")
        data = json.loads(original)
        manifest_path.write_text(json.dumps(data).replace(next(iter(data["icons"].values()))["sha256"], "0" * 64), encoding="utf-8")
        if not check_dir(copy, icons_rs):
            raise RuntimeError("self-test: tampered hash was accepted")
        shutil.rmtree(copy)
        shutil.copytree(directory, copy)
        (copy / "extra.ttf").write_bytes(b"font")
        if not check_dir(copy, icons_rs):
            raise RuntimeError("self-test: extra font was accepted")
        shutil.rmtree(copy)
        shutil.copytree(directory, copy)
        (copy / "LICENSE-MIT").unlink()
        if not check_dir(copy, icons_rs):
            raise RuntimeError("self-test: missing licence was accepted")
        shutil.rmtree(copy)
        shutil.copytree(directory, copy)
        (copy / "ic_fluent_unlisted_24_regular.svg").write_text("<svg/>", encoding="utf-8")
        if not check_dir(copy, icons_rs):
            raise RuntimeError("self-test: unlisted SVG was accepted")
        source = icons_rs.read_text(encoding="utf-8")
        swapped = re.sub(r'(ic_fluent_apps_24_color\.svg)(.*?)(ic_fluent_save_24_regular\.svg)', r'\3\2\1', source, count=1, flags=re.S)
        if swapped == source:
            raise RuntimeError("self-test: could not build reordered mapping fixture")
        bad_rs = Path(tmp) / "icons_reordered.rs"
        bad_rs.write_text(swapped, encoding="utf-8")
        if not check_dir(directory, bad_rs):
            raise RuntimeError("self-test: reordered FLUENT_ICON_FILES mapping was accepted")
        shutil.rmtree(copy)
        shutil.copytree(directory, copy)
        manifest = json.loads((copy / "manifest.json").read_text(encoding="utf-8"))
        color_variant = next((variant for variant, entry in manifest["icons"].items() if entry.get("style") == "color"), None)
        if color_variant is None:
            raise RuntimeError("self-test: fixture has no color icon to exercise")
        (copy / manifest["icons"][color_variant]["file"]).write_text(
            (directory / manifest["icons"][color_variant]["file"]).read_text(encoding="utf-8").replace('class="fixed" ', "", 1),
            encoding="utf-8",
        )
        manifest["icons"][color_variant]["sha256"] = hashlib.sha256((copy / manifest["icons"][color_variant]["file"]).read_bytes()).hexdigest()
        (copy / "manifest.json").write_text(json.dumps(manifest), encoding="utf-8")
        if not check_dir(copy, icons_rs):
            raise RuntimeError("self-test: color SVG without fixed layer was accepted")
    print(
        "ICONS CHECK SELF-TEST PASS: tampered hash, extra font, missing licence, unlisted SVG, reordered mapping and color fixed layer rejected"
    )

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--dir", type=Path, default=DEFAULT_DIR)
    ap.add_argument("--icons-rs", type=Path, default=DEFAULT_RS)
    ap.add_argument("--self-test", action="store_true")
    args = ap.parse_args()
    errors = check_dir(args.dir, args.icons_rs)
    if errors:
        sys.stderr.write("ICONS CHECK FAIL:\n  " + "\n  ".join(errors) + "\n")
        return 1
    manifest = json.loads((args.dir / "manifest.json").read_text(encoding="utf-8"))
    print(f"ICONS CHECK PASS: {len(manifest['icons'])} mapped UiIcon entries, {len(set(e['file'] for e in manifest['icons'].values()))} Fluent SVG files, MIT licence + pinned commit verified")
    if args.self_test:
        self_test(args.dir, args.icons_rs)
    return 0

if __name__ == "__main__":
    raise SystemExit(main())
