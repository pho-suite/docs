# A1 — Font compact modal, list and button role polish

Baseline PR #69 `ef41666`, actual native PHO Font at 640×480 and 1100×800 using isolated copy of hello.docx. Reference supplied Word 365 2611 build 20625.20262, Windows 11 1920×1032/100%, EN White and Black: both Word Font screenshots show a **light** modal. The supplied "dialog-font-paragraph" is Font (not Paragraph). The supplied Replace light shows the dialog but the dark screenshot does not; neither Paragraph nor dark Replace has a usable dedicated reference. These states are next separate A1 milestones.

| Role | Word reference (approx.) | PHO #69 | PHO after |
|---|---|---|---|
| Modal box | 502×509 px, light under both themes; no scrim | ~570×560, forced light, dim scrim | ~500×550, light under both themes, no scrim; remaining height/title/footer padding and unavailable controls differ |
| Family / style lists | contiguous rectangular listboxes, blue/white selection; ~214/80 px widths | separate large rounded outlined buttons, wide gaps | 200/112 pt bordered listboxes, 22-point contiguous selected rows, actual local inventory and style state |
| Font/Advanced tabs | small tab surface/border, active background | blue underlined ribbon-style tab | 24-point bordered tabs, Advanced remains truthfully unavailable |
| Effects | small square checkboxes in grid | larger checkboxes | small role checkbox indicators; same actions and disabled state |
| Footer | ~74×24 rectangular neutral action buttons | pill Close, grey ghost unsupported buttons; at 640 Close not visible | real 74×24 neutral outlined Close, radius 3, 1-point border, distinct hover/press/2-point focus; disabled Set As Default/Text Effects retain reasons; fixed footer outside scroll |
| Compact | no supplied Word compact capture | fixed 560 body, cropped effects and entire Close/Preview | width 488 body cap (outer ~500), compact scrollable body with footer independent; preview reachable by scroll |

Changes use existing local font family inventory and four actual formatting style combinations; selected list row remains a real clickable/accessibility Button with selected state. The current font Size is explicitly unavailable for absolute changes; no fake size list, no fictitious preview engine, no added Font capability. **Close** remains the truthful action because existing Font changes apply immediately, not a staged transaction like Word OK/Cancel. A no-scrim modal still blocks the surrounding editor.

## Verified behavior

- All existing 11 specialized Font modal regressions retained: actual receipt/top-modal scope, current/stale AT dismissal and same-pass Escape priority, ordered physical pointer/key origins, held resize, discarded pass, abandoned focus, unrelated Notice modal, genuine canvas-origin events, and checkbox dismissal. Previously the compact footer test explicitly excluded the clipped control; it now physically clicks the visible Close in both compact/desktop.
- New 40-case actual modal tree matrix (EN/VI, White/Black, 1×/1.25×, 640/900/1100/1366/1920), one actual selected row per list, 22-point non-overlapping contiguous full hits, all real footer bounds and full actual painted borders in clip (1-point raster rounding tolerance); actual preview reachable after body scroll. Real native image inspection caught compact outer clipping of the lower footer border; the body budget was reduced before final gate; the standard floating body scroll remains to avoid duplicate-widget diagnostics from a solid-track candidate.
- Real family row pointer action selects Noto Sans Math exactly once via `.uno:CharFontName`, dirty state persists across Close; no raw input leaked, no rollback or duplicate command. Actual list painting test checks normal/hover/pressed, selected square blue fill and focus.
- Native actual before/after 640 and 1100, final native 1920 White/Black and 640 VI/Black. Desktop native capture is resized on a smaller Pop!_OS/X11 display and the open movable modal retains its original anchor; compare modal role dimensions rather than claiming exact screen centre. No Word images copied into repo.

Local gate: `scripts/ui-check.sh`, 257 tests (215 UI), format/lint/i18n/font/icon checks and native Rust build. MSRV and cargo deny offline checks. Full security C++ phase unavailable locally from prior #69 (clang-format/clang-tidy missing, no C++ changes); await CI. See [all-screen roadmap](WORD-UX-ALL-SCREENS.vi.md).
