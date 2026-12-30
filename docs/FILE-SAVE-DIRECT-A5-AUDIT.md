# A5 — File Save is a command, not a second page

Reference: supplied Word Backstage Save state returns to the document. PHO #89 kept an unnecessary persistent Save page and asked for a second click (existing actual [1100 File montage](images/visual-polish/live/live-word-polish-a5-file1100.png)). The File rail labels, row geometry and Word-style button states remain unchanged.

* A named document invokes the existing real save on one File > Save activation; only successful save closes File and clears the action panel. Dirty state, local snapshot, original destination and core/session guards remain owned by the existing save implementation.
* Untitled documents open the existing Save As destination instead of writing the private seed. No new file picker/locations/cloud or fake action.
* Failed save keeps the originating File page and existing notice (including source-change recovery policy according to AutoSave); after dismissal Save As remains available. No external overwrite; no changes to engine, recovery, autosave or Save As overwrite guards.
* Pointer release and keyboard Space remain under Backstage ownership through the transition; the retired File rail AT click cannot accidentally save again. Ctrl+S/QAT keep their existing direct semantics.
* The old extra Save page rendering and just its two now-unused translations were removed. On Start with no open document the existing honest unsupported flow remains unchanged.

## Regression

Four actual-render profile fixtures (640 EN/White/keyboard, 1100 VI/Black/125% pointer, 1920 EN/White pointer and 1920 VI/Black/125% keyboard) verify one save receipt and snapshot; return only on success; no raw key/mouse/IME leakage; retired rail action cannot save twice. Real session-level external-change guard preserves external bytes and dirty state, modal blocks background Save As until dismissed, then existing proper path panel opens. Untitled emits zero save receipts and retains a destination suggestion distinct from the private seed. Existing Save As/overwrite/source change/recovery tests retained.

## Native evidence

Actual PHO native 1920×1032 White/EN isolated Xvfb + pinned LibreOfficeKit disposable DOCX:
- [Dirty editor](images/visual-polish/live/live-word-polish-a5-save-direct-dirty.png) and [File rail before activation](images/visual-polish/live/live-word-polish-a5-save-direct-file-before.png).
- [One File Save activation returns saved editor](images/visual-polish/live/live-word-polish-a5-save-direct-returned-editor.png). Directly parsed saved DOCX word/document.xml and asserted synthetic typed marker persisted; title lost dirty asterisk.
- [Actual external-write refusal](images/visual-polish/live/live-word-polish-a5-save-direct-refused.png) after subsequent genuine edit. Modal remains over original File Home; synthetic external file SHA unchanged after refusal.
- Actual no-argument Start > Blank at 640×480: [File before](images/visual-polish/live/live-word-polish-a5-save-untitled-file-before.png) -> one Save click -> [existing Save As](images/visual-polish/live/live-word-polish-a5-save-untitled-save-as-direct.png). Suggested path uses isolated synthetic HOME; no original document or personal home touched.

Exact local full security gate **293 Rust / 249 UI**, C++ lint/tidy and pinned sanitizer smoke, i18n/font/icon checks, MSRV/deny passed. Pinned fidelity corpus **12/12** and native build passed. No gate weakened.
