# Feature and product names

**Updated:** 2026-12-21. This file records the naming and clean-room check for names and assets
used by PHO Docs. It is a record of an engineering check, not legal advice.

## PHO Docs (display name)

- **Date:** 2026-12-20
- **Decision:** use **PHO Docs** as the display name and `pho-docs` as the technical id:
  **PHO** = Productivity – Human-AI Collaboration – Openness, **Docs** = the word processor.
  Technical ids: the `pho-docs` binary/app, `pho-docs-ui-egui` crate, app id `pho-docs`,
  `<state>/pho-docs/` state directory, and this documentation repository. The display name does
  not use "Office" or "Microsoft".
- **Why:** a plain descriptive name for a document editor, keeping the PHO suite prefix and
  leaving the LibreOffice core an implementation detail. It avoids copying a vendor name or product
  mark.
- **Rejected alternatives:** `PHOWord` / `PHOWriter` / `OfficeDocs` / `DocsOffice` (copy vendor
  naming or imply an association with Microsoft Office).

### Search performed

- **Not yet performed for "PHO Docs".** Before any public release, run exact-phrase web/trademark
  searches for "PHO Docs" / "PHO" and check the relevant trademark databases; this file records the
  result. Do not present the name as cleared.
- **Where used:** window title, Backstage, About/diagnostics later, README, docs, package metadata,
  notices and attribution.

## Clean-room UI and assets

- The layout and functional behaviour follow familiar word-processor patterns (Backstage, ribbon
  tabs, status bar, shortcuts), but **no Microsoft proprietary icons, logos, images, colours, fonts,
  themes, templates or strings** are copied or bundled.
- UI icons are original or come from an audited permissive source (with provenance in
  [`ATTRIBUTION.md`](../ATTRIBUTION.md) when assets are added). Colours and typography come from the pinned
  `craft-theme`/`craft-ui` implementation, not from vendor screenshots.
- The UI uses **PHO Docs** wording, not "Microsoft Office" or "Word", in the product name,
  window title, Backstage or visible controls. Compatibility statements such as "opens ODT,
  DOCX, RTF and TXT" describe formats without claiming vendor affiliation.
- Fonts follow decision A6: only audited bundled OFL 1.1/Apache-2.0 fonts (Noto/STIX baseline and
  future Office-compatible additions such as Selawik/Carlito/Liberation/Caladea after audit);
  never Microsoft proprietary or GPL/LGPL/AGPL fonts. The five P0 baseline fonts are cached, not
  shipped in this repository; P5 packages them with their licence texts and notices.
- The current UI uses egui panels/labels plus `craft-ui` `Button`/`Dialog` controls, `craft-theme`
  tokens and original text labels; it has no copied assets.
- **Updated 2026-12-21 (P4a):** the internal Word for Windows research pack (kept untracked outside
  the repo) is used only as a behavioural benchmark (Backstage/Ribbon/panes/dialogs/views); its
  screenshots, icons, images, logos, fonts and strings are not copied into code, docs or assets.
  New command labels ("Blank document", "Navigation Pane", "Styles Pane", "Page Break", "Print
  preview", etc.) are original descriptive UI strings in English/Vietnamese catalogs.
- **Updated 2026-12-21 (P4b1):** Insert Table/Picture, Layout Portrait/Landscape/A4/Letter/A5/
  Legal, Ruler, Subscript/Superscript, Formatting marks, Clear formatting and related parity
  labels are original descriptive UI strings in the English/Vietnamese catalogs; the structure
  follows public word-processor behaviour, without copying vendor assets, icons, screenshots or
  product names. Inserted pictures come only from a user-selected local file copied into the
  private session; no online image/stock fetch is implemented.

## Format names

ODT is the native format; DOCX, RTF and TXT are import/export compatibility formats. Format names
remain in compatibility statements, tests, file filters and documentation, not in the product
name. LibreOffice is the external processing engine and keeps its own MPL-2.0 and third-party
notices (see `NOTICE` and P0-SPIKE §7). Microsoft Office names, if mentioned in internal plans,
are references to the target UX only and must not appear as a claim of affiliation.

## Dependencies and attribution

Upstream `craft-*` crates are pinned from `storytold/craft-libs` and aliased `pho-*` in the
workspace where documented (`LIBRARIES.en.md`); their original names and licences remain recorded
in `Cargo.lock`, `NOTICE` and the release `THIRD-PARTY-LICENSES.txt` when packaging is added.
Storytold `egui`/`eframe` and `winit` forks remain MIT OR Apache-2.0 with their own provenance.


**Asset note (2026-12-21):** generic UI icons use pinned Fluent UI System Icons under the MIT License (A8 exception, `crates/ui-egui/icons/fluent/` with license/copyright/manifest/check); no Microsoft logo, brand-mark icon, screenshot or proprietary font (Segoe Fluent Icons/MDL2) is used, and the product remains PHO Docs.
