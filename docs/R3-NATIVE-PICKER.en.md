# R3 proposal — native file picker

**Tiếng Việt:** [R3-NATIVE-PICKER.vi.md](R3-NATIVE-PICKER.vi.md)

**Updated:** 2026-12-21. **Status:** proposed decision memo, docs only — **not approved**; no dependency added. R3 changes require a separate human-only PR.

## Context

PHO Docs currently uses validated absolute-path text fields for Open/Save As/Export. That is
dependency-free and testable, but less discoverable than a native OS file dialog. Native pickers
would require a new dependency or platform-specific FFI code, so this is an R3 decision outside the
P4 slice.

## Option

Evaluate one well-maintained picker crate (for example `rfd`) in an isolated R3 PR, pinned by exact
version/checksum and approved only after licence and transitive-dependency audit. No crate is added
by this memo.

## Benefits

- Native Open/Save dialogs on Linux/macOS/Windows improve discoverability and path entry.
- Returned paths can still pass through the existing absolute-path validation and engine
  `Session::open`/Save As checks; the UI keeps text-path fallback.

## Risks and costs

- New third-party and transitive dependency tree (licence, advisory, maintenance and pinning
  obligations); candidate licence must be verified by `cargo-deny`, not assumed.
- Linux dialog backend may pull GTK/XDG portal or other platform crates; headless CI and minimal
  environments need a deterministic fallback/no-panic path.
- Paths from pickers remain untrusted: parent symlinks, state-dir targets, unsupported extensions,
  oversized files and `SourceChanged` rules must stay enforced by the engine, never bypassed.
- Accessibility/localization and keyboard flow need review; no cloud/network picker or recent-files
  upload is acceptable.

## Required tests (if approved later)

- Dependency/licence audit + `cargo-deny`, pin/checksum and MSRV check in the R3 PR.
- Headless/unit tests around path validation and cancel/error paths (no dialog required in CI).
- Negative tests: path inside `<state>/pho-docs`/`pho-docs-new`, relative/`..`, symlink parent/target,
  unsupported extension, empty result; Save As over seed/protected path rejected.
- Manual OS smoke on Linux/macOS/Windows when available; text-path fallback remains.

## Recommendation

Keep current validated text paths for P4. Open a separate R3 PR only if native dialogs are
prioritized for P5/P6; do not mix with ordinary UI changes.
