# Security policy

**Updated:** 2026-12-18. English only (security reporting policy; see
[`docs/README.md`](docs/README.md)).

PHO Docs is a planned local-first word processor for PHO Suite: LibreOffice is its processing core
in a separate process (`pho-docs-core`), macros are off, and there is no account or server. The
repository does not ship code yet; this policy covers releases once they exist.

## Reporting a vulnerability

Report privately through GitHub Security Advisories:
<https://github.com/pho-suite/docs/security/advisories/new>

Do not open a public issue for a vulnerability. Please include:

- the affected version or commit,
- the operating system and desktop app version,
- exact steps or a minimal document/command that reproduces it,
- the impact you expect (data loss, path escape, code execution, secret exposure, ...).

Targets are best-effort, not a contract: acknowledgement within 72 hours and a fix or mitigation in
a preview release within 30 days when the report is confirmed. Please allow that time before
publishing.

## Supported versions

Only the latest published release preview and the `main` branch receive fixes. Older preview tags
are not patched.

## In scope

- Path containment or data-loss bugs in open/save, recovery, recent/settings/window placement
  (`window.json`), import/export and PDF export.
- A document (ODT/DOCX/RTF/TXT, embedded object/image, external link) that runs a macro, fetches
  the network without consent, or escapes the core process.
- Command/argument injection, process-group cancellation and process escaping in the core
  supervisor and LOK bridge.
- IPC flaws in `crates/protocol`/`crates/core`: malformed or oversized frames, version mismatch
  acceptance, missing size caps or timeouts.
- A bypass of the pinned LibreOffice version check, macro-off policy or external-link policy.
- Secret exposure (future AI provider keys must never be stored or logged).
- Denial of service that freezes the app or corrupts state from an untrusted document,
  recent/settings/window placement file, recovery draft or IPC message.

## Out of scope

- LibreOffice itself and third-party components without a PHO Docs-specific exploit path; report
  them upstream and tell us so we can move the pinned version.
- The fact that LibreOffice reads the session copy of the document the user chose and writes
  temporary files into the app's per-session directory and per-instance profile directory under
  `<state>/pho-docs/` (writes by the core outside those directories remain in scope).
- Missing code signing or notarization of preview packages, which the release notes state.
- Documents or files you explicitly export or share.
