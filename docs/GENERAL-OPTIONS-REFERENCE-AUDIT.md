# Options General — actual aligned and compact input roles

Base #119 `9d806b6d07581004cf375236e5d069edc2ed2044`.
Compare the supplied private Word 365 Options General White/Black reference
(1920×1032, 96 DPI). Only native disposable PHO screenshots are included;
Word reference screenshots and any account/user metadata stay local.

## Native measured delta

| Role | Supplied Word approximate | PHO #119 | Candidate |
|---|---:|---:|---:|
| Theme field | y663–683, ~124×21 | y763–790, ~170×28 | y642–663, 126×22 |
| User name / initials / Background / Theme column | common x839 | x825 / 825 / 843 / 835 | common x850 |
| Name / initials widths | 224 / 70 | 170 / 70 | 224 / 70 |
| General disabled check row pitch | ~22 | ~28 | ~24, true small Craft checkbox |
| Multiple display fixed choice role | two radio options under User Interface | separate heading, two disabled checkboxes | existing mutually exclusive *disabled* radio choices first |
| Theme dropdown | narrow rectangular arrow | generic rounded triangle | existing actual egui ComboBox, 1px edge, Fluent ChevronDown |
| Compact long ScreenTip | reference desktop only | looser generic field | localized disabled selected text wraps inside real bounded lane; full footer visible |

The native candidate residual font/spacing differs from Word (Theme top
21 px above and field column 11 px right vs Word). No exact parity claim.
The initial candidate exposed actual Black VI640 localized ScreenTip overflow
and partially clipped Cancel; corrected production child width because
egui ComboBox width is a minimum, not maximum. Actual final native 640 at
96 DPI and 800×600 physical at 120 DPI shows readable two-line disabled
ScreenTip and full OK/Cancel; actual theme and checkbox reachable by
normal body wheel. No truncation or fake UI.

## Real state and ownership

Only General body changes. Existing fixed metadata values (PHO Docs / PD)
remain disabled, never read or expose owner identity. All existing
unsupported controls stay disabled with their same explanatory reasons;
radio optimization is not implemented/configurable. Actual theme and
Never change the document page color retain the existing staged preference
flow and current values, no new cloud/account/backend, no engine/core or
dependency changes. Shared local Option notes remain; narrow local form
style is restored after rendering.

Native actual desktop White1920 chose Black and unchecked paper preference;
staged UI stayed White and preference file retained exact original bytes
before OK; actual OK persisted `theme=black` and
`never_change_page_color=0`, document source bytes unchanged. Native actual
compact Black VI640 chose White and unchecked; source and exact preference
bytes stayed unchanged before and after actual Cancel, chrome stayed Black
while staged. Actual popup opens and renders supported choices; no private
input paths in screenshots.

Actual native keyboard focus is also verified: Tab traversal reaches
the true Theme ComboBox at stop 9, Enter opens it, four Down presses and
Enter stage Black. The separate portable headless Craft modal fixture
exposes actual AT focus and Click support, but synthetic nested popup
open/settle does not reproduce the external window popup lifetime (both
raw focused Enter and pointer press/release). No production keyboard
workaround or fake popup state was added. The separate reproducible
`scripts/native-general-options-check.py` is the actual native Theme
pointer/keyboard/staging regression, with fresh private Xvfb displays and
synthetic document/state only. It verifies actual pixels, 96 and 120 DPI
compact footer, actual Cancel/OK and exact source/preference bytes.
Run with the built app, pinned bridge and LibreOffice runtime:
```
python3 -I scripts/native-general-options-check.py --app /path/to/pho-docs \
  --bridge /path/to/pho-docs-core --lo-program /path/to/program \
  --evidence /path/to/new-synthetic-evidence-directory
```
The existing portable security gate is unchanged.

Headless tests retain actual accessible field roles/labels, aligned bounds
and disabled states, real focus and supported Click capability, disabled AT
attempt leaves draft untouched, compact body wheel/footer, real checkbox
pointer and keyboard staged Cancel/OK, no raw editor event. Existing Options
behavior/feature tests retained.

![Synthetic native before and after](images/visual-polish/live/live-word-polish-general-options-comparison.png)

Exact local unchanged security gate: PASS, 332 Rust tests including 287 UI;
C++ lint/sandbox/smoke, dependency advisories/bans/licenses/sources PASS;
fidelity corpus 12/12. Separate native script PASS at 96/120 DPI.
