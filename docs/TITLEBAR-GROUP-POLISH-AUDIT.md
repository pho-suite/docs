# Owner-observed titlebar and group caption polish

Baseline #123 `a47e6388370b99bab7695efa979a72e9b4801100`. The owner specifically reported the small Save icon, vertically unbalanced titlebar Search field and mixed centered/left-aligned group headings. No new functions or engine changes. Existing private Word 1920×1032/100% reference measured QAT Save 16×16, Undo14×16, Redo16×16 ink; generic Fluent monochrome remains original and no proprietary Word artwork/reference images are committed.

## Matched actual native 1920×1032, 96dpi, White

| Role | Before | After |
|---|---:|---:|
| Save ink | 12×12 px | 17×17 px (Word16×16; 1px residual) |
| Undo / Redo ink | 12×14 px each | 16×18 px each; existing Fluent contours differ |
| Search border at x960 | y8 and y38 (lower than row center) | y4 and y34, equal 4px outer clearance in actual 39px band |
| Clipboard caption ink center | x37 | x92, actual group center |
| Other former left captions | Voice x1484, Sensitivity1574.5, Editor1659, Add-ins1736 | x1505,1592.5,1676,1753; centered in own groups |

- QAT uses the existing toolkit `RibbonLook` per-role glyph slot 21pt without ToolRail muted ink, keeping actual 24×24 hit targets, 30pt center pitch, command enable/active state/ownership. Only titlebar role is increased; no SVG or global token changes.
- The private original Word screenshot actually has the Search border at y8/39 in its own row; PHO previously copied the absolute y8. Per owner request, center the 31pt field and its actual text within PHO's own usable titlebar instead (excluding Colorful accent). This is an explicit relative-alignment correction, not a claim absolute Word y-coordinate match. Compact Search retains existing actual fit path. Prior stored width/horizontal position and neighbor budgets preserved.
- All groups use one centered natural label geometry; launcher clearance, scoped/legacy receipt fields, real command leaf identity/availability and responsive pager stay intact. No full-width selectable blank caption or new fake control.
- Actual rendered EN/VI White/Black tests verify centered natural caption and launcher clearance across every registered role, real 5-width ribbon leaf/pager coverage, actual QAT hits/command ownership, actual Search paired paint/hit and label center (1×/1.25×), and shifted newly gained top edge physical click/stale-drag ownership. Full unchanged UI gate **336 Rust tests (291 UI)** passed on the exact retained 21pt code, native app build passed. Existing source unchanged.
- Native [before Home](images/visual-polish/live/live-word-titlebar-group-before-home-96dpi.png), [after Home](images/visual-polish/live/live-word-titlebar-group-after-home-96dpi.png), [after Insert](images/visual-polish/live/live-word-titlebar-group-after-insert-96dpi.png), [after Layout](images/visual-polish/live/live-word-titlebar-group-after-layout-96dpi.png) from disposable synthetic fixture and actual pointer tab switches; no account/real document content. Source SHA unchanged. Native screenshot evidence only 96dpi White; rendered tests separately cover EN/VI White/Black and scaled widths.

## Calibration and publication holds

The separately attempted 20pt QAT slot might reduce one pixel, but its fresh full gate failed the unchanged Rust synthetic `handshake_timeout_kills_hanging_bridge` fixture (expected timeout, then pid.txt absent). Exact 20pt UI library 291/291, native app build, and a single targeted unchanged supervisor diagnostic passed, which is not a replacement for that failed gate. Retain the previously full-UI-green exact 21pt code and native evidence; do not retry-to-green or weaken assertions. No core changes. The independent #78/#101 core integrity publication blocker remains [documented](RIBBON-DISPLAY-VISUAL-AUDIT.md); visual draft only, no merge.
