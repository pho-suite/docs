# Paper workspace polish

Reference: local Word editor screenshots provided in the PHO suite review pack. No proprietary Word screenshots or assets are added to this repository.

- Reference light editor: ribbon bottom y=177, paper border y=195 (#C6C6C6), paper fill starts at y=196; vertical scrollbar 9 px + 4 px gutters.
- New paper workspace: square 1-point border outside the painted document; 19-point vertical gap, fixed vertical scrollbar gutter (9 + 4 + 4), no floating shadow. Horizontal scrollbar appears only for horizontal overflow. Ruler clips/aligned to actual page viewport.
- Canvas-origin interactions preserve release handling, while scrollbar-origin interactions do not emit document presses/releases.
- Implementation commit: c6aa3ac3e0c8a4b80d612b927268c4b0033f8583.
- Verification: `./scripts/ui-check.sh` passed 231 tests, including zoom and actual painted page geometry, scroll behavior and scrollbar gesture isolation.
- Native screenshots captured with Pop!_OS/X11 and the real LibreOfficeKit bridge, using the sample hello.docx, 100% zoom, UI scale 100%. White and Black at 1920 × 1032; compact at 1100 × 800.

| White | Black | Compact |
| --- | --- | --- |
| ![White](images/visual-polish/live/live-word-polish-paper-white.png) | ![Black](images/visual-polish/live/live-word-polish-paper-black.png) | ![Compact](images/visual-polish/live/live-word-polish-paper-compact.png) |

This is a focused workspace pass, not a claim that the entire application matches Word pixel for pixel.
