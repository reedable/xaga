// @vitest-environment node

import { readFileSync } from "node:fs";
import { createContext, runInContext } from "node:vm";
import { afterEach, describe, expect, it, vi } from "vitest";

const script = readFileSync("src-tauri/src/article_loader.js", "utf8");
function loader(enabled = true) {
  const invoke = vi.fn().mockResolvedValue(undefined);
  const listeners: Record<string, () => void> = {};
  let mutate = () => {};
  const context = createContext({
    window: {
      __TAURI_INTERNALS__: { invoke },
      __LOAD_REMOTE_IMAGE__: enabled,
      addEventListener: (name: string, fn: () => void) => {
        listeners[name] = fn;
      },
    },
    document: {
      contentType: "text/html",
      documentElement: { outerHTML: "<html>Available article</html>" },
      images: [],
      baseURI: "https://example.org/article",
      querySelectorAll: () => [],
    },
    MutationObserver: class {
      constructor(fn: () => void) {
        mutate = fn;
      }
      observe() {}
      disconnect() {}
    },
    URL,
    setTimeout,
    clearTimeout,
  });
  runInContext(script, context);
  return { context, invoke, listeners, mutate: () => mutate() };
}

afterEach(() => vi.useRealTimers());
describe("loader diagnostics", () => {
  it("a failed diagnostic callback does not recursively report itself", async () => {
    const { context, invoke } = loader();
    invoke.mockClear().mockRejectedValue(new Error("transport unavailable"));
    await runInContext("__xagaDiagnostic('script_started')", context);
    expect(invoke).toHaveBeenCalledTimes(1);
  });
});

describe("favicon selection", () => {
  it("prefers 32x32 over 16x16 regardless of declaration order", () => {
    const { context } = loader();
    const link = (href: string, sizes: string) => ({
      rel: "icon",
      getAttribute: (name: string) =>
        ({ href, sizes })[name as "href" | "sizes"],
    });
    context.URL = URL;
    context.document.baseURI = "https://example.org/article";
    context.document.querySelectorAll = () => [
      link("/favicon-16.png", "16x16"),
      link("/favicon-32.png", "32x32"),
    ];

    expect(runInContext("__xagaFaviconCandidates()", context)).toEqual([
      "https://example.org/favicon-32.png",
      "https://example.org/favicon-16.png",
    ]);
  });
  it("orders later ties first and resolves against the document base", () => {
    const { context } = loader();
    context.document.baseURI = "https://cdn.example.org/dir/";
    context.document.querySelectorAll = () =>
      [
        { rel: "icon", href: "first.png", sizes: "32x32" },
        { rel: "apple-touch-icon", href: "touch.png", sizes: "32x32" },
        { rel: "manifest", href: "site.webmanifest", sizes: "" },
        { rel: "icon", href: "second.png", sizes: "16x16 32x32" },
        { rel: "ICON", href: "vector.svg", sizes: "any" },
        { rel: "icon", href: "last.png", sizes: "32x32" },
      ].map(({ rel, href, sizes }) => ({
        rel,
        getAttribute: (name: string) =>
          ({ href, sizes })[name as "href" | "sizes"],
      }));

    expect(runInContext("__xagaFaviconCandidates()", context)).toEqual([
      "https://cdn.example.org/dir/vector.svg",
      "https://cdn.example.org/dir/last.png",
      "https://cdn.example.org/dir/second.png",
      "https://cdn.example.org/dir/first.png",
    ]);
  });

  it("uses the base origin for the conventional icon when no icon is declared", () => {
    const { context } = loader();
    context.document.baseURI = "https://cdn.example.org/dir/";
    expect(runInContext("__xagaFaviconCandidates()", context)).toEqual([
      "https://cdn.example.org/favicon.ico",
    ]);
  });
});

