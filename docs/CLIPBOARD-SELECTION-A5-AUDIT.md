# A5 — Clipboard visual selection availability

Word reference Home caret-only disables Cut/Copy; PHO #93 had the actual safety guard but these controls still appeared enabled. This scoped follow-up synchronizes actual Ribbon, QAT and context availability with the current observed document selection while retaining the authoritative #93 action guard.

* Valid observable TextSelection rectangles enable Cut/Copy; empty, malformed or absent callback does not create a text selection.
* Actual GraphicSelection nonempty object payload (including unknown object state) disables plaintext Cut/Copy, clears stale text/mini geometry; observed EMPTY clears the object flag. The actual pinned core transition graphic → text emits GraphicSelection EMPTY then TextSelection; a late text receipt while a graphic is active is ignored, so an EMPTY alone cannot revive stale text. No fictitious Picture Format/context tab or rich clipboard support.
* Authoritative empty selection query also clears stale text UI state. Session restart/restore resets both flags. Existing keyboard action still queries actual current plaintext and requires Written::Written even if visual receipt is stale/uncertain; no trust in enabled UI for safety.
* Existing common command availability supplies truthful localized tooltip: no text selected, or non-text unsupported. Paste unchanged. QAT preserves user's real stored commands but disables them where unavailable.

## Exact native actual evidence

[Before vs after caret-only](images/visual-polish/live/live-word-polish-a5-clipboard-selection-before-after.png), [all four states at 1920/1100/640](images/visual-polish/live/live-word-polish-a5-clipboard-selection-states-comparison.png). Same actual synthetic embedded picture fixture copied into isolated Xvfb each run; all source SHA checks unchanged. Actual click + keyboard Home/Shift+End selects text; click image changes to real graphic; click text caret clears selection. Real Cut/Copy Fluent icons and labels change disabled/normal state, including actual configured QAT Cut/Copy, without geometry reflow.

| Actual native profile | Caret/no selection | Text | Graphic | Graphic context | Caret return |
|---|---|---|---|---|---|
| 1920 White/EN | [home](images/visual-polish/live/live-word-polish-a5-clipboard-selection-1920-home.png) | [text](images/visual-polish/live/live-word-polish-a5-clipboard-selection-1920-text-selected.png) | [graphic](images/visual-polish/live/live-word-polish-a5-clipboard-selection-1920-graphic-selected.png) | [context](images/visual-polish/live/live-word-polish-a5-clipboard-selection-1920-graphic-context.png) | [caret](images/visual-polish/live/live-word-polish-a5-clipboard-selection-1920-caret-return.png) |
| 1100 Black/VI | [home](images/visual-polish/live/live-word-polish-a5-clipboard-selection-1100-home.png) | [text](images/visual-polish/live/live-word-polish-a5-clipboard-selection-1100-text-selected.png) | [graphic](images/visual-polish/live/live-word-polish-a5-clipboard-selection-1100-graphic-selected.png) | [context](images/visual-polish/live/live-word-polish-a5-clipboard-selection-1100-graphic-context.png) | [caret](images/visual-polish/live/live-word-polish-a5-clipboard-selection-1100-caret-return.png) |
| 640 White/EN | [home](images/visual-polish/live/live-word-polish-a5-clipboard-selection-640-home.png) | [text](images/visual-polish/live/live-word-polish-a5-clipboard-selection-640-text-selected.png) | [graphic](images/visual-polish/live/live-word-polish-a5-clipboard-selection-640-graphic-selected.png) | [context](images/visual-polish/live/live-word-polish-a5-clipboard-selection-640-graphic-context.png) | [caret](images/visual-polish/live/live-word-polish-a5-clipboard-selection-640-caret-return.png) |

Explicit real graphic Ctrl+X still queries and shows the #93 safety Notice: [1920 EN](images/visual-polish/live/live-word-polish-a5-clipboard-selection-1920-keyboard-notice.png), [1100 VI](images/visual-polish/live/live-word-polish-a5-clipboard-selection-1100-keyboard-notice.png), no changes. Original source untouched.

## Tests

Actual-render 6 profiles (640/1100/1920 × EN/White/100% and VI/Black/125%), real-shaped synthetic transport receipts for caret, text, graphic, stale text while active, graphic EMPTY only, text, malformed, caret. Ribbon/QAT/context selected availability, disabled AT cannot issue UNO, and authoritative keyboard Copy still works with actual selected text but no confirmed visual receipt. All 15 existing Clipboard ownership/safety tests and new matrix passed.

Initial full UI found two old fixture assumptions: root Paste competing Copy leaf needed a genuine positive selection receipt (now supplied by its fake bridge, not hardcoded UI enabled), and exact Paragraph Tab traversal has two fewer stops because caret-only Cut/Copy are correctly disabled. All original ownership assertions retained. Complete full UI rerun 256/256; exact final strengthened gate/corpus result on PR. No core or rich clipboard changes.
