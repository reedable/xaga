# Fetching untrusted remote content

How Xaga secures the _network_ side of loading remote content — feeds, article pages, and PDFs. What happens to the bytes after they arrive (parsing, processing, the write into storage) is covered in the companion document, [handling_remote_content.md](handling_remote_content.md). Reading that content back and rendering it is a further boundary, covered in [handling_persisted_content.md](handling_persisted_content.md). Content the user supplies directly rather than fetches (OPML/bookmarks import) is covered in [handling_user_supplied_content.md](handling_user_supplied_content.md).

Code: `crates/xaga-core/src/network_proxy.rs` (the proxy), `src-tauri/src/article_loader.rs` (loader webview), `src-tauri/src/commands/articles.rs` (PDF persistence and presentation), `src-tauri/src/commands/feeds.rs` (feed fetch), `src-tauri/src/fetch_client.rs` (client factory), `src-tauri/src/lib.rs` (wiring).

## Network requirements

Three invariants govern every outbound request:

1. **Containment** — a fetch can only reach globally-routable addresses, no matter what URLs, redirects, or subresources an attacker supplies.
2. **Request metadata** — Xaga limits outgoing headers and persistent loader storage as described in [What a fetch discloses](#what-a-fetch-discloses) and [User-controllable trade-offs](#user-controllable-trade-offs).
3. **Bounded resources** — no response can exhaust the app's memory or stall it indefinitely.

## Threat model

The app fetches URLs it does not control: feed URLs entered by the user (or imported from OPML), article links found inside feeds, and every redirect and subresource those trigger. A hostile publisher can use any of these to aim requests at targets the app must never reach: `127.0.0.1`, LAN hosts (routers, printers, dev servers), link-local/cloud-metadata addresses.

A URL-string denylist cannot stop this:

- **DNS rebinding** — a hostname that looks public can resolve to a private address, or resolve publicly once for the check and privately again for the connection. The WKWebView does its own DNS resolution, so a check in the app never sees what the webview actually connects to.
- **Redirects** — the webview follows redirects inside its own network stack; the app never sees the intermediate URLs.
- **Subresources** — a public page can embed `<img src="http://192.168.1.1/…">` and the webview will fetch it.

## Main and settings network policy

`ui_network.rs` starts a separate scoped listener for each trusted UI window,
using the same proxy server and observer interface as the article loader. Its
policy rejects parsed HTTP and CONNECT requests before DNS or an upstream
connection. Each macOS UI window uses a separate WebKit data store, so its
proxy configuration does not replace a loader's configuration. Stores are
nonpersistent by default. The **Keep main window state between launches**
privacy preference selects a dedicated persistent store for the main window
at the next launch. Settings, the error console, and website loaders continue
to use their own stores. Disabling the preference stops using the dedicated
store on the next launch, which deletes it. See
[Clearing website data](#clearing-website-data). Local
application protocols, data images and Blob presentation do not use this proxy.
Application settings and library persistence remain native operations.
The Error Console uses this same UI construction policy. The measurements below
cover Main and Settings unless explicitly stated; sharing configuration does not
establish additional network enforcement evidence.

Development permits only the configured loopback development server host and
port, pinned to a loopback address. Bundled builds have no proxy exception.
Unrequested new windows and native downloads are rejected. The existing native
WebRTC and speculative-DNS restrictions remain applied before construction.

**Enforcement gap:** the native `ui_network_webview` test demonstrates that
WebKit bypasses this proxy for HTTP loopback image requests: both trusted
windows reach the test server directly. Consequently, the proxy must not yet be
regarded as a complete network boundary. Image-reference persistence must not
assume complete isolation. Reproduce the failing check with:

```sh
XAGA_VERIFY_LOOPBACK_ISOLATION=1 cargo test -p xaga --test ui_network_webview
```

That proxy-bypass fixture does not apply the bundled application's CSP. The
bundled policy separately restricts `img-src` to `'self' data:`: network image
URLs outside the app origin are refused by WebKit before a request reaches the
proxy. SVG scripts, stylesheets, and fonts are governed by their corresponding
CSP directives, not by `img-src` alone.

`node scripts/verify-svg-webview.mjs` exercises native macOS WebKit fixtures
with the exact CSP read from `tauri.conf.json`, separate main/settings UI data
stores, and deny-all proxies. It compares them with a no-CSP control and records
requests at a controlled loopback server as well as at each proxy. Tested SVG
cases include inline scripts and event handlers, external scripts/styles/fonts,
`image` and `xlink:href`, `use`, `feImage`, foreign-object HTML images, and CSS
images. HTTP and HTTPS image targets include loopback and `.invalid` hosts.
The protected fixtures produce CSP violations and no destination or proxy
requests; the control executes scripts and reaches loopback directly. Data-URI
SVGs used as HTML/CSS images load without requesting their external resources,
including in the no-CSP control.

The same probe runs the production Markdown sanitizer, image preparation, and
reading-pane HTML builder in an opaque-origin `allow-scripts` Blob iframe. A response
from the reading pane’s hash-pinned script confirms the frame is running. These checks
establish the tested rendering boundaries, not complete proxy routing, all SVG
features, or end-to-end behavior of the packaged application. They do not cover
top-level SVG acquisition in the article loader or other operating systems.

`cargo test -p xaga --test loader_loopback_webview --offline` probes HTTP
publisher HTML and top-level SVG with the production loader native configuration
and `article_loader.js` (image-only mode for SVG). A fixture proxy serves the
controlled publisher origin and forwards other requests to the production SSRF
proxy. The publisher responses supply no CSP, as a remote publisher is permitted
to do; the trusted UI CSP is not injected. The fixture retains the windows and
acknowledges capture IPC so requests can be observed independently of capture
completion; it is not an end-to-end persistence test.

On macOS WebKit, both fixtures reached `127.0.0.1` and `localhost` directly via
HTTP fetch, no-CORS fetch, XHR, images, scripts, stylesheet imports, child frames,
beacons, and WebSocket handshake requests. The top-level SVG also requested its
declarative image. These requests bypassed the configured proxy. A direct control
request through the production proxy was refused before reaching the destination.
Fetch and XHR read the local fixture response because that fixture explicitly
allowed CORS; this does not establish arbitrary cross-origin response readability.
HTTPS fetch attempts also opened direct TLS connections to the controlled local
listener; the listener does not serve TLS, so successful HTTPS requests were not
established. WebSocket handshake arrival does not establish a successful upgrade.

This diagnostic exits successfully when its controls and observations complete,
not when containment is proven. It covers an HTTP publisher origin, IPv4 loopback
and the localhost name, not HTTPS publisher origins, IPv6, address aliases,
redirects, all request classes, or other platforms. Loader loopback containment
therefore remains an enforcement gap.

Refusals that reach the proxy use the existing error sink with “Remote content
was blocked.” and a Details action. Diagnostics identify the window and target
host/port, not the originating article or DOM element. Requests already blocked
by CSP do not reach the proxy and do not produce a proxy notification.

## Containment: the network proxy’s SSRF policy

The network proxy supports SSRF and deny-all policies. Its SSRF policy moves name resolution _out_ of the client. Every consumer (webview or reqwest) is pointed at a local HTTP proxy on `127.0.0.1:<random port>` (bound at startup, `lib.rs`), and for each request the proxy:

1. **Rejects local names before DNS**, including `.local` (case-insensitive, with or without a trailing dot) and unqualified names. Otherwise **resolves** the target host itself (`validate_target`, `network_proxy.rs`) — on the blocking pool, so DNS never stalls a runtime worker. DNS names are made absolute to prevent search-domain expansion into `.local`; IP literals skip DNS. This prevents direct local-name requests from triggering mDNS and macOS's Local Network permission prompt before the address filter runs.
2. **Rejects** the request if _any_ resolved address is disallowed — not filtered to the allowed ones. A host publishing both a public and a private record is unreachable entirely, closing the "one good record smuggles the request past the check" hole.
3. **Dials the exact validated IP** (pinning). There is no second lookup for a rebind to exploit.

Requests routed through the proxy are re-validated on every new connection, including redirects and subresources. This does not cover WebKit’s demonstrated loopback bypass described above.

Article loads use a scoped listener built from the same proxy configuration, so
network failures can be attributed to the load without adding outbound headers.
Its lifetime follows the loader window; other consumers retain the shared
startup listener. See [article loading diagnostics](../runtime/article_loading_diagnostics.md)
for collection and observation limits.

The proxy speaks two request forms (`parse_request_line`, `network_proxy.rs`): `CONNECT host:port` (HTTPS tunneling) and absolute-form `GET http://…` (plain HTTP).

### Address policy

`is_blocked` (`network_proxy.rs`) is the security-critical core: only globally-routable addresses pass.

IPv4 (`is_blocked_v4`): loopback `127/8`; private `10/8`, `172.16/12`, `192.168/16`; link-local `169.254/16` (includes `169.254.169.254` cloud metadata); unspecified `0.0.0.0`; broadcast; documentation ranges; CGNAT `100.64/10`; IETF protocol assignments `192.0.0/24`.

IPv6: `::1` and `::`; unique-local `fc00::/7` (includes `fd00:ec2::254` IMDS); link-local `fe80::/10`; and — the subtle part — every form that _carries_ an IPv4 destination is judged by the embedded v4 address, so a public-looking IPv6 wrapper cannot smuggle a private IPv4 past the filter:

- IPv4-mapped `::ffff:a.b.c.d`
- NAT64 `64:ff9b::/96`
- deprecated IPv4-compatible `::a.b.c.d`
- 6to4 `2002::/16` (v4 in the 2nd/3rd hextets)

The resolver is injectable (`HostResolver` trait) so tests can simulate DNS — including rebinding — deterministically and offline.

### Plaintext HTTP enforcement

The `http_allowed` setting (default `false`) is enforced in the proxy, not in the clients: when off, absolute-form `http://` requests are refused with status `HTTP_BLOCKED_STATUS` (470, defined in `persistence/feeds.rs`) and a plain-text explanation body. For requests routed through the proxy, this check applies to the feed client, loader webview, subresources, and redirect hops — a `https → http` downgrade redirect from any client arrives as absolute-form http and is refused. The non-standard status lets fetch paths distinguish "blocked by the user's own setting" from a real server 4xx: `fetch_xml` maps it to `FeedError::HttpBlocked`, and the webview surfaces the explanation body. The proxy holds the setting handle and reads it per request; it starts before settings load, and the value is `false` (blocked) until seeded.

The setting does not change addresses. `normalize_url` and the feed `fetch_url` rewrite `http://` to `https://` whatever its value, so saved addresses and the first request for a feed use HTTPS. An item's ID is derived from its normalized address. If the rewrite depended on the setting, changing the setting would give the same address a different ID. A feed that is available only over HTTP therefore cannot be added.

### CONNECT port policy

`CONNECT` establishes an opaque tunnel: once one is up, the proxy cannot see the bytes flowing through it, so it cannot tell TLS from plaintext (or any other protocol) inside the tunnel. The plaintext-HTTP refusal above only sees absolute-form `http://` requests — it does not fire for a `CONNECT host:80` that then carries plaintext HTTP through the tunnel.

The `connect_nonstandard_ports_allowed` setting (default `false`) closes this at the port level instead of the content level: `CONNECT` to any port other than 443 is refused with `403 Forbidden` before address validation or dialing. When `true`, `CONNECT` is permitted to any port (address validation still applies); feeds served on non-443 https ports need this enabled to connect. Same setting-handle pattern as `http_allowed`: read per request, `false` until settings are loaded.

The fetch clients do not set `.https_only()`: enforcing in the proxy covers every consumer at a single point; a client-side `.https_only()` would be a second, partial implementation of the same rule.

### Who dials through it

Every outbound consumer:

1. **The article loader webview** (`article_loader.rs`). Each loader window is built with `WebviewWindowBuilder::proxy_url` pointing at the proxy. The proxy validates requests it receives; the WebKit loopback bypass described above remains outside that enforcement. Requires the `macos-proxy` feature to take effect on macOS.
2. **Per-invocation fetch clients** (`fetch_client.rs`), reqwest clients whose `Proxy::all` points at the proxy. A client is built by the factory at each command invocation — feed commands build one per call — so settings changes apply on the next fetch without a relaunch. TLS is rustls. Used for:
   - **Feed XML** — all feed commands (`add_feed`, `refresh_all_feeds`, `import_feeds`) fetch through it (`commands/feeds.rs`). Feed URLs are normalized to https, so they use the CONNECT path.
3. **The embedding model download** uses the article loader's isolated WebKit view and scoped proxy (`src-tauri/src/model_download.rs`). A native adapter starts a direct `WKDownload`, so model responses never enter the page renderer. The initial URL and each redirect pass the proxy's destination policy before connecting; the proxy revalidates and pins its connection. The CLI uses installed models and directs acquisition to the desktop app. Every file and complete staged set is checked against the pinned manifest before installation. Later loads re-verify the installed bytes before fastembed or ONNX Runtime receives them; mismatch fails locally without initiating network recovery.

**Atom retrieval stays on reqwest.** A feed publisher can observe repeated
requests for the same feed URL and the network client's request signature.
Polling an Atom feed with a WebKit signature could make Xaga stand out among
feed readers, independently of cookies and conditional cache validators.
Xaga retains separate clients for feed polling and article loading to avoid
introducing that signal. Both clients use the shared destination-filtering proxy
for requests it receives.

## What a fetch discloses

On the reqwest fetch paths, a request carries nothing about the app or the user beyond what the connection itself requires. By default a request sends:

- **No `User-Agent`.** The request names neither the app nor its version — the header whose value would otherwise advertise exploitable versions to every polled host. Omission is spec-compliant (RFC 9110 makes the header a SHOULD, not a MUST) and matches the default behavior of these clients.
- **No `Accept-Encoding`.** Nothing is negotiated and responses are never decompressed; the bytes counted against `feed_max_body_bytes` are exactly the bytes on the wire. A request that asks for nothing discloses nothing about the build. (Opt-in: `gzip_allowed`, below.)
- **No `Referer` on redirect hops**, so redirect targets don't learn the originating feed URL. (Opt-in: `referer_allowed`.)
- **No cookies** — the clients have no cookie jar, so there is no cross-fetch state a host could use to correlate requests.
- **No conditional-GET validators.** `ETag`/`If-Modified-Since` are not sent: validators are a server-writable tracking channel — see [performance_tradeoff.md](performance_tradeoff.md).

Scope: this covers the reqwest paths (feed XML). The article loader webview sends WebKit's platform-default UA — the genuine identity of the engine making that fetch, without claiming to be a different browser.

### Encoding negotiation

Compression is a user-controllable trade-off on top of the negotiate-nothing default: the `gzip_allowed` setting (boolean, default `false`) makes the factory build feed clients with gzip negotiation. The consequence of enabling it: every fetched host learns that this client negotiates gzip — a truthful statement of capability, but one more property narrowing which software the client could be. In exchange, feed transfers shrink to a fraction of their uncompressed size (typically well over half saved; feed XML compresses heavily).

The body cap keeps its meaning under compression: reqwest inflates before `chunk()` yields bytes, so `feed_max_body_bytes` counts _decompressed_ bytes and a small compressed response cannot smuggle an oversized body past the cap. This decompression-bomb bound is pinned by test (`persistence::feeds::tests::gzip_cap_counts_decompressed_bytes`), and peak per-fetch memory stays bounded by the cap exactly as in the uncompressed case.

## Resource bounds

- **Request heads** into the proxy are capped at `MAX_HEAD_BYTES` (16 KiB) to bound memory and reject header floods.
- **Per-request timeout** — every feed request carries a total timeout (`fetch_xml`, `persistence/feeds.rs`) covering connection negotiation, TLS, request send, header wait, and body read; the value comes from the `feed_timeout_secs` setting (default 10 seconds, `DEFAULT_FEED_TIMEOUT_SECS`), mirroring `loader_timeout_secs`. A refresh fetches up to eight feeds at once (`REFRESH_CONCURRENCY`), so with N feeds that all time out, fetching takes about N ÷ 8 × timeout, rounded up to a whole number of timeouts. Sanitizing a fetched feed can add up to 30 seconds. Each request runs on its own task, so parsing one feed does not use up another's timeout.
- **Body byte cap** — feed response bodies are read in chunks and the fetch aborts with `FeedError::BodyTooLarge` once the accumulated bytes would exceed the cap (`fetch_xml`, `persistence/feeds.rs`), bounding the memory a single response can occupy. The value comes from the `feed_max_body_bytes` setting (default 10 MiB, `DEFAULT_FEED_MAX_BODY_BYTES`). The declared `Content-Length` is not pre-checked — an over-limit response downloads up to the cap before aborting. `fix_bare_ampersands` allocates a second copy of the body, so peak per-fetch memory is ~2× the cap. The eight feeds a refresh fetches at once can together use ~16× the cap, about 160 MiB at the default, before the copies of their HTML that [DOMPurify](handling_remote_content.md#parsing) needs. A feed whose response exceeds the cap fails to add/refresh; compatibility of 10 MiB with large legitimate feeds is unmeasured. reqwest is built without the `charset` feature, so the chunked read's lossy-UTF-8 decode matches the `.text()` it replaced. Under gzip the cap counts decompressed bytes (see "Encoding negotiation").
- **Redirect cap** — each reqwest client caps redirects at the `max_redirects` setting (default 3, hard ceiling 10, clamped at settings load; 0 = the initial request only, verified by test `limited_zero_refuses_first_redirect`). The article loader applies the same setting to its first page load, as described below.

### Loader redirect cap

`RedirectCap` (`src-tauri/src/loader_redirects.rs`) limits the redirects that an
article loader follows before its first page starts loading. WebKit asks the
navigation handler for permission once for the initial request and once for each
main-frame redirect, before it sends the request. The loader counts those calls
and refuses the first one over `max_redirects`, so that request is not sent. A
refusal ends the load at once with `article:too-many-redirects`, destroys the
window, and releases its proxy and pending request.

The cap covers article loads, including visible windows and PDF responses, and
image-only loads, which include image recovery and favicon requests.
Each load reads the setting when it starts. A favicon request over the cap is
recorded as a warning, and the next candidate is requested.

Counting stops when the first page starts loading. The handler receives only a
URL, so after that point it cannot distinguish a redirect from an iframe, script,
or link navigation. The cap therefore does not cover:

- later navigations, including links in a visible window
- iframes, images, and other subresources; WebKit does not call the handler for
  image redirects
- search model downloads, which do not navigate the webview

The proxy's destination policy still applies to those requests as described above.
Navigations that WebKit upgrades from HTTP to HTTPS have not been tested, so
whether an upgrade counts as a redirect is unknown.

## User-controllable trade-offs

- **`http_allowed`** (default `false`) — allow plaintext `http://` fetches. Consequence: traffic to such feeds is readable and modifiable on path.
- **`max_redirects`** (default 3, range 0–10; 10 is always in force, the user cannot exceed it) — redirect hops honored on the reqwest paths and before an article loader's first page starts loading (see "Loader redirect cap"). Consequence of raising it: each permitted hop is another attacker-influenced URL the app will follow. The default itself is a recorded exception — see below.
- **`referer_allowed`** (default `false`) — send `Referer` on redirect hops. Consequence: redirect targets learn the originating feed URL.
- **`gzip_allowed`** (default `false`) — negotiate gzip on the reqwest paths. Consequence: hosts learn the client negotiates gzip (see "Encoding negotiation").
- **`allowed_domains`** (default empty) — domains granted persistent webview storage in the loader (see below). Consequence: those sites can recognize a returning user. Removing a domain asks first, because it deletes its store.
- **`connect_nonstandard_ports_allowed`** (default `false`) — allow `CONNECT` to target a port other than 443. Consequence: `CONNECT` to any port is tunneled opaquely, so a plaintext (or otherwise non-TLS) service on a non-443 port is reachable through the tunnel with no visibility into what the tunneled bytes are.

### Settings controls and runtime updates

Settings → Privacy exposes `referer_allowed` and `gzip_allowed`; Settings →
Security exposes `http_allowed`, `connect_nonstandard_ports_allowed`, and
`max_redirects`. Descriptions state their consequences, retrieval scope, and
when changes apply. General exposes loader/feed timeouts and the feed body cap,
with feed/import size limits grouped together. Defaults and enforcement above
are unchanged.

`get_fetch_settings` returns the resolved process values. `set_fetch_setting`
accepts a typed single-setting change, writes through the account settings
funnel, then updates only that setting’s live handle. The proxy shares the HTTP
and CONNECT handles with `AppState`, so changes affect new proxy requests and
tunnels without restart; existing connections are unaffected. Stale-view reloads
refresh these handles as well. Feed commands build clients from the next
invocation’s saved settings; WebKit headers are unaffected. An article load reads
`max_redirects` when it starts.

Timeouts and feed-size limits retain their existing `u64` semantics, including
zero and values above JavaScript’s safe-integer range. Their IPC representation
is a decimal string in both directions. Native decoding rejects fractional byte
counts or seconds, negative, exponent-form, and overflowing values rather than
rounding them. Feed
size is edited in MiB using exact decimal conversion, including fractional MiB
for arbitrary existing byte values. Values must resolve to whole bytes within
the u64 range.
Redirect input uses the same string transport but is limited to 0–10. Numeric
controls save on blur, Enter, and coordinated Settings close; failed writes retain
the draft for retry. Browser coverage checks presentation and mock saving;
backend tests check persistence, resolved defaults, and live handle updates.
These checks do not establish WebKit traffic enforcement beyond the evidence
and limits recorded above.

### Redirect default exception

Xaga follows up to **three redirects** by default to support ordinary content
loading. A default of zero would prevent all redirects. Revisit this decision
if the redirect default or its governing security rule changes.

## Clearing website data

WebKit names its folders after the bundle identifier, or after the process when
there is no bundle, and never after the product name. Xaga therefore clears
website data through the WebKit API, which always addresses the running app.

**Clear Website Data…** asks first. It says that cookies and other website data are
deleted, including those of the domains in `allowed_domains`, which stay in the list. It
also says that the library and settings stay and that the action cannot be undone. The command (`website_data_policy::clear`) empties the default store and
every per-domain store WebKit lists, including stores of domains no longer in
`allowed_domains`. It leaves out the main window's store. It empties stores in place
because WebKit refuses to remove a store for some time after its last window closes.
It then reads the stores back, and returns `website-data:remains` if anything is left.

An empty store can still hold deleted site names in unused pages of its database
files. After emptying the stores, the command therefore leaves a marker in the app's
WebKit folder and relaunches Xaga. Before WebKit starts, launch deletes the folders of
the default store and every per-domain store, then the marker. If a folder cannot be
deleted, Xaga shows an error and the next launch tries again.

No Xaga window uses the default store, so every launch deletes its data and caches,
which earlier versions left behind.

`website_data_policy::remove_unkept` removes each store that the saved settings no
longer keep. It runs at launch, after a domain is removed, after **Keep main window
state between launches** is turned off, and when a loader window with a persistent
store closes. A store that is in use is retried on the next of these occasions. If the
settings file cannot be read, nothing is removed.

WebKit must be initialized before its stores can be listed, so the launch pass runs
after the main window opens.

## Additional loader protections

The proxy controls _where_ requests can go; the loader adds controls on _what_ gets loaded and what the loaded page can do:

- **WebRTC disabled on macOS** (`webkit/webview_policy.rs`): every Xaga-created WebView receives a native `WKWebViewConfiguration` with peer connections disabled before construction and the first navigation. This applies to subframes and later navigations, including persistent allow-listed loader sessions. JavaScript cannot undo the engine preference. The WebKit `_setPeerConnectionEnabled:` SPI is availability-checked and read back; if enforcement fails, the WebView is not created. The main window is built explicitly in setup for the same reason. This SPI is private API, as is the existing macOS proxy integration. Other platforms do not yet have an equivalent native WebRTC policy.
- **Remote popups denied**: loader content cannot create unmanaged WebViews through `window.open` or new-window links.
- **Speculative DNS disabled on macOS**: the same native configuration disables and verifies `_dnsPrefetchingEnabled` before construction. WebKit's speculative lookups can otherwise bypass the HTTP proxy. Normal proxied requests still use the proxy's pre-resolution hostname policy.
- **Scheme guard** (`article_loader.rs`): only `http`/`https` URLs are ever loaded. Without this, a crafted feed link (`file://`, `data:`, custom schemes) would be loaded and its DOM shipped back by the init script — local-file and intranet disclosure.
- **Ephemeral state by default**: loader windows are incognito — no cookies written to disk. Only user-allow-listed domains (the `allowed_domains` setting) get a persistent, per-domain `WKWebsiteDataStore` whose identifier is derived by hashing the domain (`domain_store_id`), so sites cannot correlate visits through shared storage.
- **IndexedDB disabled by default on macOS**: the article loader applies and verifies WebKit’s native restriction before navigation. **Allow IndexedDB** opts in app-wide for new loaders. See [IndexedDB and website privacy](handling_remote_content.md#indexeddb-and-website-privacy) for storage and keychain behavior.
- **Injection-safe bootstrap**: the values prepended to the init script are emitted via `serde_json::to_string`, so special characters in the URL cannot break out of the script context (`article_loader.rs`).
- **Hidden means hidden**: a hidden loader window re-hides itself on any focus event the remote page manages to trigger (`article_loader.rs`).
- **Kill after capture (hidden loaders)**: once the page's HTML is delivered and its downloaded images are read, the hidden webview is closed so untrusted scripts cannot keep running or spam IPC (`receive_html`, `commands/loader_capture.rs`). Reading the images takes at most two seconds, and page scripts can run during that time.
- **Per-request timeout**: the whole load is bounded by the configurable `loader_timeout_secs` (default 10 seconds).
- **PDF format validation**: the article download consumer requires a `%PDF-` prefix before persistence or presentation. Other formats produce `article:unsupported-download`; rejection does not imply a deceptive server.

### EasyPrivacy

With EasyPrivacy enabled, the loader reads the installed revision before
creating its WebKit view. The same policy covers article navigation, page
resources, favicon acquisition, and direct image recovery. WebKit retains the
rule list for that view, while subsequent loads read the current installed file.
The WebKit store reuses compiled lists keyed by the snapshot hash and translator
version. Preparation errors use the existing webview setup failure path.

The translator uses unqualified `||host^` rules for exact HTTP(S) hostnames.
It omits subdomain expansion, path rules, modifier-bearing and conditional blocks,
scripts, cosmetic filtering, and scriptlets. It honors host-scoped filter
disables. Host-scoped exceptions exclude potentially
overlapping host rules regardless of their modifiers. A host-independent
subdocument exception limits filtering to the top frame. Script exceptions
remain outside the translated coverage. An unrecognized host-independent
exception prevents preparation because its scope cannot be established.
The separate image policy and existing network controls still apply.

## Loader fingerprint exposure

The macOS loader injects its capture script into WebKit’s default client world
at document start. The script shares the page DOM with publisher JavaScript and
has separate globals and a separate message handler. Native close and timeout
callbacks evaluate in the same client world. While a visible loader stays open,
the capture script checks the shared document URL for in-page navigation.
Tauri’s initialization objects
remain visible to publisher scripts. See [Tauri command surface](command_surface.md)
for the checks that restrict loader calls.

Run `cargo test -p xaga --test fingerprint_webview --offline` in a macOS GUI
session. The fixture compares a loader that injects its script into the page
world with two loaders that use the isolated transport. It checks exposure of
loader globals, access to the capture message handler, and rejection of a
page-world capture invoke. It also opens a Safari tab for comparison and saves
measurements locally to `/tmp/xaga-fingerprint-comparison.json`.

In the original comparison, the loader user agent omitted Safari’s
`Version/... Safari/...` suffix in JavaScript and request headers. WebRTC was
unavailable in the loader and constructible in Safari. The hidden loader
reported a different viewport and zero outer-window dimensions. The loader’s
page-world globals included `__xagaCaptureImage` and `__LOADER_ID__`.

On the tested machine, canvas and offline-audio hashes, sampled font widths,
WebGL details, screen information, language, timezone, and hardware concurrency
matched Safari. All recorded fields were identical across the two fresh loader
stores. These results show stable observable signals, not a measured probability
of identifying a person or matching them across devices.

Scope: one machine, ordinary Safari with its existing preferences, and a
loopback HTTP origin (a secure context). The fixture uses capture IPC stubs and loads the local page without configuring
the network proxy. It measures
page-visible characteristics and the received user agent, not remote-origin
privacy behavior, TLS fingerprints, private Safari browsing, or population
uniqueness. Raw measurements contain machine characteristics and remain in /tmp.

## Visible loader: wait for the article

A site can answer the article's address with a page that has no article, such as a
bot check, and then load the article in the same window. When Readability finds no
article in a visible loader's capture, the load waits for the window's next page and
extracts that instead. It repeats this until the article load timeout, then takes one
last snapshot. The load fails with the extraction error if no page has an article,
or as soon as the user closes the window. Xaga does not detect or answer the check.

Only a capture from the article's source URL, or from the URL of the first captured
page, can complete the wait. The user can browse elsewhere in the window without
saving another page as the article. Downloads are rejected during the wait. The
pending request for the next page is registered together with the delivery of the
current capture, and is removed when the load ends.

Hidden loaders close after their first capture and do not wait.

`article_processor_webview` checks this with the production loader and processor.

## Visible loader: offer to update on close

A user-opened article loader remains open after its initial capture. When the
user closes it, the loader sends the current capture to Rust and closes. Rust
checks the loader’s current URL before processing the capture. For a matching
HTML page, it sends the main window a `loader:closed` processing notice and then
a result with the same capture ID. The end of the load removes the pending
loader request. The registered loader session remains available for
the close capture.

For the current article, when native attribution confirms the same page and HTML
extraction produces Markdown, Xaga must offer **Update article?** with
**Keep Old** and **Update**. Closing the loader does not authorize a save: only
**Update** saves the extracted content to the locally stored `.md`. **Keep Old**
or dismissing the dialog leaves the saved article unchanged. The prompt says that the
saved title, text, and images are replaced, that tags, the bookmark, highlights, and
comments stay, and that the action cannot be undone. Return does not confirm it. A
different page
or a PDF does not trigger this HTML article update prompt.

Active native downloads and programmatic download cleanup close without an HTML
capture. The second close, after the close capture has been delivered, must pass
through without starting another capture.

Run `sh scripts/test-article-update-on-close.sh` for the regression checks of the
native close decision, JavaScript recapture, and reading-pane confirmation and save flow.

## Limits

Limits on what these checks establish:

- Proxy behavior is a property of the bundled app; `tauri dev` runtime checks are not representative for webview-level policies (see the CSP note in [handling_persisted_content.md](handling_persisted_content.md)).

The macOS native policy has a GUI smoke test: `cargo test -p xaga --test webview_policy`. It checks that standard and prefixed peer-connection constructors are absent at document-start, in a subframe, and after another navigation, using only in-memory HTML and ephemeral storage. Proxy unit tests verify that local names never reach the resolver. These controls do not establish the cause of an operating-system permission prompt.

## Native resource downloads

`resource_download.rs` owns app-generated temporary staging paths and the
`ByteValidator` validation interface. It performs no network requests and no
library writes. A consumer supplies a validator and a byte limit. Successful
transport alone cannot release content: staging checks that the assigned path
contains a regular file within the consumer's limit before invoking the validator.
Image and PDF validators retain the capped byte-read path. The validator can
instead inspect the staged file incrementally and return its owner as accepted
output, retaining temporary storage until the consumer moves or drops the file.
Rejection and abandoned accepted output remove staging. Server filenames and
callback completion paths do not choose which file is read. Each request retains its own
assigned path, including on macOS where completion reports no path.

`loader_download.rs` is the article-loader adapter. It accepts at most one
resource per loader. The native request ID and purpose choose
the consumer: PDF for an article request, image for an image-purpose request, which
includes favicons, or model file for a native model purpose carrying a compiled manifest entry. Downloads
without a pending consumer are rejected. Renderer callbacks cannot replace a
capture while its native download is active. The callback may report a redirected URL, as
verified on macOS. It is not proof of the initiating frame. The first accepted
download of an image-purpose request must pass the image validator regardless of
its response MIME type, disposition, URL, or filename; a response containing PDF bytes is
rejected as an image and cannot reach PDF persistence or presentation. The original
requested favicon URL remains storage identity. Completion is matched to the accepted
callback URL, ignoring fragments. Other backends need native verification.

The isolated article loader orders page-declared HTTP(S) icons against the
document base URL. Safari 27.2 macOS tabs preferred the SVG with `sizes="any"`,
then a 32-by-32 raster over 16-, 64-, and 128-pixel alternatives. Later
declarations won equal-size trials, and both missing and invalid declared
icons fell back to another declared icon. Xaga uses declared square sizes to
approximate this choice, trying the closest size to 32 first and treating
`any` as scalable. With no eligible declarations, it tries `/favicon.ico` on
the document base origin, including a cross-origin base. Safari tabs did not
use touch or manifest icons in the controlled cases, even with a missing
conventional icon. A manifest request alone did not supply a tab icon.

The article loader delivers up to eight distinct candidates with the HTML and closes.
It never requests one. After the article is saved, Xaga requests an icon only if the
library [needs it](handling_persisted_content.md#images-in-summaries-and-bodies). Each
candidate uses a separate ephemeral image-purpose loader (`load_favicon`) with its own
scoped proxy, the same destination policy, and the whole load timeout. The successful
candidate's requested URL is the storage identity. If all candidates fail, the article
keeps its saved reference. A page without an article causes no request.

Favicon and recovery responses use the same `ImageValidator`, for both native
downloads and image-document callbacks. Image documents supply original bytes
through the bounded same-origin fetch; favicon acquisition does not use a canvas
capture. Renderer MIME claims do not determine acceptance. Both consumers have
the same 8 MiB input limit and format checks. After validation, favicon processing
thumbnails PNG/JPEG/GIF/ICO/WebP to at most 64-by-64 with preserved aspect ratio
and PNG encoding. SVG and AVIF retain their validated original bytes because the
Rust thumbnail decoder does not support them. Recovery always retains original
bytes. The library writer stores the favicon
at the extensionless shared path `metadata/favicons/<normalized-url-hash>` and records
only that local reference in the article. A later successful request
atomically replaces the same identity; a failed one preserves the cached
resource. PDF validation remains separate.

The ordinary Rust suite injects PDF bytes into a production favicon download
and asserts that it is rejected without image or PDF output.
The macOS `favicon-pdf` smoke case checks that a real `application/pdf` WebKit
response reaches the download callback and that the image validator rejects its
bytes. That fixture supplies the validator itself. Run both with
`sh scripts/test-favicon-pdf-consumer-isolation.sh` in a macOS GUI session.

Standalone SVG image documents are recognized by their image content type;
capture does not require an HTML `img` element or canvas readback. This supports
SVG favicons as well as summary/body image recovery through the shared path.
Navigation can execute SVG scripts and load subresources in the isolated loader,
just as publisher HTML can. Script execution there is intentional; byte validation
is not an execution barrier. The confirmed loopback proxy-bypass limitation
described above applies to this acquisition context too.

Disk growth is checked every 50 ms during transfer. Crossing the consumer limit (8 MiB for images, 64 MiB for PDFs, 256 MiB for models) completes the
capture with failure and lets the normal loader lifetime close the hidden window.
This sampled guard is not a hard disk quota: writes can overshoot between checks.
The existing overall loader deadline remains in force. The ordinary Tauri download callback has no progress or cancel API. The native
model adapter uses WebKit's direct download, redirect-decision, cancellation and
progress interfaces while reusing this staging and completion path. Temporary directories are
removed on normal completion, validation rejection, timeout, and window cleanup;
process crashes may leave OS-temporary remnants. Automatic crash-recovery cleanup
is not implemented. Decoding runs off the native UI thread; late results after a
load has ended are discarded rather than persisted.

The PDF consumer uses the shared validator interface to enforce a `%PDF-` prefix
and a 64 MiB limit, then commits accepted bytes through the library writer.
Xaga enables the local Wry PDF response-routing feature by default on macOS.
The Wry override also routes HTTP attachment responses through download handlers
when their MIME types are displayable. Attachment headers select routing only;
the assigned consumer still validates the bytes before persistence.
Local reuse, presentation, and the patch policy are described in
`docs/architecture/security/wry_pdf_routing.md`. The PDF reqwest probe is removed.
The [loader redirect cap](#loader-redirect-cap) limits redirects before the first
page or PDF response. Destination checks apply to requests that reach the proxy,
subject to the loopback bypass described above, and the loader deadline bounds
waiting.

### Native loader lifecycle verification

Run `cargo test -p xaga --test loader_lifecycle_webview --locked` on a Mac
with a desktop session, or run it with the other native tests through
`npm run test:gui`. The harness uses the production loader, capture and
cancellation commands, download adapter, validators, and native WebKit policy.
It does not start the application or open a user library.

Controlled local responses cover cancellation before HTML capture, while the headers
of a favicon request are withheld, and during a native favicon download. Each
cancellation overlaps an independent article load and favicon request that succeed. Concurrent favicon requests also cover
a valid favicon, rejected image bytes, a response stalled before headers, and a
download stalled after its first byte. Both stalls end at the loader deadline.
The cases verify attribution, warning diagnostics on
resource failure, discarded cancelled captures, and harmless cancellation after
completion. Cleanup assertions check pending requests, native windows, session
registrations, scoped-proxy ownership and listener closure, and temporary staging
directories. Held responses are released after cancellation or timeout. The capture handler
reads the WebKit URL before locking pending requests. The URL getter can wait
for the main thread, which handles other loader callbacks that need the same
lock.

On macOS 27.2.1 (26B131), the production loader followed same-origin HTTP
redirects to valid PDF bytes, invalid PDF bytes, and a valid favicon. The PDF
cases recorded the original and redirected URLs, delivered accepted bytes or a
validation error, and released staging. The favicon case
delivered the validated icon and released staging. The
`persisted_resources_webview` fixture also followed a redirect during image
recovery, stored the validated bytes, preserved the article body, and reused the
local image without requesting either redirect hop again.

The harness also checks the [loader redirect cap](#loader-redirect-cap) over HTTP and
HTTPS, with redirects that alternate between `localhost` and `127.0.0.1`. A chain at
the cap loads. A chain one redirect longer ends without sending the refused request,
for hidden and visible pages, PDFs, and images. With a cap of zero, an iframe and a
script navigation that start after the first page still follow two redirects. Set
`XAGA_LOADER_REDIRECTS_ONLY=1` to run only these cases.

When the production loader's favicon request redirected to a reserved
hostname, the scoped proxy recorded the refusal and the request returned
no favicon. The cleanup assertions verified
that the window, session, proxy listener, and staging were released.

The server uses a random localhost port. The harness grants only that exact
origin the existing loader callback permission and configures a deny-all proxy
with that local endpoint exception. Production permissions are unchanged.
A separate proxy-routed HTTP client followed a redirect from the allowed
endpoint to a second controlled listener. The proxy reported the refusal and
the destination accepted zero connections. This result covers the explicit
proxy path. The [reachable-destination WebKit check](../../development/resource_verification.md#reachable-destination-redirect-refusal)
also exercised the production loader against a private IPv4 guest. The proxy
recorded private-address refusal in hidden and visible top-frame and child-frame
cases. Independent destination logs showed zero connections during the four
WebKit runs and one for each direct reachability control. The result covers
that private IPv4 fixture and leaves the separate loopback gap unchanged.

The `ui_network_webview` test checks UI proxy cleanup with fixture pages
and download refusal with the production window constructors and bundled
assets. The [bundled UI procedure](../../development/resource_verification.md#bundled-ui-download-refusal)
records which response cases it covers. HTTPS loader responses, every
callback interleaving, and cleanup after a process crash remain outside
the lifecycle evidence above.

## Article images

With both image permissions on, Xaga saves the images that the page itself downloaded
(`src-tauri/src/downloaded_images.rs`). The capture script lists the address the browser
selected for each `img`. Native code then asks WebKit for a web archive of the page
(`createWebArchiveData`) and takes the listed images from it, before the window closes.
Creating the archive sends no request.

The capture script must not fetch these images. In a WebKit test with a nonpersistent
data store, `fetch()` with `credentials: omit` and `cache: force-cache` sent a second
request for every image, including cacheable ones. It carried an `Origin` header and
script fetch metadata, and no cookies, so an image host could tell it from the page's own
request. It also failed for hosts that do not allow cross-origin reads.

- An image that the page has not downloaded, such as a lazy-loaded image outside the
  view, keeps its remote address. Viewing the article can request it through
  [image recovery](#direct-content-image-recovery).
- An image must have an `image/` type and be at most 2 MiB, and all images together at
  most 24 MiB. An archive over 256 MiB is not read. Reading stops after two seconds.
- The type comes from the response. It does not prove the format of the bytes.
- `loader_missing_load_event_webview` counts requests for downloaded, redirected, and
  lazy-loaded images on a page that never finishes. `loader_lifecycle_webview` counts
  them for responsive images.

## Direct content-image recovery

The shared loader accepts an explicit native image purpose in addition to the
article purpose. Image recovery retains the loader's HTTP(S) scheme check,
proxy/session configuration, WebRTC/DNS policy, timeout and teardown. It does
not navigate a visible article window away from the user's page.

For a displayed image document, the loader reads original bytes with a bounded
same-origin fetch of the final document URL (`credentials: omit`, `force-cache`).
This can issue an additional request when the response is not reusable from
cache. It avoids cross-origin article-page readback. Native downloads use the same temporary staging and validation process with
an image consumer. Both paths pass through `ImageValidator`; renderer-supplied
MIME is not trusted as proof of format. The `receive_image` callback requires the
invoking loader's matching request ID and image purpose, and rechecks ownership
after validation so cancellation or a native download can win safely.

Content-image validation currently decodes PNG, JPEG, GIF, WebP and ICO using the
existing Rust codecs, with a 32 MiB decoder allocation budget, and returns the
original bytes rather than a re-encoded thumbnail. Dimensions and animation are
therefore retained. This is not a claim that every animation frame was decoded
by validation. SVG is checked with a non-rendering XML parser for a complete
SVG root in the SVG namespace; validation does not execute scripts, resolve
external entities, or fetch resources. It does not sanitize the original SVG.
AVIF (including animated `avis` sequences) is detected with libavif's file-type
probe and validated by libavif with the AOM decoder. Validation decodes every
frame, including alpha, without converting to RGB or changing the original bytes.
The decoder uses one thread, permits at most 256 frames and 8,388,608 pixels per
frame, and rejects sequences exceeding 67,108,864 cumulative frame pixels before
frame decoding. These limits bound work by input size, frame count, and pixels;
they are not a wall-clock deadline or an exact decoder memory quota. Existing stored
files still follow the local reading-pane display path. Acquisition continues to navigate in
the isolated loader; these byte checks do not disable publisher scripts during
that preceding navigation.

Image readback and acceptance are capped at 8 MiB per resource. WebKit
can transfer a larger image document before readback starts. A recovery invocation
uses the existing 24 MiB decoded/32 MiB base64 transport budget and a shared
loader-timeout budget. Duplicate URLs are requested once per invocation, and
already-persisted resources for the same URL are reused locally. Native download
size monitoring remains sampled, not a hard disk quota. Favicon-specific
thumbnailing and PDF validation remain separate consumers. Image recovery
updates only image references through the entry writer; it does not save an
article response or replace a PDF.

### Observed image navigation and stall bounds

Run the focused native cases with
`XAGA_LOADER_RESOURCE_BOUNDS_ONLY=1 cargo test -p xaga --test loader_lifecycle_webview --locked`.
The fixture uses the production loader and a controlled localhost endpoint.

On macOS 27.2.1 (26B131), a 10,487,908-byte PNG with `Cache-Control: no-store`
produced two requests, one for image-document navigation and one for image
readback. The server socket accepted all 10,487,908 body bytes for the first
request and 20,975,816 across both requests. The loader returned
`image bytes unavailable` after about 414 ms. The readback reached Rust with
no image payload to validate. These counts measure body bytes written to the
server socket. They do not measure WebKit heap allocation, decoding work, or
the exact bytes WebKit consumed for the cancelled readback.

The before-headers and after-first-byte favicon stalls wrote zero and one body
bytes respectively. They ended without an icon after about five
seconds, the configured loader deadline. The oversized-image and stall cases
released the pending request, loader window, session, scoped proxy and staging.
The observed deadline bounds these stalls, while the 8 MiB readback and
validation limits leave the preceding WebKit transfer outside the size bound.

## Search model download

Desktop startup checks only local model files after the library startup gate.
A download or retry requires the user's confirmation. The request uses the
loader's WebKit downloader and the pinned manifest. Hugging Face receives the
request IP address, WebKit's truthful request signature, and timing. The pinned
revision, requested files and order can still distinguish Xaga; this does not
establish indistinguishability from a browser. Model requests use fifteen-minute
per-file deadlines and sampled size monitoring, with a 256 MiB acceptance limit. See [embedding model trust](embedding_model_trust.md)
for installation, verification, and invalid-file removal.
