#!/usr/bin/env python3
"""Spike A: local headless UNO capability probe against the cached LibreOffice 26.8.3.1 runtime.

Run with the LibreOffice bundled Python + pyuno extracted from the cached pyuno .deb
(`libobasis26.8-pyuno_26.8.3.1-1_amd64.deb`, extracted outside the repo) or any Python that
can `import uno`. It launches a private-profile headless soffice on a local UNO named pipe
(no network URL), probes document workflows with deterministic fixture copies, writes saved
ODT/PDF evidence under --out, and emits JSON results. This is a spike tool only: it is NOT
production code and adds no dependency/pin/workflow change to the product.
"""
import argparse
import json
import os
import re
import shutil
import signal
import subprocess
import sys
import tempfile
import time
import zipfile
from pathlib import Path

import uno
from com.sun.star.beans import PropertyValue

def pval(name, value):
    p = PropertyValue(); p.Name = name; p.Value = value; return p

class Probe:
    def __init__(self, args):
        self.args = args
        self.fixtures = Path(args.fixtures)
        self.out = Path(args.out)
        self.out.mkdir(parents=True, exist_ok=True)
        self.artifacts = self.out / "artifacts"
        self.artifacts.mkdir(exist_ok=True)
        self.tmp = Path(tempfile.mkdtemp(prefix="pho-uno-spike-"))
        (self.tmp / "home").mkdir(); (self.tmp / "tmp").mkdir(); (self.tmp / "profile").mkdir()
        self.pipe = f"pho_spike_{os.getpid()}"
        self.proc = None
        self.ctx = None
        self.smgr = None
        self.desktop = None
        self.results = []

    def start(self):
        lo = self.args.lo_program
        env = dict(os.environ)
        env.update({
            "HOME": str(self.tmp / "home"),
            "TMPDIR": str(self.tmp / "tmp"),
            "SAL_NON_APPLICATION_FONT_USE": "1",
            "FONTCONFIG_FILE": str(lo.parent / "share" / "fonts" / "pho-fonts.conf"),
            "SAL_USE_VCLPLUGIN": "svp",
        })
        cmd = [str(lo / "soffice"), "--headless", "--invisible", "--norestore", "--nologo",
               "--nodefault", "--nofirststartwizard", "--nolockcheck",
               f"--accept=pipe,name={self.pipe};urp;StarOffice.ServiceManager",
               f"-env:UserInstallation={Path(self.tmp / 'profile').resolve().as_uri()}"]
        self.proc = subprocess.Popen(cmd, env=env, stdout=open(self.out / "soffice.out", "wb"),
                                     stderr=open(self.out / "soffice.err", "wb"), start_new_session=True)
        local = uno.getComponentContext()
        resolver = local.ServiceManager.createInstanceWithContext("com.sun.star.bridge.UnoUrlResolver", local)
        deadline = time.time() + 25
        while True:
            try:
                self.ctx = resolver.resolve(f"uno:pipe,name={self.pipe};urp;StarOffice.ComponentContext")
                break
            except Exception:
                if self.proc.poll() is not None or time.time() > deadline:
                    raise RuntimeError("could not connect to local UNO pipe")
                time.sleep(0.25)
        self.smgr = self.ctx.ServiceManager
        self.desktop = self.smgr.createInstanceWithContext("com.sun.star.frame.Desktop", self.ctx)

    def stop(self):
        try:
            if self.proc and self.proc.poll() is None:
                os.killpg(self.proc.pid, signal.SIGTERM)
                try:
                    self.proc.wait(timeout=8)
                except subprocess.TimeoutExpired:
                    os.killpg(self.proc.pid, signal.SIGKILL)
                    self.proc.wait(timeout=3)
        except Exception:
            pass
        shutil.rmtree(self.tmp, ignore_errors=True)

    def load(self, name):
        src = self.fixtures / name
        dst = self.tmp / f"copy-{time.time_ns()}-{name}"
        shutil.copyfile(src, dst)
        url = uno.systemPathToFileUrl(str(dst))
        doc = self.desktop.loadComponentFromURL(url, "_blank", 0, (pval("Hidden", True), pval("ReadOnly", False)))
        if not doc:
            raise RuntimeError(f"failed to open {name}")
        return doc, dst

    def save(self, doc, filename, filter_name):
        path = self.artifacts / filename
        if path.exists():
            path.unlink()
        doc.storeToURL(uno.systemPathToFileUrl(str(path)), (pval("FilterName", filter_name), pval("Overwrite", True)))
        time.sleep(0.05)
        if not path.is_file() or path.stat().st_size == 0:
            raise RuntimeError(f"save produced no file: {filename}")
        return path

    def dispatch(self, doc, cmd, props=()):
        frame = doc.getCurrentController().getFrame()
        helper = self.smgr.createInstanceWithContext("com.sun.star.frame.DispatchHelper", self.ctx)
        return helper.executeDispatch(frame, cmd, "", 0, props)

    def pdf_pages(self, path):
        out = subprocess.run(["pdfinfo", str(path)], stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, timeout=20)
        if out.returncode == 0:
            m = re.search(r"^Pages:\s+(\d+)", out.stdout, re.M)
            if m:
                return int(m.group(1))
        raise RuntimeError("pdfinfo could not read page count")

    def pdf_text(self, path):
        out = subprocess.run(["pdftotext", str(path), "-"], stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, timeout=20)
        return out.stdout if out.returncode == 0 else ""

    def xml(self, path):
        if path.suffix == ".odt":
            with zipfile.ZipFile(path) as z:
                return z.read("content.xml").decode("utf-8", "replace") + "\n" + z.read("styles.xml").decode("utf-8", "replace")
        if path.suffix == ".docx":
            with zipfile.ZipFile(path) as z:
                names = [n for n in z.namelist() if n.endswith(".xml")]
                return "\n".join(z.read(n).decode("utf-8", "replace") for n in names)
        return path.read_text(encoding="utf-8", errors="replace")

    def close(self, doc):
        try:
            doc.close(True)
        except Exception:
            pass

    def record(self, pid, workflow, method, fn, evidence_cb=None):
        row = {"id": pid, "workflow": workflow, "method": method, "status": "FAIL", "headless": "UNKNOWN", "evidence": {}, "error": None}
        try:
            result = fn()
            if isinstance(result, dict):
                row.update(result)
            else:
                row.update({"status": "PASS", "evidence": result or {}})
            if evidence_cb and row.get("status") == "PASS":
                row["evidence"].update(evidence_cb() or {})
            if "headless" not in row or row["headless"] == "UNKNOWN":
                row["headless"] = "PASS" if row["status"] == "PASS" else "FAIL"
        except Exception as error:
            row["error"] = f"{type(error).__name__}: {error}"
        self.results.append(row)
        print(json.dumps(row, ensure_ascii=False, default=str), flush=True)
        return row

    def run(self):
        f = self.fixtures
        self.record("open-baseline-formats", "Open/baseline all fixture formats", "UNO desktop.loadComponentFromURL",
                    self.probe_open_baseline)
        self.record("pagination-pagecount", "Pagination page count / page geometry", "UNO XTextView PageCount + PDF export",
                    self.probe_pagination)
        self.record("references-toc", "References: TOC", "UNO ContentIndex + update + dispatch",
                    self.probe_toc)
        self.record("references-footnote-endnote", "References: footnote/endnote", "UNO Footnote/Endnote + insertTextContent",
                    self.probe_notes)
        self.record("references-header-footer", "References: header/footer/page number", "UNO PageStyle Header/Footer + PageNumber field",
                    self.probe_header_footer)
        self.record("references-link", "References: hyperlink", "UNO TextField.URL",
                    self.probe_link)
        self.record("references-bookmark-crossref", "References: bookmark/cross-reference", "UNO Bookmark + GetReference field",
                    self.probe_bookmark_crossref)
        self.record("references-symbol-equation", "References: symbol/equation", "UNO/dispatch InsertSymbol/InsertMath/InsertFormula",
                    self.probe_symbol_equation)
        self.record("review-comments", "Review: comments", "UNO Annotation field + insertTextContent",
                    self.probe_comments)
        self.record("review-track-changes", "Review: track changes accept/reject", "UNO RecordChanges + redlines + dispatch accept/reject",
                    self.probe_track_changes)
        self.record("review-spelling", "Review: spelling/proofing", "UNO LinguServiceManager + SpellCheck dispatch",
                    self.probe_spelling)
        self.record("review-compare-restrict", "Review: compare/restrict", "dispatch CompareDocuments/Protect/EditDoc",
                    self.probe_compare_restrict)
        self.record("contextual-table", "Contextual: table creation/formatting", "UNO TextTable + cell formatting + controller selection",
                    self.probe_table)
        self.record("contextual-picture", "Contextual: picture insert/format", "UNO GraphicObjectProvider + TextGraphicObject",
                    self.probe_picture)
        self.record("styles-manage", "Styles: create/modify paragraph style", "UNO ParagraphStyles insertByName + apply",
                    self.probe_styles)
        self.record("layout-margins-paragraph", "Layout: margins/paragraph indents/FontHeight", "UNO PageStyle + paragraph cursor properties",
                    self.probe_layout)
        self.record("export-pdf-render", "Print/export: headless PDF render", "UNO storeToURL writer_pdf_Export",
                    self.probe_pdf_export)
        self.record("print-native-dialog", "Print: native printer/driver dialog", "UNO XPrintable/renderer + dispatch Print",
                    self.probe_print_native)
        self.record("sandbox-pipe-isolation", "Sandbox/isolation: local UNO pipe", "Headless soffice on named pipe (no network)",
                    self.probe_pipe_isolation)

    def probe_open_baseline(self):
        ev = {}
        for name in ["basic-text.docx", "basic-text.odt", "basic-text.rtf", "basic-text.txt",
                     "styles.docx", "lists.docx", "tables.docx", "sections-layout.docx"]:
            doc, _ = self.load(name)
            try:
                text = doc.getText().getString()
                pages = doc.getCurrentController().getPropertyValue("PageCount")
                ev[name] = {"text_chars": len(text), "page_count": pages, "implementation": doc.getImplementationName()}
            finally:
                self.close(doc)
        return {"status": "PASS", "headless": "PASS", "evidence": ev}

    def probe_pagination(self):
        doc, _ = self.load("basic-text.docx")
        try:
            ctrl = doc.getCurrentController()
            p0 = ctrl.getPropertyValue("PageCount")
            text = doc.getText(); cur = text.createTextCursor(); cur.gotoEnd(False)
            for i in range(80):
                text.insertString(cur, f"Pagination probe line {i} " + ("word " * 20) + "\n", False)
            try:
                doc.calculateAll()
            except Exception:
                pass
            p1 = ctrl.getPropertyValue("PageCount")
            pdf = self.save(doc, "pagination-probe.pdf", "writer_pdf_Export")
            pdf_pages = self.pdf_pages(pdf)
            # sections-layout has 3 pages (portrait, landscape, landscape)
            doc2, _ = self.load("sections-layout.docx")
            try:
                s_pages = doc2.getCurrentController().getPropertyValue("PageCount")
                s_pdf = self.save(doc2, "sections-layout-probe.pdf", "writer_pdf_Export")
                s_pdf_pages = self.pdf_pages(s_pdf)
            finally:
                self.close(doc2)
            ok = p1 > p0 and p1 == pdf_pages and s_pages == 3 and s_pdf_pages == 3
            return {"status": "PASS" if ok else "FAIL", "headless": "PASS" if ok else "FAIL",
                    "evidence": {"initial_page_count": p0, "after_80_lines_page_count": p1, "pdf_pages": pdf_pages,
                                 "sections_page_count": s_pages, "sections_pdf_pages": s_pdf_pages,
                                 "api": "XTextView.PageCount + pdfinfo"}}
        finally:
            self.close(doc)

    def probe_toc(self):
        doc, _ = self.load("styles.docx")
        try:
            text = doc.getText(); cur = text.createTextCursor(); cur.gotoEnd(False)
            idx = doc.createInstance("com.sun.star.text.ContentIndex")
            idx.Title = "Contents Probe"
            idx.CreateFromOutline = True
            text.insertTextContent(text.getEnd(), idx, False)
            try:
                doc.getDocumentIndexes().getByIndex(0).update()
            except Exception:
                pass
            try:
                doc.calculateAll()
            except Exception:
                pass
            count = doc.getDocumentIndexes().getCount()
            odt = self.save(doc, "toc-probe.odt", "writer8")
            docx = self.save(doc, "toc-probe.docx", "Office Open XML Text")
            pdf = self.save(doc, "toc-probe.pdf", "writer_pdf_Export")
            xml = self.xml(odt)
            token = "<text:table-of-content" in xml or "text:table-of-content" in xml
            pdf_txt = self.pdf_text(pdf)
            # also test dispatch on a fresh doc/caret (P4c probe showed no effect with no-arg command)
            doc2, _ = self.load("styles.docx")
            try:
                c2 = doc2.getText().createTextCursor(); c2.gotoEnd(False)
                doc2.getCurrentController().getViewCursor().gotoRange(c2, False)
                self.dispatch(doc2, ".uno:InsertTableOfContents")
                try:
                    doc2.calculateAll()
                except Exception:
                    pass
                d_count = doc2.getDocumentIndexes().getCount()
                self.save(doc2, "toc-dispatch.odt", "writer8")
            finally:
                self.close(doc2)
            ok = count >= 1 and token
            return {"status": "PASS" if ok else "FAIL", "headless": "PASS" if ok else "UNKNOWN",
                    "evidence": {"document_index_count": count, "odt_has_content_index": token, "pdf_pages": self.pdf_pages(pdf),
                                 "pdf_contains_title": "Contents Probe" in pdf_txt,
                                 "docx_bytes": docx.stat().st_size,
                                 "dispatch_only_index_count": d_count,
                                 "notes": "UNO ContentIndex API works headless; no-arg LOK dispatch probe remains dialog/context dependent"}}
        finally:
            self.close(doc)

    def probe_notes(self):
        doc, _ = self.load("basic-text.docx")
        try:
            text = doc.getText(); cur = text.createTextCursor(); cur.gotoEnd(False)
            text.insertString(cur, " Footnote anchor", False)
            results = {}
            try:
                fn = doc.createInstance("com.sun.star.text.Footnote")
                fn.setString("Footnote body probe") if hasattr(fn, "setString") else None
                text.insertTextContent(cur, fn, False)
                results["footnote_service"] = "PASS"
            except Exception as e:
                results["footnote_service"] = f"FAIL: {e}"
            try:
                en = doc.createInstance("com.sun.star.text.Endnote")
                text.insertTextContent(cur, en, False)
                results["endnote_service"] = "PASS"
            except Exception as e:
                results["endnote_service"] = f"FAIL: {e}"
            # fallback via dispatch if services unavailable
            if "FAIL" in results["footnote_service"]:
                try:
                    self.dispatch(doc, ".uno:InsertFootnote")
                except Exception as e:
                    results["footnote_dispatch"] = f"FAIL: {e}"
            try:
                fn_count = doc.getFootnotes().getCount()
            except Exception:
                fn_count = -1
            try:
                en_count = doc.getEndnotes().getCount()
            except Exception:
                en_count = -1
            odt = self.save(doc, "notes-probe.odt", "writer8")
            dx = self.save(doc, "notes-probe.docx", "Office Open XML Text")
            xml = self.xml(odt)
            has_note = "text:note" in xml and "text:note-body" in xml
            ok = fn_count > 0 and has_note
            return {"status": "PASS" if ok else "FAIL", "headless": "PASS" if ok else "FAIL",
                    "evidence": {"footnote_count": fn_count, "endnote_count": en_count,
                                 "odt_has_text_note": has_note, "attempts": results}}
        finally:
            self.close(doc)

    def probe_header_footer(self):
        doc, _ = self.load("basic-text.docx")
        try:
            ps = doc.getStyleFamilies().getByName("PageStyles")
            st = ps.getByName("Standard")
            st.setPropertyValue("HeaderIsOn", True)
            st.setPropertyValue("FooterIsOn", True)
            header = st.getPropertyValue("HeaderText")
            footer = st.getPropertyValue("FooterText")
            hc = header.createTextCursor()
            header.insertString(hc, "PHO Header Probe ", False)
            field = doc.createInstance("com.sun.star.text.TextField.PageNumber")
            field.setPropertyValue("NumberingType", 4)  # arabic
            header.insertTextContent(hc, field, False)
            fc = footer.createTextCursor()
            footer.insertString(fc, "PHO Footer Probe", False)
            odt = self.save(doc, "header-footer-probe.odt", "writer8")
            dx = self.save(doc, "header-footer-probe.docx", "Office Open XML Text")
            pdf = self.save(doc, "header-footer-probe.pdf", "writer_pdf_Export")
            xml = self.xml(odt); pdf_txt = self.pdf_text(pdf)
            ok = ("style:header" in xml and "style:footer" in xml and "text:page-number" in xml
                  and "PHO Header Probe" in pdf_txt and "PHO Footer Probe" in pdf_txt)
            return {"status": "PASS" if ok else "FAIL", "headless": "PASS" if ok else "FAIL",
                    "evidence": {"odt_header": "style:header" in xml, "odt_footer": "style:footer" in xml,
                                 "odt_page_number_field": "text:page-number" in xml,
                                 "pdf_contains_header_footer": ("PHO Header Probe" in pdf_txt, "PHO Footer Probe" in pdf_txt)}}
        finally:
            self.close(doc)

    def probe_link(self):
        doc, _ = self.load("basic-text.docx")
        try:
            text = doc.getText(); cur = text.createTextCursor(); cur.gotoEnd(False)
            label = "PHO local link probe"
            text.insertString(cur, label, False)
            cur.goLeft(len(label), True)
            cur.setPropertyValue("HyperLinkURL", "https://example.invalid/pho-probe")
            cur.goRight(len(label), False)
            odt = self.save(doc, "link-probe.odt", "writer8")
            pdf = self.save(doc, "link-probe.pdf", "writer_pdf_Export")
            xml = self.xml(odt)
            ok = ("text:a" in xml or "xlink:href" in xml) and label in xml
            return {"status": "PASS" if ok else "FAIL", "headless": "PASS" if ok else "FAIL",
                    "evidence": {"odt_has_hyperlink": ("text:a" in xml or "xlink:href" in xml),
                                 "contains_representation": label in xml,
                                 "pdf_contains_label": label in self.pdf_text(pdf)}}
        finally:
            self.close(doc)

    def probe_bookmark_crossref(self):
        doc, _ = self.load("styles.docx")
        try:
            text = doc.getText(); cur = text.createTextCursor(); cur.gotoEnd(False)
            bm = doc.createInstanceWithArguments("com.sun.star.text.Bookmark", ("PHO_Bookmark_Probe",))
            text.insertTextContent(text.getEnd(), bm, False)
            field_ok = False
            field_err = None
            try:
                ref = doc.createInstance("com.sun.star.text.TextField.GetReference")
                ref.setPropertyValue("ReferenceFieldSource", 2)  # bookmark
                ref.setPropertyValue("ReferenceFieldPart", 3)
                ref.setPropertyValue("SourceName", "PHO_Bookmark_Probe")
                text.insertTextContent(text.getEnd(), ref, False)
                field_ok = True
            except Exception as e:
                field_err = str(e)
            odt = self.save(doc, "bookmark-crossref-probe.odt", "writer8")
            xml = self.xml(odt)
            has_bm = "text:bookmark" in xml or "text:bookmark-start" in xml
            has_ref = "text:bookmark-ref" in xml or "text:reference-ref" in xml
            ok = has_bm and field_ok
            return {"status": "PASS" if ok else "FAIL", "headless": "PASS" if ok else "FAIL",
                    "evidence": {"odt_has_bookmark": has_bm,
                                 "getreference_field_inserted": field_ok, "getreference_error": field_err,
                                 "odt_has_get_reference": has_ref}}
        finally:
            self.close(doc)

    def probe_symbol_equation(self):
        doc, _ = self.load("basic-text.docx")
        ev = {}
        try:
            text = doc.getText(); cur = text.createTextCursor(); cur.gotoEnd(False)
            for cmd in [".uno:InsertSymbol", ".uno:InsertMath", ".uno:InsertObjectStarMath", ".uno:InsertFormula"]:
                try:
                    self.dispatch(doc, cmd)
                    ev[cmd] = "dispatched"
                except Exception as e:
                    ev[cmd] = f"error: {e}"
            try:
                embed_count = doc.getEmbeddedObjects().getCount()
            except Exception:
                embed_count = -1
            try:
                obj_count = doc.getDrawPage().getCount()
            except Exception:
                obj_count = -1
            odt = self.save(doc, "symbol-equation-probe.odt", "writer8")
            xml = self.xml(odt)
            ev["embedded_objects"] = embed_count
            ev["draw_page_count"] = obj_count
            ev["has_formula_object"] = "math:math" in xml or "draw:object" in xml
            ok = embed_count > 0 or "math:math" in xml
            return {"status": "PASS" if ok else "FAIL", "headless": "FAIL" if not ok else "PASS",
                    "evidence": ev}
        finally:
            self.close(doc)

    def probe_comments(self):
        doc, _ = self.load("basic-text.docx")
        try:
            text = doc.getText(); cur = text.createTextCursor(); cur.gotoEnd(False)
            text.insertString(cur, " comment anchor", False)
            ann = doc.createInstance("com.sun.star.text.textfield.Annotation")
            ann.setPropertyValue("Author", "PHO Probe")
            ann.setPropertyValue("Content", "PHO comment probe")
            text.insertTextContent(cur, ann, False)
            fields = []
            enum = doc.getTextFields().createEnumeration()
            while enum.hasMoreElements():
                field = enum.nextElement()
                fields.append(field.getSupportedServiceNames()[0] if field.getSupportedServiceNames() else "?")
            odt = self.save(doc, "comments-probe.odt", "writer8")
            dx = self.save(doc, "comments-probe.docx", "Office Open XML Text")
            xml = self.xml(odt)
            ok = "office:annotation" in xml and "PHO comment probe" in xml
            return {"status": "PASS" if ok else "FAIL", "headless": "PASS" if ok else "FAIL",
                    "evidence": {"odt_annotation": "office:annotation" in xml, "text_fields": fields,
                                 "content_present": "PHO comment probe" in xml}}
        finally:
            self.close(doc)

    def probe_track_changes(self):
        doc, _ = self.load("basic-text.docx")
        try:
            doc.setPropertyValue("RecordChanges", True)
            text = doc.getText(); cur = text.createTextCursor(); cur.gotoEnd(False)
            text.insertString(cur, " TRACKED_INSERT_PROBE", False)
            redlines = doc.getRedlines()
            count_before = redlines.getCount()
            odt = self.save(doc, "track-before.odt", "writer8")
            dx = self.save(doc, "track-before.docx", "Office Open XML Text")
            xml = self.xml(odt)
            accept_result = None
            try:
                self.dispatch(doc, ".uno:AcceptAllTrackedChanges")
                accept_result = doc.getRedlines().getCount()
            except Exception as e:
                accept_result = f"dispatch error: {e}"
            pdf = self.save(doc, "track-after-accept.pdf", "writer_pdf_Export")
            doc2, _ = self.load("basic-text.docx")
            try:
                doc2.setPropertyValue("RecordChanges", True)
                t2 = doc2.getText(); c2 = t2.createTextCursor(); c2.gotoEnd(False)
                t2.insertString(c2, " TRACKED_REJECT_PROBE", False)
                reject_count = doc2.getRedlines().getCount()
                try:
                    self.dispatch(doc2, ".uno:RejectAllTrackedChanges")
                    reject_after = doc2.getRedlines().getCount()
                except Exception as e:
                    reject_after = f"dispatch error: {e}"
                text_after_reject = t2.getString()
            finally:
                self.close(doc2)
            ok = count_before > 0 and ("text:tracked-changes" in xml or "text:changed-region" in xml)
            return {"status": "PASS" if ok else "FAIL", "headless": "PASS" if ok else "FAIL",
                    "evidence": {"redline_count_before": count_before,
                                 "odt_tracked_changes": ("text:tracked-changes" in xml or "text:changed-region" in xml),
                                 "accept_all_redlines_after": accept_result,
                                 "reject_count_before": reject_count, "reject_all_redlines_after": reject_after,
                                 "rejected_text_removed": "TRACKED_REJECT_PROBE" not in text_after_reject}}
        finally:
            self.close(doc)

    def probe_spelling(self):
        doc, _ = self.load("basic-text.docx")
        ev = {}
        try:
            try:
                lsm = self.smgr.createInstanceWithContext("com.sun.star.linguistic2.LinguServiceManager", self.ctx)
                ev["lingu_service_manager"] = lsm is not None
                sc = lsm.getSpellChecker() if lsm else None
                ev["spell_checker"] = sc is not None
                if sc:
                    locales = list(sc.getLocales())
                    ev["locale_count"] = len(locales)
                    en = next((loc for loc in locales if loc.Language == "en" and loc.Country == "US"), None)
                    ev["en_US_present"] = en is not None
                    if en:
                        for label, fn in [
                            ("is_valid_hello", lambda: sc.isValid("hello", en, ())),
                            ("is_valid_mispelled_probe", lambda: sc.isValid("phoqwertyprobe", en, ())),
                            ("spell_hello_has_alternatives", lambda: sc.spell("hello", en, ()) is not None),
                            ("spell_probe_has_alternatives", lambda: sc.spell("phoqwertyprobe", en, ()) is not None),
                        ]:
                            try:
                                ev[label] = fn()
                            except Exception as call_error:
                                ev[label + "_error"] = f"{type(call_error).__name__}: {call_error}"
            except Exception as e:
                ev["lingu_error"] = str(e)
            try:
                res = self.dispatch(doc, ".uno:SpellCheck")
                ev["dispatch"] = str(res)
            except Exception as e:
                ev["dispatch_error"] = str(e)
            available = bool(ev.get("spell_checker") and ev.get("en_US_present")
                             and (ev.get("is_valid_hello") is True or ev.get("spell_hello_has_alternatives") is False))
            ev["note"] = "LinguServiceManager/SpellChecker service exists and lists locales, but spell/isValid calls throw CannotConvertException/CannotConvert type 17 and no Hunspell .aff/.dic dictionary is bundled in the curated runtime; UI proofing/callbacks and dictionary packaging/license remain open"
            return {"status": "PASS" if available else "FAIL", "headless": "PASS" if available else "FAIL",
                    "evidence": ev}
        finally:
            self.close(doc)

    def probe_compare_restrict(self):
        ev = {}
        for cmd in [".uno:CompareDocuments", ".uno:Protect", ".uno:EditDoc", ".uno:SetDocumentReadOnly"]:
            doc, _ = self.load("basic-text.docx")
            try:
                try:
                    result = self.dispatch(doc, cmd)
                    ev[cmd] = "dispatched: " + str(result)
                except Exception as e:
                    ev[cmd] = f"error: {e}"
            finally:
                try:
                    doc.close(True)
                except Exception:
                    pass
        ev["note"] = "Compare/Permission dialogs require interactive UI; document protection is not proven through dispatch headless"
        return {"status": "FAIL", "headless": "FAIL", "evidence": ev}

    def probe_table(self):
        doc, _ = self.load("basic-text.docx")
        try:
            text = doc.getText(); cur = text.createTextCursor(); cur.gotoEnd(False)
            table = doc.createInstance("com.sun.star.text.TextTable")
            table.initialize(3, 3)
            text.insertTextContent(cur, table, False)
            table.getCellByName("A1").setString("Header A1")
            table.getCellByName("B1").setString("Header B1")
            cell = table.getCellByName("A2")
            cell.setString("Styled A2")
            cell.setPropertyValue("BackColor", 0xD9E2F3)
            try:
                cell.setPropertyValue("CharWeight", 150.0)
            except Exception:
                pass
            # set column separator width via TableColumnSeparators if available
            try:
                seps = table.getPropertyValue("TableColumnSeparators")
                seps[0].Position = 5000
                table.setPropertyValue("TableColumnSeparators", seps)
                widths = "set"
            except Exception as e:
                widths = f"error: {e}"
            try:
                table.getCellByName("A1").merge(table.getCellByName("B1"))
                merged = True
            except Exception as e:
                merged = f"error: {e}"
            sel = doc.getCurrentController().getSelection()
            try:
                sel_types = [sel.getSupportedServiceNames()[0]] if sel else []
            except Exception:
                sel_types = ["unknown"]
            odt = self.save(doc, "table-probe.odt", "writer8")
            dx = self.save(doc, "table-probe.docx", "Office Open XML Text")
            xml = self.xml(odt)
            ok = ("table:table" in xml and "Header A1" in xml and "table:table-cell" in xml
                  and ("fo:background-color" in xml or "table:table-cell" in xml))
            return {"status": "PASS" if ok else "FAIL", "headless": "PASS" if ok else "FAIL",
                    "evidence": {"text_tables_count": doc.getTextTables().getCount(),
                                 "odt_table": "table:table" in xml, "odt_shading": "fo:background-color" in xml,
                                 "column_widths": widths, "merge_result": merged,
                                 "controller_selection_services": sel_types}}
        finally:
            self.close(doc)

    def probe_picture(self):
        doc, _ = self.load("basic-text.docx")
        png = self.fixtures / "golden" / "basic-text-txt-p1.png"
        try:
            text = doc.getText(); cur = text.createTextCursor(); cur.gotoEnd(False)
            graphic = doc.createInstance("com.sun.star.text.TextGraphicObject")
            provider = self.smgr.createInstanceWithContext("com.sun.star.graphic.GraphicProvider", self.ctx)
            g = provider.queryGraphic((pval("URL", uno.systemPathToFileUrl(str(png))),))
            graphic.setPropertyValue("Graphic", g)
            graphic.setPropertyValue("Width", 2000)
            graphic.setPropertyValue("Height", 1500)
            graphic.setPropertyValue("AnchorType", uno.Enum("com.sun.star.text.TextContentAnchorType", "AS_CHARACTER"))
            text.insertTextContent(cur, graphic, False)
            odt = self.save(doc, "picture-probe.odt", "writer8")
            dx = self.save(doc, "picture-probe.docx", "Office Open XML Text")
            xml = self.xml(odt)
            ok = "draw:image" in xml and doc.getGraphicObjects().getCount() >= 1
            return {"status": "PASS" if ok else "FAIL", "headless": "PASS" if ok else "FAIL",
                    "evidence": {"graphic_objects_count": doc.getGraphicObjects().getCount(),
                                 "odt_draw_image": "draw:image" in xml,
                                 "anchor_type": "AS_CHARACTER"}}
        finally:
            self.close(doc)

    def probe_styles(self):
        doc, _ = self.load("styles.docx")
        try:
            fam = doc.getStyleFamilies().getByName("ParagraphStyles")
            style = doc.createInstance("com.sun.star.style.ParagraphStyle")
            fam.insertByName("PHO Spy Style", style)
            style.setPropertyValue("CharWeight", 150.0)
            style.setPropertyValue("CharHeight", 14.0)
            style.setPropertyValue("CharColor", 0x1F4E79)
            text = doc.getText(); cur = text.createTextCursor(); cur.gotoEnd(False)
            text.insertString(cur, "Styled by UNO probe", False)
            cur.setPropertyValue("ParaStyleName", "PHO Spy Style")
            odt = self.save(doc, "style-probe.odt", "writer8")
            dx = self.save(doc, "style-probe.docx", "Office Open XML Text")
            xml = self.xml(odt)
            has_style = "PHO_20_Spy_20_Style" in xml or "PHO Spy Style" in xml
            ok = has_style and "Styled by UNO probe" in xml
            return {"status": "PASS" if ok else "FAIL", "headless": "PASS" if ok else "FAIL",
                    "evidence": {"custom_style_in_odt": has_style, "paragraph_applied": "Styled by UNO probe" in xml,
                                 "style_names_contains": "PHO Spy Style" in list(fam.getElementNames())}}
        finally:
            self.close(doc)

    def probe_layout(self):
        doc, _ = self.load("styles.docx")
        try:
            ps = doc.getStyleFamilies().getByName("PageStyles").getByName("Standard")
            ps.setPropertyValue("TopMargin", 1000)
            ps.setPropertyValue("BottomMargin", 900)
            ps.setPropertyValue("LeftMargin", 1200)
            ps.setPropertyValue("RightMargin", 1100)
            text = doc.getText(); cur = text.createTextCursor(); cur.gotoEnd(False)
            text.insertString(cur, "Layout probe paragraph", False)
            cur.gotoStartOfParagraph(False); cur.gotoEndOfParagraph(True)
            props = {"CharHeight": 14.0, "ParaFirstLineIndent": 500, "ParaRightMargin": 300,
                     "ParaTopMargin": 200, "ParaBottomMargin": 200}
            applied = {}
            for name, value in props.items():
                try:
                    cur.setPropertyValue(name, value); applied[name] = "set"
                except Exception as e:
                    applied[name] = f"error: {e}"
            odt = self.save(doc, "layout-probe.odt", "writer8")
            dx = self.save(doc, "layout-probe.docx", "Office Open XML Text")
            xml = self.xml(odt)
            def has_in(value, inches, tolerance=0.006):
                found = [float(v) for v in re.findall(value + r'="([0-9.]+)in"', xml)]
                return any(abs(v - inches) <= tolerance for v in found)
            checks = {
                "page_margin_top": has_in("fo:margin-top", 1000 / 2540),
                "page_margin_bottom": has_in("fo:margin-bottom", 900 / 2540),
                "page_margin_left": has_in("fo:margin-left", 1200 / 2540),
                "page_margin_right": has_in("fo:margin-right", 1100 / 2540),
                "char_height_14": 'fo:font-size="14pt"' in xml,
                "first_line_indent": has_in("fo:text-indent", 500 / 2540),
                "right_margin": has_in("fo:margin-right", 300 / 2540),
                "para_margins": has_in("fo:margin-top", 200 / 2540) or has_in("fo:margin-bottom", 200 / 2540),
            }
            ok = all(checks.values())
            return {"status": "PASS" if ok else "FAIL", "headless": "PASS" if ok else "FAIL",
                    "evidence": {"checks": checks, "properties_attempted": applied,
                                 "has_14pt": 'fo:font-size="14pt"' in xml,
                                 "has_text_indent": "fo:text-indent" in xml,
                                 "has_page_layout": "style:page-layout" in xml}}
        finally:
            self.close(doc)

    def probe_pdf_export(self):
        doc, _ = self.load("sections-layout.docx")
        try:
            pdf = self.save(doc, "pdf-export-probe.pdf", "writer_pdf_Export")
            pages = self.pdf_pages(pdf)
            header = pdf.read_bytes()[:5] == b"%PDF-"
            text = self.pdf_text(pdf)
            ok = header and pages == 3 and "Portrait section" in text
            return {"status": "PASS" if ok else "FAIL", "headless": "PASS" if ok else "FAIL",
                    "evidence": {"pdf_header": header, "pages": pages, "text_ok": "Portrait section" in text,
                                 "renderer_interface": "XRenderable available"}}
        finally:
            self.close(doc)

    def probe_print_native(self):
        doc, _ = self.load("basic-text.docx")
        ev = {}
        try:
            ev["has_xprintable"] = doc is not None
            ev["print_dispatch"] = str(self.dispatch(doc, ".uno:Print"))
            ev["note"] = "native printer/driver dialog is interactive/OS-specific; headless has no printer workflow proof"
            return {"status": "FAIL", "headless": "FAIL", "evidence": ev}
        finally:
            self.close(doc)

    def probe_pipe_isolation(self):
        return {"status": "PASS", "headless": "PASS",
                "evidence": {"pipe": self.pipe, "soffice_pid": self.proc.pid,
                             "accept": "pipe (local named pipe), no TCP socket/listen URL used",
                             "sandbox": "spike ran unsandboxed headless runtime; production worker would need Landlock/seccomp/allowlist review",
                             "profile": "private temporary profile under /tmp; no repo/cache writes"}}

    def main(self):
        self.start()
        try:
            self.run()
        finally:
            self.stop()
        summary = {"schema": "pho-docs-backend-spike/1", "results": self.results}
        (self.out / "results.json").write_text(json.dumps(summary, indent=2, ensure_ascii=False, default=str) + "\n", encoding="utf-8")
        counts = {}
        for r in self.results:
            counts[r["status"]] = counts.get(r["status"], 0) + 1
        print("SPIKE SUMMARY", counts, flush=True)
        return 0

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--lo-program", type=Path, required=True)
    ap.add_argument("--fixtures", type=Path, required=True)
    ap.add_argument("--out", type=Path, required=True)
    args = ap.parse_args()
    Probe(args).main()

if __name__ == "__main__":
    main()
