import { act, useEffect } from "react";
import { createRoot } from "react-dom/client";
import { MemoryRouter } from "../test/NavigationRouter";
import { useLocation } from "react-router-dom";
import { afterEach, expect, it, vi } from "vitest";
import useRouter from "./useRouter";
import { ALL_ENTITIES } from "../collections";
import type { Entry, Feed, Topic, NavigationState } from "../types";
import { emptySite } from "../sites";

vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
let root: ReturnType<typeof createRoot> | undefined;
let container: HTMLDivElement;
let router: ReturnType<typeof useRouter>;
let currentLocation: ReturnType<typeof useLocation>;
function Host() {
  const value = useRouter();
  const location = useLocation();
  useEffect(() => {
    router = value;
    currentLocation = location;
  }, [value, location]);
  return null;
}
async function render(state: NavigationState) {
  container = document.createElement("div");
  root = createRoot(container);
  await act(async () =>
    root!.render(
      <MemoryRouter initialEntries={[{ pathname: "/", state }]}>
        <Host />
      </MemoryRouter>
    )
  );
}
afterEach(async () => {
  await act(async () => root?.unmount());
});

it("keeps the resolved Article URL when selecting another Annotation in that Article", async () => {
  await render({
    entryId: "article",
    annotationId: "first",
    url: "https://example.org/article",
    mimeType: "text/html",
  });
  await act(async () =>
    router.selectAnnotation({ id: "second", reference: "article" })
  );
  expect(router.state).toMatchObject({
    entryId: "article",
    annotationId: "second",
    url: "https://example.org/article",
    mimeType: "text/html",
  });
});

it("clears the previous Article URL when selecting an Annotation in a different Article", async () => {
  await render({
    entryId: "article",
    url: "https://example.org/article",
    mimeType: "text/html",
  });
  await act(async () =>
    router.selectAnnotation({ id: "annotation", reference: "other" })
  );
  expect(router.state.entryId).toBe("other");
  expect(router.state.annotationId).toBe("annotation");
  expect(router.state.url).toBeUndefined();
  expect(router.state.mimeType).toBeUndefined();
});

it("uses the URL already carried by an Annotation row when changing Articles", async () => {
  await render({ entryId: "article", url: "https://example.org/article" });
  await act(async () =>
    router.selectAnnotation({
      id: "annotation",
      reference: "other",
      url: "https://example.org/other",
    })
  );
  expect(router.state).toMatchObject({
    entryId: "other",
    annotationId: "annotation",
    url: "https://example.org/other",
  });
});

it("keeps tag selection while reading, and leaves it on collection navigation", async () => {
  await render({ tagIds: ["b", "a"] });
  await act(async () => router.selectTags(["b", "a", "a"]));
  expect(router.state.tagIds).toEqual(["a", "b"]);
  await act(async () =>
    router.selectEntity({
      __kind: "entry",
      id: "entry",
      title: "Entry",
      url: "https://example.org",
      createdAt: "now",
      isFavorite: false,
    } as Entry)
  );
  expect(router.state.tagIds).toEqual(["a", "b"]);
  await act(async () => router.selectTags([]));
  expect(router.state).toEqual({ tagIds: [] });
  await act(async () => router.selectCollection(ALL_ENTITIES));
  expect(router.state.tagIds).toBeUndefined();
});

const feed: Feed = {
  __kind: "feed",
  articleView: null,
  id: "feed",
  title: "Feed",
  createdAt: "2026-01-01",
  url: "https://example.org/feed",
  members: [],
  isFavorite: false,
  entryCount: 2,
  unreadCount: 1,
  savedCount: 0,
};
const topic: Topic = { ...feed, __kind: "topic", threshold: null, id: "topic" };

it.each([
  [feed, { collectionId: feed.id }],
  [topic, { collectionId: topic.id }],
  [emptySite("example.org"), { collectionId: "example.org" }],
  [ALL_ENTITIES, { collectionId: ALL_ENTITIES.id }],
] as const)(
  "routes $0.title through common collection selection without filter route state",
  async (collection, scope) => {
    await render({
      isFavorite: true,
      entryId: "article",
    });
    await act(async () => router.selectCollection(collection));
    expect(router.state).toEqual(scope);
    const selected = router.state;
    await act(async () => router.selectEntity(collection));
    expect(router.state).toBe(selected);
  }
);

