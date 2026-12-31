# Local Picture path modal: measured Office dialog role

Base #118 `c33257537ecd9da47479fc4375b79424f3eaed0c`.
The owner provided actual Word Insert Pictures menu screenshots; the native
Word file chooser is not the same as this local path form and is not
implemented or claimed here. The measured existing Word legacy dialog
pattern (light in Black chrome under the supplied Font/Paragraph/Zoom/Table
references, neutral paired 74×24 controls, no cover scrim) is the appropriate
shared role. Private Word images are not included.

## Native comparison and constraints

| Actual 96 DPI role | Baseline | Candidate |
|---|---|---|
| Black VI 640 dialog | 492×173, dark, heavy dim scrim | 492×167, light, no scrim |
| Path input | 480×28 natural, already balanced | same available width, explicit centered 26px shared path entry, real associated label |
| Insert/Cancel | small left blue pill + ghost | 74×24 right-aligned neutral rectangular paired actions, real default/focus state |
| Compact | actual 640/96 and 640 physical/120 DPI fields and buttons visible | actual 640/96 and 120 DPI controls remain readable/bounded; **no baseline clipping bug claimed** |
| Escape while focused | actual native #118 unfocused field but remained open | actual native dismisses the top Picture dialog, source unchanged |

Actual White EN 1920 and Black VI 1100/640, plus real Xvfb 120-DPI
640 physical. The latter is below 640 logical points; no broad titlebar
changes. No personal paths or typed filename are in delivered screenshots.

## Preserved behavior and exact evidence

Reused the real shared centered local path entry already used by Start and
Save/Export (renamed helper only). Native image picker, remote/cloud
images, format choices and any richer image backend remain out of scope.
Existing absolute path, regular local file, allowed extensions and 10 MiB
guard remain unchanged; existing error Notice preserves path for correction.
The actual top Picture Escape is now handled after the canvas is blocked;
the preexisting shared modal ownership retains matching key/button release.
A top Notice retains the underlying Picture; Picture over Find dismisses
only itself. Cancel wins competing Insert, same existing Table rule.
No core, engine or dependency edits.

Native real pointer Cancel and Escape preserve disposable original bytes.
The exact same generated 144×96 RGB PNG inserted in the native baseline and
candidate; actual saved DOCX in each contains exactly one drawing/one
embedded media whose decoded RGB pixels are identical to the generated
image, and all three original text paragraphs. Fresh native candidate
reopen shows the image and leaves its saved bytes unchanged.

New actual UI tests verify centered painted galley and associated TextInput
bounds, initial focus, real 74×24 footer ordering in 24 width/theme/language/
DPI combinations. Actual invalid extension causes Notice/no InsertGraphic;
Notice Escape retains form, both same-frame Cancel orders dispatch zero,
Picture Escape retains underlying Find, actual valid native-like pointer
activates exactly one InsertGraphic in synthetic bridge fixture and copied
private PNG bytes match; zero leaked raw input. Existing Insert ribbon and
core validation tests preserved.

![Synthetic native before and after](images/visual-polish/live/live-word-polish-picture-path-comparison.png)
