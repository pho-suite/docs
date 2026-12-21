# Backend decision memo — Word-parity capabilities (References, Review, contextual, Styles, margins, print)

**Tiếng Việt:** [BACKEND-DECISION.vi.md](BACKEND-DECISION.vi.md)

**Updated:** 2026-12-21. **Status:** decision memo + bounded spike plan, **Owner decision recorded 2026-12-21: Option A selected** (bounded spike first; Linux-first; no production pin/dependency/workflow change in this PR).

## 1. Why a decision is needed

The current pinned LibreOfficeKit 26.8.3.1 build (`861effc5289d539f15c4c18d1ba8579ffd78728b`, cached locally) covers the core editor,
saving/recovery, tiles, PDF export, basic formatting/layout and the P0.1 fidelity corpus. P4c1 probes and
the independent review (2026-12-21) show that Word professional workflows are blocked by the backend API
surface, not only by missing UI buttons:

| Capability | Current evidence under pinned LOK | Product impact |
|---|---|---|
| References: TOC, footnote/endnote, header/footer, page number, caption, cross-reference, symbol, equation | P4c1 probe: no non-interactive effect for these commands | Cannot claim Word References parity; disabled with reasons |
| Review: comments, track changes accept/reject, compare, restrict, spelling | P4c1 probe: no useful non-interactive effect (TrackChanges RecordChanges=true only enables recording); no proofing/selection callback | Cannot claim Word Review parity |
| Contextual tabs: Table/Picture/Shape/Chart | No object-selection callback/state in the bridge; registry hook exists but stays disabled | One-way insert only; no contextual editing |
| Styles management / creation | P4c1 probe: style create/modify commands had no non-interactive effect; built-in apply styles work | Styles pane limited to apply |
| Page margins, Link/Hyperlink, absolute FontHeight, first-line/right indent, separate before/after spacing, At least line spacing | Margins/Link dialog-only or no metadata API; probes no effect | Layout/Insert/Paragraph dialogs have honest blockers |
| Print to OS printer/driver | Print is local PDF preview/export only | No native print workflow |
| Navigation heading jump / page count / page gaps / thumbnails | No heading/object/page-count API callback; canvas is single-page 12-tile | Read-only bounded outline; no pagination |

The independent review's correction is also relevant: some earlier “missing” claims were stale
(or scope decisions), and basic DOCX/ODT/RTF/TXT edit/save/reopen is proven. The remaining gap is
**professional workflow capability and complex document/layout fidelity**, which is a backend decision
before a UI decision.

## 2. Options compared

| Option | What it means | Unlocks | Cost / risk | Licence / SBOM / security | Tests and evidence required | Recommendation |
|---|---|---|---|---|---|---|
| **A. Upgrade/patch LOK or add an allowlisted UNO worker** | Move the pinned LOK build (or add a separately sandboxed local UNO/LOK worker) that exposes References/Review/contextual/Styles/margins/print APIs through strict schemas | References, Review, contextual object tabs, Styles manage, margins/indents/link, native print hooks, pagination/page count | R3 dependency/runtime pin movement and reproducible build; bridge protocol expansion; LO profile/headless behaviour; larger package; engineering time to probe and test each workflow | Must preserve Linux sandbox/seccomp/Landlock, env allowlist, profile hardening, fail-closed path/size/command validation; new/changed LO component or UNO bridge needs licence/SBOM review (TDF SBOM + human legal sign-off still open; P0 Go not claimed); no network/UNO socket exposed beyond private session | Spikes per capability with negative/allowlist tests; fixture round-trip (comments/revisions/fields/equations/headers/margins) + PDF/page diff; sandbox negative test; 3-OS plan | **Run bounded spike A first**; adopt only after security/licence review and passing negative tests |
| **B. Keep pinned LOK, optimise supported subset** | Stay on cached 26.8.3.1 and keep blockers permanent; improve shell, local workflows, honest disabled UI, fidelity of supported constructs | Stable/secure local-first prototype; DOCX/ODT basic fidelity; print preview; fast iteration | Cannot reach Word professional parity; user-visible disabled workflows remain; risk of looking like Word but not behaving | Lowest licence/security risk; no new dependency/pin | Existing gates + P0.1 corpus + UX/a11y/perf tests | **Safe fallback** if A spike fails or licence/security cost is not approved |
| **C. Own ODT/DOCX document model/editor** | Build an independent document/layout model (possibly independent paged canvas) for capabilities LOK cannot expose; potentially keep LOK for import/export only | Long-term control over layout, selection, contextual tabs, styles, pagination, print | Very high engineering cost and risk; duplicates LibreOffice; large rewrite; accessibility/spell/format compatibility burden | New code owned by project but very large; still needs font/format/licence care; no Microsoft code/assets | Multi-year parity corpus and engine tests; crash/security/fuzz tests; performance model | **Not recommended now**; revisit only if A fails and owner requires full parity |

