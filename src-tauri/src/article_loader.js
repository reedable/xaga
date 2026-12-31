// Only fixed vocabulary crosses this boundary. Never report page text or URLs.
function __xagaDiagnostic(event, count) {
  try {
    return window.__TAURI_INTERNALS__
      .invoke("add_loader_diagnostic_event", {
        event: event,
        count: count || 1,
      })
      .catch(function () {});
  } catch (_) {
    return Promise.resolve();
  }
}
__xagaDiagnostic("script_started");
var __xagaImageCounts = {};
// WebKit can deliver more than one load callback for a document. Keep this
// guard outside the callback so a repeated delivery cannot start a second DOM
// observer and image-capture pass.
var __xagaLoadHandled = false;
function __xagaImageProblem(event) {
  __xagaImageCounts[event] = Math.min(
    100000,
    (__xagaImageCounts[event] || 0) + 1
  );
}
function __xagaReportImageCounts() {
  Object.keys(__xagaImageCounts).forEach(function (event) {
    __xagaDiagnostic(event, __xagaImageCounts[event]);
  });
  __xagaImageCounts = {};
}

window.open = function () {
  return null;
};
window.focus = function () {};

// currentSrc is a live DOM property and is absent from serialized HTML. Preserve
// it in an inert document: changing a live or detached image src can fetch bytes.
function __xagaSnapshotHtml() {
  var images = document.images ? [].slice.call(document.images) : [];
  if (
    !images.some(function (img) {
      return !!img.currentSrc;
    })
  )
    return document.documentElement.outerHTML;
  var inert = document.implementation.createHTMLDocument("");
  var root = inert.importNode(document.documentElement, true);
  var copies = root.querySelectorAll("img");
  for (var i = 0; i < images.length; i++) {
    copies[i].removeAttribute("data-xaga-selected-src");
    if (images[i].currentSrc)
      copies[i].setAttribute("data-xaga-selected-src", images[i].currentSrc);
  }
  return root.outerHTML;
}

// ---------------------------------------------------------------------------
// Fetch remote images as data: URLs before the HTML is captured, so the stored
// article carries its images locally and rendering it later makes no network
// request. An image whose host sends no `Access-Control-Allow-Origin` cannot be
// read (fetch() rejects); their selected URLs survive conversion without bytes
// and receive the unavailable presentation in the reading pane. Set
// __XAGA_FETCH_IMAGES__ to false to disable.
// ---------------------------------------------------------------------------
var __XAGA_FETCH_IMAGES__ = window.__LOAD_REMOTE_IMAGE__ === true;
var __xagaImageFetchAttempted = false;
var __XAGA_IMAGE_MAX_BYTES__ = 2 * 1024 * 1024;
var __XAGA_IMAGE_TOTAL_BYTES__ = 24 * 1024 * 1024;
var __XAGA_IMAGE_CONCURRENCY__ = 6;

// The Rust side aborts the whole load after __LOADER_TIMEOUT_MS__
// (DEFAULT_LOADER_TIMEOUT_SECS = 10s), and that budget must also cover the page
// load itself. Fetching therefore gets a fraction of what remains, never a fixed
// figure — overrunning it does not merely skip images, it fails the article.
var __XAGA_LOADER_BUDGET_MS__ =
  typeof window.__LOADER_TIMEOUT_MS__ === "number" &&
  window.__LOADER_TIMEOUT_MS__ > 0
    ? window.__LOADER_TIMEOUT_MS__
    : 10000;
var __XAGA_IMAGE_OVERALL_MS__ = Math.max(
  1500,
  Math.floor(__XAGA_LOADER_BUDGET_MS__ * 0.45)
);
var __XAGA_IMAGE_PER_IMAGE_MS__ = Math.max(
  750,
  Math.floor(__XAGA_IMAGE_OVERALL_MS__ / 3)
);

