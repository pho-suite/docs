<h1>
  <img alt="PHO Docs" src="assets/brand/pho-docs-animated.svg" width="220">
</h1>

**Updated:** 2026-12-23.

Word processor prototype for PHO Suite (LibreOffice core, Rust UI). The clean-room Office-style
shell currently opens per-document windows with Backstage, ribbon, status bar, clean-room tiles with full-document scrolling and a bounded viewport cache,
find/replace, table/picture insertion, layout orientation/size, Ruler, command search, persisted
QAT/recent/pinned preferences, local sample gallery, local Version History snapshots, AutoSave
indicator/toggle, Read/Focus views and local Options pages, vertical ruler, selection mini toolbar, plain-text Paste options, Word Count
dialog, basic Font/Paragraph dialog, bounded read-only Outline/Draft views; P2/P3 slices
provide the protocol, supervisor, hardened C++ LOK bridge, Rust engine and recovery/restart flow.
The owner target is clean-room 1:1 Word parity in layout/interaction/detail/flow with a fixed
reference environment (not yet achieved; plan/acceptance in `docs/UI-PLAN.en.md` §8). The UI-first
new Office look slice adds five Office themes (Use system setting/White/Dark Gray/Black/Colorful),
*Never change the document page color*, Ribbon Display Options, and pinned MIT Fluent UI System
Icons (manifest/license/check gate; no Microsoft fonts/logos/screenshots). P0.1 fidelity
baseline: `fixtures/doc-fidelity/` (12 original files, 5 groups) and `scripts/fidelity-check.py`
pass 12/12 with golden page checks and negative tests. The P0 final SBOM/legal review is deferred
with its blockers open (see `docs/P0-SPIKE.en.md` §7.1); P0 Go is not claimed.

Run (Linux, Rust 1.98+): `cargo run -p pho-docs`. Gates: `./scripts/security-check.sh` runs UI
guards, MSRV check, fmt, clippy, tests and `cargo deny check`.

Plan: [BUILD-PLAN.en.md](docs/BUILD-PLAN.en.md) ([Tiếng Việt](docs/BUILD-PLAN.vi.md)).
Process: [Secure SDLC and AgentDLC](docs/SECURE-SDLC.en.md) ([Tiếng Việt](docs/SECURE-SDLC.vi.md)).
Docs map: [docs/README.md](docs/README.md). Naming record: [docs/feature-names.md](docs/feature-names.md).
Performance/a11y baseline: [docs/PERF.en.md](docs/PERF.en.md) ([Tiếng Việt](docs/PERF.vi.md)).
Visual polish + fixed reference protocol: [docs/DESIGN-POLISH.en.md](docs/DESIGN-POLISH.en.md).
Backend decision (Option A bounded spike, recorded 2026-12-21): [docs/BACKEND-DECISION.en.md](docs/BACKEND-DECISION.en.md).
Fidelity corpus harness: `python3 scripts/fidelity-check.py` ([README](fixtures/doc-fidelity/README.md)).
Fluent UI System Icons provenance/license: `crates/ui-egui/icons/fluent/` (`manifest.json`, `LICENSE-MIT`, `NOTICE.md`); gate `python3 scripts/check-icons.py`. Brand logo: `assets/brand/pho-docs.svg` (static app icon), `pho-docs-animated.svg` (README) and rasterised `pho-docs-256.png` from the original PHO Suite logo set; in-app mark and window icon use the static logo.
Security policy: [SECURITY.md](SECURITY.md).

## License

MIT or Apache-2.0, at your option. See [LICENSE-MIT](LICENSE-MIT), [LICENSE-APACHE](LICENSE-APACHE)
and [NOTICE](NOTICE).