it("qualifies a favorite article and keeps article selection in its collection", async () => {
  await render({ collectionId: "example.org" });
  const entry: Entry = {
    __kind: "entry",
    color: null,
    id: "entry",
    title: "Entry",
    createdAt: "2026-01-01",
    url: "https://example.org/article",
    isFavorite: true,
  };
  await act(async () => router.selectEntity(entry));
  expect(router.state).toMatchObject({
    collectionId: "example.org",
    entryId: entry.id,
  });
  expect(router.state.isFavorite).toBeUndefined();
  const favorite = { ...entry, entryCount: 0, unreadCount: 0, savedCount: 0 };
  await act(async () => router.selectFavorite(favorite));
  expect(router.state).toEqual({
    isFavorite: true,
    entryId: entry.id,
    url: entry.url,
    openingOrigin: "ordinary",
    openingRevision: expect.any(Number),
  });
  await act(async () => router.selectEntity(ALL_ENTITIES));
  expect(router.state).toEqual({
    collectionId: ALL_ENTITIES.id,
  });
});

it("keeps collection browsing out of history and preserves article collection snapshots", async () => {
  const a: Entry = {
    __kind: "entry",
    color: null,
    id: "a",
    title: "A",
    url: "https://example.org/a",
    createdAt: "2026-01-01",
    isFavorite: false,
  };
  const b = { ...a, id: "b", title: "B", url: "https://example.org/b" };
  await render({ collectionId: ALL_ENTITIES.id });
  await act(async () => router.selectEntity(a));
  const aLocation = currentLocation;
  const aSnapshot = structuredClone(currentLocation.state);
  await act(async () => router.selectCollection(topic));
  expect(router.state).toEqual({ collectionId: topic.id });
  expect(currentLocation).toBe(aLocation);
  await act(async () => router.selectCollection(feed));
  expect(currentLocation).toBe(aLocation);
  await act(async () => router.selectCollection(emptySite("example.org")));
  expect(currentLocation).toBe(aLocation);
  expect(currentLocation.state).toEqual(aSnapshot);
  await act(async () => router.selectEntity(b));
  expect(router.state).toMatchObject({
    collectionId: "example.org",
    entryId: "b",
  });
  const bLocation = currentLocation;
  await act(async () => router.selectCollection(ALL_ENTITIES));
  expect(router.state).toEqual({ collectionId: ALL_ENTITIES.id });
  expect(currentLocation).toBe(bLocation);
  await act(async () => router.goBack());
  expect(router.state).toEqual(aSnapshot);
  await act(async () => router.selectCollection(topic));
  expect(currentLocation.state).toEqual(aSnapshot);
  await act(async () => router.goForward());
  expect(router.state).toMatchObject({
    collectionId: "example.org",
    entryId: "b",
  });
  await act(async () => router.goBack());
  expect(router.state).toEqual(aSnapshot);
});

it("records a switched view without adding history or changing the entry's collection", async () => {
  await render({
    collectionId: "feed",
    entryId: "article",
    url: "https://a.example/",
  });
  const length = window.history.length;
  await act(async () =>
    router.selectCollection({ id: "topic" }, { keepReader: true })
  );
  await act(async () => router.replaceArticleView("reader"));
  // Browsing continues in the Topic, while the entry keeps its Feed.
  expect(router.state).toMatchObject({
    collectionId: "topic",
    entryId: "article",
    articleView: "reader",
  });
  expect(currentLocation.state).toMatchObject({
    collectionId: "feed",
    articleView: "reader",
  });
  expect(window.history.length).toBe(length);
});

it("starts another article without the previous article's view", async () => {
  await render({ entryId: "article", url: "https://a.example/" });
  await act(async () => router.replaceArticleView("reader"));
  await act(async () => router.selectUrl("https://b.example/"));
  expect(router.state.articleView).toBeUndefined();
});

