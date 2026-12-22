# Fluent UI System Icons notice

PHO Docs uses selected SVG icons from Microsoft Fluent UI System Icons:
- Source: https://github.com/microsoft/fluentui-system-icons
- Pinned commit: acc9fdaa5aa29883ff9acf9b5c944c18d2eb7331
- License: MIT (full text in `LICENSE-MIT`; Copyright (c) 2020 Microsoft Corporation)
- Scope: generic UI icons only (24 px regular, filled and color), mapped to PHO Docs `UiIcon` in `manifest.json`; no Microsoft logos, brand marks, fonts (Segoe Fluent Icons/Segoe MDL2 Assets) or screenshots are included.
- Regular and filled files are unmodified source SVGs; SHA-256 recorded in `manifest.json`. Color files are source SVGs with `class="fixed"` added to the root `<svg>` element so the pinned craft-ui SVG renderer keeps their original colours; the unmodified source hash is recorded as `source_sha256` and the stored file hash as `sha256`.
