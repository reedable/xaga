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
// WebKit can deliver more than one load callback for a document. Keep this
// guard outside the callback so a repeated delivery cannot start a second DOM
// observer and image-capture pass.
var __xagaLoadHandled = false;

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

var __XAGA_SAVE_IMAGES__ = window.__LOAD_REMOTE_IMAGE__ === true;

// Addresses of the page's remote images. Native code saves the ones WebKit has
// already downloaded. Do not fetch them here: WebKit would send each image host a
// second request that differs from the page's own.
function __xagaImageUrls() {
  if (!__XAGA_SAVE_IMAGES__) {
    __xagaDiagnostic("images_skipped_disabled");
    return [];
  }
  var urls = [];
  var images = document.images ? [].slice.call(document.images) : [];
  images.forEach(function (img) {
    var url = img.currentSrc || img.src || "";
    if (/^https?:/i.test(url) && urls.indexOf(url) < 0) urls.push(url);
  });
  if (!urls.length) __xagaDiagnostic("images_skipped_no_candidates");
  return urls;
}

// A visible window's load collects no icon addresses.
function __xagaIconCandidates() {
  return __XAGA_SAVE_IMAGES__ && !window.__LOADER_KEEP_OPEN__
    ? __xagaFaviconCandidates()
    : [];
}

// ---------------------------------------------------------------------------
// Favicon. Only the URL is resolved here — the bytes cannot be read from this
// document, because a favicon is usually served from a CDN host that sends no
// Access-Control-Allow-Origin and every in-page readback (fetch, XHR, canvas)
// requires it. After the article is saved, Rust opens the URL in its own image
// loader if the library needs the icon. See
// docs/architecture/security/fetching_remote_content.md.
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

/** True when this document is an image, not an article. */
function __xagaIsImageDocument() {
  return (document.contentType || "").indexOf("image/") === 0;
}

window.addEventListener("beforeunload", function () {
  try {
    window.__TAURI_INTERNALS__.invoke("loader_will_unload", {});
  } catch (e) {}
});

// The capture that native code is receiving. It can take seconds, because native
// code reads the page's images before it answers.
var __xagaCaptureInFlight = null;

// Sends the page as it is now. Native code reads its images before closing the window.
function __xagaSendCapture() {
  var mimeType = document.contentType || "text/html";
  var isPdf = mimeType === "application/pdf";
  if (isPdf) __xagaDiagnostic("images_skipped_pdf");
  try {
    __xagaDiagnostic("capture_started");
    var capture = {
      id: window.__LOADER_ID__,
      html: isPdf ? "" : __xagaSnapshotHtml(),
      mimeType: mimeType,
      imageUrls: isPdf ? [] : __xagaImageUrls(),
      faviconCandidates: isPdf ? [] : __xagaIconCandidates(),
    };
    __xagaDiagnostic("capture_sent");
    __xagaCaptureInFlight = window.__TAURI_INTERNALS__
      .invoke("receive_html", capture)
      .catch(function () {
        __xagaDiagnostic("ipc_failed");
      })
      .then(function (consumed) {
        __xagaCaptureInFlight = null;
        return consumed;
      });
    return __xagaCaptureInFlight;
  } catch (e) {
    __xagaDiagnostic("capture_failed");
    return Promise.resolve();
  }
}

// Native code invokes this at the overall deadline, even if load has not
// fired or the DOM never settles.
var __xagaTimedOut = false;
window.__xagaCaptureOnTimeout = function () {
  if (__xagaTimedOut) return;
  if (__xagaCaptureInFlight) {
    // Do not send the page twice. If native code uses this capture and finds no
    // article in it, it calls this function again for a last snapshot.
    __xagaCaptureInFlight.then(function (consumed) {
      if (consumed !== true) window.__xagaCaptureOnTimeout();
    });
    return;
  }
  __xagaTimedOut = true;
  __xagaSendCapture();
};

window.__captureAndClose = function () {
  var mimeType = document.contentType || "text/html";
  var isPdf = mimeType === "application/pdf";
  if (isPdf) __xagaDiagnostic("images_skipped_pdf");
  window.__TAURI_INTERNALS__.invoke("capture_and_close_loader", {
    html: isPdf ? "" : __xagaSnapshotHtml(),
    mimeType: mimeType,
    imageUrls: isPdf ? [] : __xagaImageUrls(),
  });
};

var __xagaImageSent = false;
function __xagaStartCapture() {
  if (__xagaLoadHandled) return;
  __xagaLoadHandled = true;
  __xagaDiagnostic("page_loaded");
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
    __xagaSendCapture().then(function (consumed) {
      // For subsequent page loads (consumed=false), the pending request
      // was already resolved by a prior load, so notify the main window
      // of the current page URL.
      if (window.__LOADER_KEEP_OPEN__ && consumed === false) {
        notifyPageLoaded();
      }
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
    await window.__TAURI_INTERNALS__.invoke("receive_image", {
      id: window.__LOADER_ID__,
      dataUri: dataUri,
    });
  } catch (_) {
    __xagaDiagnostic("ipc_failed");
  }
}
if (window.__LOADER_IMAGE_ONLY__ && document.readyState === "complete")
  __xagaCaptureImage();
