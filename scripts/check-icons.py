#!/usr/bin/env python3
"""Verify the pinned Fluent and original PHO icon manifests, licences and hashes.

Checks that only manifest-listed 24 regular/filled SVG icons exist, all hashes and pinned commit match,
the full MIT licence + Microsoft copyright notice are present, original SVGs contain only
self-contained monochrome paths, and every non-brand `UiIcon` maps to exactly one manifest.
"""
import argparse
import hashlib
import json
import re
import shutil
import sys
import tempfile
import xml.etree.ElementTree as ET
from urllib.parse import unquote
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
DEFAULT_DIR = REPO / "crates" / "ui-egui" / "icons" / "fluent"
DEFAULT_RS = REPO / "crates" / "ui-egui" / "src" / "icons.rs"
EXPECTED_SOURCE = "https://github.com/microsoft/fluentui-system-icons"
EXPECTED_COMMIT = "acc9fdaa5aa29883ff9acf9b5c944c18d2eb7331"
FILE_RE = re.compile(r"^ic_fluent_[a-z0-9_]+_24_(regular|filled)\.svg$")
FORBIDDEN = ("microsoft", "windows", "office", "excel", "powerpoint", "teams", "onedrive", "sharepoint", "copilot", "xbox", "linkedin", "github", "logo")

