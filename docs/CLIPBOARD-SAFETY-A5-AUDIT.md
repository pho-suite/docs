# A5 — Fail closed on unavailable plaintext Cut/Copy selection

## Reproduced data-loss defect

The existing host clipboard supports plaintext only. The old UI called the allowlisted UNO Copy/Cut after selected_text() returned None; its clipboard offer was conditional, the document mutation was not. A selected picture has no corresponding plaintext clipboard data.

On an isolated native #92 disposable ODT containing an original synthetic picture, actual picture click > Home Cut made the document dirty and removed the picture. Actual File Save persisted draw:image=0 and Pictures parts=0, vs initial 1/1. Repeated while a separate client owned an isolated X11 clipboard with a synthetic sentinel: the sentinel remained unchanged before/after Cut, but the file again lost the picture. This is actual loss, not a hypothetical capability gap. No user document touched.

## Scope

For authoritative selected_text() None, show localized actionable Notice (select text; pictures/non-text unsupported; this action did not change the document); do not call OS clipboard offer, UNO Copy/Cut or edit/dirty path. Only Some(valid text) enters the existing offer; require the documented actual Written::Written result, not Written::Fenced (measure/synthetic deliberately wrote nothing), and block both commands on offer Error. Same already-pinned craft-platform direct dependency only exposes that return type; Cargo.lock adds exactly one dependency edge, no source/version changes. Oversize/truncated and backend errors remain guarded. No changes to Paste, command allowlist, engine or graphics clipboard support. Ribbon visual selection enablement is assessed separately; this safety guard must hold even with stale UI selection state.

This protects empty/non-text-only selection. Rich/mixed selection preservation and graphic clipboard require an authoritative supported non-text payload/backend; the UI remains a plaintext-only clipboard, and no rich-format support is claimed.

## Native keyboard route

Initial actual native keyboard probe selected the synthetic first line but Ctrl+C/X did nothing (clipboard sentinel stayed, selection remained); Ctrl+V worked and replaced the selected disposable line with the sentinel. This exposed a preexisting native routing gap, not a successful guard test. The pinned egui-winit implementation explicitly translates native Ctrl+C/X into Event::Copy/Cut and consumes the Key before egui. The app previously only handled Key shortcuts and Event::Paste.

Route actual native Copy/Cut only when the real document canvas has focus, active viewport, and no modal, Find field, ribbon or popup owner. Extend existing ownership receipts to these native events; do not intercept text widgets' own clipboard events. Consume duplicate Copy/Cut events when a logical Key shortcut already dispatched and at most one native operation per pass, consistent with the existing shortcut route. Logical Copy/Cut fallback now requires that same focused canvas owner, preventing a mixed Key+native batch (native event can already have been consumed by another widget) from bypassing it. Other Key shortcuts and Paste ownership unchanged.

## Tests

Actual synthetic headless ribbon pointer, AT, Enter and Space for both Copy and Cut with authoritative empty selection even when the UI flag is stale; actual focused-canvas Ctrl+C/Ctrl+X too. No UNO command, clipboard output, raw editor event, dirty state or hidden mutation; actionable Notice. Existing positive fake selected text, platform-offer failure, genuine keyboard ownership and Paste tests remain intact. Actual native event shape, duplicate native events and Key+native deduplication (one offer/command), empty native selection and actual Find text field own Copy/Cut (no document command), ribbon/modal isolation all pass. Framework actual measuring run returns Written::Fenced, proving no offer/UNO/dirty/notice. All 15 targeted wide Clipboard tests pass.

## Exact actual native evidence

[Graphic comparison](images/visual-polish/live/live-word-polish-a5-clipboard-graphic-comparison.png). Actual baseline #92 [selected picture](images/visual-polish/live/live-word-polish-a5-clipboard-baseline-sentinel-selected.png) > [Cut removes picture](images/visual-polish/live/live-word-polish-a5-clipboard-baseline-sentinel-after-cut.png) > [Save persisted 0/0](images/visual-polish/live/live-word-polish-a5-clipboard-baseline-sentinel-after-save.png), while isolated X11 clipboard sentinel unchanged.

Exact final native 1920×1032 pinned core, separate disposable copies:
- Pointer Home Cut: [notice](images/visual-polish/live/live-word-polish-a5-clipboard-final-pointer-blocked.png), [saved picture 1/1](images/visual-polish/live/live-word-polish-a5-clipboard-final-pointer-after-save.png).
- Genuine Ctrl+X native event: [notice](images/visual-polish/live/live-word-polish-a5-clipboard-final-keyboard-blocked.png), [saved picture 1/1](images/visual-polish/live/live-word-polish-a5-clipboard-final-keyboard-after-save.png).
- Both titles remain clean before Save, isolated X11 clipboard exact sentinel before/after, actual saved ODT draw:image=1 and Pictures parts=1. Initial synthetic fixture created via real pinned InsertGraphic of original 240×120 picture, never edited directly.
- Genuine text [selected first line](images/visual-polish/live/live-word-polish-a5-clipboard-final-text-selected.png), [Ctrl+C](images/visual-polish/live/live-word-polish-a5-clipboard-final-text-copied.png), [Ctrl+X removes first line](images/visual-polish/live/live-word-polish-a5-clipboard-final-text-cut.png), [Ctrl+V restores it](images/visual-polish/live/live-word-polish-a5-clipboard-final-text-pasted.png), [actual Save](images/visual-polish/live/live-word-polish-a5-clipboard-final-text-after-save.png). Isolated OS clipboard asserted exact PHO Docs P0 sample after Copy and Cut; actual saved content.xml contains marker exactly once.
- Read-only actual core callback probe (correct primary protocol button): initial GraphicSelection EMPTY, selected synthetic image emits active isWriterGraphic payload while authoritative plaintext state has zero bytes; text drag emits GraphicSelection EMPTY and actual TEXT_SELECTION rectangle, 17 plaintext bytes. Future visual availability can use this observed state, but safety always uses authoritative query.

All 15 targeted Clipboard tests passed including pure and mixed non-canvas ownership; exact final native build passed. Full combined strengthened gate result on PR. Prior intermittent raw/core callback symptoms unchanged and not presented as resolved.
