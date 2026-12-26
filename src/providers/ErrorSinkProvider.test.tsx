import { act, useEffect } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, describe, expect, it, vi } from "vitest";
import { useErrorSink } from "../hooks/useErrorSink";
import { PlatformContext, type Platform } from "../platform/Platform";
import type { ArticleDiagnostic } from "../types";
import ArticleLoadError from "../utils/ArticleLoadError";
import ErrorSinkProvider from "./ErrorSinkProvider";
import FaviconLoadError from "../utils/FaviconLoadError";

vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
const mounted: ReturnType<typeof createRoot>[] = [];
afterEach(async () => {
  for (const root of mounted.splice(0)) await act(() => root.unmount());
  document.body.innerHTML = "";
});

function Trigger() {
  const { pushError } = useErrorSink();
  return (
    <button
      data-testid="fail-article"
      onClick={() =>
        pushError(
          new ArticleLoadError("test-id", "fetch", {
            code: "app:error",
            message: "Something went wrong.",
            detail: "private exception",
          })
        )
      }
    >
      Fail article
    </button>
  );
}

describe("article error details", () => {
  it("opens the correct attempt and copies details without rendering technical text", async () => {
    const report: ArticleDiagnostic = {
      id: "test-id",
      mode: "load",
      startedAtMs: 0,
      outcome: "failed",
      droppedEvents: 0,
      events: [
        {
          elapsedMs: 100,
          source: "native",
          step: "capture_wait",
          outcome: "failed",
          code: "article:timeout",
          detail: "private technical detail",
        },
      ],
    };
    const read = vi.fn().mockResolvedValue(report);
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, "clipboard", {
      configurable: true,
      value: { writeText },
    });
    const container = document.createElement("div");
    document.body.appendChild(container);
    const root = createRoot(container);
    mounted.push(root);
    await act(() =>
      root.render(
        <PlatformContext.Provider
          value={{ getArticleDiagnostic: read } as unknown as Platform}
        >
          <ErrorSinkProvider>
            <Trigger />
          </ErrorSinkProvider>
        </PlatformContext.Provider>
      )
    );
    const click = async (label: string) => {
      const button = [...document.querySelectorAll("button")].find(
        (b) => b.getAttribute("data-testid") === label
      );
      expect(button, label).toBeDefined();
      await act(async () => {
        button!.click();
      });
    };
    await click("fail-article");
    await click("diagnostic-details");
    expect(read).toHaveBeenCalledWith("test-id");
    expect(document.body.textContent).toContain("article:timeout");
    expect(document.body.textContent).not.toContain("private technical detail");
    expect(document.body.textContent).not.toContain("private exception");
    await click("copy-diagnostics");
    expect(JSON.parse(writeText.mock.calls[0][0])).toEqual(report);
    expect(
      document.querySelector('[role="dialog"] [role="status"]')?.textContent
    ).toMatch(/\S/);
  });
});

it.each([false, true])(
  "shows favicon warning without claiming article failure (remedy=%s)",
  async (retry) => {
    let push: (error: unknown) => void = () => {};
    function Capture() {
      const nextPush = useErrorSink().pushError;
      useEffect(() => {
        push = nextPush;
      }, [nextPush]);
      return null;
    }
    const container = document.createElement("div");
    document.body.appendChild(container);
    const root = createRoot(container);
    mounted.push(root);
    await act(() =>
      root.render(
        <ErrorSinkProvider>
          <Capture />
        </ErrorSinkProvider>
      )
    );
    const failure = new FaviconLoadError("https://example.org/article", retry);
    await act(() => push(failure));
    const alert = document.querySelector('[role="alert"]');
    expect(alert?.textContent).toContain(failure.message);
    expect(alert?.getAttribute("data-severity")).toBe("warning");
    expect(alert?.textContent).toContain(failure.message);
    // A second notification for the same article must not replace the first.
    await act(() =>
      push(new FaviconLoadError("https://example.org/article", !retry))
    );
    expect(alert?.textContent).toContain(failure.message);
  }
);