function __xagaWithTimeout(promise, ms, onTimeout) {
  var timer;
  return Promise.race([
    promise,
    new Promise(function (resolve) {
      timer = setTimeout(function () {
        __xagaImageProblem("image_timeout");
        resolve(onTimeout);
      }, ms);
    }),
  ]).finally(function () {
    clearTimeout(timer);
  });
}

// Fetches an image and returns a data: URL, or null if it cannot be read
// (opaque/CORS-blocked response, HTTP error, non-image, or over the per-image
// cap). `budget` carries the running total of fetched bytes to enforce the
// per-load cap. Never throws — a rejection (typically a cross-origin image
// without permissive CORS headers) resolves to null.
function __xagaFetchAsDataUrl(url, budget) {
  return fetch(url, { credentials: "omit", cache: "force-cache" })
    .then(function (res) {
      if (res.type === "opaque" || !res.ok) {
        __xagaImageProblem("image_http");
        return null;
      }
      var len = res.headers.get("content-length");
      if (len && Number(len) > __XAGA_IMAGE_MAX_BYTES__) {
        __xagaImageProblem("image_size");
        return null;
      }
      return res.blob();
    })
    .then(function (blob) {
      if (!blob) return null;
      if (blob.size > __XAGA_IMAGE_MAX_BYTES__) {
        __xagaImageProblem("image_size");
        return null;
      }
      if (blob.type && blob.type.indexOf("image/") !== 0) {
        __xagaImageProblem("image_type");
        return null;
      }
      if (budget.bytes + blob.size > __XAGA_IMAGE_TOTAL_BYTES__) {
        __xagaImageProblem("image_size");
        return null;
      }
      return new Promise(function (resolve) {
        var reader = new FileReader();
        reader.onload = function () {
          budget.bytes += blob.size;
          resolve(reader.result);
        };
        reader.onerror = function () {
          __xagaImageProblem("image_unreadable");
          resolve(null);
        };
        reader.readAsDataURL(blob);
      });
    })
    .catch(function () {
      __xagaImageProblem("image_unreadable");
      return null;
    });
}

function __xagaFetchImages() {
  if (!__XAGA_FETCH_IMAGES__)
    return __xagaDiagnostic("images_skipped_disabled");

  var budget = { bytes: 0 };
  var imgs = [];
  var all = document.images ? [].slice.call(document.images) : [];

  for (var i = 0; i < all.length; i++) {
    var img = all[i];
    var src = img.currentSrc || img.src || "";
    if (!src) continue;
    if (src.indexOf("data:") === 0) continue;
    if (!/^https?:/i.test(src)) continue;
    imgs.push(img);
  }

  if (!imgs.length) return __xagaDiagnostic("images_skipped_no_candidates");

  var cursor = 0;
  function worker() {
    if (cursor >= imgs.length) return Promise.resolve();
    var img = imgs[cursor++];
    var src = img.currentSrc || img.src;
    __xagaImageFetchAttempted = true;
    return __xagaWithTimeout(
      __xagaFetchAsDataUrl(src, budget),
      __XAGA_IMAGE_PER_IMAGE_MS__,
      null
    )
      .then(function (dataUrl) {
        if (!dataUrl) return;
        __xagaImageProblem("image_captured");
        // Stash the original remote URL so processEntry can pair it with the
        // data: bytes (read pre-Readability, then stripped there so it does
        // not trip Readability's lazy-load src rewrite).
        img.setAttribute("data-xaga-url", src);
        img.setAttribute("src", dataUrl);
        // srcset would let the renderer pick a remote candidate anyway.
        img.removeAttribute("srcset");
        img.removeAttribute("sizes");
        img.removeAttribute("loading");
      })
      .catch(function () {})
      .then(worker);
  }

  return __xagaDiagnostic("images_attempted", imgs.length).then(function () {
    var pool = [];
    for (var w = 0; w < Math.min(__XAGA_IMAGE_CONCURRENCY__, imgs.length); w++)
      pool.push(worker());

    return __xagaWithTimeout(Promise.all(pool), __XAGA_IMAGE_OVERALL_MS__, null)
      .catch(function () {
        __xagaImageProblem("image_unreadable");
      })
      .then(__xagaReportImageCounts);
  });
}