def sha256(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()

def check_original(directory):
    errors = []
    manifest_path = directory / "manifest.json"
    try:
        if directory.is_symlink() or manifest_path.is_symlink():
            raise ValueError("symlinked original catalogue")
        manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
        if manifest.get("schema") != "pho-docs-original-icons/1" or manifest.get("source") != "PHO Docs original artwork" or manifest.get("license") != "MIT OR Apache-2.0":
            raise ValueError("unexpected source/schema/license")
        icons = manifest["icons"]
        if not isinstance(icons, dict) or not icons:
            raise ValueError("empty original icon catalogue")
    except Exception as error:
        return {}, [f"original manifest error: {error}"]
    seen = set()
    ns = "{http://www.w3.org/2000/svg}"
    for variant, entry in icons.items():
        if not re.fullmatch(r"[A-Z][A-Za-z0-9]*", variant) or not isinstance(entry, dict):
            errors.append(f"invalid original icon entry: {variant}")
            continue
        name = entry.get("file", "")
        if not isinstance(name, str) or not re.fullmatch(r"[a-z][a-z0-9_]*\.svg", name) or name in seen:
            errors.append(f"invalid or duplicate original icon filename: {name}")
            continue
        seen.add(name)
        path = directory / name
        try:
            if not path.is_file() or path.is_symlink() or sha256(path) != entry.get("sha256"):
                raise ValueError("missing/symlinked or hash mismatch")
            raw = path.read_bytes()
            if b"<!" in raw or b"<?" in raw:
                raise ValueError("XML directives are not allowed")
            svg = ET.fromstring(raw)
            if svg.tag != ns + "svg" or svg.attrib != {"width": "24", "height": "24", "viewBox": "0 0 24 24"} or not list(svg):
                raise ValueError("expected a 24-point SVG with filled paths")
            for node in svg:
                if node.tag != ns + "path" or list(node) or set(node.attrib) != {"d", "fill", "fill-rule"} or node.get("fill") != "#212121" or node.get("fill-rule") != "evenodd" or not re.fullmatch(r"[MmLlHhVvCcSsQqTtAaZz0-9., +\-]+", node.get("d", "")):
                    raise ValueError("only self-contained monochrome filled paths allowed")
        except (OSError, ET.ParseError, ValueError) as error:
            errors.append(f"invalid original SVG {name}: {error}")
    for path in directory.iterdir():
        if path.name not in seen | {"manifest.json", "README.md"} or path.is_symlink():
            errors.append(f"unexpected file in original icon directory: {path.name}")
    return icons, errors


def check_dir(directory, icons_rs, original_directory=None):
    original_directory = original_directory or directory.parent / "pho"
    original, errors = check_original(original_directory)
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
        if style not in ("regular", "filled"):
            errors.append(f"invalid style for {variant}: {style!r}")
            continue
        if Path(file_name).name != file_name or file_name != f"ic_fluent_{fluent}_24_{style}.svg":
            errors.append(f"file name does not match fluent_name/style for {variant}")
        if not path.is_file() or path.is_symlink():
            errors.append(f"missing or symlinked SVG {file_name}")
            continue
        if sha256(path) != entry.get("sha256"):
            errors.append(f"sha256 mismatch for {file_name}")
        if not re.fullmatch(r"assets/[^/]+/SVG/" + re.escape(file_name), entry.get("source_path", "")):
            errors.append(f"invalid source_path for {variant}")
        if unquote(entry.get("source_url", "")) != f"https://raw.githubusercontent.com/microsoft/fluentui-system-icons/{EXPECTED_COMMIT}/{entry.get('source_path', '')}":
            errors.append(f"invalid source_url for {variant}")
        seen_files.setdefault(file_name, variant)
    allowed = set(seen_files) | {"manifest.json", "LICENSE-MIT", "NOTICE.md"}
    for path in directory.iterdir():
        if path.name not in allowed:
            errors.append(f"unexpected file in Fluent icon directory: {path.name}")
        if path.suffix.lower() in {".ttf", ".otf", ".woff", ".woff2", ".eot", ".png", ".jpg", ".jpeg", ".svg"} and path.name not in seen_files and path.suffix.lower() == ".svg":
            errors.append(f"unlisted SVG: {path.name}")
    if set(icons) & set(original):
        errors.append("original and Fluent variants overlap")
    # Filename aliases can carry identical SVG bytes. Keep only the established
    # equivalent-metaphor groups; a different command must not accidentally
    # borrow another command's glyph merely because the filename differs.
    shared_metaphors = {
        frozenset(("Find", "Search")),
        frozenset(("BlankPage", "File")),
        frozenset(("Modified", "Edit")),
    }
    by_digest = {}
    for variant, entry in list(icons.items()) + list(original.items()):
        if isinstance(entry, dict) and isinstance(entry.get("sha256"), str):
            by_digest.setdefault(entry["sha256"], []).append(variant)
    for variants in by_digest.values():
        if len(variants) > 1 and frozenset(variants) not in shared_metaphors:
            errors.append(f"unexpected identical glyphs: {sorted(variants)}")
    combined = {k: "fluent/" + v["file"] for k, v in icons.items() if isinstance(v, dict) and isinstance(v.get("file"), str)}
    combined.update({k: "pho/" + v["file"] for k, v in original.items() if isinstance(v, dict) and isinstance(v.get("file"), str)})
    if icons_rs is not None:
        source = icons_rs.read_text(encoding="utf-8")
        match = re.search(r"pub\(crate\) enum UiIcon \{(.*?)\}", source, re.S)
        if not match:
            errors.append("UiIcon enum not found in icons.rs")
        else:
            variants = [line.strip().rstrip(",") for line in match.group(1).splitlines() if line.strip() and not line.strip().startswith("//")]
            brand_variants = {"AppMark"}
            expected_variants = set(variants) - brand_variants
            if expected_variants != set(combined):
                missing = sorted(expected_variants - set(combined))
                extra = sorted(set(combined) - expected_variants)
                errors.append(f"UiIcon/manifest mismatch: missing={missing} extra={extra}")
            variants = [variant for variant in variants if variant not in brand_variants]
        includes = re.findall(r'include_bytes!\("\.\./icons/([^"]+)"\)', source)
        if set(includes) != set(combined.values()):
            errors.append("include_bytes SVG set differs from manifest")
        if match:
            variants = [
                line.strip().rstrip(",")
                for line in match.group(1).splitlines()
                if line.strip() and not line.strip().startswith("//") and line.strip().rstrip(",") != "AppMark"
            ]
            glyphs_match = re.search(r"static GLYPHS: \[UiIcon; GLYPH_COUNT\] = \[(.*?)\];", source, re.S)
            if not glyphs_match:
                errors.append("GLYPHS table not found in icons.rs")
            else:
                glyphs = re.findall(r"UiIcon::([A-Za-z0-9_]+)", glyphs_match.group(1))
                if glyphs != variants:
                    errors.append("GLYPHS order differs from UiIcon enum order")
            files_match = re.search(r"static ICON_FILES: &\[\(&str, &\[u8\]\)\] = &\[(.*?)\];", source, re.S)
            if not files_match:
                errors.append("ICON_FILES table not found in icons.rs")
            else:
                entries = re.findall(r'\("([^"]+)", include_bytes!\("\.\./icons/([^"]+)"\)\)', files_match.group(1))
                if len(entries) != len(variants):
                    errors.append(f"ICON_FILES/entry count mismatch: {len(entries)} vs {len(variants)}")
                for index, (variant, (asset_name, file_name)) in enumerate(zip(variants, entries)):
                    expected = combined.get(variant)
                    if expected != file_name:
                        errors.append(
                            f"positional icon mismatch at index {index} ({variant}): UiIcon -> {asset_name} -> {file_name}, manifest expects {expected}"
                        )
    return errors

def self_test(directory, icons_rs):
    with tempfile.TemporaryDirectory(prefix="pho-icons-selftest-") as tmp:
        original = Path(tmp) / "pho"
        shutil.copytree(directory.parent / "pho", original)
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
        shutil.rmtree(copy)
        shutil.copytree(directory, copy)
        data = json.loads((copy / "manifest.json").read_text(encoding="utf-8"))
        entry = data["icons"]["Bold"]
        entry["source_path"] = entry["source_path"].replace("/SVG/", "/uk/SVG/")
        entry["source_url"] = entry["source_url"].replace("/SVG/", "/uk/SVG/")
        (copy / "manifest.json").write_text(json.dumps(data), encoding="utf-8")
        if not check_dir(copy, icons_rs):
            raise RuntimeError("self-test: localized glyph accepted")
        shutil.rmtree(copy)
        shutil.copytree(directory, copy)
        native = Path(tmp) / "pho"
        data = json.loads((native / "manifest.json").read_text(encoding="utf-8"))
        entry = next(iter(data["icons"].values()))
        glyph = native / entry["file"]
        glyph.write_text('<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><image href="external.png"/></svg>')
        entry["sha256"] = sha256(glyph)
        (native / "manifest.json").write_text(json.dumps(data), encoding="utf-8")
        if not check_dir(copy, icons_rs):
            raise RuntimeError("self-test: external image accepted")
        shutil.rmtree(native)
        shutil.copytree(directory.parent / "pho", native)
        data = json.loads((copy / "manifest.json").read_text(encoding="utf-8"))
        data["icons"]["Copy"] = dict(data["icons"]["Save"])
        (copy / "manifest.json").write_text(json.dumps(data), encoding="utf-8")
        if not any("unexpected identical glyphs" in error for error in check_dir(copy, icons_rs)):
            raise RuntimeError("self-test: unrelated identical glyph accepted")
        source = icons_rs.read_text(encoding="utf-8")
        swapped = re.sub(r'(ic_fluent_save_24_regular\.svg)(.*?)(ic_fluent_copy_24_regular\.svg)', r'\3\2\1', source, count=1, flags=re.S)
        if swapped == source:
            raise RuntimeError("self-test: could not build reordered mapping fixture")
        bad_rs = Path(tmp) / "icons_reordered.rs"
        bad_rs.write_text(swapped, encoding="utf-8")
        if not check_dir(directory, bad_rs):
            raise RuntimeError("self-test: reordered ICON_FILES mapping was accepted")
    print(
        "ICONS CHECK SELF-TEST PASS: tampered hash, extra font, missing licence, unlisted SVG and reordered mapping, localized source, external SVG content and unrelated identical glyph rejected"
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
    original = json.loads((args.dir.parent / "pho" / "manifest.json").read_text(encoding="utf-8"))
    print(f"ICONS CHECK PASS: {len(manifest['icons']) + len(original['icons'])} mapped UiIcon entries, {len(set(e['file'] for e in manifest['icons'].values()))} Fluent SVGs, {len(original['icons'])} original SVGs, licences + pinned commit verified")
    if args.self_test:
        self_test(args.dir, args.icons_rs)
    return 0

if __name__ == "__main__":
    raise SystemExit(main())
