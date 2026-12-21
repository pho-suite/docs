# R3 proposal — sanitized rich HTML/RTF clipboard

**Tiếng Việt:** [R3-RICH-CLIPBOARD.vi.md](R3-RICH-CLIPBOARD.vi.md)

**Updated:** 2026-12-21. **Status:** proposed decision memo, docs only — **not approved**; no dependency added. R3 changes require a separate human-only PR.

## Context

PHO Docs currently accepts plain-text clipboard paste only (1 MiB cap, NUL rejection) and Copy/Cut
use text selection via craft-ui; `.uno:Paste` is not exposed and rich HTML/RTF from the OS clipboard
never enters the document. P4c2 added truthful plain-text Paste options; rich paste stays blocked.

## Option

Evaluate a sanitized rich clipboard backend in an isolated R3 PR: a new dependency (or approved
craft-ui clipboard extension) that reads HTML/RTF/plain-text offers, parses and sanitizes into a
bounded, explicit rich-paste command without raw OS clipboard data reaching LOK's `.uno:Paste`.
No dependency is added by this memo.

## Benefits

- Preserves basic formatting (bold/italic/lists/tables where safe) when pasting from local apps.
- Can expose Paste Options (Keep Text Only vs sanitized rich) consistent with Office-like flow.

## Risks and costs

- New dependency tree and licence/security review; parser/backend must be pinned and audited.
- HTML/RTF sanitization is security-sensitive: strip scripts, event handlers, external images/
  links/network fetches, embedded objects, macros, macros/active content, hidden text and oversized
  payloads; enforce byte caps and bounded nesting/table sizes.
- LOK `.uno:Paste` takes OS clipboard content in existing code and is deliberately disallowed; a
  safe path needs a mediated structured document fragment or strict command schema, with negative
  tests proving raw clipboard bytes never reach `postUnoCommand`.
- Cross-platform clipboard formats and accessibility expectations; fallback to plain text always
  available.

## Required tests (if approved later)

- Dependency/licence audit + `cargo-deny`, pin/checksum, MSRV check in R3 PR.
- Positive sanitized HTML/RTF paste producing limited formatting in ODT; plain-text Keep Text Only.
- Negative tests: scripts/event handlers/external URLs/remote images/`file://`/embedded objects/
  macros/oversized (over cap) / NUL/control/binary garbage/deep nesting/table explosion; malformed
  clipboard formats; no network request; no `.uno:Paste` raw clipboard call.
- Clipboard unavailable/unsupported format fallback and recovery no data loss.

## Recommendation

Keep plain-text-only clipboard for P4 and preserve `.uno:Paste` disabled. Open a separate R3 PR
only if rich paste is prioritized; do not mix with ordinary UI fixes.
