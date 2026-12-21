#!/usr/bin/env python3
"""Verify the bundled A6 font set, checksums, licence texts and app-font-only config."""
from pathlib import Path
import argparse
import hashlib
import os
import re
import shutil
import sys
import tempfile
import xml.etree.ElementTree as ET

ROOT = Path(__file__).resolve().parent.parent
BUNDLE = ROOT / "packaging" / "fonts"
EXPECTED = {
    "pho-fonts.conf": "36006c3e4fb77725316c50ec37199fa2ee580351ebd26aba26608a617f96ccab",
    "truetype/pho/NotoSansSymbols2-Regular.ttf": "3ce38effdb615dd929c8b0f52768dfa2cd21f206e3824bc7df61e4074b41ae52",
    "truetype/pho/NotoSansSymbols-Regular.ttf": "0088617baec0e8ac47e022cc1f38695f772301c9ef6d1f24a785abbef1e05d79",
    "truetype/pho/NotoSansMath-Regular.ttf": "7283c396e9b22699bb542d9631030dc804a7e5b954f193d8f8f5b5f1162fbc61",
    "truetype/pho/NotoSans-Regular.ttf": "f5f552c8c5edb61fe6efb824baf4d4de47b1a8689ab4925ff43f7bd6a4ebece5",
    "truetype/pho/STIXGeneral-Regular.otf": "5add3f3f2bd7fd897d2fa5ccbe468607c52111dc44cdfaaf2d851a574f5357a7",
    "licenses/NotoSansSymbols2-v2.008-OFL.txt": "b118dd41337806a5d4797052c77caf3bd096aed783e5eb21b4d11154351e1ac0",
    "licenses/NotoSansSymbols-v2.003-OFL.txt": "b118dd41337806a5d4797052c77caf3bd096aed783e5eb21b4d11154351e1ac0",
    "licenses/NotoSansMath-v3.000-OFL.txt": "c9c63b8ed6cf76b2ce0c58b241acfc1195c2c928334c989c7047cbdac58773d9",
    "licenses/NotoSans-v2.015-OFL.txt": "cee9892f9f0cc8fe882c9e9537ee6a89621d86ee7ceaf70b02e2b2b1c25c061a",
    "licenses/STIX-Font-License-2010.pdf": "f9e7dfa5f80b16145050794cf430c2473b6c060d2adbbef61bbb335d063e5680",
}
METADATA = {"SHA256SUMS", "SOURCE.txt", "README.en.md", "README.vi.md"}
ALLOWED_DIRS = {"truetype", "truetype/pho", "licenses"}
FORBIDDEN_NAMES = re.compile(r"(arial|calibri|cambria|timesnewroman|times new roman|segoe|consolas|symbol\.ttf)", re.I)
FORBIDDEN_LICENSES = (b"GNU GENERAL PUBLIC LICENSE", b"GNU LESSER GENERAL PUBLIC LICENSE", b"GNU AFFERO GENERAL PUBLIC LICENSE")
ALLOWED_FAMILIES = {"OpenSymbol", "Liberation Serif", "serif", "sans-serif", "Noto Sans Symbols 2", "STIXGeneral", "Noto Sans Symbols", "Noto Sans Math", "Noto Sans"}


def sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for chunk in iter(lambda: handle.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def verify_conf(conf_path: Path) -> list[str]:
    errors: list[str] = []
    try:
        root = ET.fromstring(conf_path.read_text(encoding="utf-8"))
    except (OSError, ET.ParseError) as error:
        return [f"pho-fonts.conf parse error: {error}"]
    if root.tag != "fontconfig" or root.attrib:
        return ["pho-fonts.conf root must be <fontconfig> without attributes"]
    dirs = 0
    includes = 0
    aliases: set[str] = set()
    for child in root:
        if child.tag == "dir":
            dirs += 1
            if dict(child.attrib) != {"prefix": "relative"} or (child.text or "").strip() != "truetype" or len(child):
                errors.append("pho-fonts.conf allows only <dir prefix='relative'>truetype</dir>")
        elif child.tag == "include":
            includes += 1
            if dict(child.attrib) != {"ignore_missing": "yes"} or (child.text or "").strip() != "/etc/fonts/fonts.conf" or len(child):
                errors.append("pho-fonts.conf allows only the known /etc/fonts/fonts.conf include")
        elif child.tag == "alias":
            if dict(child.attrib) != {"binding": "strong"} or (child.text or "").strip():
                errors.append("pho-fonts.conf alias must be a strong alias")
                continue
            families = [entry for entry in child if entry.tag == "family"]
            prefers = [entry for entry in child if entry.tag == "prefer"]
            if len(families) != 1 or len(prefers) != 1 or len(child) != 2:
                errors.append("pho-fonts.conf alias must contain one family and one prefer")
                continue
            name = (families[0].text or "").strip()
            if families[0].attrib or len(families[0]) or name not in ALLOWED_FAMILIES:
                errors.append(f"pho-fonts.conf aliases unknown family: {name}")
            aliases.add(name)
            prefer = prefers[0]
            if prefer.attrib or (prefer.text or "").strip():
                errors.append(f"pho-fonts.conf alias {name} prefer has unexpected text or attributes")
            for family in prefer:
                if family.tag != "family" or family.attrib or len(family) or (family.text or "").strip() not in ALLOWED_FAMILIES:
                    errors.append(f"pho-fonts.conf alias {name} has disallowed family")
        else:
            errors.append(f"pho-fonts.conf disallowed element: {child.tag}")
    if dirs != 1 or includes != 1:
        errors.append("pho-fonts.conf must have exactly one relative dir and one known include")
    if aliases != {"OpenSymbol", "Liberation Serif", "serif", "sans-serif"}:
        errors.append("pho-fonts.conf alias set differs from the audited config")
    return errors


def verify_bundle(bundle: Path) -> list[str]:
    errors: list[str] = []
    if bundle.is_symlink() or not bundle.is_dir():
        return ["packaging/fonts is not a real directory"]
    files: set[str] = set()
    dirs: set[str] = set()

    def walk(directory: Path, rel: Path) -> None:
        try:
            entries = list(os.scandir(directory))
        except OSError as error:
            errors.append(f"{rel}: {error}")
            return
        for entry in entries:
            entry_rel = rel / entry.name
            rel_text = entry_rel.as_posix()
            try:
                meta = entry.stat(follow_symlinks=False)
            except OSError as error:
                errors.append(f"{rel_text}: {error}")
                continue
            if entry.is_symlink():
                errors.append(f"symlink is not allowed: {rel_text}")
            elif entry.is_dir(follow_symlinks=False):
                dirs.add(rel_text)
                walk(Path(entry.path), entry_rel)
            elif entry.is_file(follow_symlinks=False):
                files.add(rel_text)
            else:
                errors.append(f"special file is not allowed: {rel_text}")

    walk(bundle, Path())
    allowed_files = set(EXPECTED) | METADATA
    extra_files = sorted(files - allowed_files)
    missing_files = sorted(allowed_files - files)
    if extra_files:
        errors.append(f"unexpected files under packaging/fonts: {extra_files}")
    if missing_files:
        errors.append(f"missing files under packaging/fonts: {missing_files}")
    extra_dirs = sorted(dirs - ALLOWED_DIRS)
    if extra_dirs:
        errors.append(f"unexpected directories under packaging/fonts: {extra_dirs}")

    manifest_path = bundle / "SHA256SUMS"
    if not manifest_path.is_file() or manifest_path.is_symlink():
        errors.append("packaging/fonts/SHA256SUMS missing or not a regular file")
        listed: dict[str, str] = {}
    else:
        listed = {}
        for raw in manifest_path.read_text(encoding="utf-8").splitlines():
            if not raw.strip():
                continue
            parts = raw.split()
            if len(parts) != 2 or re.fullmatch(r"[0-9a-f]{64}", parts[0]) is None:
                errors.append(f"malformed SHA256SUMS line: {raw!r}")
                continue
            digest, rel = parts
            if rel.startswith("/") or ".." in Path(rel).parts or rel in listed:
                errors.append(f"unsafe or duplicate manifest path: {rel}")
                continue
            listed[rel] = digest
        if listed.keys() != EXPECTED.keys():
            errors.append("SHA256SUMS entry set differs from pinned list")
    for rel, expected in EXPECTED.items():
        path = bundle / rel
        try:
            meta = path.lstat()
        except OSError as error:
            errors.append(f"{rel}: {error}")
            continue
        if path.is_symlink() or not path.is_file():
            errors.append(f"{rel} is not a regular file")
            continue
        if listed.get(rel) != expected:
            errors.append(f"{rel}: manifest hash differs from pinned audit hash")
        if sha256(path) != expected:
            errors.append(f"{rel}: checksum mismatch")
    for rel in files:
        if FORBIDDEN_NAMES.search(rel):
            errors.append(f"forbidden font filename: {rel}")
    for rel in [name for name in EXPECTED if name.endswith(".txt")]:
        path = bundle / rel
        if not path.is_file():
            continue
        data = path.read_bytes()
        upper = data.upper()
        if any(text in upper for text in FORBIDDEN_LICENSES):
            errors.append(f"forbidden copyleft license text in {rel}")
        if b"SIL OPEN FONT LICENSE" not in upper:
            errors.append(f"OFL license text missing from {rel}")
    conf = bundle / "pho-fonts.conf"
    if conf.is_file():
        errors.extend(verify_conf(conf))
    return errors


def self_test() -> int:
    failures = []
    with tempfile.TemporaryDirectory(prefix="pho-docs-font-self-test-") as tmp:
        base = Path(tmp) / "good"
        shutil.copytree(BUNDLE, base)
        if verify_bundle(base):
            failures.append("clean copy should pass")
        extra = base / "truetype/pho/evil.txt"
        extra.write_text("not a font but fontconfig may scan it", encoding="utf-8")
        if not verify_bundle(base):
            failures.append("extra non-font file should fail")
        shutil.rmtree(base)
        base = Path(tmp) / "good2"
        shutil.copytree(BUNDLE, base)
        outside = Path(tmp) / "outside-licenses"
        shutil.move(str(base / "licenses"), outside)
        (base / "licenses").symlink_to(outside, target_is_directory=True)
        if not verify_bundle(base):
            failures.append("symlinked licenses parent should fail")
        shutil.rmtree(base)
        base = Path(tmp) / "good3"
        shutil.copytree(BUNDLE, base)
        conf = base / "pho-fonts.conf"
        original = conf.read_text(encoding="utf-8")
        bad = original.replace('<dir prefix="relative">truetype</dir>', '<dir prefix="relative">/usr/share/fonts</dir>')
        if bad == original:
            failures.append("self-test could not rewrite dir")
        conf.write_text(bad, encoding="utf-8")
        if not verify_bundle(base):
            failures.append("absolute dir prefix should fail")
        bad_include = original.replace("</fontconfig>", '<include ignore_missing="yes">/tmp/evil.conf</include></fontconfig>')
        conf.write_text(bad_include, encoding="utf-8")
        if not verify_bundle(base):
            failures.append("extra include should fail")
        shutil.rmtree(base)
    if failures:
        for failure in failures:
            sys.stderr.write(f"FONTS SELF-TEST FAIL: {failure}\n")
        return 1
    print("FONTS CHECK SELF-TEST PASS: extra file, symlink parent, absolute dir and extra include rejected")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--self-test", action="store_true")
    args = parser.parse_args()
    if args.self_test:
        return self_test()
    errors = verify_bundle(BUNDLE)
    if errors:
        for error in errors:
            sys.stderr.write(f"fonts check failed: {error}\n")
        return 1
    print("FONTS CHECK PASS: 5 audited OFL fonts, config, licences and SHA-256 manifest verified")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