it("shows native network errors through the existing sink and diagnostic action", async () => {
  let deliver: (error: unknown) => void = () => {};
  const stop = vi.fn();
  const subscribe = vi.fn(async (callback: (error: unknown) => void) => {
    deliver = callback;
    return stop;
  });
  const container = document.createElement("div");
  document.body.appendChild(container);
  const root = createRoot(container);
  await act(() =>
    root.render(
      <ErrorSinkProvider subscribeErrors={subscribe}>{null}</ErrorSinkProvider>
    )
  );
  await act(() =>
    deliver({
      code: "proxy:blocked",
      message: "fixture-network-error",
      detail: "main; private evidence",
      diagnosticId: "network-1",
    })
  );
  expect(document.querySelector('[role="alert"]')?.textContent).toContain(
    "fixture-network-error"
  );
  expect(
    document.querySelector('[data-testid="diagnostic-details"]')
  ).not.toBeNull();
  expect(document.body.textContent).not.toContain("private evidence");
  await act(() => root.unmount());
  expect(stop).toHaveBeenCalledOnce();
});

it("shows the image-load message and diagnostics through the existing AppError contract", async () => {
  let push: (error: unknown) => void = () => {};
  function CaptureImageError() {
    const nextPush = useErrorSink().pushError;
    useEffect(() => {
      push = nextPush;
    }, [nextPush]);
    return null;
  }
  const container = document.createElement("div");
  document.body.appendChild(container);
  const root = createRoot(container);
  mounted.push(root);
  await act(() =>
    root.render(
      <ErrorSinkProvider>
        <CaptureImageError />
      </ErrorSinkProvider>
    )
  );
  const log = vi.spyOn(console, "error").mockImplementation(() => {});
  try {
    await act(() =>
      push({
        code: "app:error",
        message: "fixture-image-error",
        detail: "One or more local article images could not be resolved.",
        diagnosticId: "image-attempt",
      })
    );
    expect(document.body.textContent).toContain("fixture-image-error");
    expect(
      document.querySelector('[data-testid="diagnostic-details"]')
    ).not.toBeNull();
    expect(document.body.textContent).not.toContain("One or more local");
  } finally {
    log.mockRestore();
  }
});

it("queues concurrent errors, retains diagnostic identity through Details, and times each plain toast separately", async () => {
  vi.useFakeTimers();
  const log = vi.spyOn(console, "error").mockImplementation(() => {});
  let push: (error: unknown) => void = () => {};
  function Capture() {
    const nextPush = useErrorSink().pushError;
    useEffect(() => {
      push = nextPush;
    }, [nextPush]);
    return null;
  }
  const read = vi.fn(async (id: string) => ({ id, events: [] }));
  const container = document.createElement("div");
  document.body.appendChild(container);
  const root = createRoot(container);
  mounted.push(root);
  const alert = () => document.querySelector('[role="alert"]')!;
  try {
    await act(() =>
      root.render(
        <PlatformContext.Provider
          value={{ getArticleDiagnostic: read } as unknown as Platform}
        >
          <ErrorSinkProvider>
            <Capture />
          </ErrorSinkProvider>
        </PlatformContext.Provider>
      )
    );
    await act(() => {
      push({
        code: "app:error",
        message: "First failure",
        detail: "",
        diagnosticId: "first",
      });
      push(new FaviconLoadError("https://example.org", false, "second"));
    });
    await act(() => vi.advanceTimersByTimeAsync(10000));
    expect(alert().textContent).toContain("First failure");
    await act(() =>
      [...alert().querySelectorAll("button")]
        .find((b) => b.getAttribute("data-testid") === "diagnostic-details")!
        .click()
    );
    expect(read).toHaveBeenLastCalledWith("first");
    await act(() =>
      push({ code: "app:error", message: "Third failure", detail: "" })
    );
    await act(() =>
      [...document.querySelectorAll("button")]
        .find((b) => b.getAttribute("data-testid") === "close")!
        .click()
    );
    expect(alert().textContent).toContain("First failure");
    await act(() =>
      alert()
        .querySelector<HTMLButtonElement>(
          'button[data-testid="dismiss-notification"]'
        )!
        .click()
    );
    expect(alert().getAttribute("data-severity")).toBe("warning");
    await act(() =>
      [...alert().querySelectorAll("button")]
        .find((b) => b.getAttribute("data-testid") === "diagnostic-details")!
        .click()
    );
    expect(read).toHaveBeenLastCalledWith("second");
    await act(() =>
      [...document.querySelectorAll("button")]
        .find((b) => b.getAttribute("data-testid") === "close")!
        .click()
    );
    await act(() =>
      alert()
        .querySelector<HTMLButtonElement>(
          'button[data-testid="dismiss-notification"]'
        )!
        .click()
    );
    expect(alert().textContent).toContain("Third failure");
    await act(() =>
      push({ code: "app:error", message: "Fourth failure", detail: "" })
    );
    await act(() => vi.advanceTimersByTimeAsync(5999));
    expect(alert().textContent).toContain("Third failure");
    await act(() => vi.advanceTimersByTimeAsync(1));
    expect(alert().textContent).toContain("Fourth failure");
    await act(() => vi.advanceTimersByTimeAsync(5999));
    expect(alert().textContent).toContain("Fourth failure");
    await act(() => vi.advanceTimersByTimeAsync(1));
    expect(document.querySelector('[role="alert"]')).toBeNull();
  } finally {
    vi.useRealTimers();
    log.mockRestore();
  }
});

