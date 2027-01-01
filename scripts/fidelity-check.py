#!/usr/bin/env python3
"""P0.1 DOCX/ODT/RTF/TXT fidelity corpus harness (cached LibreOfficeKit bridge).

Runs open -> tile -> PDF/page render -> edit -> undo/redo -> save -> reopen with
structural XML/text checks, PDF page-size/count checks and optional pixel comparison
against golden PNGs. Never treats an untested construct as passing; artifacts and
JSON results are written under --out-dir (default target/fidelity).
"""
import argparse
import hashlib
import json
import os
import re
import selectors
import shutil
import struct
import subprocess
import sys
import tempfile
import threading
import time
import zipfile
import xml.etree.ElementTree as ET
from pathlib import Path

DEADLINE_SECONDS = 30.0
ALLOWED_FORMATS = {"docx", "odt", "rtf", "txt"}
FIXTURE_ID_RE = re.compile(r"^[a-z0-9][a-z0-9-]{1,40}$")
SHA256_RE = re.compile(r"^[0-9a-f]{64}$")
EDIT_MARKER = "PHOEDIT"
ALLOWED_PARTS = {
    "docx": {"document", "styles", "numbering"},
    "odt": {"document", "styles"},
    "rtf": {"file"},
    "txt": {"file"},
}
HARD_FAILURES = {
    "source_unchanged",
    "reopen_document_opened",
    "reopen_has_marker",
    "reopen_text_markers",
    "edited_marker_present",
    "undo_marker_removed",
}

def require_pillow():
    try:
        import PIL  # noqa: F401
        from PIL import Image, ImageChops, ImageStat  # noqa: F401
    except Exception as error:
        raise RuntimeError(f"Pillow is required for the golden pixel gate: {error}") from error

def classify_status(expected, failures):
    """Classify fixture status from expected manifest metadata and failed check names.

    - Hard integrity failures always corrupt, even if a manifest tries to list them as known loss.
    - Unexpected failures always fail; known-loss only covers explicitly listed check names.
    - unsupported is skipped before running (non-blocking, not claimed).
    """
    status = expected.get("status", "pass")
    if status == "unsupported":
        return "unsupported"
    if any(failure in HARD_FAILURES for failure in failures):
        return "corrupt"
    allowed = set(expected.get("known_loss", [])) if status == "known-loss" else set()
    unexpected = [failure for failure in failures if failure not in allowed]
    if unexpected:
        return "fail"
    if failures:
        return "known-loss"
    return "pass" if status == "pass" else ("corrupt" if status == "corrupt" else "pass")

def read_exact(fd, count, deadline):
    data = b""
    with selectors.DefaultSelector() as selector:
        selector.register(fd, selectors.EVENT_READ)
        while len(data) < count:
            remaining = deadline - time.monotonic()
            if remaining <= 0:
                raise TimeoutError("bridge reply timed out")
            if not selector.select(remaining):
                raise TimeoutError("bridge reply timed out")
            chunk = os.read(fd, count - len(data))
            if not chunk:
                raise RuntimeError("bridge closed before reply")
            data += chunk
    return data

