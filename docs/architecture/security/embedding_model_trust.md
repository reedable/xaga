# Embedding model content trust

How Xaga verifies the embedding model it downloads and loads, and which assumptions remain after verification. [Fetching remote content](fetching_remote_content.md) covers destination restrictions and resource limits. This document covers expected hashes, their origin, and dependence on the publisher and distributed app.

Code: the pinned manifest, `ModelFile::verify_download`, `ModelInstallation`,
and load-time `read_verified_model_files` in
`crates/xaga-core/src/embeddings/model.rs`. The desktop's `ModelValidator` retains
accepted file staging for the installer. Verified complete sets are installed
through `fs::replace_dir_atomic`.

## What verification establishes

Every completed download is hashed incrementally from its staged file and compared with expected values
compiled into the binary. The download URL selects an immutable revision. Every
later load hashes the installed bytes again before fastembed or ONNX Runtime
receives them.

These checks depend on the expected values being trustworthy and on the app
binary containing the intended manifest. They establish that the bytes match a
chosen artifact; they do not establish that the artifact is harmless.

## The chain of trust

1. **Downloaded and installed bytes are checked against the manifest.** Download
   computes SHA-256 before committing its staging directory. A mismatch rejects
   installation and deletes staging. Load reads each installed file once and
   checks those same bytes before constructing fastembed. A load mismatch
   preserves installed files and neither initiates nor offers a download. The
   pinned revision means a remote `main` update is not an explanation for a
   mismatch.
2. **Expected hashes were compared before recording.** For `model.onnx`, the
   Hugging Face Git-LFS SHA-256 was compared with local hashes of two separate
   downloads at different times. The small non-LFS files have no published
   SHA-256, so their values came from the two local downloads. Agreement provides
   evidence against tampering affecting only one observation. It does not exclude
   an attacker controlling all of those observations consistently.
3. **The observations used one machine and network environment.** Both downloads
   and the API request used TLS from one machine. A persistent compromise of its
   network or trusted certificate authorities could produce matching false data.
   A genuinely independent network path would provide additional evidence; it
   was not used.
4. **The artifact still depends on its publisher, Qdrant.** Matching bytes remain
   whatever Qdrant uploaded. There is no cryptographic attestation that its ONNX
   conversion of `sentence-transformers/all-MiniLM-L6-v2` is faithful or safe, and
   no independent publisher of hashes for this artifact. Its use as fastembed’s
   default source, unchanged since mid-2025 and widely consumed, provides
   reputational evidence rather than independent verification.
5. **The claimed conversion from upstream has not been reproduced.** Reproducing
   the ONNX export would replace dependence on Qdrant’s conversion with dependence
   on upstream weights and the conversion tools.
6. **The checksums depend on the distributed app.** Someone able to replace the
   app binary can replace its manifest too. Authenticating that binary requires
   the code-signing and distribution process. The project has not established
   protection against a modified build shipping rewritten checksums. Repository
   users also depend on the integrity of Git history.

## What the behavior check proves

The recorded artifact produced normalized 384-dimensional output when loaded.
This demonstrates function, not safety. With the hash checks, subsequent loads
pass the same selected bytes to the model parser, preventing undetected changes
by the server or after installation. The parser still has to handle that
artifact safely.

## Load-time verification cost

Measured 2026-10-18 on arm64 macOS 27.0.1 with an optimized build. Hashing the
complete installed 91,102,069-byte model set took a median 258.50 ms across 21
samples (257.91–259.65 ms). Files were read before timing because model loading
already materializes those bytes; the measurement isolates the SHA-256 work added
by load-time verification and excludes disk reads and ONNX initialization. Re-run
`measure_installed_model_hashing` in release mode when the model set or hashing
implementation changes.

## Download consent and startup

After the library startup gate permits initialization, Xaga checks the model files locally. A set with any required file missing is treated as missing. Xaga offers a download when launch prompts are enabled. Declining saves the preference, which can be re-enabled in Settings. The main window also offers a manual download when prompts are disabled.

Each download or retry requires confirmation. The prompt names Hugging Face, the approximate 91 MB download, local execution, unavailable features, and disclosure of the request IP address and timing. The account resource right is held across download and installation. Another process holding the right or a failed download leaves the user able to choose a later retry. One process accepts only one request at a time.

The desktop and frontend share the embedding startup status. Missing, downloading, and download failure states leave file-backed workflows available. Once installation completes, Xaga initializes the model and database in the same session. Read-write instances start the writer service. Read-only instances initialize a query model with a read-only database handle. Only successful initialization makes semantic search and related items available.