it("keeps refresh failures until dismissal and presents each failure separately", async () => {
  vi.useFakeTimers();
  const log = vi.spyOn(console, "error").mockImplementation(() => {});
  const { feedRefreshError } = await import("../utils/feedRefreshError");
  const failures = [
    {
      id: "one",
      title: "First fixture feed",
      code: "feed:http" as const,
      message: "fixture-network-error",
    },
    {
      id: "two",
      title: "Second fixture feed",
      code: "feed:http-blocked" as const,
      message: "fixture-transport-policy",
    },
  ];
  let push: (error: unknown) => void = () => {};
  function CaptureRefresh() {
    const nextPush = useErrorSink().pushError;
    useEffect(() => {
      push = nextPush;
    }, [nextPush]);
    return null;
  }
  const root = createRoot(
    document.body.appendChild(document.createElement("div"))
  );
  mounted.push(root);
  try {
    await act(() =>
      root.render(
        <ErrorSinkProvider>
          <CaptureRefresh />
        </ErrorSinkProvider>
      )
    );
    await act(() => push(feedRefreshError(failures)));
    await act(() => vi.advanceTimersByTimeAsync(60000));
    const alert = document.querySelector('[role="alert"]')!;
    expect(alert).not.toBeNull();
    for (const failure of failures)
      expect(alert.textContent).not.toContain(failure.title);
    const details = document.querySelector<HTMLButtonElement>(
      '[data-testid="feed-refresh-details"]'
    )!;
    await act(() => {
      details.focus();
      details.click();
    });
    const dialog = document.querySelector('[role="dialog"]')!;
    expect(dialog.querySelectorAll("li")).toHaveLength(failures.length);
    for (const failure of failures) {
      const row = dialog.querySelector(`[data-feed-id="${failure.id}"]`)!;
      expect(row.querySelector("h3")?.textContent).toBe(failure.title);
      expect(row.querySelector("p")?.textContent).toBe(failure.message);
    }
    await act(() => vi.advanceTimersByTimeAsync(60000));
    expect(document.querySelector('[role="dialog"]')).not.toBeNull();
    await act(() =>
      document
        .querySelector<HTMLButtonElement>(
          '[data-testid="close-feed-failures"]'
        )!
        .click()
    );
    expect(document.querySelector('[role="alert"]')).not.toBeNull();
    await act(() =>
      document
        .querySelector<HTMLButtonElement>(
          '[data-testid="dismiss-notification"]'
        )!
        .click()
    );
    await act(() => vi.advanceTimersByTimeAsync(1000));
    expect(document.querySelector('[role="alert"]')).toBeNull();
  } finally {
    log.mockRestore();
    vi.useRealTimers();
  }
});

