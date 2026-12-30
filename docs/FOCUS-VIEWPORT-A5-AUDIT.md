# A5 Focus: native viewport ownership and restore

## Reference and scope

Supplied `word-view-focus-light.png` is a 1920×1080 Word screenshot with near-minimal black chrome, a dark surround and a centered paper. The PHO baseline already had a usable compact local Focus view, but remained inside the ordinary 1100×800 configured client window (old screenshot helper resized to that capture size under the default Xvfb DPI; xwininfo/xprop still confirmed no fullscreen state before/after the actual Focus action). The exact final geometry evidence below instead uses a non-mutating 100% DPI capture. The legacy screenshot is a mode comparison, not pixel-for-pixel font/DPI parity. This slice fixes native fullscreen/restore and actual Escape routing only. It intentionally retains the existing title/status controls and explicit Exit Focus button. The remaining Word minimal-strip/chrome treatment is visual work, not part of this native lifecycle change; matching paper scale/zoom or desktop screenshots does not imply exact parity.

## Actual X11/WM verification, no manual app geometry

Synthetic disposable ODT with a locally generated picture, actual pinned LO core and PHO UI; isolated private Xvfb :97 (1920×1080) with Openbox 3.6.1 packages from the official OS repository extracted under `/tmp` only. No WM installed, no user desktop or original document touched. `WINIT_X11_SCALE_FACTOR=1` makes the native fixture 100% DPI. The native window was observed with `xwininfo -id` and `_NET_WM_STATE` via `xprop`; screenshot helper copy omits its usual XResizeWindow call, and the exact geometry was asserted before any restore capture.

| Actual path | x,y; dimensions | WM state |
|---|---|---|
| Normal before | 410,140; 1100×800 | empty |
| Focus by status button | 0,0; 1920×1080 | `_NET_WM_STATE_FULLSCREEN` |
| Immediate Escape (no extra mouse click) | 410,140; 1100×800 | empty |
| Focus again, type in actual canvas | 0,0; 1920×1080 | fullscreen, dirty title `*` |
| Pointer Exit Focus | 410,140; 1100×800 | empty, dirty title `*` |
| Explicit Ctrl+S after exit | same normal geometry | persisted synthetic `Focusmarker` in ODT `content.xml` |
| Actual maximize caption before Focus | 0,0; 1920×1080 | both maximized atoms |
| Focus from maximized | 0,0; 1920×1080 | fullscreen |
| Immediate Escape (no extra mouse click) | 0,0; 1920×1080 | exactly both prior maximized atoms |
| Separate dirty Focus: close caption → real Unsaved prompt → Cancel | 0,0; 1920×1080 | stays fullscreen; dirty marker and title `*` retained |
| Close again → real Don’t Save confirmation → root Start | 410,140; 1100×800 | empty; same root window id, original disposable source SHA unchanged |

Before explicit Save, original fixture SHA-256 unchanged, including after viewport transitions while unsaved. Existing zoom/ribbon/selection semantics were not replaced. Captures: `docs/images/visual-polish/live/live-word-polish-a5-focus-viewport-*`.

## Ownership and keyboard receipts

- Native viewport state is per document. Only when a host reports `fullscreen=Some(false)` does PHO issue a single egui `ViewportCommand::Fullscreen(true)`. It requests no manual geometry, no monitor set override, no resizing. On leaving its owned mode it sends false once; the Winit/WM restore observed above preserves the prior mode and position. If the root-hosted document closes into the surviving Start window, its owned mode is released only after actual close confirmation; Cancel retains both fullscreen and edits. The root-close test also proves borrowed fullscreen remains untouched. It never changes native fullscreen already reported true before entering, and if the platform later reports exit from an acknowledged native mode it stops local Focus rather than fighting the host. Unknown native state retains local Focus without sending a fullscreen command.
- Initial test found immediate Escape from status Focus missing even on the old baseline. Pinned Craft key hook strips owned Escape from egui input and retains actual `Intent::Cancel`. The existing Backstage path already uses `escape_mods` + retained intent. Focus now consumes either actual raw plain Escape or the retained plain Cancel only for Focus, only in the eligible actual canvas/window or exact Focus status-button route, without consuming from modal, find/search, other status controls, or any open popup. Matching Escape key-up/repeat stays locally owned; no unrelated text or key is filtered. Actual pointer+AccessKit test verifies untouched raw core trace, and native immediately exits both normal and maximized without requiring canvas click. No broad new input hook, no forced window focus or platform hack.
- Unit UI harness verifies unknown platform state, single request, no repeat while pending, acknowledgement, cancellation before acknowledgement, prior reported fullscreen borrowing, and external reported restore. This is an API receipt test, not a claim of arbitrary externally manipulated X11 EWMH state. Pinned Winit X11 `fullscreen()` reports its shared requested state; arbitrary WM-only changes that the host does not report cannot be observed through this cross-platform API. Windows, Wayland and multi-monitor native placement not independently executed here. No claim of parity on unsupported hosts.
