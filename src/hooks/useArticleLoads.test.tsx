import { act, useEffect } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { ArticleLoadProgress } from "../components/content/ArticleLoadProgress";
import { useArticleLoads } from "./useArticleLoads";

const mocks = vi.hoisted(() => ({
  platform: { getFetchSettings: vi.fn() },
  sink: { pushError: vi.fn() },
}));
vi.mock("../platform/Platform", () => ({ usePlatform: () => mocks.platform }));
vi.mock("./useErrorSink", () => ({ useErrorSink: () => mocks.sink }));
vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);

const article = "https://example.org/article";
const other = "https://example.org/other";
let root: ReturnType<typeof createRoot>;
let container: HTMLDivElement;
let hook: ReturnType<typeof useArticleLoads>;

function Host({ url }: { url: string }) {
  const value = useArticleLoads(url);
  useEffect(() => {
    hook = value;
  }, [value]);
  return value.articleLoad ? (
    <ArticleLoadProgress load={value.articleLoad} />
  ) : null;
}
const show = (url: string) => act(async () => root.render(<Host url={url} />));
const wait = (ms: number) =>
  act(async () => void (await vi.advanceTimersByTimeAsync(ms)));
const bar = () => container.querySelector('[role="progressbar"]');
const fill = () => bar()?.firstElementChild as HTMLElement | null | undefined;
const isFull = () => fill()?.className.includes("Full") ?? false;

/** Starts a load that the test settles. */
async function start(url = article) {
  const controller = new AbortController();
  let succeed!: () => void;
  let fail!: (error: Error) => void;
  let result!: Promise<unknown>;
  await act(async () => {
    result = hook
      .trackLoad(
        url,
        controller.signal,
        () =>
          new Promise<void>((resolve, reject) => {
            succeed = resolve;
            fail = reject;
          })
      )
      .catch((error: unknown) => error);
  });
  return {
    abort: () => act(async () => controller.abort()),
    succeed: () => act(async () => succeed()),
    fail: (error: Error) =>
      act(async () => {
        fail(error);
        expect(await result).toBe(error);
      }),
  };
}

beforeEach(async () => {
  vi.clearAllMocks();
  vi.useFakeTimers();
  mocks.platform.getFetchSettings.mockResolvedValue({
    loaderTimeoutSecs: "10",
  });
  container = document.createElement("div");
  root = createRoot(container);
  await show(article);
});
afterEach(async () => {
  await act(async () => root.unmount());
  vi.useRealTimers();
});

it("fills over the timeout in effect when each load starts", async () => {
  const first = await start();
  expect(bar()?.getAttribute("aria-label")).toMatch(/\S/);
  expect(fill()?.style.animationDuration).toBe("10000ms");
  mocks.platform.getFetchSettings.mockResolvedValue({
    loaderTimeoutSecs: "30",
  });
  await wait(1000);
  expect(fill()?.style.animationDuration).toBe("10000ms");
  await first.succeed();
  await wait(100);
  await start();
  expect(fill()?.style.animationDuration).toBe("30000ms");
});

it("counts the time spent reading the timeout", async () => {
  let read!: (value: { loaderTimeoutSecs: string }) => void;
  mocks.platform.getFetchSettings.mockReturnValue(
    new Promise((resolve) => (read = resolve))
  );
  await start();
  expect(bar()).not.toBeNull();
  expect(fill()).toBeNull();
  await wait(250);
  await act(async () => read({ loaderTimeoutSecs: "10" }));
  expect(fill()?.style.animationDelay).toBe("-250ms");
});

it("shows a load that ends early as full for 100 ms", async () => {
  const load = await start();
  await wait(2000);
  expect(isFull()).toBe(false);
  await load.succeed();
  expect(isFull()).toBe(true);
  await wait(99);
  expect(isFull()).toBe(true);
  await wait(1);
  expect(bar()).toBeNull();
});

it("stays until a load that outlasts the timeout ends", async () => {
  const load = await start();
  await wait(15_000);
  expect(bar()).not.toBeNull();
  await load.succeed();
  expect(isFull()).toBe(true);
  await wait(100);
  expect(bar()).toBeNull();
});

it("finishes the same way when a load fails, and passes the error on", async () => {
  const load = await start();
  await load.fail(new Error("Unreachable"));
  expect(isFull()).toBe(true);
  await wait(100);
  expect(bar()).toBeNull();
});

it("disappears at once when a load is canceled", async () => {
  const load = await start();
  await load.abort();
  expect(bar()).toBeNull();
  await load.succeed();
  expect(bar()).toBeNull();
});

it("shows a load only for its own article", async () => {
  const load = await start();
  await show(other);
  expect(bar()).toBeNull();
  await wait(3000);
  await show(article);
  expect(fill()?.style.animationDelay).toBe("-3000ms");
  await show(other);
  await load.succeed();
  expect(bar()).toBeNull();
});

it("starts a new load from empty while the last one is still full", async () => {
  const first = await start();
  await wait(2000);
  await first.succeed();
  expect(isFull()).toBe(true);
  await start();
  expect(isFull()).toBe(false);
  expect(fill()?.style.animationDelay).toMatch(/^-?0ms$/);
  await wait(100);
  expect(bar()).not.toBeNull();
});

it("keeps showing a load when an overlapping one ends", async () => {
  await start();
  const second = await start();
  await second.succeed();
  expect(isFull()).toBe(false);
  await wait(100);
  expect(bar()).not.toBeNull();
});

it("reports an unreadable timeout without interrupting the load", async () => {
  const error = new Error("Unreadable");
  mocks.platform.getFetchSettings.mockRejectedValue(error);
  const load = await start();
  expect(mocks.sink.pushError).toHaveBeenCalledWith(error);
  expect(bar()).not.toBeNull();
  await load.succeed();
  expect(isFull()).toBe(true);
});