## 3. Bounded spike plan (no implementation in this PR)

No new machine, network download, dependency or pin change is made by this memo. If the owner approves
spike A, timebox it (suggested 2–3 working days) and record results before changing pins:

1. **Baseline (done, P0.1):** `fixtures/doc-fidelity/` + `scripts/fidelity-check.py` prove the current
   cached LO baseline for 12 fixture files (5 fixture groups) with golden page PNGs and negative tests.
   This gives a regression oracle for any later backend change.
2. **Capability matrix probe (no production code):** in a local experimental branch/worktree, probe the
   exact LOK/UNO APIs for each workflow in the table: open a fixture, read state, perform one deterministic
   operation (e.g. insert TOC/comment/revision/style/margin), save, reopen, verify structure and PDF.
   Record which APIs exist, whether they are non-interactive/headless-safe, and required callback/state
   plumbing. Do not ship a UI button until the probe passes.
3. **Isolation/security assessment:** compare keeping the existing C++ bridge with a dedicated local UNO
   worker: process boundaries, Landlock/seccomp allowlist, no network sockets, path validation, frame
   size caps, crash/timeout/restart/cleanup, profile hardening, no macros/scripts, log redaction.
   Any dependency/pin/workflow change is a separate R3 PR with human approval.
4. **Licence/SBOM check:** identify changed LO/UNO components and licenses, update SBOM/attribution
   evidence; P0 legal/TDF blockers remain deferred and must be dispositioned before P0 Go.
5. **Exit criteria:** spike passes only if the selected workflow set works under sandbox with negative
   tests + fixture evidence + licence/security review; otherwise record the capability as unsupported and
   fall back to B (truthful disabled UI, no fake active controls). No silent scope expansion.

## 4. Owner decision (recorded 2026-12-21) and R3 boundaries

**Decided by owner (2026-12-21), based on this memo's recommendation:**

- **Option A selected:** run a bounded **2–3 working day** backend spike, **Linux-first**, evaluating a
  LibreOffice/LOK upgrade/patch or an allowlisted local UNO worker to unlock References, Review,
  contextual tabs, Styles manage, margins/link/indents/FontHeight, print and pagination/page count.
  Adopt a capability only if it passes security/sandbox, license/SBOM, negative tests and fixture
  evidence gates; otherwise keep it unsupported/disabled with truthful reasons. **Option B is the
  fallback; Option C (own document model) is not selected.**
- **No production pin/dependency/workflow change during the spike.** The spike runs on a separate
  branch/worktree (`spike/uno-backend`), never merged into main, and uses local cached runtime (or
  external trial artifacts kept outside the repo with source/hash/license recorded). Any later LO pin
  update, dependency, UNO worker component or workflow/CI change is a **separate R3 PR with human
  approval**.
- **Definitively out of scope for v1:** cloud/account/OneDrive/SharePoint/Copilot, Mail Merge, Macros/VBA
  and Add-ins (keep local equivalents or truthful disabled reasons; never fake active controls).
- **Still separate unapproved R3 items under this decision:** native file picker, rich HTML/RTF clipboard
  and CI workflow wiring (including the fidelity harness); this decision does not approve them.
- **Spike deliverables:** `docs/BACKEND-SPIKE.en.md` / `.vi.md` with an actual capability matrix probe
  (per workflow: API, headless/non-interactive result, saved ODT/DOCX/PDF fixture evidence,
  PASS/FAIL/UNKNOWN), sandbox/isolation assessment, license/SBOM delta, 3-OS cost, and an explicit
  adopt/not-adopt + R3 plan; probe logs/code live only in the spike branch. If network/tool access is
  blocked, record it and probe what the cached runtime allows. No Word-parity completion is claimed and
  no P5c work is opened.

**Baseline retained until the spike concludes:** pinned LOK 26.8.3.1 (build
`861effc5289d539f15c4c18d1ba8579ffd78728b`), truthful disabled reasons, and the P0.1 fixture harness
results (12/12 pass).