describe("deadline snapshot", () => {
  it("starts capture only once when WebKit repeats the load callback", async () => {
    vi.useFakeTimers();
    const { context, invoke, listeners } = loader();
    context.document.images = [{ src: "https://example.org/image.png" }];

    listeners.load();
    listeners.load();
    await vi.advanceTimersByTimeAsync(300);

    expect(
      invoke.mock.calls.filter(([name]) => name === "receive_html")
    ).toHaveLength(1);
  });
  it("keeps normal settled-page capture working", async () => {
    vi.useFakeTimers();
    const { context, invoke, listeners } = loader();
    runInContext(
      "__xagaFaviconCandidates = function() { return []; }",
      context
    );
    listeners.load();
    await vi.advanceTimersByTimeAsync(300);
    expect(
      invoke.mock.calls.filter(([name]) => name === "receive_html")
    ).toHaveLength(1);
  });
  it("sends image and icon addresses with the deadline snapshot, only once", async () => {
    vi.useFakeTimers();
    const { context, invoke, listeners } = loader();
    context.document.images = [{ src: "https://example.org/image.png" }];
    listeners.load();
    runInContext("window.__xagaCaptureOnTimeout()", context);
    await vi.advanceTimersByTimeAsync(300);
    const captures = invoke.mock.calls.filter(
      ([name]) => name === "receive_html"
    );
    expect(captures).toHaveLength(1);
    expect(captures[0][1]).toMatchObject({
      imageUrls: ["https://example.org/image.png"],
      faviconCandidates: ["https://example.org/favicon.ico"],
    });
  });

  describe("when the page settles just before the deadline", () => {
    async function settledLoader() {
      vi.useFakeTimers();
      const loaded = loader();
      // Native code answers after it has read the page's images.
      let answer = (_consumed: boolean) => {};
      loaded.invoke.mockImplementation((name: string) =>
        name === "receive_html"
          ? new Promise((resolve) => {
              answer = resolve;
            })
          : Promise.resolve()
      );
      loaded.listeners.load();
      await vi.advanceTimersByTimeAsync(300);
      const timeOut = () =>
        runInContext("window.__xagaCaptureOnTimeout()", loaded.context);
      const countCaptures = () =>
        loaded.invoke.mock.calls.filter(([name]) => name === "receive_html")
          .length;
      const respond = async (consumed: boolean) => {
        answer(consumed);
        await vi.advanceTimersByTimeAsync(0);
      };
      expect(countCaptures()).toBe(1);
      return { timeOut, countCaptures, respond };
    }

    it("does not send a capture that native code is still receiving again", async () => {
      const { timeOut, countCaptures, respond } = await settledLoader();
      timeOut();
      expect(countCaptures()).toBe(1);
      await respond(true);
      expect(countCaptures()).toBe(1);
    });
    it("sends a snapshot if native code did not use that capture", async () => {
      const { timeOut, countCaptures, respond } = await settledLoader();
      timeOut();
      await respond(false);
      expect(countCaptures()).toBe(2);
    });
    it("sends the last snapshot that native code requests after using that capture", async () => {
      const { timeOut, countCaptures, respond } = await settledLoader();
      timeOut();
      await respond(true);
      timeOut();
      expect(countCaptures()).toBe(2);
    });
    it("sends a snapshot of a page that was already captured without an article", async () => {
      const { timeOut, countCaptures, respond } = await settledLoader();
      await respond(true);
      timeOut();
      expect(countCaptures()).toBe(2);
    });
  });

  it("delivers available HTML when continuous mutations prevent settling", async () => {
    vi.useFakeTimers();
    const { context, invoke, listeners, mutate } = loader();
    listeners.load();
    for (let i = 0; i < 50; i++) {
      await vi.advanceTimersByTimeAsync(200);
      mutate();
    }
    expect(
      invoke.mock.calls.filter(([name]) => name === "receive_html")
    ).toHaveLength(0);
    runInContext("window.__xagaCaptureOnTimeout()", context);
    await vi.advanceTimersByTimeAsync(1000);
    const captures = invoke.mock.calls.filter(
      ([name]) => name === "receive_html"
    );
    expect(captures).toHaveLength(1);
    expect(captures[0][1]).toMatchObject({
      html: "<html>Available article</html>",
    });
  });
  it("can snapshot before load and does not deliver twice", () => {
    const { context, invoke } = loader();
    runInContext(
      "window.__xagaCaptureOnTimeout(); window.__xagaCaptureOnTimeout()",
      context
    );
    expect(
      invoke.mock.calls.filter(([name]) => name === "receive_html")
    ).toHaveLength(1);
  });
});