// ---------------------------------------------------------------------------
// Favicon. Only the URL is resolved here — the bytes cannot be read from this
// document, because a favicon is usually served from a CDN host that sends no
// Access-Control-Allow-Origin and every in-page readback (fetch, XHR, canvas)
// requires it. Rust navigates this same webview to the URL instead; the
// resulting image document is same-origin with the image, so the branch at the
// bottom of this file can read it off a canvas. See the loader-navigation
// section of docs/architecture/security/fetching_remote_content.md.
// ---------------------------------------------------------------------------
function __xagaFaviconCandidates() {
  var candidates = [];
  var links = document.querySelectorAll("link[rel][href]");
  for (var i = 0; i < links.length; i++) {
    var link = links[i];
    if (!link.rel.toLowerCase().split(/\s+/).includes("icon")) continue;
    if (!link.getAttribute("href").trim()) continue;
    var url;
    try {
      url = new URL(link.getAttribute("href"), document.baseURI);
    } catch (_) {
      continue;
    }
    if (url.protocol !== "http:" && url.protocol !== "https:") continue;
    url.hash = "";
    var sizes = (link.getAttribute("sizes") || "").toLowerCase().split(/\s+/);
    var distance = Infinity;
    for (var size of sizes) {
      if (size === "any") {
        distance = -1;
        break;
      }
      var match = /^(\d+)x(\d+)$/.exec(size);
      if (match && Number(match[1]) > 0 && match[1] === match[2]) {
        distance = Math.min(distance, Math.abs(Number(match[1]) - 32));
      }
    }
    candidates.push({ url: url.href, distance: distance, index: i });
  }
  if (candidates.length === 0) {
    try {
      return [new URL("/favicon.ico", document.baseURI).href];
    } catch (_) {
      return [];
    }
  }
  candidates.sort(function (a, b) {
    return a.distance - b.distance || b.index - a.index;
  });
  return Array.from(
    new Set(
      candidates.map(function (candidate) {
        return candidate.url;
      })
    )
  ).slice(0, 8);
}

/** True when this document is the favicon itself, not an article. */
function __xagaIsImageDocument() {
  return (document.contentType || "").indexOf("image/") === 0;
}

window.addEventListener("beforeunload", function () {
  try {
    window.__TAURI_INTERNALS__.invoke("loader_will_unload", {});
  } catch (e) {}
});

// Native code invokes this at the overall deadline, even if load has not
// fired or the DOM never settles. Do not wait for images or favicon work.
var __xagaTimedOut = false;
window.__xagaCaptureOnTimeout = function () {
  if (__xagaTimedOut) return;
  __xagaTimedOut = true;
  var mimeType = document.contentType || "text/html";
  var imageStatus = !__XAGA_FETCH_IMAGES__
    ? "images_skipped_disabled"
    : __xagaImageFetchAttempted
      ? "images_interrupted_deadline"
      : "images_skipped_deadline";
  __xagaDiagnostic(imageStatus);
  try {
    window.__TAURI_INTERNALS__
      .invoke("receive_html", {
        id: window.__LOADER_ID__,
        html: mimeType === "application/pdf" ? "" : __xagaSnapshotHtml(),
        mimeType: mimeType,
        favicon: null,
        faviconData: null,
      })
      .catch(function () {
        __xagaDiagnostic("ipc_failed");
      });
  } catch (e) {
    __xagaDiagnostic("capture_failed");
  }
};

