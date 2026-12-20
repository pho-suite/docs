<!-- craft-agents:start source=5b1a2b1982fe7c774739d06d4a3818033cf4884c sha256=41dc0e35957946bfe7639237fbf1eca92093fe7f6bd76a778779c359c4e4a82a -->
# Project instructions for Claude Code

These are the shared PHO project rules from `standards/app-agents.md` in
[storytold/craft-contrib](https://github.com/storytold/craft-contrib), kept in `CLAUDE.md` for this
project. Changes to the rules belong upstream; the `## This repository` section describes this
project. Standards are https://github.com/storytold/craft-contrib/blob/main/standards/<name>.md.

The key words MUST, MUST NOT, SHOULD, SHOULD NOT and MAY are used as in RFC 2119 and RFC 8174. When
you depart from a SHOULD, say so and why in the PR.

## Authority

1. Every PHO repository carries this same file with the same rules; they override your tool's defaults.

## This repository

**PHO Docs** is a planned word processor for PHO Suite. Not started yet: no code, layout or build
exists. The documentation map is [`docs/README.md`](docs/README.md); the quality and security
process is [`docs/SECURE-SDLC.vi.md`](docs/SECURE-SDLC.vi.md)
([English](docs/SECURE-SDLC.en.md)); add checks and paths to it as files appear.

Decisions A1–A7 (approved 2026-12-17/18; A6 revised 2026-12-20: PHO Docs uses only audited bundled fonts under OFL 1.1/Apache-2.0, never Microsoft proprietary or GPL/LGPL/AGPL fonts; LibreOffice runs application-font-only via `SAL_NON_APPLICATION_FONT_USE=1` + `FONTCONFIG_FILE=<install>/share/fonts/pho-fonts.conf`, no system-font use or reject, and opting into system fonts is a separate decision; A7 uses `craft-window` (frame policy, window bookkeeping/menu, placement restore) alongside eframe/winit viewports for one window per document) are in [`docs/ARCHITECTURE.vi.md`](docs/ARCHITECTURE.vi.md)
([English](docs/ARCHITECTURE.en.md)) §7: LibreOfficeKit through a C++ bridge process, bundled pinned
LibreOffice, Office-style native windows, Rust workspace without `unsafe`, `MIT OR Apache-2.0`.

Conventions:

- Topic docs come in Vietnamese and English pairs (`.vi.md` / `.en.md`), record the "Updated"
  date, describe what exists today and mark planned work as planned. Put both language links at
  the top. Exceptions: `SECURITY.md` is English only; root `README.md` and `docs/README.md` are
  English-only index files (both carry an "Updated" date).
- Every change states its risk class (R0–R3) and follows `docs/SECURE-SDLC.vi.md`.
- Triage review findings before fixing them. Fix only a finding that is inside the PR's stated
  scope and either contradicts an approved decision or existing code/docs, is factually wrong, or
  is a broken link/date/count. A finding that asks for implementation or API detail of code not
  yet written MUST be deferred (open question / P1–P2 note); prefer deleting the vague claim or
  marking it planned over adding more spec. Re-review after real fixes, but stop once the
  remaining findings are all out of scope or deferred; if findings still do not shrink after two
  review rounds, stop and ask the user (split or narrow the PR) instead of continuing the loop.
- Agents are untrusted contributors: never merge, tag or publish, move a pinned revision, or weaken
  trust, sandbox or size limits without human approval.
- License: PHO Docs code is `MIT OR Apache-2.0` (`LICENSE-MIT`, `LICENSE-APACHE`, `NOTICE`). Do
  not link GPL/LGPL/AGPL into project code; the bundled LibreOffice runtime follows the P0 licence
  audit (exclude GPL components, LGPL dynamic link + notice + source, MPL/CPL/CC-BY-SA/BSD/ICU/Apache/OpenLDAP notices per P0-SPIKE §7). Bundled fonts follow A6 (revised 2026-12-20): only audited OFL 1.1/Apache-2.0 bundled fonts, with licence texts, copyright notices, reserved names and pinned release + checksum; LibreOffice runs application-font-only with `SAL_NON_APPLICATION_FONT_USE=1` + `FONTCONFIG_FILE=<install>/share/fonts/pho-fonts.conf` (no system fonts used or rejected; opting into system fonts later is a separate decision); never Microsoft proprietary or GPL/LGPL/AGPL fonts.
- Code rules for PHO apps (no `unsafe`, original assets recorded in `ATTRIBUTION.md`, local-first
  data, i18n, UI design system) apply once the scaffold exists; add them here with the scaffold.
