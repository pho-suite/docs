# Responsive top ribbon tab strip

Reference: the supplied local Word 365 build 2611 / 20625.20262 desktop screenshots, 1920 × 1032 at 100% Windows scale, show a continuous, clearly selected tab strip. No compact Word reference was supplied; this is a PHO responsive design fix, **not** a claim to reproduce Word's exact small-window behavior. No Microsoft artwork was imported.

## Problem and scope

The #60 native 640 × 480 View screenshot has File, Home, Insert, Draw, Design and a clipped Layout label; the actual selected View tab is not visible or indicated. The top row's horizontal ScrollArea is only the available width minus 390 points (right-hand controls); it provides no obvious means of finding hidden tabs. The ribbon body pager already works and was not the issue.

- Measure actual translated/key-tip label widths. Retain the existing frameless, desktop Word-style tab strip where it fits. At 640, reserve File and active tab first, then original registry-order prefix tabs that fit. More tabs has a visible label and existing Fluent ChevronDown; at exceptionally tight widths a named icon fallback is available. No clipped tab buttons, and right-hand Comments/Editing/Catch up/Share controls retain their previous layout.
- More tabs lists only omitted configured-visible tabs; hidden preferences stay hidden. Existing contextual tabs appear disabled with their honest reasons. Choosing a tab pins it into the visible strip with the existing accent underline and restores keyboard focus. The ribbon body still uses its own separate group pager.
- Compact controls allocate the measured text width (minimum 32 points) and 26-point height, use named AccessKit buttons/selected state, and expose expanded/has-popup on More tabs. Arrow keys traverse the menu; Enter/Space, pointer and AccessKit activate. Escape, click-away, stale IDs across resize, and modal retirement close or retire the popup. Overflow input cannot edit the canvas or activate an underlying body command on the dismissal gesture.
- No new engine command, no SVG asset edit, no new dependency, no change to supported document capabilities.

## Native verification

Native Pop!_OS X11 capture with the same local LibreOfficeKit engine and isolated copy of seed hello.docx, 100% zoom and fixed View state. White native #60 and final compared with pixel diff over the actual tab row `y=40..79`:

| Client width | Changed tab-row pixels |
| --- | ---: |
| 1100 × 800 | **0 / 42,900** |
| 1920 × 1032 | **0 / 74,880** |

Native 640 White: File, Home, View (selected underline), More tabs; native 640 Black Vietnamese: Tệp, Xem (selected), Tab khác. No overlap with the right-side controls.

## Tests

Implementation `d271fbe`. Full `scripts/ui-check.sh` passes **239 tests (197 UI + 42 other)** plus fmt/Clippy, i18n, fonts, pinned Fluent asset audits.
- New actual AccessKit/interactive-rectangle checks at 640/1100/1920, English/Vietnamese, White/Black, 100%/125%: File and selected tab present, all original visible tabs reachable via direct strip or popup, no clipped hit targets or overlap with right chips; all 10 active tabs and key-tip labels fit at 640 in EN/VI.
- New actual input test: Space opens; arrow navigation and Enter selects; pointer choice; hidden preference remains hidden; Escape beats concurrent stale AT, body and canvas click-away do not activate/edit, widening to 1920 retires the popup, narrowing does not recycle stale menu IDs. Source is unchanged. Existing 640 body-pager and all other UI routes pass.
- Native screenshots below are the actual running app, not a mockup. Menu interaction and dismissal were tested in the actual egui UI fixture, not a manual OS input recording.

| 640 before | 640 after |
| --- | --- |
| ![Before](images/visual-polish/live/live-word-polish-tab-overflow-before.png) | ![White after](images/visual-polish/live/live-word-polish-tab-overflow-narrow-white.png) |

![640 Black Vietnamese](images/visual-polish/live/live-word-polish-tab-overflow-narrow-black-vi.png)

| 1100 desktop strip unchanged | 1920 desktop strip unchanged |
| --- | --- |
| ![1100](images/visual-polish/live/live-word-polish-tab-overflow-1100.png) | ![1920](images/visual-polish/live/live-word-polish-tab-overflow-1920.png) |
