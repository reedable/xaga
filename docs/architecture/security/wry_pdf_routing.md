# Wry download response routing

Xaga's workspace pins its Wry override to revision
`529eac8e66b2e0449c9541cc395a64c0b8aede8c` of the `reedable/wry` fork. The
package version is `0.57.0+patch.2`.

The revision also carries upstream commit
[66cdfa1d](https://github.com/tauri-apps/wry/commit/66cdfa1d76265cd9a5b1773087d7eec98918adc5),
which Wry released in 0.57.1. Without it, Wry activates the app for every web view it
creates, so each hidden window that cleans a Feed or loads an article could bring Xaga to
the front. With it, Wry activates the app only for a web view that is visible and focused.
Tauri does not tell Wry that a window is hidden, so Xaga also builds its hidden loader and
processor windows with `.focused(false)`.

## Build features

Wry's default-off `macos-download-pdf` feature changes the macOS navigation
response policy. Xaga's default-enabled `wry-pdf-downloads` feature forwards to it
through a macOS-targeted direct dependency. Tauri uses the same resolved Wry
package; no Tauri source modifications are involved.

Xaga connects article downloads to the shared staging pipeline with `PdfValidator`.
There is no preliminary reqwest PDF request. Main and settings windows reject
downloads; article loaders select the PDF consumer before HTML capture and the
image consumer during favicon capture.

Model acquisition uses the same loader lifecycle with a native WebKit direct
download adapter. It does not navigate model responses or depend on Wry's MIME
response-routing override. The Wry pin above remains the PDF and attachment
routing patch. See [model acquisition](embedding_model_trust.md#webkit-acquisition-and-installation).

## Persistence and presentation

Validated PDF bytes are committed through the library writer to
`pdfs/{url_hash12(normalize_url(source_url))}.pdf`. The source URL, rather than a
redirect destination, defines identity. One normalized URL has one Markdown
identity record. If `entries/{hash12}.md` already exists, it takes precedence:
it may contain richer feed metadata and user-authored state, so the PDF writer
preserves it and does not create a competing companion. Otherwise, the writer
first creates an Entry-format, frontmatter-only identity companion at
`pdfs/{hash12}.md`. It records the normalized source URL so a future migration
can reverse the otherwise one-way filename; its initial title is that URL. The
PDF companion-file loader validates that the URL is normalized HTTP(S), hashes back to the
companion's stem, and has an empty body. These operations share the entry's
writer lane. A successful HTML save removes the PDF, retaining a selected
Markdown source under `pdfs/` and deleting a companion only when a canonical
Entry is the selected source. A
failed PDF validation leaves all previous files intact.

Local lookup precedes article ingestion. Stored PDFs are size-bounded and their
signature is rechecked before use. Explicit refresh bypasses local lookup.
New downloads require a writable library; cached files remain readable in a
read-only library. If a URL has no Entry, URL-based lookup can still open a
validated legacy PDF at the URL's derived filename. An existing Entry must
carry a valid reference. Entry discovery includes companions under `pdfs/`, with
canonical Entry precedence and saved-ID validation. Recovery indexes metadata-only
PDF Entries for browsing and computes an Entry vector from their title or
source URL. See [persisted entity identity](../library/persisted_entity_identity.md).

The General setting **Show PDFs in the reading pane** controls presentation.
It is off by default (`inline_pdf_reader` defaults to `false`). When enabled, the frontend displays validated bytes through a local Blob URL.
Otherwise, `open_stored_pdf` resolves and validates the library file by Entry ID,
or by source URL when the renderer has no Entry, and asks the default
application to open it. This trusted command
does not accept a caller-supplied filesystem path. The setting does not change
the remote retrieval path.

PDF acceptance requires a `%PDF-` prefix and a maximum size of 64 MiB. This is a
format check, not proof that a PDF parser can process the document safely.
Download staging is removed on completion, cancellation, and window cleanup.
The loader deadline bounds waiting; the disk-size monitor samples every 50 ms
and can overshoot between checks. WebKit downloads retain the loader's proxy
and session configuration. The `max_redirects` setting limits redirects before a
PDF response as it does before a page; the proxy still enforces destination policy
on each connection. See [the loader redirect cap](fetching_remote_content.md#loader-redirect-cap).

## Policy

On macOS, an HTTP response with `Content-Disposition: attachment` is routed to
the download handler even if WebKit reports that its MIME type is displayable.
The disposition token is case-insensitive; a filename is optional and never
selects Xaga's staging path. Missing headers, `inline`, and other disposition
tokens do not force downloads. This rule does not require the PDF feature.
It still requires a download handler, and the consumer validates the bytes.

Responses WebKit cannot display are downloaded when a handler exists. With
`macos-download-pdf` enabled on macOS, a displayable response also becomes a
download when a handler exists and all of these conditions hold:

- Main-frame response.
- HTTP or HTTPS response URL.
- MIME type `application/pdf`, case-insensitive, ignoring MIME parameters.

The PDF predicate does not use URL extensions. Missing MIME or URL does not
match. Local Blob/file URLs and displayable subframes without an attachment
header retain their normal policy. The feature is build-wide and includes
visible loaders; it does not select windows by label. Applications must reject
downloads where they have no resource consumer.

MIME is only a routing hint. Wry does not validate PDF bytes or choose Xaga's
storage layout. The consumer assigns temporary storage, validates the bytes,
and persists accepted output through the library writer.

## Native verification

`src-tauri/tests/resource_download_webview.rs` serves controlled resources
through a local proxy using a reserved external hostname. Its cases are `icon`,
`pdf`, `invalid-pdf`, `favicon-pdf`, `html`, and `blob-pdf`. Run each in a macOS
GUI session:

```sh
XAGA_DOWNLOAD_SMOKE_CASE=pdf cargo test -p xaga --test resource_download_webview --features wry-pdf-downloads --locked --offline
```

The download cases verify redirect delivery, one retrieval of the final resource,
retained staging paths when the callback returns no path, injected validation,
and cleanup. The PDF fixture is a one-page PDF; the invalid fixture is labelled
PDF but fails the signature validator. The test uses the production validator with the current
`%PDF-` signature check; it does not establish parser safety.
The `favicon-pdf` case assigns that PDF response to the favicon consumer and
verifies rejection by image validation rather than acceptance by the PDF consumer.

The `image-attachment` and `malformed-image-attachment` cases serve complete
and truncated PNG bytes with `Content-Disposition: attachment` after a redirect.
Both must reach the image validator and remove staging; only the complete PNG
is accepted. The native suite includes both cases. WebKit on macOS 27.2.1
reports these responses as displayable and renders them if the response policy
uses only `canShowMIMEType`; the explicit attachment check prevents that route.

The rendering cases check HTML document and local PDF iframe load signals with
no download callback. They do not visually inspect PDF pixels or establish
all bundled application behaviors. The proxy fixture verifies routing through
a configured proxy; forbidden-destination enforcement is covered separately.

Wry's `response_policy.rs` includes predicate and decision unit tests, with
feature-enabled and feature-disabled builds covering the compile-time feature selection.
