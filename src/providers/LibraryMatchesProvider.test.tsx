import { act, useEffect } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { useLibraryMatchesError } from "./LibraryMatchesContext";
import { LibraryMatchesProvider } from "./LibraryMatchesProvider";

const mocks = vi.hoisted(() => {
  const subscription = () => vi.fn().mockResolvedValue(() => {});
  return {
    changed: () => {},
    platform: {
      matchLibrary: vi.fn(),
      onUnreadChanged: subscription(),
      onEmbeddingsChanged: subscription(),
      onBookmarkChanged: subscription(),
      onAnnotationChanged: subscription(),
      onAnnotationReplaced: subscription(),
      onAnnotationDeleted: subscription(),
      onEntryTagsChanged: subscription(),
      onAnnotationTagsChanged: subscription(),
      onTagsChanged: subscription(),
    },
    sink: { pushError: vi.fn() },
    filter: {
      filter: "all",
      libraryFilter: { tagIds: [], text: "words" },
      libraryFiltering: true,
    },
    favorites: [],
    tree: [],
    folders: [],
  };
});
vi.mock("../platform/Platform", () => ({ usePlatform: () => mocks.platform }));
vi.mock("../hooks/useErrorSink", () => ({ useErrorSink: () => mocks.sink }));
vi.mock("../hooks/useCollectionFilter", () => ({
  useCollectionFilter: () => mocks.filter,
}));
vi.mock("./HistoryNavigationContext", () => ({
  useHistoryNavigation: () => undefined,
}));
vi.mock("./FavoritesContext", () => ({
  useFavorites: () => ({ favorites: mocks.favorites, tree: mocks.tree }),
}));
vi.mock("./SmartFoldersContext", () => ({
  useSmartFolders: () => ({ folders: mocks.folders }),
}));
vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);

let root: ReturnType<typeof createRoot>;
beforeEach(() => {
  vi.useFakeTimers();
  mocks.platform.onUnreadChanged.mockImplementation(async (callback) => {
    mocks.changed = callback;
    return () => {};
  });
  root = createRoot(document.createElement("div"));
});
afterEach(async () => {
  await act(async () => root.unmount());
  vi.useRealTimers();
});
const wait = (ms: number) => act(async () => vi.advanceTimersByTimeAsync(ms));

it("runs one match at a time and matches once more for later changes", async () => {
  const finish: (() => void)[] = [];
  mocks.platform.matchLibrary.mockImplementation(
    () => new Promise((resolve) => finish.push(() => resolve({})))
  );
  await act(async () =>
    root.render(<LibraryMatchesProvider children={null} />)
  );
  await wait(250);
  expect(mocks.platform.matchLibrary).toHaveBeenCalledOnce();

  for (let change = 0; change < 3; change++) {
    mocks.changed();
    await wait(500);
  }
  expect(mocks.platform.matchLibrary).toHaveBeenCalledOnce();

  await act(async () => finish[0]());
  expect(mocks.platform.matchLibrary).toHaveBeenCalledTimes(2);
  await act(async () => finish[1]());
  await wait(500);
  expect(mocks.platform.matchLibrary).toHaveBeenCalledTimes(2);
});

it("offers another try when the first match of a filter fails", async () => {
  let failure: ReturnType<typeof useLibraryMatchesError>;
  function Capture() {
    const value = useLibraryMatchesError();
    useEffect(() => {
      failure = value;
    }, [value]);
    return null;
  }
  mocks.platform.matchLibrary.mockRejectedValue(new Error("fixture failure"));
  await act(async () =>
    root.render(
      <LibraryMatchesProvider>
        <Capture />
      </LibraryMatchesProvider>
    )
  );
  await wait(250);
  expect(failure).toBeDefined();
  mocks.platform.matchLibrary.mockResolvedValue({});
  await act(async () => failure!.retry());
  await wait(250);
  expect(failure).toBeUndefined();
});
