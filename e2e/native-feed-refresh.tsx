// Native integration fixture: all refresh and notification behavior is production code.
import { useRef, useState } from "react";
import { createRoot } from "react-dom/client";
/* oxlint-disable react/only-export-components -- Standalone native test entry point. */
import { getCurrentWindow } from "@tauri-apps/api/window";
import { PlatformContext } from "../src/platform/Platform";
import { TauriPlatform } from "../src/platform/TauriPlatform";
import ErrorSinkProvider from "../src/providers/ErrorSinkProvider";
import FeedsContext from "../src/providers/FeedsContext";
import { ExpandedListProvider } from "../src/providers/ExpandedListProvider";
import { useFeeds } from "../src/hooks/useFeeds";
import type { Feed } from "../src/types";

const platform = new TauriPlatform();
function Refresh() {
  const controller = useRef(new AbortController());
  const { refreshAllFeeds, loading } = useFeeds(controller);
  const [busy, setBusy] = useState(false);
  return (
    <button
      disabled={busy || loading}
      onClick={async () => {
        setBusy(true);
        try {
          await refreshAllFeeds();
        } finally {
          setBusy(false);
        }
      }}
    >
      Refresh
    </button>
  );
}
function Fixture() {
  const [error, setError] = useState<unknown>(null);
  const [loading, setLoading] = useState(false);
  const [loadingFeedIds, setLoadingSet] = useState(new Set<string>());
  const [refreshing, setRefreshing] = useState(false);
  const refreshingRef = useRef(false);
  const refreshAbortRef = useRef(new AbortController());
  const [feeds, setFeeds] = useState<Feed[]>([]);
  return (
    <PlatformContext.Provider value={platform}>
      <ErrorSinkProvider>
        <ExpandedListProvider>
          <FeedsContext.Provider
            value={{
              error,
              loading,
              loadingFeedIds,
              refreshing,
              refreshingRef,
              refreshAbortRef,
              feeds,
              favoriteFeedIds: [],
              setError,
              setLoading,
              setLoadingSet,
              setRefreshing,
              setFeeds,
            }}
          >
            <Refresh />
          </FeedsContext.Provider>
        </ExpandedListProvider>
      </ErrorSinkProvider>
    </PlatformContext.Provider>
  );
}
createRoot(document.getElementById("root")!).render(<Fixture />);
async function waitFor(predicate: () => unknown) {
  const deadline = Date.now() + 15000;
  while (!predicate()) {
    if (Date.now() > deadline)
      throw new Error(
        "Native UI condition timed out: " +
          predicate.toString() +
          "\n" +
          document.body.innerText
      );
    await new Promise((resolve) => setTimeout(resolve, 25));
  }
}
let inspectedAlert = false;
function visibleAlert() {
  const alert = document.querySelector<HTMLElement>('[role="alert"]');
  if (!alert) return false;
  const style = getComputedStyle(alert);
  const bounds = alert.getBoundingClientRect();
  if (!inspectedAlert) {
    inspectedAlert = true;
    console.log(
      "Native alert rendering",
      JSON.stringify({
        hidden: document.hidden,
        visibility: style.visibility,
        opacity: style.opacity,
        width: bounds.width,
        height: bounds.height,
      })
    );
  }
  return (
    bounds.width > 0 &&
    bounds.height > 0 &&
    style.visibility === "visible" &&
    Number(style.opacity) > 0
  );
}
async function verifyFeedSettings() {
  const signal = new AbortController().signal;
  const good = (await platform.listFeeds(signal))?.find(
    ({ id }) => id === "good"
  );
  if (!good || good.articleView !== undefined)
    throw new Error("Existing Feed should inherit the global view");
  const saved = await platform.updateFeedSettings(
    signal,
    good.id,
    good.title,
    "summary"
  );
  if (saved.articleView !== "summary")
    throw new Error("Feed settings response lacked the saved override");

  const outcome = await platform.refreshAllFeeds(signal);
  if (outcome.feeds.find(({ id }) => id === good.id)?.articleView !== "summary")
    throw new Error("Refresh response lacked the saved override");
  const readView = async () => {
    const feed = (await platform.listFeeds(signal))?.find(
      ({ id }) => id === good.id
    );
    if (!feed) throw new Error("The saved Feed is missing");
    return feed.articleView;
  };
  if ((await readView()) !== "summary")
    throw new Error("Refreshing did not preserve the saved Feed override");
  await platform.updateFeedSettings(signal, good.id, good.title, undefined);
  if ((await readView()) !== undefined)
    throw new Error("Clearing the override did not restore inheritance");
  return "Feed preference saved, refreshed, and cleared through native IPC";
}

async function verifyRefreshNotification() {
  await waitFor(() => document.querySelector("button"));
  const refresh = document.querySelector("button")!;
  refresh.click();
  await waitFor(visibleAlert);
  await waitFor(() =>
    document.querySelector('[data-testid="feed-refresh-details"]')
  );
  (
    document.querySelector(
      '[data-testid="feed-refresh-details"]'
    ) as HTMLButtonElement
  ).click();
  await waitFor(() =>
    document.querySelector('[role="dialog"] [data-feed-id="bad"]')
  );
  const failure = document.querySelector('[data-feed-id="bad"]')!;
  const message = failure.textContent ?? "";
  if (
    !failure.querySelector("h3")?.textContent ||
    !failure.querySelector("p")?.textContent
  )
    throw new Error("Incomplete refresh failure details");
  (
    document.querySelector(
      '[data-testid="close-feed-failures"]'
    ) as HTMLButtonElement
  ).click();
  await waitFor(() => !document.querySelector('[role="dialog"]'));
  await waitFor(() => !refresh.disabled);
  (
    document.querySelector(
      '[data-testid="dismiss-notification"]'
    ) as HTMLButtonElement
  ).click();
  await waitFor(() => !document.querySelector('[role="alert"]'));
  refresh.click();
  await waitFor(() => !refresh.disabled);
  await waitFor(visibleAlert);
  return message;
}

try {
  const message = new URLSearchParams(location.search).has("settings-only")
    ? await verifyFeedSettings()
    : await verifyRefreshNotification();
  await getCurrentWindow().setTitle("PASS: " + message);
} catch (error) {
  console.error("Native refresh verification", error);
  await getCurrentWindow().setTitle("FAIL: " + String(error));
}
