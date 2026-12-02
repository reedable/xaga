# Distribution license inputs

See [dependency distribution material](../docs/development/dependency_licenses.md)
for generation, supplement identities, and verification.

The standard license texts are preserved from these exact installed packages:

| File                      | Package input      | Original file    |
| ------------------------- | ------------------ | ---------------- |
| `licenses/MPL-2.0.txt`    | `avif-parse` 2.1.0 | `LICENSE`        |
| `licenses/Apache-2.0.txt` | `bitreader` 0.3.11 | `LICENSE-APACHE` |

The texts were retrieved from these packages; the source references are
[avif-parse 2.1.0](https://crates.io/crates/avif-parse/2.1.0) and
[bitreader 0.3.11](https://crates.io/crates/bitreader/0.3.11).
These standard texts supplement declarations of the same license when a
package omits the full text. Existing component-specific notices are still
preserved. Matching MPL source includes all original source headers.

AVIF validation uses `libavif-sys` 0.18.0 (libavif 1.4.2) and `libaom-sys`
0.18.1 (libaom 3.15.3), built from their packaged source with the AOM codec.
Both declare BSD-2-Clause. Preserve their wrapper and vendored library notices,
including libaom's `vendor/PATENTS` (Alliance for Open Media Patent License 1.0).
The notice collector includes patent license files alongside copyright licenses.

`notices/qrcode-generator-2.0.4.txt` preserves the copyright, MIT declaration,
and trademark attribution from the first 17 lines of the installed
`qrcode-generator` 2.0.4 `dist/qrcode.js`. Its standard MIT permission and
warranty clauses are copied from the installed React license, excluding the
React copyright. `supplements.json` pins this notice to the complete installed
qrcode-generator package content and records its provenance. The package's
registry integrity and resolved download are recorded separately in the
shipped inventory.

Additional component notices under `notices/` preserve upstream license files
from the exact revisions recorded in the installed Cargo packages. Each entry
in `supplements.json` records its immutable provenance and installed content
identity.

The ONNX Runtime notices preserve the available upstream 1.18.1 license and
third-party notice files. `DISTRIBUTION.txt` records the exact Pyke archive hash,
its missing licensing and build provenance, upstream source references, and
the limits of verified correspondence between those sources and the binary.
The owner directed this explicit disclosure instead of requiring a new
licensing statement from the publisher.

`notices/lliwio-css-0.0.5.txt` records the copyright owner's authorization to
include the proprietary lliwio-css component in Xaga while retaining all rights
reserved. Its `LicenseRef-Reedable-Lliwio-All-Rights-Reserved` declaration is
scoped to the content-pinned package and explicit `copyright-owner`
distribution permission in `supplements.json`. It does not change the licensing
of other dependencies or grant a standalone license to lliwio-css recipients.
