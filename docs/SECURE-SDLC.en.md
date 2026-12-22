# Secure SDLC and AgentDLC process

**Tiếng Việt:** [SECURE-SDLC.vi.md](SECURE-SDLC.vi.md)

**Updated:** 2026-12-21. **Status:** process in effect; P1 Rust scaffold, P2 slices 1–3c (bridge/engine/Office UI clipboard+recovery+restart), P3 slices a/b/c (Home ribbon/keyboard selection/AccessKit text fallback/Find-Replace/handoff), P4 slice a (UI-PLAN/command registry/New blank/panes/Page Break/print preview), P4 slice b1 (Insert Table/Picture, Layout Orientation/Size, Home gaps, Ruler page geometry, bridge callback mutex), P4 slice b2 local (private UI state, command search, persisted QAT/recent/pinned/language/ruler, local sample gallery, Options first set), P4 slice c1 local (capability probe evidence, Version History snapshots, AutoSave toggle/status, Options local pages, Read/Focus views), P4 slice c2 local (vertical ruler, selection mini toolbar, plain-text Paste options, Word Count dialog, Font/Paragraph dialog, parity checklist), P4 slice c3 closure (bounded read-only Outline/Draft views, Web/Side/Split blockers, R3 decision memos), P5a (audited font bundle, fail-closed app-font-only config wiring, a11y/perf baseline), P5b Linux (fail-closed Landlock/seccomp core sandbox, RLIMIT_FSIZE/RSS/session-quota monitors, recovery-modal input gating; macOS/Windows sandbox blocked, no fake), P5d clean-room visual polish (theme/tokens, code-drawn icons, compact ribbon/QAT/status, screenshots) and the mechanical gates
(`scripts/ui-check.sh`, `scripts/security-check.sh`, `cargo deny check`) exist; the C++ bridge and
document core gates are added with P2. How PHO Docs ensures
quality and security for every change, whether written by a human or an agent.

## 1. Principles

- Every change goes through the same set of mechanical gates and a review matrix by **risk class**.
- Agents are untrusted contributors: least privilege, never self-approve/merge/publish, must prove
  claims with real command output.
- Independent reviewer: another person or another agent with a clean context, given the diff, not
  the author's conclusions.
- Gates are fail-closed: missing tool or missing evidence stops the change, no guessing.

## 2. Risk class

| Class | Scope | Extra gate |
|---|---|---|
| **R0** | docs, comments, tests, UI cosmetic, i18n | normal gate |
| **R1** | internal engine/UI logic not touching a trust boundary | normal gate + 1 review |
| **R2** | trust boundary: reading/writing files and documents, spawning external processes, download/unpack/install, packaging/licence bundle, network/AI, MCP, store/settings, `scripts/`, `.github/` (except `workflows/`) | approved plan, 4-question threat-check, negative/abuse test, independent review, human CODEOWNERS |
| **R3** | dependency/rev/SHA-256 manifest, `.github/workflows/` (CI/release workflows), signing/release, network/hyperlink confirmation permissions or runtime trust | human only; separate PR; never mixed with normal changes |

