# Original generated-PDF completion fixtures

The three `native-*.pdf` files are exact synthetic Writer export outputs
from the P0.3d strict fidelity corpus with pinned LibreOffice 26.8.3.1,
build `861effc5289d539f15c4c18d1ba8579ffd78728b`. Their input files are the
project's original `fixtures/doc-fidelity/basic-text.odt`, `tables.odt` and
`sections-layout.odt`. The source corpus passed its prior native gate. No
external template, user document or protected asset is included.

| File | SHA-256 |
|---|---|
| native-simple.pdf | 5d9d70196684be5ba18f2fae0fded2559c30576369a10bddc162cf57bcb29eba |
| native-tables.pdf | 79e634d4d33c602aeb104a66311fbb271361538182020b0e3cafeb276da0d404 |
| native-sections.pdf | cd54287ae3668a4c14c864a5ed8c4403002a2d981edf092052d1b5257b5f03d7 |
| fake-simple.pdf | e7e96ab239c8f1d9590bc2f562e23ff55bb032ba0ba40ca97102933328b534b7 |

`fake-simple.pdf` is a deterministic original one-page blank PDF with four
plain objects and a normal classic cross-reference table. The fake bridge
embeds these exact bytes so its private executable is self-contained.
These fixtures test the fresh generated-output completion envelope only,
not complete PDF semantics, arbitrary PDF import, or a PDF sanitizer.
