# A1 — Options responsive modal and measured button roles

Baseline: PR #68 `38fabe7`. Reference Word 365 2611 build 20625.20262, Windows 11, en-US, 1920×1032, 1×, White/Black Options > General screenshots in the supplied private review pack. The following comparison is to the actual supported PHO modal, not to absent Word settings.

| Role | Word reference, approximately | PHO #68 | PHO candidate |
|---|---|---|---|
| Desktop modal | 826×677 px | ~832×738 px | ~816×696 pt; Craft title/padding differences remain |
| Category rail | ~140×604, ~27–30 px row, text-only, neutral selected outline | 160 pt rail; icon plus separate rounded label button | 140 pt wide desktop (146 compact), 29 pt rows, single full-row hit, selected thin outline |
| OK / Cancel | 74×24 px, text-only, neutral surface/outline | blue rounded OK with check icon, ghost Cancel with x icon; entirely clipped at 640×480 | equal 74×24 pt hit bounds, right aligned with 8-point gap, radius 3, 1-point outline, 2-point focus ring |
| Theme | Word Options Black is dark, White is light | always forced light | follows actual Office theme; staged theme change still waits for OK |
| Background | no modal dimming in supplied screenshot | scrim | no scrim, same modal input trap |
| Body | normal dense form rows, separate vertical scroll | fixed 620-point body and 380 minimum height; compact clipping | bounded rail/body, 4-point local item spacing, wrapped General fields and separate per-category scrolling |

The native 640×480 before shot shows **both confirmation controls missing** and clipped content. After, all eleven category labels remain available and both footer controls are visible, including VI/Black. Native 1100 and desktop compare the same supported General page. Desktop captures use an actual X11 client resize on Pop!_OS with a smaller physical screen; the already open movable modal retains its previous anchor. Compare measured modal/control bounds rather than claiming desktop center alignment with the Windows reference. No Word images are shipped.

## Functional contract

- Existing category availability, local preferences, deferred draft and merge-on-commit logic remain unchanged. No new backend, no new Word/cloud settings. Disabled categories have a reason and truthful accessibility disabled state, not activated controls.
- Rail row and footer label use real full hit rectangles and AccessKit Button role with full local labels; selection is separate from keyboard focus. Press/hover/focus fill/strokes use theme roles. Footer remains pinned relative to scroll areas; the two controls still execute the original accepted/cancelled route.
- Real UI tests verify EN/VI × White/Black × 1×/1.25×, 640/900/1100/1366/1920 = 40 cases, eleven ordered nonoverlapping category hit regions and disabled/selected states, matching 74×24 footer controls, bounds inside viewport. An actual button paint witness checks normal, hover, press, focus, radius and outline under White/Black. Real pointer chooses Display; AT toggles actual Ruler preference; keyboard Space on Cancel leaves shared preferences unchanged; AT OK persists and applies the preference on re-open, and clicking outside the undimmed modal does not enter the engine or dirty the fixture. Existing tests cover supported/disabled pages and draft/concurrent changes, Cancel and commit retry.
- Native evidence: before/after 640/1100/1920 White EN and final Black EN/VI; capture title/file is disposable. Full UI gate 254 tests (212 UI), format/lint/i18n/font/icon checks; native Rust build. Full security script's UI phase passed; C++ phase blocked by absent local clang-format/clang-tidy (no C++ changes); independent MSRV and cargo deny offline all pass.
- Remaining differences: title band height, Windows-native shell/drag placement and font rendering; some unsupported controls visibly disabled and local-only help, Word content unavailable. Further Options body per-page visual parity and other modal roles remain A1 later; no global button skin changes.

See [full all-screen roadmap](WORD-UX-ALL-SCREENS.vi.md).
