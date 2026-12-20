# SBOM and licence information request — LibreOffice 26.8.3 (packages 26.8.3.1-1) Linux 6-package set

**Tiếng Việt:** [SBOM-REQUEST.vi.md](SBOM-REQUEST.vi.md)

**Updated:** 2026-12-20. **Status:** draft request for TDF; **not sent** by this repository or its
automation. This is a request for factual component/licence information, not legal advice or a
legal opinion.

## 1. Context

We are preparing **PHO Docs**, an **independent, non-commercial prototype** (not a TDF product
and not yet publicly distributed). For a proof of concept we are evaluating bundling a small
LibreOffice Writer/LibreOfficeKit runtime extracted from the official LibreOffice **26.8.3**
Linux x86-64 `.deb` tarball (Debian package version **26.8.3.1-1**):

- Source tarball: `LibreOffice_26.8.3_Linux_x86-64_deb.tar.gz`
- SHA-256: `e7cd3538e85818ff9dd9bb65386769fde927011242aace5a144989f4000dcabf`
- BuildId observed: `861effc5289d539f15c4c18d1ba8579ffd78728b`
- Architecture: `amd64`; package version: `26.8.3.1-1`
- Method: hand-extracted with `dpkg-deb -x` into a local directory (not installed with `apt`; the
  extracted set is **not dependency-closed** because some host libraries and separate packages
  from the same tarball (`libobasis26.8-ooofonts`, `libobasis26.8-images`) are intentionally not
  bundled).

The six packages actually used:

- `libobasis26.8-core_26.8.3.1-1_amd64.deb`
- `libobasis26.8-en-us_26.8.3.1-1_amd64.deb`
- `libobasis26.8-libreofficekit-data_26.8.3.1-1_amd64.deb`
- `libobasis26.8-writer_26.8.3.1-1_amd64.deb`
- `libreoffice26.8_26.8.3.1-1_amd64.deb`
- `libreoffice26.8-ure_26.8.3.1-1_amd64.deb`

## 2. What we have already checked and changed locally

Our local technical audit is **not** an authoritative SBOM or legal review; these are the
changes in our experimental copy:

- Removed `program/libmysqlclo.so` (MariaDB Connector/C) and its MySQL SDBC component/registry
  registration (`services.rdb` component and `sdbc:mysql:mysqlc:*` node in `main.xcd`); excluded
  Connector/C from our draft notice/source scope.
- Removed `program/resource/common/fonts/opens___.ttf` (OpenSymbol) and instead bundled five
  unmodified OFL 1.1 fonts (Noto Sans Symbols 2, Noto Sans Symbols, Noto Sans Math, Noto Sans,
  STIXGeneral) with their licence files; LibreOffice runs application-font-only with
  `SAL_NON_APPLICATION_FONT_USE=1` and a local `pho-fonts.conf` (system fonts are neither used
  nor rejected in that mode).
- Stripped help third-party JS/CSS assets (FlexSearch, PrismJS, normalize.css, Paginathing,
  polyfills), the BeanShell sample scripts under `share/Scripts/beanshell/`, and
  `share/numbertext/{hr,sh,sr}.sor` whose headers conflicted with the `LICENSE` entry.
- Gallery/media, JPEG/PNG image assets and the remaining package contents are still present; we
  have not assumed they are notice-free or unnecessary.
- We prepared **draft** local filtered notice/licence/source-offer files from the actual set;
  they still need authoritative component and legal review. We are **not** claiming the export
  or licence gate is clean.

## 3. Requests — please answer each numbered item

1. **SBOM / component manifest for these six packages.** Do you have a CycloneDX or SPDX
   document, or a table giving component name/version, licence, source URL, and whether each
   component is dynamically linked, statically embedded, or a data/script file? If TDF does not
   publish an official SBOM for this release, please point us to the official source
   tag/build manifest, licence inventory, or generation script we can use to build one
   ourselves for exactly these six packages.
2. **Static/embedded component confirmation.** We cannot reliably infer all statically embedded
   components from stripped binaries. We observed or suspect components such as libjpeg-turbo,
   libpng, libtiff, expat, libeot, Zstd, Hyphen, MyThes, Numbertext, OpenSSL 3.5.9, libcmis,
   and the removed connector; please confirm their exact embedded versions and source identity,
   and include any components we did not name — we are **not** asserting that TDF omitted any
   legal notice.
3. **Filtered NOTICE and licence/source-offer guidance for the actual set.** We have a draft
   filtered `NOTICE`, third-party licence text collection, and source-offer checklist covering
   the families that remain in our copy (LGPL, MPL, CPL, BSD, ICU, Apache, OpenLDAP, etc.;
   CC-BY-SA was removed with `hr.sor`/`sh.sor`/`sr.sor` if that is correct). Please provide the
   authoritative filtered NOTICE/licence texts and source-offer wording or locations for the
   six-package set, or confirm the correct attribution/notice/source-offer practice for a
   non-commercial preview redistribution. This is a factual/licence-compliance request, not a
   request for legal advice.
4. **Contact channel and response format.** Which official TDF address, issue tracker, or
   process should receive this request, and in what format would you prefer the response
   (e.g. email, SPDX/CycloneDX attachment, public issue/mailing-list reply)? Contact to use:
   `[TDF official contact channel — verify before sending]`. We will verify the official channel
   before sending; this draft has not been sent anywhere.

## 4. Email draft (plain text, ready to adapt)

```text
To: [TDF official contact channel — verify before sending]
From: [Sender name / reply-to]
Date: [Date]
Subject: Request: SBOM / licence-completeness info for LibreOffice 26.8.3 Linux deb packages

Hello TDF team,

I am working on PHO Docs, an independent non-commercial prototype (not a TDF product and
not yet publicly distributed). We are evaluating a small Writer/LibreOfficeKit runtime
extracted from LibreOffice 26.8.3 Linux x86-64 (deb package version 26.8.3.1-1):
LibreOffice_26.8.3_Linux_x86-64_deb.tar.gz
SHA-256 e7cd3538e85818ff9dd9bb65386769fde927011242aace5a144989f4000dcabf.

We use six packages extracted with dpkg-deb -x (not apt-installed):
libobasis26.8-core, libobasis26.8-en-us, libobasis26.8-libreofficekit-data,
libobasis26.8-writer, libreoffice26.8, libreoffice26.8-ure, all version 26.8.3.1-1,
architecture amd64.

Locally we removed libmysqlclo.so (MariaDB Connector/C) + MySQL SDBC registration,
removed opens___.ttf (OpenSymbol) and bundle five OFL 1.1 fonts with local config,
and stripped help JS/CSS, BeanShell sample scripts, and three numbertext .sor files.
We are not claiming our licence gate is clean.

Could you please help with these factual questions?
1. Is there an SBOM/component manifest (CycloneDX/SPDX or a table with component,
   version, licence, source URL, dynamic/static/file) for these six packages? If no
   official SBOM exists, what official source manifest or generation script should we
   use to build one?
2. Can you confirm the statically embedded components and versions (for example
   libjpeg-turbo, libpng, libtiff, expat, libeot, Zstd, Hyphen, MyThes, Numbertext,
   OpenSSL 3.5.9, libcmis, connector, and any we missed)? We are not alleging missing
   notices.
3. What filtered NOTICE, third-party licence texts, and source-offer wording/locations
   should be used for the actual six-package set for a non-commercial preview?
4. Which official channel and format do you prefer for this request and response?
   Please verify/redirect this draft to the right public contact if needed.

This is a request for information, not legal advice and not a legal opinion. Thank you.
[Sender name / date]
```