window.__captureAndClose = function () {
  var mimeType = document.contentType || "text/html";
  if (mimeType === "application/pdf") {
    __xagaDiagnostic("images_skipped_pdf");
    window.__TAURI_INTERNALS__.invoke("capture_and_close_loader", {
      html: "",
      mimeType: mimeType,
    });
    return;
  }
  __xagaFetchImages().then(function () {
    window.__TAURI_INTERNALS__.invoke("capture_and_close_loader", {
      html: __xagaSnapshotHtml(),
      mimeType: mimeType,
      // URL only: this window is visible and the user may be browsing it,
      // so it is never navigated away to read the favicon's bytes.
      favicon: __xagaFaviconCandidates()[0] || null,
      faviconData: null,
    });
  });
};

// ---------------------------------------------------------------------------
// Favicons and recovery acquire original bytes and share native validation.
// Favicon thumbnailing happens only after that boundary.
var __xagaImageSent = false;
function __xagaCaptureFavicon() {
  __xagaDiagnostic("favicon_started");
  return __xagaCaptureImage();
}

if (
  __XAGA_FETCH_IMAGES__ &&
  __xagaIsImageDocument() &&
  !window.__LOADER_IMAGE_ONLY__
) {
  if (document.readyState === "complete") __xagaCaptureFavicon();
  else window.addEventListener("load", __xagaCaptureFavicon);
}

function __xagaStartCapture() {
  if (__xagaLoadHandled) return;
  __xagaLoadHandled = true;
  __xagaDiagnostic("page_loaded");
  // Favicon documents are handled above; none of the article capture applies.
  if (window.__LOADER_IMAGE_ONLY__) {
    __xagaCaptureImage();
    return;
  }
  if (__xagaIsImageDocument()) return;

  var debounceTimer = null;
  var sent = false;

  function notifyPageLoaded() {
    try {
      window.__TAURI_INTERNALS__.invoke("loader_page_loaded");
    } catch (e) {}
  }

  function send() {
    if (sent || __xagaTimedOut) return;
    sent = true;
    __xagaDiagnostic("dom_settled");
    observer.disconnect();
    var mimeType = document.contentType || "text/html";
    if (mimeType === "application/pdf") {
      __xagaDiagnostic("images_skipped_pdf");
      try {
        __xagaDiagnostic("capture_sent");
        window.__TAURI_INTERNALS__
          .invoke("receive_html", {
            id: window.__LOADER_ID__,
            html: "",
            mimeType: mimeType,
          })
          .catch(function () {
            __xagaDiagnostic("ipc_failed");
          });
      } catch (e) {}
      return;
    }
    // Fetch before serialising. The observer is already disconnected, so
    // rewriting src attributes cannot retrigger the debounce.
    __xagaFetchImages()
      .then(function () {
        if (__xagaTimedOut) return;
        __xagaDiagnostic("images_finished");
        __xagaDiagnostic("capture_started");
        var html = __xagaSnapshotHtml();
        var faviconCandidates =
          __XAGA_FETCH_IMAGES__ && !window.__LOADER_KEEP_OPEN__
            ? __xagaFaviconCandidates()
            : [];
        try {
          __xagaDiagnostic("capture_sent");
          window.__TAURI_INTERNALS__
            .invoke("receive_html", {
              id: window.__LOADER_ID__,
              html: html,
              mimeType: mimeType,
              // URL only. On the hidden single-shot path Rust navigates
              // this window to it next and the bytes come back through
              // receive_favicon; other paths keep the URL and no bytes.
              faviconCandidates: faviconCandidates,
              faviconData: null,
            })
            .then(function (consumed) {
              // For subsequent page loads (consumed=false), the pending request
              // was already resolved by a prior load, so notify the main window
              // of the current page URL.
              if (window.__LOADER_KEEP_OPEN__ && !consumed) {
                notifyPageLoaded();
              }
            })
            .catch(function () {
              __xagaDiagnostic("ipc_failed");
            });
        } catch (e) {
          __xagaDiagnostic("capture_failed");
        }
      })
      .catch(function () {
        __xagaDiagnostic("capture_failed");
      });
  }

  var observer = new MutationObserver(function () {
    clearTimeout(debounceTimer);
    debounceTimer = setTimeout(send, 300);
  });

  observer.observe(document.documentElement, {
    childList: true,
    subtree: true,
    characterData: true,
  });

  debounceTimer = setTimeout(send, 300);

  // An isolated script cannot intercept publisher calls to History methods.
  // Read the shared document URL while a visible loader stays open.
  if (window.__LOADER_KEEP_OPEN__ && window.__XAGA_ISOLATED_CAPTURE__) {
    var pageUrl = window.location.href;
    setInterval(function () {
      var currentUrl = window.location.href;
      if (currentUrl !== pageUrl) {
        pageUrl = currentUrl;
        notifyPageLoaded();
      }
    }, 300);
  } else if (window.__LOADER_KEEP_OPEN__) {
    // Other transports run in the page world and can intercept History calls.
    var spaTimer = null;
    function notifySpaNavigation() {
      clearTimeout(spaTimer);
      spaTimer = setTimeout(notifyPageLoaded, 300);
    }

    var origPush = history.pushState.bind(history);
    var origReplace = history.replaceState.bind(history);
    history.pushState = function () {
      origPush.apply(history, arguments);
      notifySpaNavigation();
    };
    history.replaceState = function () {
      origReplace.apply(history, arguments);
      notifySpaNavigation();
    };
    window.addEventListener("hashchange", notifySpaNavigation);
  }
}
window.addEventListener("load", __xagaStartCapture);

