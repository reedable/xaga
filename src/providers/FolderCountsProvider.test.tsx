import { act, useEffect } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { FavoriteNode } from "../favorites";
import type { Counts } from "../utils/collectionCounts";
import { CollectionProviders } from "../test/CollectionProviders";
import { useFolderCounts } from "./FolderCountsContext";
import { FolderCountsProvider } from "./FolderCountsProvider";

const platform = vi.hoisted(() => {
  const subscription = () => vi.fn().mockResolvedValue(() => {});
  return {
    countFolders: vi.fn(),
    onUnreadChanged: subscription(),
    onEmbeddingsChanged: subscription(),
    onBookmarkChanged: subscription(),
    onAnnotationChanged: subscription(),
    onAnnotationReplaced: subscription(),
    onAnnotationDeleted: subscription(),
    onEntryTagsChanged: subscription(),
    onAnnotationTagsChanged: subscription(),
    onTagsChanged: subscription(),
  };
});
const sink = vi.hoisted(() => ({ pushError: vi.fn() }));
vi.mock("../platform/Platform", () => ({ usePlatform: () => platform }));
vi.mock("../hooks/useErrorSink", () => ({ useErrorSink: () => sink }));
vi.mock("../hooks/useCollectionFilter", () => ({
  useCollectionFilter: () => ({ countKind: null, countAll: true }),
}));
vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);

let counts: ReadonlyMap<string, Counts> | undefined;
function Capture() {
  const value = useFolderCounts();
  useEffect(() => {
    counts = value;
  }, [value]);
  return null;
}
let root: ReturnType<typeof createRoot>;
const render = (favorites: FavoriteNode[]) =>
  act(async () =>
    root.render(
      <CollectionProviders lists={{ favorites }}>
        <FolderCountsProvider>
          <Capture />
        </FolderCountsProvider>
      </CollectionProviders>
    )
  );
const folder = (children: FavoriteNode[]): FavoriteNode => ({
  type: "group",
  id: "research",
  title: "Research",
  children,
});

beforeEach(() => {
  vi.clearAllMocks();
  counts = undefined;
  platform.countFolders.mockResolvedValue([
    { id: "research", entryCount: 4, unreadCount: 2, savedCount: 1 },
  ]);
  root = createRoot(document.createElement("div"));
});
afterEach(async () => act(async () => root.unmount()));

it("counts every folder in one request, and again when one holds something else", async () => {
  await render([folder([])]);
  expect(platform.countFolders).toHaveBeenCalledOnce();
  expect(counts?.get("research")).toEqual({
    entryCount: 4,
    unreadCount: 2,
    savedCount: 1,
  });
  await render([folder([{ type: "feed", id: "feed" }])]);
  expect(platform.countFolders).toHaveBeenCalledTimes(2);
});

it("makes no request without a folder", async () => {
  await render([{ type: "feed", id: "feed" }]);
  expect(platform.countFolders).not.toHaveBeenCalled();
  expect(counts).toBeUndefined();
});
