#!/usr/bin/env python3
"""Verify the bundled A6 font set, checksums, licence texts and app-font-only config."""
from pathlib import Path
import hashlib
import re
import sys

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
FORBIDDEN_NAMES = re.compile(r"(arial|calibri|cambria|timesnewroman|times new roman|segoe|consolas|symbol\.ttf)", re.I)
FORBIDDEN_LICENSES = (b"GNU GENERAL PUBLIC LICENSE", b"GNU LESSER GENERAL PUBLIC LICENSE", b"GNU AFFERO GENERAL PUBLIC LICENSE")


def fail(message: str) -> None:
    sys.stderr.write(f"fonts check failed: {message}\n")
    raise SystemExit(1)


def sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for chunk in iter(lambda: handle.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def main() -> int:
    manifest_file = BUNDLE / "SHA256SUMS"
    if manifest_file.is_symlink() or not manifest_file.is_file():
        fail("packaging/fonts/SHA256SUMS missing or not a regular file")
    listed: dict[str, str] = {}
    for raw in manifest_file.read_text(encoding="utf-8").splitlines():
        if not raw.strip():
            continue
        parts = raw.split()
        if len(parts) != 2 or re.fullmatch(r"[0-9a-f]{64}", parts[0]) is None:
            fail(f"malformed SHA256SUMS line: {raw!r}")
        digest, rel = parts
        if rel.startswith("/") or ".." in Path(rel).parts or rel in listed:
            fail(f"unsafe or duplicate manifest path: {rel}")
        listed[rel] = digest
    if listed.keys() != EXPECTED.keys():
        fail(f"manifest entry set mismatch: {sorted(set(listed) ^ set(EXPECTED))}")
    for rel, expected in EXPECTED.items():
        path = BUNDLE / rel
        try:
            meta = path.lstat()
        except OSError as error:
            fail(f"{rel}: {error}")
        if path.is_symlink() or not path.is_file():
            fail(f"{rel} is not a regular file")
        if listed[rel] != expected:
            fail(f"{rel}: manifest hash differs from pinned audit hash")
        if sha256(path) != expected:
            fail(f"{rel}: checksum mismatch")
    fonts = [p.relative_to(BUNDLE).as_posix() for p in BUNDLE.rglob("*") if p.is_file() and p.suffix.lower() in {".ttf", ".otf", ".ttc", ".woff", ".woff2"}]
    allowed_fonts = {rel for rel in EXPECTED if rel.startswith("truetype/")}
    if set(fonts) != allowed_fonts:
        fail(f"unexpected font files present: {sorted(set(fonts) - allowed_fonts)}")
    for rel in fonts:
        if FORBIDDEN_NAMES.search(rel):
            fail(f"forbidden font filename: {rel}")
    for rel in [rel for rel in EXPECTED if rel.endswith(".txt")]:
        data = (BUNDLE / rel).read_bytes()
        upper = data.upper()
        if any(text in upper for text in FORBIDDEN_LICENSES):
            fail(f"forbidden copyleft license text in {rel}")
        if b"SIL OPEN FONT LICENSE" not in upper:
            fail(f"OFL license text missing from {rel}")
    conf = (BUNDLE / "pho-fonts.conf").read_text(encoding="utf-8")
    for needle in ['<dir prefix="relative">truetype</dir>', "<family>OpenSymbol</family>", "<family>STIXGeneral</family>", "<family>Noto Sans Symbols 2</family>"]:
        if needle not in conf:
            fail(f"pho-fonts.conf missing {needle}")
    if "<dir>" in conf or "<dir prefix=\"absolute\"" in conf:
        fail("pho-fonts.conf must only load the relative bundled truetype directory")
    print("FONTS CHECK PASS: 5 audited OFL fonts, config, licences and SHA-256 manifest verified")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
