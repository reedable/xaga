import { act, useEffect } from "react";
import { createRoot } from "react-dom/client";
import { MemoryRouter } from "../../test/NavigationRouter";
import { afterEach, expect, it, vi } from "vitest";
import type { Feed, Topic } from "../../domain";
import { CollectionProviders } from "../../test/CollectionProviders";
import useRouter from "../../hooks/useRouter";
import { emptySite } from "../../sites";
import FeedList from "./FeedList";
import SiteList from "./SiteList";
import TopicList from "./TopicList";
vi.mock("../../hooks/useLibraryReadOnly", () => ({
  useLibraryReadOnly: () => false,
}));
vi.mock("react-virtuoso", () => import("../../test/mockVirtuoso"));

vi.mock("../../hooks/useFeeds", () => ({
  useFeeds: () => ({ loadingFeedIds: new Set<string>() }),
}));
const mocks = vi.hoisted(() => ({
  countKind: "unread" as "unread" | "saved" | null,
}));
vi.mock("../../platform/Platform", () => ({ usePlatform: () => ({}) }));
vi.mock("../../hooks/useErrorSink", () => ({
  useErrorSink: () => ({ pushError: vi.fn() }),
}));
vi.mock("../../hooks/useCollectionFilter", () => ({
  useCollectionFilter: () => ({ countKind: mocks.countKind }),
}));
vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);

const feed: Feed = {
  __kind: "feed",
  articleView: null,
  id: "feed",
  title: "Feed",
  createdAt: "2026-01-01",
  url: "https://example.org/feed",
  members: [],
  isFavorite: false,
  entryCount: 5,
  unreadCount: 3,
  savedCount: 2,
};
const topic: Topic = {
  ...feed,
  __kind: "topic",
  threshold: null,
  id: "topic",
  title: "Topic",
};
const site = {
  ...emptySite("example.org"),
  entryCount: 5,
  unreadCount: 3,
  savedCount: 2,
};
let root: ReturnType<typeof createRoot>;
let container: HTMLDivElement;
let router: ReturnType<typeof useRouter>;
function Observe() {
  const value = useRouter();
  useEffect(() => {
    router = value;
  }, [value]);
  return null;
}
afterEach(async () => {
  await act(async () => root.unmount());
  container.remove();
});

it.each([
  ["feed", "unread", "3"],
  ["topic", "saved", "2"],
  ["site", "unread", "3"],
  ["feed", null, undefined],
] as const)(
  "selects a %s from the sidebar with its %s count",
  async (kind, countKind, count) => {
    mocks.countKind = countKind;
    container = document.createElement("div");
    document.body.append(container);
    root = createRoot(container);
    await act(async () =>
      root.render(
        <MemoryRouter initialEntries={[{ pathname: "/", state: {} }]}>
          <CollectionProviders
            lists={{ feeds: [feed], topics: [topic], sites: [site] }}
          >
            <Observe />
            {kind === "feed" && (
              <FeedList
                isExpanded
                feeds={[feed]}
                onEditFeed={vi.fn()}
                onClickHeader={vi.fn()}
              />
            )}
            {kind === "topic" && (
              <TopicList
                isExpanded
                topics={[topic]}
                onEditTopic={vi.fn()}
                onClickHeader={vi.fn()}
              />
            )}
            {kind === "site" && (
              <SiteList
                isExpanded
                sites={[site]}
                onEditSite={vi.fn()}
                onClickHeader={vi.fn()}
              />
            )}
          </CollectionProviders>
        </MemoryRouter>
      )
    );
    const collection = { feed, topic, site }[kind];
    const row = [
      ...container.querySelectorAll<HTMLElement>(".MuiListItemButton-root"),
    ].find((item) => item.textContent?.includes(collection.title))!;
    expect(row).toBeDefined();
    expect(
      row
        .closest('[role="listitem"]')
        ?.querySelector<HTMLElement>("[data-collection-count]")?.dataset
        .collectionCount
    ).toBe(count);
    await act(async () => row.click());
    expect(router.state).toEqual({ collectionId: collection.id });
    expect(row.classList.contains("Mui-selected")).toBe(true);
  }
);