it("keeps a resolved type that browser history has and React has not rendered", async () => {
  await render({ entryId: "article", url: "https://a.example/" });
  const previous = window.history.state;
  window.history.replaceState(
    {
      usr: {
        entryId: "article",
        url: "https://a.example/",
        mimeType: "application/pdf",
      },
    },
    ""
  );
  try {
    await act(async () => router.replaceArticleView("reader"));
    expect(router.state.mimeType).toBe("application/pdf");
  } finally {
    window.history.replaceState(previous, "");
  }
});

it("qualifies a Collection that is opened from Favorites, apart from its own place", async () => {
  await render({ collectionId: ALL_ENTITIES.id });
  await act(async () => router.selectFavorite(feed));
  expect(router.state).toEqual({ collectionId: "feed", isFavorite: true });
  await act(async () => router.selectCollection(feed));
  expect(router.state).toEqual({ collectionId: "feed" });
});

it("opens one Tag as a Collection and several together", async () => {
  await render({ collectionId: ALL_ENTITIES.id });
  await act(async () => router.selectTags(["a", "a"]));
  expect(router.state).toEqual({ collectionId: "a" });
  await act(async () => router.selectTags(["b", "a"]));
  expect(router.state).toEqual({ tagIds: ["a", "b"] });
});

it.each([
  [
    "another article",
    () =>
      router.selectEntity({
        __kind: "entry",
        id: "other",
        title: "Other",
        url: "https://example.org/other",
        createdAt: "2026-01-01",
        isFavorite: false,
      } as Entry),
    { entryId: "other" },
  ],
  [
    "an annotation of another article",
    () => router.selectAnnotation({ id: "note", reference: "other" }),
    { entryId: "other", annotationId: "note" },
  ],
  [
    "a link",
    () => router.selectUrl("https://example.org/link"),
    { url: "https://example.org/link" },
  ],
  ["nothing, once it is deleted", () => router.clearDeletedArticle(["a"]), {}],
] as const)(
  "lists All Items when %s opens from a favorite article",
  async (_, open, opened) => {
    await render({ entryId: "a", isFavorite: true });
    await act(async () => void open());
    expect(router.state).toMatchObject({
      collectionId: ALL_ENTITIES.id,
      ...opened,
    });
    expect(router.state.isFavorite).toBeUndefined();
  }
);

it("keeps a favorite article's list when one of its annotations is selected", async () => {
  await render({ entryId: "a", isFavorite: true });
  await act(async () =>
    router.selectAnnotation({ id: "note", reference: "a" })
  );
  expect(router.state).toMatchObject({
    entryId: "a",
    annotationId: "note",
    isFavorite: true,
  });
  expect(router.state.collectionId).toBeUndefined();
});

it("keeps the favorite qualifier while articles open from a favorite Collection", async () => {
  await render({ collectionId: "feed", isFavorite: true });
  await act(async () =>
    router.selectAnnotation({ id: "note", reference: "a" })
  );
  await act(async () =>
    router.selectAnnotation({ id: "note", reference: "b" })
  );
  expect(router.state).toMatchObject({
    collectionId: "feed",
    isFavorite: true,
    entryId: "b",
  });
});

it("leaves a Collection that is gone for All Items and keeps the article", async () => {
  await render({ collectionId: "gone", isFavorite: true, entryId: "a" });
  await act(async () => router.leaveCollection());
  expect(router.state).toMatchObject({
    collectionId: ALL_ENTITIES.id,
    entryId: "a",
  });
  expect(router.state.isFavorite).toBeUndefined();
});

it("leaves several Tags for All Items and keeps the article", async () => {
  await render({ tagIds: ["a", "b"], entryId: "a" });
  await act(async () => router.leaveCollection());
  expect(router.state.tagIds).toBeUndefined();
  expect(router.state).toMatchObject({
    collectionId: ALL_ENTITIES.id,
    entryId: "a",
  });
});
