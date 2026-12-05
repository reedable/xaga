# Dependency distribution material

Every bundled application carries third-party notices, selected license terms,
and matching MPL-covered source under
`Xaga.app/Contents/Resources/resources/compliance/`. Xaga's proprietary terms
exclude these third-party materials.

## Inventory and generation

`npm run ui:build` records the npm package directories contributing modules to
the Vite output in `target/compliance/frontend.json`. Package roots come from
`package-lock.json`, including packages with nested `package.json` files.
`scripts/license-materials.mjs` reads those installed package versions and
lockfile integrity records. It also walks normal dependencies from the Xaga
package in locked, target-filtered Cargo metadata. This conservatively includes
proc-macro and feature-unified inputs; it does not claim that every inventoried
Rust package contributes executable instructions after linker elimination.

Tauri's `beforeBundleCommand` runs `npm run licenses:generate` after compilation
and before copying resources. This ordering makes downloaded native build
inputs available for inspection. The release job clears the cached release
artifacts for `ort-sys` before compiling if the reviewed ONNX Runtime directory
is missing. Cargo can then rerun the build script to download and verify the
archive on runners that restored compiled dependencies. The tracked `.gitkeep`
keeps the resource directory present during compilation. It contains no
compliance material and cannot satisfy the package gate. Fetch locked Cargo sources before building on
a fresh machine. Generation currently supports `aarch64-apple-darwin`; adding a
target requires reviewing that target's native inputs and package inspection.

Each component records its resolved version, registry or Git identity, installed
file-content identity, declared license expression, selected alternatives,
notice paths, and any supplied source directory. SPDX `AND` retains all
obligations; `OR` prefers an offered Apache-2.0 alternative and otherwise keeps
the first supported alternative. Standard Apache-2.0 and MPL-2.0 texts are
supplied from the versioned inputs recorded in `compliance/README.md`. Unsupported
expressions, missing license declarations without a reviewed supplement, missing
notice files, stale reviewed supplements, and unrecorded native distributions
fail generation. The pinned Pyke archive uses
`Unknown` to disclose missing publisher terms
and binary provenance. Its preserved upstream notices and source references
identify what is known and what has not been verified. This label supplies no
license grant. Package verification requires the disclosure to be present. All discovered
license, copying, copyright, attribution, and notice files are preserved,
including nested vendored notices. License-file collection is a mechanical
check; review the preserved files and record any distribution uncertainty explicitly
when adding or updating a distribution input.

MPL source is copied from the exact installed package, including local
modifications and existing source headers. Recipients receive these files in
`sources/`, with `SOURCE-INSTRUCTIONS.txt` and the applicable notices. This
avoids depending on continued availability of an upstream download. The bundled
EasyPrivacy snapshot retains its existing attribution and share-alike license.
The AVIF fixture attribution is included conservatively even though ordinary
production builds exclude test-only fixture bytes. Rust toolchain notices are
also included, and the inventory fingerprints the target's standard-library
archives so replacements at the same compiler version invalidate the baseline.

## Reviewed supplements

`compliance/supplements.json` supplies missing upstream license material and
records native distributions downloaded outside Cargo or npm. Store the exact
upstream texts under `compliance/`, with immutable source references and their
retrieval provenance. Do not infer a license from another package's terms.

A `components` record contains:

- `id`: `cargo:name@version` or `npm:name@version`.
- `content`: the installed directory identity from `contentIdentity` in
  `scripts/license-materials.mjs`.
- `license`: a reviewed declaration when the package omits its declaration.
- `notices`: repository-relative paths to the required distribution material.

The proprietary `@reedable/lliwio-css` component uses
`LicenseRef-Reedable-Lliwio-All-Rights-Reserved`. Its content-pinned supplement
must include `distributionPermission: "copyright-owner"` and the owner's
distribution notice. This exception permits inclusion in Xaga while retaining
all rights reserved; it grants no standalone redistribution license and does
not apply to other packages. Changed package content requires a new review.

A `native` record contains `id`, `version`, `directory`, `content`, `source`,
`license`, and `notices`. `directory` identifies the actual extracted build
input, supports `${HOME}`, and must match the reviewed `content` identity.
`source` must identify the immutable archive or source revision, including its
checksum. For native MPL-covered code, also provide `coveredSourceDirectory`
and its reviewed `sourceContent` identity; binary archives cannot serve as
source. In particular, ONNX Runtime needs its matching upstream license and
third-party notices, not only the `ort-sys` crate's license. Review every native
archive and its bundled dependencies before adding a record.

A failed generation writes all collected unresolved components to
`target/compliance/unresolved.json` and removes the incomplete generated material, retaining only the empty
directory marker.
Resolve missing distribution material by preserving available upstream evidence
and explicitly disclosing undeclared publisher terms. A missing publisher
license is recorded transparently in the packaged notices. Publishers need not
issue a new licensing statement for this process.

## Final-package release gate

Sealing inspects both the app tar archive and a read-only mounted DMG. It
compares their compliance files with the generated material and binds a passing
`compliance.json` record to both final asset SHA-256 hashes and the prepared
commit. Publication reopens both containers and verifies their retained record
before any branch/tag push, draft creation, or asset upload. The draft contains
`release.json`, `compliance.json`, and both binary assets. Publication remains a
manual action.

Automatic baseline lookup considers published releases across all release
branches, ordered by publication date, with the same target and channel (`rc`
or `release`). A baseline must carry a passing record identifying those
published assets' GitHub SHA-256 digests. Drafts, missing records, failed checks,
other targets, and other channels cannot advance it. API failures block the
check rather than masquerading as a missing baseline.

A missing baseline, changed inventory, or changed verifier implementation runs
the full semantic material check. An unchanged inventory skips that full check;
both final packages must still match the verified compliance-file manifest on
every release. Missing or changed notices block publication even if all
resolved dependency versions remain unchanged. A failed check never writes to
a published baseline.

To intentionally change notices with an unchanged inventory, run the full check
on the exact retained final package before publication:

```sh
RELEASE_PACKAGE=/absolute/path/to/release-package npm run licenses:verify
```

This manual command needs macOS disk-image mounting but no baseline lookup or
GitHub access. It writes a replacement passing record only after both packages
pass. Repackaging changes asset hashes: regenerate the sealed release identity
and check the new exact assets; do not reuse a record from another build.

## Verification

```sh
node --test scripts/license-materials.test.mjs scripts/release-compliance.test.mjs scripts/release-workflow.test.mjs
XAGA_TEST_DISK_IMAGE=1 node --test --test-name-pattern='real disk image' scripts/release-compliance.test.mjs
```

The ordinary tests exercise inventory identity, license resolution, MPL source
preservation, baseline selection, artifact binding, missing notices, manual
checks, and publication recovery. The opt-in macOS check creates and mounts real
temporary disk images and verifies that removing a notice fails inspection.
Synthetic fixtures establish the gate behavior; they do not establish that an
actual Xaga release has a complete, legally adequate dependency inventory.
Verify real final release packages and retain their passing record before
external distribution.