class Bridge:
    def __init__(self, bridge, lo_program, session, profile):
        self.last_ordered_stamp = -1
        prefix = lo_program.parent
        env = {
            "PATH": os.environ.get("PATH", ""),
            "HOME": str(session),
            "TMPDIR": str(session),
            "SAL_NON_APPLICATION_FONT_USE": "1",
            "FONTCONFIG_FILE": str(prefix / "share/fonts/pho-fonts.conf"),
            "ASAN_OPTIONS": "detect_leaks=0",
        }
        if sys.platform.startswith("linux"):
            env["PHO_DOCS_SANDBOX"] = "required"
            env["PHO_DOCS_MAX_FILE_BYTES"] = str(1024 * 1024 * 1024)
        profile.mkdir(parents=True, exist_ok=True)
        self.proc = subprocess.Popen(
            [str(bridge), "--lo-program", str(lo_program), "--session-dir", str(session), f"-env:UserInstallation={profile.resolve().as_uri()}"],
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE, env=env,
        )
        self.stderr_buf = []
        threading.Thread(target=lambda: self.stderr_buf.append(self.proc.stderr.read()), daemon=True).start()

    def send(self, message):
        payload = json.dumps(message, separators=(",", ":")).encode("utf-8")
        self.proc.stdin.write(struct.pack(">I", len(payload) + 1) + b"\x01" + payload)
        self.proc.stdin.flush()

    def read_frame(self):
        deadline = time.monotonic() + DEADLINE_SECONDS
        header = read_exact(self.proc.stdout.fileno(), 4, deadline)
        length = struct.unpack(">I", header)[0]
        if length == 0 or length > 16 * 1024 * 1024:
            raise RuntimeError(f"invalid frame length {length}")
        body = read_exact(self.proc.stdout.fileno(), length, deadline)
        return body[0], body[1:]

    def request(self, message):
        self.send(message)
        events = []
        while True:
            try:
                kind, body = self.read_frame()
            except Exception as error:
                tail = b"".join(self.stderr_buf).decode(errors="replace")[-800:]
                raise RuntimeError(f"{error} during {message}; rc={self.proc.poll()} stderr={tail!r}") from error
            if kind == 2:
                events.append(json.loads(body))
                continue
            if kind != 1:
                raise RuntimeError(f"unexpected frame kind {kind}")
            reply = json.loads(body)
            if reply.get("type") == "tile":
                kind, pixels = self.read_frame()
                if kind != 3:
                    raise RuntimeError("tile bytes frame missing")
                return reply, events, pixels
            return reply, events, None

    def command(self, command, args=None):
        request = {"type": "command", "command": command}
        if args is not None:
            request["args"] = args
        reply, events, _ = self.request(request)
        if reply.get("type") != "accepted":
            raise RuntimeError(f"command {command} failed: {reply}")
        if command in {".uno:ExecuteSearch", ".uno:SelectAll", ".uno:Undo", ".uno:Redo"}:
            matching = [json.loads(event["payload"]) for event in events if event.get("kind") == "LOK_CALLBACK_UNO_COMMAND_RESULT"]
            matching = [receipt for receipt in matching if receipt.get("commandName") == command]
            if len(matching) != 1:
                raise RuntimeError(f"{command} accepted before its unique receipt: {matching}")
            stamp = matching[0].get("startUnixTimeMics")
            if type(stamp) is not int or stamp <= self.last_ordered_stamp:
                raise RuntimeError(f"{command} completion receipt was not unique and increasing")
            self.last_ordered_stamp = stamp
        return events

    def key(self, code, modifiers=0):
        events = []
        for event in ("key_input", "key_up"):
            reply, callbacks, _ = self.request({"type": "key", "event": event, "char_code": 0, "key_code": code, "modifiers": modifiers})
            if reply.get("type") != "accepted":
                raise RuntimeError(f"key {code}/{modifiers} failed: {reply}")
            events.extend(callbacks)
        return events

    def save(self, name, fmt):
        reply, _, _ = self.request({"type": "save", "name": name, "format": fmt})
        if reply.get("type") != "saved" or reply.get("bytes", 0) <= 0:
            raise RuntimeError(f"save {name} failed: {reply}")
        return reply

    def shutdown(self):
        try:
            self.send({"type": "shutdown"})
            deadline = time.monotonic() + 60.0
            while True:
                kind, body = self.read_frame() if time.monotonic() < deadline else (None, None)
                if kind == 2:
                    continue
                if kind != 1:
                    raise RuntimeError("shutdown reply missing")
                reply = json.loads(body)
                if reply.get("type") != "bye":
                    raise RuntimeError(f"unexpected shutdown reply: {reply}")
                break
            self.proc.stdin.close()
            rc = self.proc.wait(timeout=60.0)
            if rc != 0:
                raise RuntimeError(f"bridge exited {rc}: {b''.join(self.stderr_buf).decode(errors='replace')[:600]}")
        except Exception:
            self.close()
            raise

    def close(self):
        try:
            if self.proc.poll() is None:
                self.proc.kill()
            self.proc.wait(timeout=5)
        except Exception:
            pass