## WebKit acquisition and installation

The native model request purpose carries a compiled `ModelFile`. The article
loader creates its normal isolated, nonpersistent WebKit view and scoped proxy,
without publisher JavaScript or the article capture script. A native adapter
calls `WKWebView.startDownloadUsingRequest`, rather than navigating to the model
URL. Model JSON, redirect bodies and HTTP errors never become page documents.
No Wry response-policy change is needed for this route.

Initial and redirected URLs are checked before connecting using the scoped
proxy's destination policy, including its current HTTP and CONNECT-port settings.
DNS checks run off the main thread. The proxy checks again and pins the actual
connection. Each file has a fifteen-minute loader deadline. The 256 MiB validation
limit and fifty-millisecond disk-size monitor remain; this is sampled monitoring,
not a pre-write quota. Native progress provides received bytes and an optional
total. Unknown totals produce indeterminate progress.

After native completion, checksum validation runs away from the UI thread and
returns the owned temporary file. The installer copies each validated file into
private staging on the model destination filesystem, then revalidates the full
copied set before committing. An existing complete installation is retained.
The account lease covers transfer and installation, including any blocking copy
or commit still finishing after async cancellation. Normal failures, timeouts
and cancellation release loader staging and the native download. Process crashes
can leave temporary remnants; automatic crash cleanup is not implemented.

`embedding:startup-changed` carries one `EmbeddingStartupStatus` through
`DomainEvent` and the shared Tauri event handler. The command snapshot returns
the same status for late subscribers. Frontend availability consumers use a
state-only projection of that snapshot; byte progress updates only the progress
consumer. Downloading, validating, installing,
initializing, available, download failure, lock contention and initialization
failure are distinct states. Error details remain visible in the main window. Download failures retain the
loader attempt ID and open the existing loading-diagnostics dialog from
**Details → Download diagnostics**. The model becomes available only after the query model or writer service starts.

Run `cargo test -p xaga --test model_download_webview --locked` in a macOS desktop
session. A reserved external-hostname fixture verifies that the native direct
download actually reaches its configured proxy. Its pinned `config.json` fixture is stored as `model-config.bin` to
preserve the exact manifest bytes through repository formatting. Controlled
responses cover JSON acquisition, initial and redirect User-Agent observations,
checksum rejection, HTTP failure, destination refusal before connection, known
and unknown progress totals, timeout, cancellation and cleanup. The view retains
no remote document URL. Core tests separately cover complete-set installation,
interruption, tampering, validation size limits and preservation of an existing
installation. Browser tests cover confirmation, retry, contention, visible
progress, separate validation/installation states, startup failure and readiness.

For an optional live HTTPS check, run
`XAGA_MODEL_LIVE_PROBE=1 cargo test -p xaga --test model_download_webview --locked`.
It downloads only the pinned 650-byte JSON companion through the production
proxy and WebKit, verifies its checksum, and removes staging without installing
a model. It does not fetch the ONNX weights or establish the remote TLS
fingerprint. A failed native probe also runs a reqwest control through the same
proxy to help distinguish failures.

## Installed checksum failure

When all required files are present, Xaga verifies the bytes it passes to the model parser. A checksum mismatch blocks normal startup with an explanation. Xaga attempts to acquire the account resource right and rechecks the named manifest file under that right before removing it. A valid replacement is preserved. The blocking message reports removal, contention, or inability to confirm removal. The next launch treats a missing file as an incomplete set, even if another file in that set would also fail verification. It never starts a replacement download automatically.

Other model and database initialization failures leave embedding features unavailable while preserving the library's access mode.

## Origin of the pinned hashes

Values recorded on 2026-07-11:

- `MODEL_REVISION` = the repo's `main` sha from the HF API (`/api/models/{repo}`, lastModified 2025-06-09).
- `model.onnx` sha256 = the published Git-LFS oid from the HF tree API, which agreed with two independent fetches (an earlier download of `main` and a fresh fetch at the pinned revision).
- The four JSON files are plain git blobs (no LFS oid published); their sha256s were computed from the same two fetches, which agreed.
- The recorded set was checked by loading the embedder.

For a model upgrade, obtain and compare hashes using the same procedure, then update the manifest (`crates/xaga-core/src/embeddings/model.rs`) and this record together.

## Limits

- **The checksum does not prove parser safety.** onnxruntime parses the selected model natively. Checking its bytes does not establish that parsing them is safe.
- **Verification precedes loading.** The core loader leaves files untouched. Desktop startup coordinates invalid-file removal separately under the account resource right. The CLI may report the verification failure without applying desktop recovery policy.