describe("native report that the page finished", () => {
  const url = "https://example.org/article";
  function finishedLoader(readyState: string) {
    vi.useFakeTimers();
    const loaded = loader();
    loaded.context.document.readyState = readyState;
    loaded.context.window.location = { href: url };
    const countCaptures = () =>
      loaded.invoke.mock.calls.filter(([name]) => name === "receive_html")
        .length;
    return { ...loaded, countCaptures };
  }

  it("captures once without a load event, before readyState is complete", async () => {
    const { context, countCaptures, listeners } = finishedLoader("interactive");
    context.window.__xagaPageFinished(url);
    await vi.advanceTimersByTimeAsync(300);
    expect(countCaptures()).toBe(1);

    listeners.load();
    context.window.__xagaPageFinished(url);
    await vi.advanceTimersByTimeAsync(300);
    expect(countCaptures()).toBe(1);
  });
  it.each([
    [
      "the window moved to another page",
      "https://example.org/next",
      "complete",
    ],
    ["the document is still being parsed", url, "loading"],
  ])("does not capture when %s", async (_, href, readyState) => {
    const { context, countCaptures, listeners } = finishedLoader(readyState);
    context.window.location.href = href;
    context.window.__xagaPageFinished(url);
    await vi.advanceTimersByTimeAsync(300);
    expect(countCaptures()).toBe(0);

    listeners.load();
    await vi.advanceTimersByTimeAsync(300);
    expect(countCaptures()).toBe(1);
  });
});

describe("visible loader close", () => {
  it("captures the current page again after initial capture completes", async () => {
    vi.useFakeTimers();
    const { context, invoke, listeners } = loader();
    runInContext(
      "__xagaFaviconCandidates = function() { return []; }",
      context
    );
    listeners.load();
    await vi.advanceTimersByTimeAsync(300);
    expect(
      invoke.mock.calls.filter(([name]) => name === "receive_html")
    ).toHaveLength(1);
    runInContext(
      'document.documentElement.outerHTML = "<html>Updated article</html>"; window.__captureAndClose()',
      context
    );
    await vi.advanceTimersByTimeAsync(0);
    expect(invoke).toHaveBeenCalledWith("capture_and_close_loader", {
      html: "<html>Updated article</html>",
      mimeType: "text/html",
      imageUrls: [],
    });
    expect(
      invoke.mock.calls.filter(([name]) => name === "capture_and_close_loader")
    ).toHaveLength(1);
  });
});

describe("article image addresses", () => {
  const remote = "https://example.org/image.png";
  function urls(enabled: boolean, images: object[]) {
    const { context, invoke } = loader(enabled);
    context.fetch = vi.fn();
    context.document.images = images;
    const result = runInContext("__xagaImageUrls()", context);
    // A request from this script would reach the image host a second time.
    expect(context.fetch).not.toHaveBeenCalled();
    const events = invoke.mock.calls.map(([, args]) => args.event);
    return { result, events };
  }

  it("lists each remote image once, by the address the browser selected", () => {
    const { result } = urls(true, [
      { src: "https://example.org/fallback.png", currentSrc: remote },
      { src: remote },
      { src: "data:image/png;base64,YQ==" },
      { src: "" },
    ]);
    expect(result).toEqual([remote]);
  });
  it.each([
    [false, [{ src: remote }], "images_skipped_disabled"],
    [true, [], "images_skipped_no_candidates"],
    [
      true,
      [{ src: "data:image/png;base64,YQ==" }],
      "images_skipped_no_candidates",
    ],
  ])("with saving %s and images %j reports %s", (enabled, images, event) => {
    const { result, events } = urls(enabled, images);
    expect(result).toEqual([]);
    expect(events).toContain(event);
  });
});

describe("shared image acquisition", () => {
  it("sends original SVG bytes", async () => {
    const { context, invoke } = loader();
    const svg =
      '<svg xmlns="http://www.w3.org/2000/svg"><rect width="16" height="16"/></svg>';
    context.Blob = Blob;
    context.FileReader = class {
      result = "";
      onload = () => {};
      async readAsDataURL(blob: Blob) {
        this.result = `data:${blob.type};base64,${Buffer.from(await blob.arrayBuffer()).toString("base64")}`;
        this.onload();
      }
    };
    const fetch = vi
      .fn()
      .mockResolvedValue(
        new Response(svg, { headers: { "content-type": "image/svg+xml" } })
      );
    context.fetch = fetch;
    runInContext(
      "document.contentType='image/svg+xml'; window.location={href:'https://example.org/image.svg'}; window.__LOADER_ID__='test'; window.__LOADER_IMAGE_ONLY__=true",
      context
    );
    await runInContext("__xagaCaptureImage()", context);
    expect(fetch).toHaveBeenCalledWith("https://example.org/image.svg", {
      credentials: "omit",
      cache: "force-cache",
    });
    expect(invoke).toHaveBeenCalledWith("receive_image", {
      id: "test",
      dataUri: `data:image/svg+xml;base64,${Buffer.from(svg).toString("base64")}`,
    });
    await runInContext("__xagaCaptureImage()", context);
    expect(fetch).toHaveBeenCalledTimes(1);
  });
});
