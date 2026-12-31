# Fixed-height input vertical alignment

Base: #116, `5a0e8d871c0880b273c8dfbf496d8cfc621794de`.

Same actual 96-DPI PHO native captures with synthetic documents, not reconstructed
Word controls. Review of private local Word screenshots is kept local: the
before/after figure contains only native PHO pixels.

## Observed delta

The pinned egui single-line TextEdit defaults to LEFT_TOP. In these
fixed-height Office slots, the actual glyph and caret were too high even
though the surrounding frame and adjacent icon were already centered.

| Actual control | Observed ink y before → candidate | Frame unchanged |
|---|---:|---:|
| Title command search, Bold | 14–22 → 20–28 | 8–39 |
| Navigation, Hello, Black VI | 230–238 → 233–241 | 226–248 |
| Replace, HELLO | 502–510 → 504–512 | 496–519 |
| File recent search placeholder | 296–304 → 302–310 | yes |
| Zoom, 100 | 554–562 → 558–566 | yes |
| Insert Table columns, 3 | approximately +2 px | 467–490 |

The private same-DPI Word command-search reference has the same y8–39 frame
and Bold ink y19–27; residual one physical pixel differs after centering.
Other font glyphs and fallback fonts can have small optical differences.
The Home ribbon font-family label is already visually balanced and is a
combo label, not a TextEdit; it is not changed.

## Scope and preserved behavior

Use the pinned TextEdit `align(Align2::LEFT_CENTER)` API in the shared
Docs Office fixed-height constructor. This aligns actual galley, placeholder
and caret together; no custom text painting, global theme change, UI
framework fork or core changes. The seven opted-in input sites are command
query, Navigation query, Start/File recent query, Save/Export destination,
Replace fields, Insert Table dimensions and Zoom percent. Existing
TextEdit IDs, margins, frames, width and height, focus, selection and
dispatch ownership are unchanged. Natural-height Insert Picture path and
read-only General placeholders remain unchanged. A separate actual Picture
path native capture measured frame y497–524 and placeholder ink y507–515
(9/8 interior gaps), already balanced; the disposable source retained its
exact bytes after cancellation.

Native verification covered White EN at 1920 and Black VI Navigation at
1920/1100/640 plus compact Replace. Independent disposable native sessions
preserved source bytes exactly; direct destination preview was not submitted.
An exploratory sequence accidentally saved a disposable document and changed
its ZIP bytes; all three original text paragraphs were still exact. The
separate isolated sequence repeated the dialogs without submitting and
confirmed byte-for-byte source retention.

Existing actual UI tests retain focus, accessibility bounds, action/keyboard
and no-raw-input checks. New assertions inspect the actual painted galley
against each corresponding accessible TextInput geometry, across existing
width, theme, language and scale matrices where applicable.

![Synthetic native before and after](images/visual-polish/live/live-word-polish-input-vertical-alignment-comparison.png)
