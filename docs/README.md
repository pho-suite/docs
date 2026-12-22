# PHO Docs documentation

**Updated:** 2026-12-21. Docs are in Vietnamese and English: each topic below has a `.vi.md` and
`.en.md` pair (the feature-names naming record is English-only).

| Document | Tiếng Việt | English | Read it for |
|---|---|---|---|
| Product | [PRODUCT.vi.md](PRODUCT.vi.md) | [PRODUCT.en.md](PRODUCT.en.md) | What the app is, planned features, out of scope, quality criteria |
| UI plan | [UI-PLAN.vi.md](UI-PLAN.vi.md) | [UI-PLAN.en.md](UI-PLAN.en.md) | Clean-room Word-desktop 1:1 parity blueprint: screens/states, command groups, panes/dialogs/views, UX behaviours, state matrix, P4a/b1/b2/c1/c2/c3 roadmap, parity checklist/closure/status and §8 Word 1:1 parity program/acceptance |
| Architecture | [ARCHITECTURE.vi.md](ARCHITECTURE.vi.md) | [ARCHITECTURE.en.md](ARCHITECTURE.en.md) | Components, flows, storage, decisions A1–A8, tech debt |
| Security | [SECURITY.vi.md](SECURITY.vi.md) | [SECURITY.en.md](SECURITY.en.md) | Threat model, security invariants, abuse cases |
| Libraries | [LIBRARIES.vi.md](LIBRARIES.vi.md) | [LIBRARIES.en.md](LIBRARIES.en.md) | Pinned workspace libraries, pin rules, candidates |
| Build plan | [BUILD-PLAN.vi.md](BUILD-PLAN.vi.md) | [BUILD-PLAN.en.md](BUILD-PLAN.en.md) | Options compared, roadmap P0–P6, P1 scaffold status, P0.1 fidelity baseline, gates, risks, MVP |
| Secure SDLC | [SECURE-SDLC.vi.md](SECURE-SDLC.vi.md) | [SECURE-SDLC.en.md](SECURE-SDLC.en.md) | Risk classes, SSDLC phases and the AgentDLC 8-step (0–7) lifecycle |
| P0 spike | [P0-SPIKE.vi.md](P0-SPIKE.vi.md) | [P0-SPIKE.en.md](P0-SPIKE.en.md) | LibreOfficeKit 26.8.3.1 spike results, measurements, findings, open items |
| SBOM request | [SBOM-REQUEST.vi.md](SBOM-REQUEST.vi.md) | [SBOM-REQUEST.en.md](SBOM-REQUEST.en.md) | Draft request to TDF for component manifest, licence/NOTICE and source-offer information (not sent) |
| Feature names | — | [feature-names.md](feature-names.md) | Display name and clean-room naming/asset check |
| R3 native picker memo | [R3-NATIVE-PICKER.vi.md](R3-NATIVE-PICKER.vi.md) | [R3-NATIVE-PICKER.en.md](R3-NATIVE-PICKER.en.md) | Proposed R3 decision memo for native file picker (docs only, no dependency) |
| R3 rich clipboard memo | [R3-RICH-CLIPBOARD.vi.md](R3-RICH-CLIPBOARD.vi.md) | [R3-RICH-CLIPBOARD.en.md](R3-RICH-CLIPBOARD.en.md) | Proposed R3 decision memo for sanitized rich HTML/RTF clipboard (docs only, no dependency) |
| Performance & a11y baseline | [PERF.vi.md](PERF.vi.md) | [PERF.en.md](PERF.en.md) | Measured cached-LO/UI headless baseline, proposed budgets, a11y checklist |
| Visual polish (P5d + new Office look) | [DESIGN-POLISH.vi.md](DESIGN-POLISH.vi.md) | [DESIGN-POLISH.en.md](DESIGN-POLISH.en.md) | Clean-room visual parity spec, 5 Office themes/page color/ribbon display/Fluent MIT icons, detail/flow audit, fixed reference protocol, screenshots index ([images/visual-polish/README.md](images/visual-polish/README.md)) |
| Backend decision | [BACKEND-DECISION.vi.md](BACKEND-DECISION.vi.md) | [BACKEND-DECISION.en.md](BACKEND-DECISION.en.md) | Owner decision recorded 2026-12-21: Option A bounded LOK/UNO spike (2–3 days, Linux-first) + scope exclusions + R3 boundaries for References/Review/contextual/Styles/margins/print |
| Fidelity corpus | [README.vi.md](../fixtures/doc-fidelity/README.vi.md) | [README.md](../fixtures/doc-fidelity/README.md) | P0.1 original DOCX/ODT/RTF/TXT corpus, manifest, golden pages and `scripts/fidelity-check.py` harness |
| Fluent icons (MIT) | — | [`crates/ui-egui/icons/fluent/NOTICE.md`](../crates/ui-egui/icons/fluent/NOTICE.md) | Pinned generic monochrome Fluent UI System Icons regular/filled SVG assets, manifest SHA-256, `LICENSE-MIT`, and `scripts/check-icons.py` gate (A8 MIT exception; no Segoe fonts/logos); PHO Docs brand logo under [`assets/brand/`](../assets/brand/) |

Security reporting policy: [`SECURITY.md`](../SECURITY.md) (English).

## Rules for these docs

- Describe what exists now; mark planned work as planned.
- One home per topic: decisions in ARCHITECTURE, plans in BUILD-PLAN, process in SECURE-SDLC. Link
  instead of copying.
- Update the "Updated" date and the facts when code changes. Delete a document when it stops being
  true rather than keeping it as history.
- Keep the Vietnamese and English versions in step; add both language links at the top of each pair.