it("retains accepted errors, suppresses aborts and duplicate favicons, and opens the retained group", async () => {
  let push: (error: unknown) => void = () => {};
  function Capture() {
    const nextPush = useErrorSink().pushError;
    useEffect(() => {
      push = nextPush;
    }, [nextPush]);
    return null;
  }
  const retain = vi.fn(async () => "retained-group");
  const open = vi.fn(async () => {});
  const platform = {
    retainErrorNotification: retain,
    openErrorConsole: open,
  } as unknown as Platform;
  const root = createRoot(
    document.body.appendChild(document.createElement("div"))
  );
  mounted.push(root);
  await act(() =>
    root.render(
      <PlatformContext.Provider value={platform}>
        <ErrorSinkProvider>
          <Capture />
        </ErrorSinkProvider>
      </PlatformContext.Provider>
    )
  );
  await act(() => {
    push(new DOMException("fixture cancellation", "AbortError"));
    push(
      new FaviconLoadError("https://fixture.test/article", false, "attempt")
    );
    push(new FaviconLoadError("https://fixture.test/article", true));
  });
  expect(retain).toHaveBeenCalledOnce();
  expect(retain.mock.calls[0]).toEqual([
    expect.objectContaining({
      target: "https://fixture.test/article",
      diagnosticId: "attempt",
    }),
  ]);
  await act(() =>
    document
      .querySelector<HTMLButtonElement>('[data-testid="open-error-console"]')!
      .click()
  );
  expect(open).toHaveBeenCalledWith("retained-group");
});

it("retains each failed feed and opens a batch without selecting an arbitrary feed", async () => {
  let push: (error: unknown) => void = () => {};
  function Capture() {
    const nextPush = useErrorSink().pushError;
    useEffect(() => {
      push = nextPush;
    }, [nextPush]);
    return null;
  }
  const retain = vi.fn(async () => "retained-group");
  const open = vi.fn(async () => {});
  const log = vi.spyOn(console, "error").mockImplementation(() => {});
  const { feedRefreshError } = await import("../utils/feedRefreshError");
  const failures = ["a", "b"].map((id) => ({
    id,
    title: id,
    code: "feed:http" as const,
    message: "fixture failure",
  }));
  const root = createRoot(
    document.body.appendChild(document.createElement("div"))
  );
  mounted.push(root);
  try {
    await act(() =>
      root.render(
        <PlatformContext.Provider
          value={
            {
              retainErrorNotification: retain,
              openErrorConsole: open,
            } as unknown as Platform
          }
        >
          <ErrorSinkProvider>
            <Capture />
          </ErrorSinkProvider>
        </PlatformContext.Provider>
      )
    );
    await act(() => push(feedRefreshError(failures)));
    expect(retain).toHaveBeenCalledTimes(2);
    failures.forEach((failure, index) =>
      expect(retain.mock.calls[index]).toEqual([
        expect.objectContaining({
          target: failure.id,
          operation: "refresh",
          feedFailure: failure,
        }),
      ])
    );
    await act(() =>
      document
        .querySelector<HTMLButtonElement>('[data-testid="open-error-console"]')!
        .click()
    );
    expect(open).toHaveBeenCalledWith(null);
  } finally {
    log.mockRestore();
  }
});

it("shows one notification for failed reads with one cause and retains each of them", async () => {
  let push: (error: unknown, cause?: "index-read") => void = () => {};
  function Capture() {
    const nextPush = useErrorSink().pushError;
    useEffect(() => {
      push = nextPush;
    }, [nextPush]);
    return null;
  }
  const retain = vi.fn(async () => "retained-group");
  const root = createRoot(
    document.body.appendChild(document.createElement("div"))
  );
  mounted.push(root);
  await act(() =>
    root.render(
      <PlatformContext.Provider
        value={{ retainErrorNotification: retain } as unknown as Platform}
      >
        <ErrorSinkProvider>
          <Capture />
        </ErrorSinkProvider>
      </PlatformContext.Provider>
    )
  );
  await act(() => {
    push(new Error("counts"), "index-read");
    push(new Error("list"), "index-read");
  });
  expect(retain).toHaveBeenCalledTimes(2);
  const dismiss = () =>
    document.querySelector<HTMLButtonElement>(
      '[data-testid="dismiss-notification"]'
    );
  await act(() => dismiss()!.click());
  // A second queued notification would replace the dismissed one.
  await act(() => new Promise((resolve) => setTimeout(resolve, 500)));
  expect(dismiss()).toBeNull();
});
