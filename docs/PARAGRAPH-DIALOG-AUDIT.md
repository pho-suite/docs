# A1 — Paragraph compact dialog and common button roles

Baseline PR #70 `4984caf`. Native 640×480 and 1100×800 before images are the unchanged Paragraph surface from #69. Word reference pack's `dialog-font-paragraph` is actually **Font**, not Paragraph; no dedicated Paragraph screenshot exists. Therefore the comparison uses the supplied Word legacy Font and light Find/Replace screenshots only for shared modal/tab/outlined-button roles (roughly 74×24 footer action, neutral rectangular surface, light legacy dialog) and the actual PHO before/after for Paragraph. No invented exact Paragraph pixel target or unavailable field.

| Role | PHO before | PHO after / shared Word role |
|---|---|---|
| Compact modal | 560-point requested body but capped outer box; text clipped horizontally, Close and preview entirely below viewport | bounded 488-point body, outer ~500 points, separate scroll and pinned footer; localized explanatory fields wrap |
| Tabs | ribbon-like underline, disabled page-break flags | 24-point rectangular legacy tab role; disabled reason preserved |
| Alignment | rounded outlined pills, selected color | actual existing four local choices, 92×24 rect minimum, selected accent outline, separate hover/press/focus and actual accessibility selected state |
| Indent/spacing actions | ghost pills or icon-only appearance under hover | outlined 24-point buttons sized to full local label + existing audited Fluent icon, wrapping between rows |
| Line spacing | grey combo | local outlined 112-point combo, actual existing four options and current state |
| Preview | one truthful current spacing label | same truthful value, small bounded preview surface; not a fake rendered Word paragraph |
| Footer and theme | blue pill Close, always light/scrim | neutral outlined 74×24 Close, shared radius 3 / border 1 / focus 2; legacy light even in Black shell, no scrim but modal trap retained |

**Immediate application remains:** real alignment, indent, line spacing and paragraph spacing commands use the same existing backend. Close is not staged OK/Cancel; earlier formatting is never rolled back. If Close and formatting activation arrive in the same live pass, dismissal wins, matching Font's safer local behavior. Absolute left/right/first-line indent, exact before/after spacing, At least, line/page-break flags remain unavailable, with actual reasons. No backend changes.

## Verification

- 40 actual rendered cases: EN/VI × White/Black × 1×/1.25× × 640/900/1100/1366/1920. Actual selected alignment and disabled tab, nonoverlapping alignment/indent hits, footer hit height/width and full painted border in the modal clip (1-point raster rounding tolerance); actual preview value reachable via body scroll. A failed speculative full-width preview candidate was reverted because it caused footer paint clip; kept the proven bounded value label.
- Actual pointer chooses Center, AT Increase Indent, keyboard Space Hanging Indent, physical open line spacing then AT Double, AT Increase paragraph spacing; test trace proves exactly five corresponding commands, no raw event or duplicate, actual selected-state updates, and dirty document preserved across real Close. No-scrim clickaway neither formats nor dismisses. Actual same-pass Right and Close AT requests in both orders preserve earlier formatting and do not emit a new command. Source bytes untouched.
- Actual choice paint test checks normal, hover, pressed, selected, rectangular radius/border and distinct focus. The 12 existing wide Paragraph input ownership tests and existing Font safety contracts remain.
- Native before/after 640/1100 and final native 1920 White/Black, compact VI Black. Final compact screenshots verified after pointer motion; no duplicate widget-ID warnings. Actual native desktop window resizing on smaller Pop!_OS/X11 physical screen retains original movable modal anchor, so compare modal/control geometry, not screen-centre position.

Local gate `scripts/ui-check.sh` 260 tests (218 UI), format/lint/fonts/icons/i18n, native Rust build; MSRV and cargo deny offline. C++ security tools unavailable locally from #69 (no C++ changes), await remote CI. No Word screenshot or asset copied into repo.

Next A1: Find and Replace. Supplied Word light reference shows native Replace (~560×230); dark reference did not capture the dialog, so only light geometry and shared role may be compared. PHO before at 640 clipped Cancel text; preserve actual find/replace and cancel semantics.