// Native code invokes this when WebKit reports that the page at `url` finished.
// Publisher scripts can keep `load` from arriving: a child frame that is opened
// and never closed also leaves readyState at "interactive". The window can have
// moved to another page by the time this runs.
window.__xagaPageFinished = function (url) {
  if (document.readyState === "loading" || window.location.href !== url) return;
  __xagaStartCapture();
};

// Direct resource mode reads original bytes from the image's own origin.
// No canvas conversion: content dimensions, encoding and animation survive.
// Both this path and native downloads cross the Rust image validator.
async function __xagaCaptureImage() {
  if (__xagaImageSent) return;
  __xagaImageSent = true;
  var dataUri = null;
  try {
    if (!__xagaIsImageDocument()) throw new Error("not an image document");
    var response = await fetch(window.location.href, {
      credentials: "omit",
      cache: "force-cache",
    });
    if (!response.ok || !response.body)
      throw new Error("image response unavailable");
    var reader = response.body.getReader();
    var chunks = [];
    var size = 0;
    while (true) {
      var next = await reader.read();
      if (next.done) break;
      size += next.value.byteLength;
      if (size > 8 * 1024 * 1024) {
        await reader.cancel();
        throw new Error("image too large");
      }
      chunks.push(next.value);
    }
    var blob = new Blob(chunks, {
      type: response.headers.get("content-type") || "application/octet-stream",
    });
    dataUri = await new Promise(function (resolve, reject) {
      var fileReader = new FileReader();
      fileReader.onload = function () {
        resolve(fileReader.result);
      };
      fileReader.onerror = reject;
      fileReader.readAsDataURL(blob);
    });
  } catch (_) {
    /* A failed resource remains unavailable, never a canvas substitute. */
  }
  try {
    await window.__TAURI_INTERNALS__.invoke(
      window.__LOADER_IMAGE_ONLY__ ? "receive_image" : "receive_favicon",
      {
        id: window.__LOADER_ID__,
        dataUri: dataUri,
        reason: dataUri ? null : "image-unreadable",
      }
    );
  } catch (_) {
    __xagaDiagnostic("ipc_failed");
  }
}
if (window.__LOADER_IMAGE_ONLY__ && document.readyState === "complete")
  __xagaCaptureImage();
