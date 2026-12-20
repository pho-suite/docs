# PHO Docs

**Updated:** 2026-12-20.

Word processor prototype for PHO Suite (LibreOffice core, Rust UI). The P1 Rust shell opens with
Backstage, ribbon frame, status bar, theme and English/Vietnamese UI; P2 bridge slices add the
protocol, supervisor, hardened C++ LOK bridge (profile config, `.uno:*` allowlist, open/tile/
input/save/PDF in the session dir). The Rust document engine/UI integration is not connected yet,
and the P0 final SBOM/legal review is deferred with its blockers open (see
`docs/P0-SPIKE.en.md` §7.1); P0 Go is not claimed.

Run (Linux, Rust 1.98+): `cargo run -p pho-docs`. Gates: `./scripts/security-check.sh` runs UI
guards, MSRV check, fmt, clippy, tests and `cargo deny check`.

Plan: [BUILD-PLAN.en.md](docs/BUILD-PLAN.en.md) ([Tiếng Việt](docs/BUILD-PLAN.vi.md)).
Process: [Secure SDLC and AgentDLC](docs/SECURE-SDLC.en.md) ([Tiếng Việt](docs/SECURE-SDLC.vi.md)).
Docs map: [docs/README.md](docs/README.md). Naming record: [docs/feature-names.md](docs/feature-names.md).
Security policy: [SECURITY.md](SECURITY.md).

## License

MIT or Apache-2.0, at your option. See [LICENSE-MIT](LICENSE-MIT), [LICENSE-APACHE](LICENSE-APACHE)
and [NOTICE](NOTICE).