def sha256_file(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()

def validate_entry(entry, root, seen):
    if not isinstance(entry, dict):
        return "fixture entry must be an object"
    for key in ("fixture_id", "format", "path", "constructs", "license", "sha256", "expected"):
        if key not in entry:
            return f"missing manifest key {key}"
    fid, fmt, path_name, sha = entry["fixture_id"], entry["format"], entry["path"], entry["sha256"]
    if not isinstance(fid, str) or not FIXTURE_ID_RE.fullmatch(fid):
        return f"invalid fixture_id {fid!r}"
    if fmt not in ALLOWED_FORMATS:
        return f"unsupported format {fmt!r}"
    if path_name != f"{fid}.{fmt}":
        return f"fixture path must equal <fixture_id>.<format>: {path_name!r}"
    if not isinstance(sha, str) or not SHA256_RE.fullmatch(sha):
        return f"invalid sha256 for {fid}.{fmt}"
    if not isinstance(entry["constructs"], list) or not all(isinstance(c, str) for c in entry["constructs"]):
        return f"invalid constructs for {fid}.{fmt}"
    expected = entry["expected"]
    if not isinstance(expected, dict) or expected.get("status") not in ("pass", "known-loss", "unsupported", "corrupt"):
        return f"invalid expected.status for {fid}.{fmt}"
    if not isinstance(expected.get("text_markers"), list) or not all(isinstance(m, str) for m in expected["text_markers"]):
        return f"invalid expected.text_markers for {fid}.{fmt}"
    structure = expected.get("structure_tokens")
    if not isinstance(structure, dict):
        return f"expected.structure_tokens must be a part-scoped mapping for {fid}.{fmt}"
    for part, tokens in structure.items():
        if part not in ALLOWED_PARTS[fmt]:
            return f"unknown structure part {part!r} for {fid}.{fmt}"
        if not isinstance(tokens, list) or not all(isinstance(t, str) for t in tokens):
            return f"invalid structure tokens for {fid}.{fmt} part {part}"
    if not isinstance(expected.get("known_loss", []), list) or not all(isinstance(x, str) for x in expected.get("known_loss", [])):
        return f"invalid expected.known_loss for {fid}.{fmt}"
    golden = expected.get("golden", {})
    if not isinstance(golden, dict) or not isinstance(golden.get("files", {}), dict):
        return f"invalid expected.golden for {fid}.{fmt}"
    if not all(isinstance(k, str) and isinstance(v, str) and SHA256_RE.fullmatch(v) for k, v in golden.get("files", {}).items()):
        return f"invalid golden file hashes for {fid}.{fmt}"
    key = (fid, fmt)
    if key in seen:
        return f"duplicate fixture {fid}.{fmt}"
    seen.add(key)
    path = root / path_name
    try:
        st = path.lstat()
    except OSError as error:
        return f"missing fixture {path_name}: {error}"
    if os.path.islink(path) or not os.path.isfile(path):
        return f"fixture is a symlink or not a regular file: {path_name}"
    if st.st_size > 16 * 1024 * 1024 or st.st_size == 0:
        return f"fixture size out of bounds: {path_name} ({st.st_size})"
    if sha256_file(path) != sha:
        return f"sha256 mismatch for {path_name}"
    return None

def load_manifest(fixtures_dir, update_golden=False):
    manifest_path = fixtures_dir / "manifest.json"
    data = json.loads(manifest_path.read_text(encoding="utf-8"))
    if data.get("schema") != "pho-docs-doc-fidelity/1":
        raise ValueError("unsupported manifest schema")
    fixtures = data.get("fixtures")
    if not isinstance(fixtures, list) or not fixtures:
        raise ValueError("manifest fixtures must be a non-empty list")
    entries = []
    seen = set()
    for entry in fixtures:
        error = validate_entry(entry, fixtures_dir, seen)
        if error:
            raise ValueError(error)
        expected = entry["expected"]
        if expected["status"] == "unsupported" and update_golden:
            raise ValueError("cannot generate golden for unsupported fixture")
        entries.append(entry)
    return data, entries

def extract_text(path, fmt):
    try:
        if fmt in ("docx", "odt"):
            with zipfile.ZipFile(path) as z:
                name = "word/document.xml" if fmt == "docx" else "content.xml"
                xml = z.read(name).decode("utf-8", errors="replace")
            if fmt == "docx":
                xml = re.sub(r"<w:tab\s*/>", "\t", xml)
                xml = re.sub(r"<w:br\s*/>", "\n", xml)
                xml = re.sub(r"</w:p>", "\n", xml)
            else:
                xml = xml.replace("<text:tab/>", "\t").replace("<text:line-break/>", "\n").replace("</text:p>", "\n")
            text = re.sub(r"<[^>]+>", "", xml)
            text = text.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", '"').replace("&apos;", "'").replace("&amp;", "&")
            return text
        if fmt == "txt":
            return path.read_text(encoding="utf-8")
        return rtf_text(path.read_bytes().decode("latin1", errors="replace"))
    except Exception as error:
        raise RuntimeError(f"cannot extract {fmt} text from {path.name}: {error}") from error

def rtf_text(raw):
    # Decode RTF escapes emitted by LibreOffice: \'hh hex bytes, \uN unicode with fallback,
    # paragraph/tab controls; strip remaining controls/groups to approximate visible text.
    text = re.sub(r"\\u(-?\d+)(?:\\'[0-9a-fA-F]{2}|[ ?])?", lambda m: chr(int(m.group(1)) % 65536), raw)
    text = re.sub(r"\\'([0-9a-fA-F]{2})", lambda m: chr(int(m.group(1), 16)), text)
    text = re.sub(r"\\par[d]?\b", "\n", text)
    text = re.sub(r"\\tab\b", "\t", text)
    text = re.sub(r"\\[a-zA-Z]+-?\d* ?", "", text)
    return text.replace("{", "").replace("}", "")

def structure_parts(path, fmt):
    if fmt == "docx":
        names = {"document": "word/document.xml", "styles": "word/styles.xml", "numbering": "word/numbering.xml"}
        with zipfile.ZipFile(path) as z:
            available = set(z.namelist())
            parts = {part: z.read(name).decode("utf-8", errors="replace") for part, name in names.items() if name in available}
        if "document" not in parts:
            raise RuntimeError("docx output lacks word/document.xml")
        return parts
    if fmt == "odt":
        names = {"document": "content.xml", "styles": "styles.xml"}
        with zipfile.ZipFile(path) as z:
            available = set(z.namelist())
            parts = {part: z.read(name).decode("utf-8", errors="replace") for part, name in names.items() if name in available}
        if "document" not in parts:
            raise RuntimeError("odt output lacks content.xml")
        return parts
    return {"file": path.read_bytes().decode("latin1" if fmt == "rtf" else "utf-8", errors="replace")}

def missing_structure_tokens(parts, mapping):
    missing = []
    for part, tokens in mapping.items():
        blob = parts.get(part)
        if blob is None:
            missing.append(f"{part}:(missing_part)")
            continue
        for token in tokens:
            if token not in blob:
                missing.append(f"{part}:{token}")
    return missing

def normalize(text):
    return " ".join(text.split()).casefold()

def png_size(path):
    data = path.read_bytes()
    if len(data) < 24 or data[:8] != b"\x89PNG\r\n\x1a\n":
        raise RuntimeError(f"not a PNG: {path.name}")
    return struct.unpack(">II", data[16:24])

def pdf_render(pdf_path, out_prefix, out_dir):
    """Render PDF pages to PNG at 72 dpi; returns list of page PNG paths."""
    if shutil.which("pdftoppm") is None:
        return None
    cmd = ["pdftoppm", "-r", "72", "-png", str(pdf_path), str(out_dir / out_prefix)]
    completed = subprocess.run(cmd, stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=60)
    if completed.returncode != 0:
        raise RuntimeError(f"pdftoppm failed: {completed.stderr.decode(errors='replace')[-300:]}")
    pages = sorted(out_dir.glob(out_prefix + "-*.png"), key=lambda p: int(re.search(r"-(\d+)\.png$", p.name).group(1)))
    if not pages:
        raise RuntimeError("pdftoppm produced no pages")
    return pages

def pdf_info(pdf_path):
    info = {"header": pdf_path.read_bytes()[:5] == b"%PDF-"}
    if shutil.which("pdfinfo"):
        out = subprocess.run(["pdfinfo", str(pdf_path)], stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, timeout=30)
        if out.returncode == 0:
            m = re.search(r"^Pages:\s+(\d+)", out.stdout, re.M)
            if m:
                info["pages"] = int(m.group(1))
            m = re.search(r"^Page size:\s+([0-9.]+)\s+x\s+([0-9.]+)", out.stdout, re.M)
            if m:
                info["first_page_pt"] = [float(m.group(1)), float(m.group(2))]
    return info

def image_diff(path_a, path_b):
    try:
        from PIL import Image, ImageChops, ImageStat
    except Exception as error:
        return {"status": "pillow_missing", "error": str(error)}
    a = Image.open(path_a).convert("RGB")
    b = Image.open(path_b).convert("RGB")
    if a.size != b.size:
        return {"status": "size_mismatch", "a_size": list(a.size), "b_size": list(b.size)}
    diff = ImageChops.difference(a, b)
    stat = ImageStat.Stat(diff)
    mean_abs = sum(stat.mean) / 3.0
    r, g, b = diff.split()
    hist = ImageChops.lighter(ImageChops.lighter(r, g), b).histogram()
    total = a.size[0] * a.size[1]
    differing = sum(hist[1:])
    return {"status": "compared", "mean_abs_diff_0_255": round(mean_abs, 3), "differing_pixel_percent": round(100.0 * differing / total, 4)}

def run_negative_tests(bridge_bin, lo_program, fixtures_dir, tmp):
    # Manifest path/symlink/hash/duplicate/part-scope validation must fail closed.
    base = {
        "fixture_id": "safe", "format": "txt", "path": "safe.txt", "constructs": ["plain-text"],
        "license": "MIT", "sha256": "0" * 64,
        "expected": {"status": "pass", "text_markers": ["safe"], "structure_tokens": {}, "known_loss": [], "golden": {"pages": 0, "files": {}}},
    }
    neg_dir = tmp / "negative-fixtures"
    neg_dir.mkdir()
    (neg_dir / "safe.txt").write_text("safe\n", encoding="utf-8")
    good = dict(base, sha256=sha256_file(neg_dir / "safe.txt"))
    cases = [
        ("path traversal", dict(good, path="../safe.txt", fixture_id="safe", format="txt")),
        ("invalid id", dict(good, fixture_id="../safe")),
        ("wrong extension", dict(good, format="docx")),
        ("bad format", dict(good, format="zip")),
        ("sha mismatch", dict(good, sha256="0" * 64)),
        ("bad expected status", dict(good, expected=dict(good["expected"], status="maybe"))),
        ("unscoped tokens", dict(good, expected=dict(good["expected"], structure_tokens=["w:tab"]))),
        ("unknown part", dict(good, expected=dict(good["expected"], structure_tokens={"styles": ["w:tab"]}))),
    ]
    for name, entry in cases:
        err = validate_entry(entry, neg_dir, set())
        if not err:
            raise RuntimeError(f"negative manifest case accepted: {name}")
    if validate_entry(good, neg_dir, set()) is not None:
        raise RuntimeError("negative baseline manifest entry rejected unexpectedly")
    if validate_entry(good, neg_dir, {("safe", "txt")}) is None:
        raise RuntimeError("duplicate fixture accepted")
    link = neg_dir / "linked.txt"
    try:
        link.symlink_to(neg_dir / "safe.txt")
    except OSError as error:
        raise RuntimeError(f"symlink negative test could not be created (explicit failure): {error}") from error
    linked = dict(good, fixture_id="linked", path="linked.txt", sha256=good["sha256"])
    if validate_entry(linked, neg_dir, set()) is None:
        raise RuntimeError("symlink fixture accepted")
    # Pure helper self-tests (part scope, status classifier, RTF decode, all-pixel diff).
    missing = missing_structure_tokens({"document": "<w:document/>", "styles": "w:tab"}, {"document": ["w:tab"]})
    if missing != ["document:w:tab"]:
        raise RuntimeError(f"structure token scope test failed: {missing}")
    if missing_structure_tokens({"document": ""}, {"styles": ["w:tab"]}) != ["styles:(missing_part)"]:
        raise RuntimeError("missing structure part was not reported")
    status_cases = [
        ({"status": "pass", "known_loss": []}, [], "pass"),
        ({"status": "pass", "known_loss": []}, ["golden_pixel_p1"], "fail"),
        ({"status": "known-loss", "known_loss": ["baseline_text_markers"]}, ["baseline_text_markers"], "known-loss"),
        ({"status": "known-loss", "known_loss": ["baseline_text_markers"]}, ["golden_pixel_p1"], "fail"),
        ({"status": "known-loss", "known_loss": ["source_unchanged"]}, ["source_unchanged"], "corrupt"),
        ({"status": "unsupported", "known_loss": []}, [], "unsupported"),
    ]
    for expected, failures, want in status_cases:
        got = classify_status(expected, failures)
        if got != want:
            raise RuntimeError(f"status classifier test failed: expected={expected} failures={failures} got={got} want={want}")
    decoded = normalize(rtf_text(r"Xin ch\u224\'e0o"))
    if "Xin chào" not in decoded and "xin chào" not in decoded:
        raise RuntimeError(f"RTF decode test failed: {decoded!r}")
    try:
        from PIL import Image
    except Exception as error:
        raise RuntimeError(f"Pillow missing in negative/self-test (golden gate must not pass): {error}") from error
    low_a = tmp / "low-a.png"
    low_b = tmp / "low-b.png"
    Image.new("RGB", (4, 4), (255, 255, 255)).save(low_a)
    Image.new("RGB", (4, 4), (243, 243, 243)).save(low_b)
    low_diff = image_diff(low_a, low_b)
    if low_diff.get("status") != "compared" or low_diff.get("differing_pixel_percent", 0.0) <= 0.0:
        raise RuntimeError(f"low-level pixel diff test failed: {low_diff}")
    low_c = tmp / "low-c.png"
    Image.new("RGB", (4, 4), (254, 255, 255)).save(low_c)
    colored_diff = image_diff(low_a, low_c)
    if colored_diff.get("status") != "compared" or colored_diff.get("differing_pixel_percent", 0.0) <= 0.0:
        raise RuntimeError(f"1/255 channel diff test failed: {colored_diff}")
    # Malformed documents must be rejected by the bridge (no crash/acceptance).
    bad_session = tmp / "negative-bridge-session"
    bad_session.mkdir(mode=0o700)
    (bad_session / "bad.docx").write_bytes(b"not a zip document")
    (bad_session / "bad.odt").write_bytes(b"PK\x03\x04truncated-zip")
    bridge = Bridge(bridge_bin, lo_program, bad_session, tmp / "negative-profile")
    try:
        reply, _, _ = bridge.request({"type": "hello", "protocol": 1, "client": "pho-docs-fidelity/0.1.0"})
        if reply.get("type") != "hello":
            raise RuntimeError(f"negative hello failed: {reply}")
        for name in ("bad.docx", "bad.odt"):
            reply, _, _ = bridge.request({"type": "open", "name": name})
            if reply.get("type") != "error" or reply.get("code") not in ("malformed_document", "load_failed"):
                raise RuntimeError(f"malformed {name} was not rejected: {reply}")
        bridge.shutdown()
    finally:
        bridge.close()
    return "NEGATIVE PASS: traversal/symlink/hash/duplicate/malformed fixtures rejected; helper self-tests PASS"

def full_xml_document(path, fmt):
    """Decode actual ordered paragraphs and core structure from fixed XML fixtures."""
    with zipfile.ZipFile(path) as archive:
        root = ET.fromstring(archive.read("word/document.xml" if fmt == "docx" else "content.xml"))
    if fmt == "docx":
        ns = "{http://schemas.openxmlformats.org/wordprocessingml/2006/main}"
        body = root.find(ns + "body")
        paragraphs = [("p", "".join(node.text or "" for node in p.iter(ns + "t"))) for p in body.iter(ns + "p")]
        tags = [ns + name for name in ("p", "tbl", "sectPr", "tab", "br")]
    elif fmt == "odt":
        ns = "{urn:oasis:names:tc:opendocument:xmlns:text:1.0}"
        office = "{urn:oasis:names:tc:opendocument:xmlns:office:1.0}"
        body = root.find(office + "body/" + office + "text")
        paragraphs = [(p.tag, "".join(p.itertext())) for p in body.iter() if p.tag in (ns + "h", ns + "p")]
        tags = [ns + name for name in ("p", "h", "list", "list-item")] + ["{urn:oasis:names:tc:opendocument:xmlns:table:1.0}table"]
    else:
        raise ValueError("full XML document check is defined only for DOCX/ODT")
    return paragraphs, {tag: sum(node.tag == tag for node in body.iter()) for tag in tags}


def has_empty_selection_callback(events):
    return any(e.get("kind") == "LOK_CALLBACK_TEXT_SELECTION" and e.get("payload") == "" for e in events)


def observe_right_collapse(bridge, right_callbacks):
    # Strict fidelity measures a deliberate append at the end, not whether
    # a physical Right followed by immediate typing beats an asynchronous
    # native callback. The raw key pair is already posted exactly once.
    # No sleeps or input replay: at most three ordinary read-only phases.
    # Empty state text is corroboration, never authoritative NONE; the
    # bridge selection-collapse guard still has the final authority.
    callbacks = list(right_callbacks)
    observations = []
    for phase in range(3):
        paint_events = []
        if phase or not has_empty_selection_callback(callbacks):
            tile, paint_events, pixels = bridge.request({"type": "paint_tile", "width": 64, "height": 64, "x_twips": 0, "y_twips": 0})
            if tile.get("type") != "tile" or not pixels or len(pixels) != tile.get("byte_len"):
                raise RuntimeError(f"Right collapse precondition paint failed: {tile}")
            callbacks.extend(paint_events)
        state, state_events, _ = bridge.request({"type": "state"})
        callbacks.extend(state_events)
        if state.get("type") != "state":
            raise RuntimeError(f"Right collapse precondition state failed: {state.get('type')}")
        empty_text = state.get("selection") == "" and state.get("truncated") is False
        observed_empty = has_empty_selection_callback(callbacks)
        observations.append({
            "paint_callback_kinds": [e.get("kind") for e in paint_events],
            "state_callback_kinds": [e.get("kind") for e in state_events],
            "observed_empty_callback": observed_empty,
            "nontruncated_empty_text": empty_text,
        })
        if observed_empty and empty_text:
            return callbacks, observations
    raise RuntimeError(f"Right collapse precondition unconfirmed; no Input or End sent: {observations}")


def run_fixture(entry, data, fixtures_dir, bridge_bin, lo_program, out_dir, tmp, update_golden):
    fid, fmt, expected = entry["fixture_id"], entry["format"], entry["expected"]
    artifacts = out_dir / f"{fid}-{fmt}"
    if artifacts.exists():
        shutil.rmtree(artifacts)
    artifacts.mkdir(parents=True)
    session = tmp / f"{fid}-{fmt}-session"
    session.mkdir(mode=0o700)
    source_name = f"source.{fmt}"
    shutil.copyfile(fixtures_dir / entry["path"], session / source_name)
    source_hash = sha256_file(session / source_name)
    result = {"fixture_id": fid, "format": fmt, "constructs": entry["constructs"], "checks": {}, "status": "pass", "artifact_dir": str(artifacts)}
    failures = []
    known_loss = set(expected.get("known_loss", []))
    def check(name, ok, detail):
        result["checks"][name] = {"ok": bool(ok), "detail": detail}
        if not ok:
            failures.append(name)
    bridge = Bridge(bridge_bin, lo_program, session, tmp / f"profile-{fid}-{fmt}")
    try:
        reply, _, _ = bridge.request({"type": "hello", "protocol": 1, "client": "pho-docs-fidelity/0.1.0"})
        if reply.get("type") != "hello" or reply.get("lok_ready") is not True:
            raise RuntimeError(f"hello failed: {reply}")
        reply, _, _ = bridge.request({"type": "open", "name": source_name})
        if reply.get("type") != "document_opened" or reply.get("width_twips", 0) <= 0 or reply.get("height_twips", 0) <= 0:
            raise RuntimeError(f"open failed: {reply}")
        result["document_size_twips"] = [reply["width_twips"], reply["height_twips"]]
        tile, _, pixels = bridge.request({"type": "paint_tile", "width": 128, "height": 128, "x_twips": 0, "y_twips": 0})
        check("baseline_tile_nonempty", tile.get("type") == "tile" and pixels is not None and any(pixels) and len(pixels) == tile.get("byte_len", -1), {"byte_len": len(pixels or b"")})
        # Baseline text markers from bridge selection.
        bridge.command(".uno:SelectAll")
        state, _, _ = bridge.request({"type": "state"})
        baseline_text = state.get("selection", "") if state.get("type") == "state" else ""
        norm_base = normalize(baseline_text)
        missing_base = [m for m in expected.get("text_markers", []) if normalize(m) not in norm_base]
        check("baseline_text_markers", not missing_base, {"missing": missing_base})
        # Baseline PDF + page images + golden comparison.
        bridge.save("base.pdf", "pdf")
        base_pdf = session / "base.pdf"
        base_info = pdf_info(base_pdf)
        check("baseline_pdf_header", base_info["header"], base_info)
        base_pages = pdf_render(base_pdf, "base", artifacts)
        if base_pages is None:
            check("pdf_page_render", False, "pdftoppm unavailable")
        else:
            result["baseline_page_pngs"] = [p.name for p in base_pages]
            golden_dir = fixtures_dir / "golden"
            golden_dir.mkdir(exist_ok=True)
            golden_files = expected.get("golden", {}).get("files", {})
            if update_golden:
                for stale in golden_dir.glob(f"{fid}-{fmt}-p*.png"):
                    stale.unlink()
                updated_files = {}
                for index, page in enumerate(base_pages, 1):
                    target = golden_dir / f"{fid}-{fmt}-p{index}.png"
                    shutil.copyfile(page, target)
                    updated_files[target.name] = sha256_file(target)
                    check(f"golden_written_p{index}", True, target.name)
                expected["golden"] = {"pages": len(base_pages), "files": updated_files}
                check("golden_updated", True, {"pages": len(base_pages), "files": updated_files})
            else:
                missing = []
                page_diffs = []
                tol = data.get("image_diff_tolerance", {})
                for index, page in enumerate(base_pages, 1):
                    golden = golden_dir / f"{fid}-{fmt}-p{index}.png"
                    if not golden.is_file():
                        missing.append(golden.name)
                        continue
                    expected_sha = golden_files.get(golden.name)
                    if expected_sha and sha256_file(golden) != expected_sha:
                        check(f"golden_hash_p{index}", False, "golden sha256 mismatch")
                    diff = image_diff(page, golden)
                    page_diffs.append(diff)
                    if diff.get("status") == "compared":
                        ok = diff["mean_abs_diff_0_255"] <= tol.get("mean_abs_diff_0_255_max", 2.0) and diff["differing_pixel_percent"] <= tol.get("differing_pixel_percent_max", 2.0)
                        check(f"golden_pixel_p{index}", ok, diff)
                    else:
                        # Missing Pillow, size mismatch or any non-comparison must never pass the gate.
                        check(f"golden_pixel_p{index}", False, diff)
                check("golden_pages_present", not missing, {"missing": missing, "page_count": len(base_pages)})
                if golden_files:
                    expected_count = len(golden_files)
                    check("golden_page_count", len(base_pages) == expected_count, {"actual": len(base_pages), "expected": expected_count})
                result["baseline_pdf_info"] = base_info
        # Deterministic edit at end: SelectAll then Right collapses the selection at the document end
        # (same pattern as the bridge smoke page-break check), avoiding focus-dependent shortcuts.
        bridge.command(".uno:SelectAll")
        right_callbacks = bridge.key(0x0403, 0)  # Right collapses selection to end
        # Only the five previously verified native TEXT->NONE fixtures
        # require this receipt. Mixed/non-TEXT fixtures retain the original
        # raw path and the same strict persisted integrity checks.
        verify_collapse = fid == "basic-text" or (fid == "tables" and fmt == "odt")
        collapse_callbacks, collapse_observations = right_callbacks, []
        if verify_collapse:
            collapse_callbacks, collapse_observations = observe_right_collapse(bridge, right_callbacks)
        for kind, text in (("input", EDIT_MARKER), ("end", "")):
            reply, callbacks, _ = bridge.request({"type": "ext_text_input", "event": kind, "text": text})
            if reply.get("type") != "accepted":
                raise RuntimeError(f"edit failed: {reply}; phase={kind}, Right callback kinds={[e.get('kind') for e in right_callbacks]}, "
                                   f"collapse observations={collapse_observations}")
            if kind == "input" and verify_collapse:
                # Keep the original genuine callback witness; also report
                # the explicit precondition observations (never synthesized).
                observed_empty = has_empty_selection_callback(collapse_callbacks + callbacks)
                check("right_collapse_empty_callback", observed_empty, {
                    "observed_before_accepted_input": observed_empty,
                    "raw_right_callback_kinds": [e.get("kind") for e in right_callbacks],
                    "precondition_observations": collapse_observations,
                })
        bridge.command(".uno:SelectAll")
        state, _, _ = bridge.request({"type": "state"})
        edited_selection = state.get("selection", "") if state.get("type") == "state" else ""
        check("edited_selection_has_marker", EDIT_MARKER in edited_selection, {"has_marker": EDIT_MARKER in edited_selection})
        bridge.save(f"edited.{fmt}", fmt)
        bridge.command(".uno:Undo")
        bridge.save(f"undo.{fmt}", fmt)
        bridge.command(".uno:Redo")
        bridge.save(f"redo.{fmt}", fmt)
        bridge.shutdown()
    finally:
        bridge.close()
    # Part-scoped structural + decoded text checks on saved outputs.
    token_map = expected.get("structure_tokens", {})
    markers = expected.get("text_markers", [])
    original_text = extract_text(session / source_name, fmt)
    if EDIT_MARKER in original_text:
        raise RuntimeError("fidelity original already contains the unique edit marker")
    original_xml = full_xml_document(session / source_name, fmt) if fmt in ("docx", "odt") else None
    for stage in ("edited", "undo", "redo"):
        path = session / f"{stage}.{fmt}"
        parts = structure_parts(path, fmt)
        missing_tokens = missing_structure_tokens(parts, token_map)
        check(f"{stage}_structure_tokens", not missing_tokens, {"missing": missing_tokens})
        text = extract_text(path, fmt)
        norm = normalize(text)
        missing_markers = [m for m in markers if normalize(m) not in norm]
        has_marker = EDIT_MARKER in text
        if stage == "undo":
            check(f"{stage}_marker_removed", not has_marker, {"has_marker": has_marker})
        else:
            check(f"{stage}_marker_present", has_marker, {"has_marker": has_marker})
        check(f"{stage}_text_markers", not missing_markers, {"missing": missing_markers})
        if original_xml is not None:
            paragraphs, counts = full_xml_document(path, fmt)
            original_paragraphs, original_counts = original_xml
            expected_text = normalize(original_text) + (normalize(EDIT_MARKER) if stage != "undo" else "")
            same_paragraphs = [(tag, value.replace(EDIT_MARKER, "")) for tag, value in paragraphs] == original_paragraphs
            check(f"{stage}_full_text_and_structure", norm == expected_text and same_paragraphs and counts == original_counts,
                  {"full_text_equal": norm == expected_text, "paragraphs_equal": same_paragraphs,
                   "structure_counts": counts, "original_counts": original_counts})
        elif fmt == "txt":
            original = (session / source_name).read_text(encoding="utf-8-sig")
            expected_text = original if stage == "undo" else original.rstrip("\n") + EDIT_MARKER + "\n" * (len(original) - len(original.rstrip("\n")))
            actual = path.read_text(encoding="utf-8-sig")
            check(f"{stage}_full_text", actual == expected_text, {"exact_text_equal": actual == expected_text})
    check("source_unchanged", sha256_file(session / source_name) == source_hash, {"sha256": source_hash})
    # Reopen redo in a fresh bridge/process profile.
    verify = Bridge(bridge_bin, lo_program, session, tmp / f"profile-{fid}-{fmt}-verify")
    try:
        reply, _, _ = verify.request({"type": "hello", "protocol": 1, "client": "pho-docs-fidelity/0.1.0"})
        if reply.get("type") != "hello":
            raise RuntimeError(f"verify hello failed: {reply}")
        reply, _, _ = verify.request({"type": "open", "name": f"redo.{fmt}"})
        check("reopen_document_opened", reply.get("type") == "document_opened", reply)
        if reply.get("type") != "document_opened":
            raise RuntimeError(f"reopen failed: {reply}")
        verify.command(".uno:SelectAll")
        state, _, _ = verify.request({"type": "state"})
        reopen_text = state.get("selection", "") if state.get("type") == "state" else ""
        norm_reopen = normalize(reopen_text)
        missing_reopen = [m for m in markers if normalize(m) not in norm_reopen]
        check("reopen_text_markers", not missing_reopen, {"missing": missing_reopen})
        check("reopen_has_marker", EDIT_MARKER in reopen_text, {"has_marker": EDIT_MARKER in reopen_text})
        tile, _, pixels = verify.request({"type": "paint_tile", "width": 128, "height": 128, "x_twips": 0, "y_twips": 0})
        check("reopen_tile_nonempty", tile.get("type") == "tile" and pixels is not None and any(pixels), {"byte_len": len(pixels or b"")})
        verify.save("reopened.pdf", "pdf")
        reopen_info = pdf_info(session / "reopened.pdf")
        check("reopen_pdf_header", reopen_info["header"], reopen_info)
        if "baseline_pdf_info" in result and "pages" in reopen_info and "pages" in result["baseline_pdf_info"]:
            check("reopen_pdf_page_count", reopen_info["pages"] == result["baseline_pdf_info"]["pages"], {"baseline": result["baseline_pdf_info"]["pages"], "reopened": reopen_info["pages"]})
        reopen_pages = pdf_render(session / "reopened.pdf", "reopened", artifacts)
        if reopen_pages and result.get("baseline_page_pngs"):
            check("reopen_page_count", len(reopen_pages) == len(result["baseline_page_pngs"]), {"baseline": len(result["baseline_page_pngs"]), "reopened": len(reopen_pages)})
            for index, page in enumerate(reopen_pages, 1):
                golden = fixtures_dir / "golden" / f"{fid}-{fmt}-p{index}.png"
                if golden.is_file():
                    check(f"reopen_page_size_p{index}", png_size(page) == png_size(golden), {"reopened": list(png_size(page)), "golden": list(png_size(golden))})
        verify.shutdown()
    finally:
        verify.close()
    # Copy artifacts for local inspection.
    for name in sorted(session.glob("*")):
        if name.is_file() and not name.name.startswith("."):
            shutil.copyfile(name, artifacts / name.name)
    allowed_known = set(expected.get("known_loss", [])) if expected.get("status") == "known-loss" else set()
    result["status"] = classify_status(expected, failures)
    result["failures"] = failures
    result["unexpected_failures"] = [f for f in failures if f not in allowed_known]
    return result

def write_manifest_atomic(path, data):
    tmp = path.with_name(path.name + ".tmp")
    tmp.write_text(json.dumps(data, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    os.replace(tmp, path)

def main():
    repo = Path(__file__).resolve().parent.parent
    ap = argparse.ArgumentParser()
    ap.add_argument("--fixtures", type=Path, default=repo / "fixtures" / "doc-fidelity")
    ap.add_argument("--bridge", type=Path, default=Path(os.environ.get("PHO_DOCS_CORE", repo / "target" / "pho-docs-cpp" / "pho-docs-core")))
    ap.add_argument("--lo-program", type=Path, default=Path(os.environ.get("PHO_DOCS_LO_PROGRAM", repo.parent / ".cache" / "pho-docs" / "libreoffice-26.8.3" / "minimal-root-curated" / "opt" / "libreoffice26.8" / "program")))
    ap.add_argument("--out-dir", type=Path, default=repo / "target" / "fidelity")
    ap.add_argument("--update-golden", action="store_true")
    args = ap.parse_args()
    if not args.bridge.is_file() or not os.access(args.bridge, os.X_OK):
        sys.stderr.write(f"bridge binary missing/not executable: {args.bridge}\n")
        return 2
    if not (args.lo_program.is_dir() and (args.lo_program.parent / "share" / "fonts" / "pho-fonts.conf").is_file()):
        sys.stderr.write(f"cached LO program/font config missing: {args.lo_program}\n")
        return 2
    try:
        require_pillow()
    except RuntimeError as error:
        sys.stderr.write(f"FIDELITY PREFLIGHT ERROR: {error}\n")
        return 2
    args.out_dir.mkdir(parents=True, exist_ok=True)
    try:
        data, entries = load_manifest(args.fixtures, args.update_golden)
    except Exception as error:
        sys.stderr.write(f"FIDELITY MANIFEST ERROR: {error}\n")
        return 2
    results = []
    with tempfile.TemporaryDirectory(prefix="pho-docs-fidelity-") as tmp_name:
        tmp = Path(tmp_name)
        try:
            negative = run_negative_tests(args.bridge, args.lo_program, args.fixtures, tmp)
        except Exception as error:
            sys.stderr.write(f"FIDELITY NEGATIVE FAIL: {error}\n")
            return 1
        print(negative)
        if data.get("unsupported_constructs"):
            print("FIDELITY UNSUPPORTED CONSTRUCTS (not tested/claimed): " + ", ".join(data["unsupported_constructs"]))
        for entry in entries:
            if entry["expected"]["status"] == "unsupported":
                result = {
                    "fixture_id": entry["fixture_id"], "format": entry["format"],
                    "constructs": entry["constructs"], "status": "unsupported", "skipped": True,
                    "checks": {}, "failures": [], "unexpected_failures": [],
                }
            else:
                try:
                    result = run_fixture(entry, data, args.fixtures, args.bridge, args.lo_program, args.out_dir, tmp, args.update_golden)
                except Exception as error:
                    result = {"fixture_id": entry["fixture_id"], "format": entry["format"], "status": "corrupt", "error": str(error), "failures": ["exception"], "unexpected_failures": ["exception"]}
            results.append(result)
            print(json.dumps(result, ensure_ascii=False))
        if args.update_golden:
            write_manifest_atomic(args.fixtures / "manifest.json", data)
    summary = {"schema": "pho-docs-fidelity-report/1", "updated": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()), "results": results}
    (args.out_dir / "report.json").write_text(json.dumps(summary, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    counts = {}
    for r in results:
        counts[r["status"]] = counts.get(r["status"], 0) + 1
    print("FIDELITY SUMMARY", counts)
    return 0 if all(r["status"] in ("pass", "known-loss", "unsupported") for r in results) else 1

if __name__ == "__main__":
    sys.exit(main())
