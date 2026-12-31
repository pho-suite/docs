# Word-reference Quick Access Toolbar menu

Base #117 `40c683a5bf91b03e4dcc867bb84e6c2736120d0d`.
The existing toolbar and Options QAT editor are real; the quick membership
menu was missing. Private Word reference 184756 is kept local and is not
committed. Native comparison below contains only disposable PHO pixels.

## Actual comparison at 96 DPI

- Word trigger approximately 28px wide; the new actual PHO activation role
  is 28×30 logical points. No additional titlebar button at constrained widths
  where it would crowd the existing title/status/Search; File > Options remains.
- Word menu outer width approximately 206px, 28px row pitch. PHO White EN
  measured 217px wide, 199px tall; Black VI 209px wide, 199px tall. Exact 28px
  rows, inset check position, simple 1px border and divider, 3px corner,
  Fluent chevron/check, genuine selected/focus/pressed/disabled roles.
  The Noto Sans heading uses a different font metric than Word; width adapts
  to fit it rather than clipping. Word-only unsupported membership commands
  are omitted rather than pretending available. Existing PHO foreground
  fences visually quiet the underlying ribbon while the menu owns input.
- Five supported commands only: Blank document, Save, Print preview, Undo,
  Redo. Print preview is not live printing or Quick Print. AutoSave remains
  the existing fixed pill, not a new editable QAT item. More Commands opens
  the real staged QAT Options editor. Membership changes existing private
  preferences immediately, only if persistence succeeds; no command executes.

## Actual verification

Native isolated White EN 1920: open popup, pointer add Print preview,
verify actual persisted preference list includes `qat=PrintPreview`, reopen
with checked row, three Down keys then Space remove, verify restored
Save/Undo/Redo list. The synthetic document source bytes stayed identical.
Native Black VI 1100: open popup, More Commands opens existing staged
two-list QAT Options editor, Escape cancels. Resize 640 shows existing title,
compact Search and File route intact; no squeezed/overlapping QAT menu.
Source bytes unchanged.

Two additional actual UI tests cover pointer/keyboard/AT membership, actual
row roles/geometry and checked state, private preference persistence, max
12 command capacity with disabled unchecked rows, old popup generation
rejection, click-away, Escape preserving underlying Find, and no raw editor
events. Existing focus and titlebar regression tests remain unchanged. No
core, dependency, external media, user document or unsupported feature
changes.

![Synthetic native before/after](images/visual-polish/live/live-word-polish-qat-quick-menu-comparison.png)