R2 paths in this repo: `crates/protocol/`, `crates/core/`, `crates/engine/`, `core/` (C++ bridge), `crates/ui-egui/src/document.rs`, `crates/ui-egui/src/shell.rs` (engine/path/canvas edge), `crates/ui-egui/src/state.rs` (local UI persistence/paths), `crates/ui-egui/src/versions.rs` (local version snapshots/restore paths), `scripts/`, `.github/` except `workflows/`, and trust-boundary files listed in `.github/CODEOWNERS` (following PHO Typeset's pattern). P2 slices 3b/3c (Office UI multi-window + tile canvas + clipboard/recovery/restart) are R2: their four-question threat checks and negative/state tests are recorded in [SECURITY.en.md](SECURITY.en.md) §5.

## 3. Secure SDLC — phases

### 3.1. Intake
- Issue/PR states the risk class and the 4 threat-check questions for R2+:
  1. What is the untrusted input?
  2. Can it get outside the file/directory/process/data?
  3. Can the user lose data or leak a secret?
  4. Which test proves it is blocked?

### 3.2. Design
- The security invariants in [SECURITY.en.md](SECURITY.en.md) §3 are the design checklist.
- One helper per mechanism: containment for files/documents, shared atomic writes, process spawn
  through one function, offsets with explicit units (byte/char).
- New security decisions go into the decision table of
  [ARCHITECTURE.en.md](ARCHITECTURE.en.md) §7.

### 3.3. Development
- PHO standards for Rust code (once it exists): `forbid(unsafe)`, clippy deny
  `unwrap_used`/`expect_used`, UI/ratchet gates, strings through `i18n::t`. No new `#[allow]` to
  dodge a lint; if unavoidable, state why in the PR and keep the `#[allow]` count from growing.
- C++ bridge `pho-docs-core` (once it exists): built with CMake or `cc`, C++20, high warning level
  (`-Wall -Wextra -Werror` or MSVC equivalent), hardening (`-fstack-protector-strong`,
  `-D_FORTIFY_SOURCE=3`, PIE/RELRO where available), clang-tidy + clang-format, ASan/UBSan in CI;
  the binary is found through an env var/build config so `cargo test` can run it.
- Bug fixes have a regression test reproducing the bug before the fix. Security/boundary bugs add a
  negative test.
- Never mix in one PR: dependency pin changes, CI/release changes, loosening trust/sandbox, deleting
  tests.

### 3.4. Verification
- Mechanical gates: `scripts/security-check.sh` bundles `scripts/ui-check.sh` (raw-colour guard,
  i18n checks, fmt, clippy `-D warnings`, tests), `scripts/cpp-check.sh` (CMake C++ build with
  ASan/UBSan, clang-format, clang-tidy and LOK bridge smoke with negative cases), the MSRV check and
  `cargo deny check` (licence/advisory/source). CI runs the same script; provisioning
  `clang-tidy`/`clang-format`, LOK headers and the cached LibreOffice runtime in the CI workflow is
  a separate R3 change.
- Touching the document core: also run open–edit–save–export PDF smoke on the original sample
  documents (`sample/*`), recording the LibreOffice version.
- Fuzzing/property tests for parsers and a coverage floor for R2 crates are future work, off by
  default.
- A release needs manual smoke on 3 OSes (install → open → edit/save → export PDF → quit/reopen),
  recording OS/package/LibreOffice version.

### 3.5. Release
- When `release.yml` is added: the gate runs `security-check.sh`; publishes only when every package
  job on 3 OSes is green.
- Packages include licence/attribution/`THIRD-PARTY-LICENSES.txt` and SHA-256; code-signing and
  notarization status is stated in the release notes. Tags are not edited again.

### 3.6. Operations
- Report security bugs per [`SECURITY.md`](../SECURITY.md): private advisory via
  <https://github.com/pho-suite/docs/security/advisories/new>, acknowledgement ≤ 72 hours, fix in a
  preview ≤ 30 days after confirmation; publish after a fix exists.
- Dependencies/advisories: checked in CI once dependencies exist; raising a rev is a separate R3 PR.

### 3.7. Periodic review (quarterly)
- Check docs match code and process, update [SECURITY.en.md](SECURITY.en.md) §5, measure: open
  HIGH/MEDIUM count, time to close, number of `#[allow]`, R2 crate test coverage.

## 4. AgentDLC

### 4.1. 8-step (0–7) lifecycle

| Step | Who | Work | Gate |
|---|---|---|---|
| 0. Setup | Human | `CLAUDE.md`; least privilege: network when needed, never read/echo secrets, never publish/tag | green session |
| 1. Receive task | Human/agent | Issue/PR states goal, risk class, acceptance, expected files, prohibitions | risk class assigned |
| 2. Plan | Agent | Relevant invariants, tests to add (positive + negative), rollback; R2+ with the 4 threat-check questions | human approval for R2+ |
| 3. Execute | Agent | Small diff, reuse helpers, regression-first, no scope creep, no dep/CI changes | touches only scope |
| 4. Self-check | Agent | Run `./scripts/security-check.sh` (once it exists) + open–edit–save–export PDF smoke when touching the core; paste real output in the PR | all green + evidence |
| 5. Adversarial review | Another agent (clean context) or human | Hunt: byte/char offsets, containment/TOCTOU/symlink/FIFO, atomicity, killing the process tree, caps, i18n, docs sync, new `#[allow]` | 0 HIGH/MEDIUM findings |
| 6. Approve & merge | Human | CODEOWNERS for R2/R3; PR template complete with risk/evidence; commit attribution; squash merge; no auto-merge | R0: normal gate; R1: 1 review; R2: human + independent; R3: human only |
| 7. After merge | Human/agent | Update docs with the behaviour change, release note, record in `docs/reviews/` if a process failure was found | closing checklist |

### 4.2. Prohibited for agents

- Self-merging, tagging, publishing, changing dependency/rev/CI pins without R3 approval.
- Editing/deleting tests to pass, adding `#[allow]` to dodge lints, turning off the ratchet/colour/
  i18n guards.
- Turning off hyperlink/network confirmation, the bridge `.uno:*` allowlist, the sandbox or size
  limits.
- Writing keys/secrets into files, logs, commits or prompts sent to external services.
- Running download scripts from the network (`curl | sh`) or enabling macros/scripts in untrusted
  documents.
- Claiming verification without command output in the PR.

### 4.3. Roles

- **Author agent**: does the task, runs the gates.
- **Reviewer agent**: reads only the diff + description, edits nothing; returns findings with
  file:line and a scenario.
- **Human maintainer**: approves R2/R3, holds merge/tag/advisory rights, runs release smoke.

### 4.4. PR template

Use `.github/pull_request_template.md` (added with CODEOWNERS in an R2 PR): risk class,
threat-check, description, command evidence, docs updated, rollback/monitoring.


**UI-first new Office look (2026-12-21):** R2 change (MIT SVG icon assets + check script + UI/preferences). Assets are vendored from a pinned commit with full license/copyright/manifest hash gate (`check-icons.py`) and no font/logo/network; no dependency/pin/workflow change, no backend/R3 scope. Tests + security gate remain required.
