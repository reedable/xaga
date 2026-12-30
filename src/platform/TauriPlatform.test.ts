import { beforeEach, describe, expect, it, vi } from "vitest";

// Favorites the openUrl scheme allowlist: only web/mail schemes reach the system
// opener; file:/javascript:/data: and custom schemes must be refused before
// the plugin is called.
const { openUrlMock } = vi.hoisted(() => ({ openUrlMock: vi.fn() }));
const { invokeMock } = vi.hoisted(() => ({ invokeMock: vi.fn() }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: invokeMock }));
const { closeRequested } = vi.hoisted(() => ({
  closeRequested: vi.fn().mockResolvedValue(() => {}),
}));
vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => ({ label: "main", onCloseRequested: closeRequested }),
}));
vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: openUrlMock }));
// TauriPlatform registers a module-load event listener; no-op it under test.
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn().mockResolvedValue(() => {}),
}));

import { onDocumentConflict } from "../events/documentConflict";
import { TauriPlatform } from "./TauriPlatform";
import samples from "./native/generated/samples.json";

it("reports an annotation save conflict for its parent entry and still rejects", async () => {
  const error = {
    code: "entry:external-edit",
    message: "Fixture conflict",
    detail: "",
  };
  invokeMock.mockRejectedValueOnce(error);
  const listener = vi.fn();
  const unsubscribe = onDocumentConflict(listener);
  try {
    await expect(
      new TauriPlatform().deleteAnnotation(new AbortController().signal, {
        id: "annotation-1",
        reference: "entry-1",
      })
    ).rejects.toEqual({
      ...error,
      operation: "delete_annotation",
      target: "entry-1",
    });
    expect(listener).toHaveBeenCalledExactlyOnceWith({
      kind: "entry",
      id: "entry-1",
    });
  } finally {
    unsubscribe();
  }
});

it("reads the embedding startup state from the native boundary", async () => {
  const status = samples.embeddingStartupStatus[0];
  invokeMock.mockResolvedValueOnce(status);
  await expect(new TauriPlatform().embeddingStartupState()).resolves.toEqual(
    status
  );
  expect(invokeMock).toHaveBeenLastCalledWith("embedding_startup_state");
});

it("maps All Entities counts from the native boundary", async () => {
  invokeMock.mockResolvedValueOnce({
    entryCount: 12,
    unreadCount: 4,
    savedCount: 7,
  });
  await expect(new TauriPlatform().getAllEntitiesCounts()).resolves.toEqual({
    entryCount: 12,
    unreadCount: 4,
    savedCount: 7,
  });
  expect(invokeMock).toHaveBeenLastCalledWith("get_all_entities_counts");
});

it("maps Site summaries and sends Site filters through the native boundary", async () => {
  invokeMock.mockResolvedValueOnce([
    {
      hostname: "example.com",
      entryCount: 2,
      unreadCount: 1,
      savedCount: 1,
    },
  ]);
  const platform = new TauriPlatform();
  await expect(
    platform.listSites(new AbortController().signal)
  ).resolves.toEqual([
    {
      id: "example.com",
      title: "example.com",
      __kind: "site",
      entryCount: 2,
      unreadCount: 1,
      savedCount: 1,
    },
  ]);

  invokeMock.mockResolvedValueOnce([]);
  await platform.listSiteEntries(
    new AbortController().signal,
    "example.com",
    "saved"
  );
  expect(invokeMock).toHaveBeenLastCalledWith("list_site_entries", {
    hostname: "example.com",
    entityFilter: "saved",
  });
});

it("maps the Saved count of Feeds, Topics and Smart Folder evaluations", async () => {
  const platform = new TauriPlatform();
  const signal = new AbortController().signal;
  invokeMock.mockResolvedValueOnce([
    {
      id: "feed",
      title: "Feed",
      url: "https://example.com/feed",
      articleView: null,
      summary: null,
      createdAt: "2026-01-01T00:00:00Z",
      updatedAt: null,
      entryCount: 5,
      unreadCount: 3,
      savedCount: 2,
      isFavorite: false,
      members: [],
    },
  ]);
  await expect(platform.listFeeds(signal)).resolves.toMatchObject([
    { __kind: "feed", entryCount: 5, unreadCount: 3, savedCount: 2 },
  ]);
  invokeMock.mockResolvedValueOnce([
    { ...samples.topic[0], entryCount: 5, unreadCount: 3, savedCount: 2 },
  ]);
  await expect(platform.listTopics(signal)).resolves.toMatchObject([
    { __kind: "topic", entryCount: 5, unreadCount: 3, savedCount: 2 },
  ]);
  invokeMock.mockResolvedValueOnce({
    ...samples.smartFolderEvaluation[0],
    entryCount: 6,
    unreadCount: 1,
    savedCount: 4,
  });
  await expect(
    platform.evaluateSmartFolder(signal, "folder", false)
  ).resolves.toMatchObject({ entryCount: 6, unreadCount: 1, savedCount: 4 });
});

it("rejects All Entities counts when the index is unavailable", async () => {
  const error = {
    code: "index:not-built",
    message: "Fixture index",
    detail: "",
  };
  invokeMock.mockRejectedValueOnce(error);
  await expect(
    new TauriPlatform().getAllEntitiesCounts()
  ).rejects.toMatchObject({ code: "index:not-built" });
});

it("preserves native download evidence when reading diagnostics", async () => {
  const download = {
    loaderLabel: "loader-0",
    sourceUrl: "https://example.org/",
    currentUrl: "https://example.org/",
    downloadUrl: "https://example.org/favicon.ico",
    destination: "/Downloads/favicon.ico",
    success: null,
  };
  invokeMock.mockResolvedValueOnce({
    id: "attempt",
    startedAtMs: 1,
    mode: "refresh",
    outcome: "succeeded",
    events: [
      {
        elapsedMs: 10,
        source: "native",
        step: "download_requested",
        outcome: "warning",
        code: "article:download-rejected",
        detail: "",
        download,
      },
    ],
    droppedEvents: 0,
  });
  const result = await new TauriPlatform().getArticleDiagnostic("attempt");
  expect(result?.events[0].download).toEqual(download);
});

describe("TauriPlatform.openUrl scheme allowlist", () => {
  const platform = new TauriPlatform();

  beforeEach(() => openUrlMock.mockClear());

  it.each(["http://example.com/", "https://example.com/", "mailto:a@b.com"])(
    "opens allowed scheme: %s",
    async (url) => {
      await platform.openUrl(url);
      expect(openUrlMock).toHaveBeenCalledWith(url);
    }
  );

  it.each([
    "file:///etc/passwd",
    "javascript:alert(1)",
    "data:text/html,<script>alert(1)</script>",
  ])("refuses disallowed scheme: %s", async (url) => {
    await platform.openUrl(url);
    expect(openUrlMock).not.toHaveBeenCalled();
  });
});

it("deduplicates native errors delivered during startup backlog drain", async () => {
  const { listen } = await import("@tauri-apps/api/event");
  const stop = vi.fn();
  const error = {
    code: "proxy:blocked",
    message: "Remote content was blocked.",
    detail: "main",
    diagnosticId: "network-1",
  };
  vi.mocked(listen).mockImplementationOnce(async (_name, handler) => {
    handler({ payload: error } as never);
    return stop;
  });
  invokeMock.mockResolvedValueOnce([error]);
  const deliver = vi.fn();
  const unlisten = await new TauriPlatform().onError(deliver);
  expect(vi.mocked(listen)).toHaveBeenLastCalledWith(
    "app:error",
    expect.any(Function),
    { target: { kind: "WebviewWindow", label: "main" } }
  );
  expect(invokeMock).toHaveBeenLastCalledWith("take_ui_errors");
  expect(deliver).toHaveBeenCalledExactlyOnceWith(error);
  unlisten();
  expect(stop).toHaveBeenCalledOnce();
});

it("awaits pending edits before deciding whether the window may close", async () => {
  closeRequested.mockClear();
  let finish!: (saved: boolean) => void;
  const saved = new Promise<boolean>((resolve) => {
    finish = resolve;
  });
  await new TauriPlatform().onWindowCloseRequested(() => saved);
  const event = { preventDefault: vi.fn() };
  let completed = false;
  const closing = closeRequested.mock.calls[0][0](event).then(() => {
    completed = true;
  });
  await Promise.resolve();
  expect(completed).toBe(false);
  finish(false);
  await closing;
  expect(event.preventDefault).toHaveBeenCalledOnce();
});

it("allows closing after edits have been saved", async () => {
  closeRequested.mockClear();
  await new TauriPlatform().onWindowCloseRequested(async () => true);
  const event = { preventDefault: vi.fn() };
  await closeRequested.mock.calls[0][0](event);
  expect(event.preventDefault).not.toHaveBeenCalled();
});

it("maps a Feed's description, and its absence, from the native boundary", async () => {
  const feed = {
    title: "Feed",
    url: "https://example.com/feed",
    createdAt: "2026-01-01T00:00:00Z",
    updatedAt: null,
    entryCount: 0,
    unreadCount: 0,
    savedCount: 0,
    isFavorite: false,
    articleView: null,
    members: [],
  };
  invokeMock.mockResolvedValueOnce([
    { ...feed, id: "described", summary: "Notes from the field" },
    { ...feed, id: "undescribed", summary: null },
  ]);
  const feeds = await new TauriPlatform().listFeeds(
    new AbortController().signal
  );
  expect(feeds.map(({ summary }) => summary)).toEqual([
    "Notes from the field",
    null,
  ]);
});

it("preserves article favorites across discovery and side-effect-free scope reads", async () => {
  const payload = {
    ...samples.entry[0],
    id: "article",
    isUnread: true,
    isFavorite: true,
  };
  const platform = new TauriPlatform();
  invokeMock.mockResolvedValueOnce([payload]);
  expect(
    (await platform.listFavoriteEntries(new AbortController().signal))[0]
      .isFavorite
  ).toBe(true);
  invokeMock.mockResolvedValueOnce({
    ...samples.article[0],
    ...payload,
  });
  expect(
    (await platform.readArticleScope(new AbortController().signal, "article"))
      .isUnread
  ).toBe(true);
  expect(invokeMock).toHaveBeenLastCalledWith("read_article_scope", {
    id: "article",
  });
});

it("carries bookmark colors through commands, list payloads, and events", async () => {
  const payload = {
    ...samples.entry[0],
    id: "marked",
    isSaved: true,
    color: "violet",
  };
  const platform = new TauriPlatform();
  invokeMock.mockResolvedValueOnce({ entry: payload, indexUpdated: true });
  const updated = await platform.addBookmark(
    new AbortController().signal,
    "marked",
    "violet"
  );
  expect(invokeMock).toHaveBeenLastCalledWith("add_bookmark", {
    id: "marked",
    color: "violet",
  });
  expect(updated.entry.color).toBe("violet");
  expect(updated.entry).not.toHaveProperty("isBookmarked");
  invokeMock.mockResolvedValueOnce([
    { ...samples.listEntity[0], id: "marked", isSaved: true, color: "violet" },
  ]);
  const entities = await platform.listAllEntities(
    new AbortController().signal,
    "saved"
  );
  expect(entities[0]).toMatchObject({
    id: "marked",
    color: "violet",
    isSaved: true,
  });
  const listener = vi.fn();
  await platform.onBookmarkChanged(listener);
  const { listen } = await import("@tauri-apps/api/event");
  const handler = vi
    .mocked(listen)
    .mock.calls.findLast(([name]) => name === "bookmark:changed")![1];
  for (const color of ["blue", "green", null]) {
    handler({
      event: "bookmark:changed",
      id: 0,
      payload: { ...payload, color, isSaved: color !== null },
    });
    expect(listener).toHaveBeenLastCalledWith(
      expect.objectContaining({
        id: "marked",
        color,
        isSaved: color !== null,
      })
    );
  }
});

it("maps each collection row's own tag IDs", async () => {
  const entry = {
    ...samples.listEntity[0],
    id: "article",
    tagIds: ["46fa4a27-1ddf-448a-a5e6-95691a29c602"],
  };
  const annotation = {
    ...entry,
    id: "annotation",
    reference: entry.id,
    isSaved: true,
    tagIds: ["46fa4a27-1ddf-448a-a5e6-95691a29c603"],
  };
  invokeMock.mockResolvedValueOnce([entry, annotation]);
  const platform = new TauriPlatform();
  const entities = await platform.listAllEntities(
    new AbortController().signal,
    "all"
  );
  expect(entities.map(({ tagIds }) => tagIds)).toEqual([
    entry.tagIds,
    annotation.tagIds,
  ]);
});

it("carries Site favorite hostnames through discovery and generic mutation commands", async () => {
  const platform = new TauriPlatform();
  const target = { type: "site" as const, hostname: "www.example.com" };
  invokeMock.mockResolvedValueOnce({
    favorites: [target, { type: "entry", id: "article" }],
  });
  expect(await platform.listFavorites(new AbortController().signal)).toEqual([
    target,
    { type: "entry", id: "article" },
  ]);
  invokeMock.mockResolvedValueOnce(undefined);
  await platform.setFavorite(target, true);
  expect(invokeMock).toHaveBeenLastCalledWith("set_favorite", {
    target,
    favorited: true,
  });
  invokeMock.mockResolvedValueOnce({
    favorites: [{ type: "site", id: "not-a-hostname-field" }],
  });
  await expect(
    platform.listFavorites(new AbortController().signal)
  ).rejects.toThrow();
});

it("creates and reads tag identities through the native boundary", async () => {
  const platform = new TauriPlatform();
  const tag = { id: "46fa4a27-1ddf-448a-a5e6-95691a29c602", name: "Research" };
  const domainTag = { id: tag.id, title: tag.name, __kind: "tag" };
  invokeMock.mockResolvedValueOnce(tag);
  expect(await platform.createTag(" RESEARCH ")).toEqual(domainTag);
  expect(invokeMock).toHaveBeenLastCalledWith("create_tag", {
    name: " RESEARCH ",
  });
  invokeMock.mockResolvedValueOnce(null);
  await platform.exportTaggedArticles(domainTag.id);
  // The interface sends the Tag's ID and no path.
  expect(invokeMock).toHaveBeenLastCalledWith("export_tagged_articles", {
    id: domainTag.id,
  });
  const snapshot = { tags: [tag], renaming: [], deleting: [], merging: [] };
  invokeMock.mockResolvedValueOnce(snapshot);
  expect(await platform.readTagStatus(new AbortController().signal)).toEqual({
    ...snapshot,
    tags: [domainTag],
  });
  expect(invokeMock).toHaveBeenLastCalledWith("read_tag_status");
  invokeMock.mockResolvedValueOnce({
    ...snapshot,
    tags: [{ ...tag, id: "research" }],
  });
  await expect(
    platform.readTagStatus(new AbortController().signal)
  ).rejects.toThrow();
  const controller = new AbortController();
  controller.abort();
  invokeMock.mockResolvedValueOnce(snapshot);
  await expect(platform.readTagStatus(controller.signal)).rejects.toThrow();
});

it("delivers committed tag creation payloads and retains listener cleanup", async () => {
  const { listen } = await import("@tauri-apps/api/event");
  const cleanup = vi.fn();
  vi.mocked(listen).mockResolvedValueOnce(cleanup);
  const listener = vi.fn();
  const result = await new TauriPlatform().onTagCreated(listener);
  const handler = vi
    .mocked(listen)
    .mock.calls.findLast(([name]) => name === "tag:created")![1];
  const tag = { id: "46fa4a27-1ddf-448a-a5e6-95691a29c602", name: "Research" };
  handler({ event: "tag:created", id: 0, payload: tag });
  expect(listener).toHaveBeenCalledWith({
    id: tag.id,
    title: tag.name,
    __kind: "tag",
  });
  expect(result).toBe(cleanup);
});

it("carries an Entry assignment delta through commands and notifications", async () => {
  const platform = new TauriPlatform();
  const tagId = "46fa4a27-1ddf-448a-a5e6-95691a29c602";
  const change = { entryId: "article", tagId, assigned: true };
  invokeMock.mockResolvedValueOnce([tagId]);
  expect(
    await platform.readEntryTags(new AbortController().signal, "article")
  ).toEqual([tagId]);
  expect(invokeMock).toHaveBeenLastCalledWith("read_entry_tags", {
    id: "article",
  });
  invokeMock.mockResolvedValueOnce(change);
  expect(await platform.setEntryTag("article", tagId, true)).toEqual(change);
  expect(invokeMock).toHaveBeenLastCalledWith("set_entry_tag", {
    id: "article",
    tagId,
    assigned: true,
  });
  const { listen } = await import("@tauri-apps/api/event");
  const callback = vi.fn();
  await platform.onEntryTagsChanged(callback);
  const handler = vi
    .mocked(listen)
    .mock.calls.findLast(([name]) => name === "entry-tags:changed")![1];
  handler({ event: "entry-tags:changed", id: 0, payload: change });
  expect(callback).toHaveBeenCalledWith(change);
});

it("queries tag intersections and counts over the native read boundary", async () => {
  const platform = new TauriPlatform();
  const ids = [
    "46fa4a27-1ddf-448a-a5e6-95691a29c602",
    "46fa4a27-1ddf-448a-a5e6-95691a29c603",
  ];
  invokeMock.mockResolvedValueOnce([]);
  expect(
    await platform.listTagEntities(new AbortController().signal, ids, "saved")
  ).toEqual([]);
  expect(invokeMock).toHaveBeenLastCalledWith("list_tag_entities", {
    tagIds: ids,
    entityFilter: "saved",
  });
  invokeMock.mockResolvedValueOnce(3);
  expect(await platform.countTagUnread(new AbortController().signal, ids)).toBe(
    3
  );
  expect(invokeMock).toHaveBeenLastCalledWith("count_tag_unread", {
    tagIds: ids,
  });
  const counts = [{ id: ids[0], entryCount: 6, unreadCount: 2, savedCount: 5 }];
  invokeMock.mockResolvedValueOnce(counts);
  expect(await platform.countTags(new AbortController().signal)).toEqual(
    counts
  );
  expect(invokeMock).toHaveBeenLastCalledWith("count_tags");
  const controller = new AbortController();
  controller.abort();
  invokeMock.mockResolvedValueOnce([]);
  await expect(
    platform.listTagEntities(controller.signal, [], "all")
  ).rejects.toThrow();
});

it("reads the counts and the items of folders in Favorites", async () => {
  const platform = new TauriPlatform();
  const { signal } = new AbortController();
  const asOf = "2026-01-15T12:00:00.000Z";
  const counts = [
    { id: "folder", entryCount: 3, unreadCount: 2, savedCount: 1 },
  ];
  invokeMock.mockResolvedValueOnce(counts);
  expect(await platform.countFolders(signal, asOf)).toEqual(counts);
  expect(invokeMock).toHaveBeenLastCalledWith("count_folders", { asOf });
  invokeMock.mockResolvedValueOnce([]);
  expect(
    await platform.listFolderEntities(signal, "folder", "unread", asOf)
  ).toEqual([]);
  expect(invokeMock).toHaveBeenLastCalledWith("list_folder_entities", {
    id: "folder",
    entityFilter: "unread",
    asOf,
  });
});

it("carries tag rename status and typed definition notifications", async () => {
  const platform = new TauriPlatform();
  const id = "46fa4a27-1ddf-448a-a5e6-95691a29c602";
  const snapshot = {
    tags: [{ id, name: "Changed" }],
    renaming: [id],
    deleting: [],
    merging: [],
  };
  invokeMock.mockResolvedValueOnce(snapshot);
  const domainSnapshot = {
    ...snapshot,
    tags: [{ id, title: "Changed", __kind: "tag" }],
  };
  expect(await platform.renameTag(id, "Changed")).toEqual(domainSnapshot);
  expect(invokeMock).toHaveBeenLastCalledWith("rename_tag", {
    id,
    name: "Changed",
  });
  invokeMock.mockResolvedValueOnce(snapshot);
  expect(await platform.readTagStatus(new AbortController().signal)).toEqual(
    domainSnapshot
  );
  invokeMock.mockResolvedValueOnce({
    ...snapshot,
    deleting: [id],
    merging: [],
  });
  expect(await platform.deleteTag(id, [])).toEqual({
    ...domainSnapshot,
    deleting: [id],
    merging: [],
  });
  expect(invokeMock).toHaveBeenLastCalledWith("delete_tag", {
    id,
    smartFolderIds: [],
  });
  const { listen } = await import("@tauri-apps/api/event");
  const callback = vi.fn();
  await platform.onTagsChanged(callback);
  const handler = vi
    .mocked(listen)
    .mock.calls.findLast(([name]) => name === "tags:changed")![1];
  handler({ event: "tags:changed", id: 0, payload: snapshot });
  expect(callback).toHaveBeenCalledWith(domainSnapshot);
});

it("sends explicit merge intent and validates the surviving identity snapshot", async () => {
  const snapshot = {
    tags: [{ id: "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa", name: "Work" }],
    renaming: [],
    deleting: [],
    merging: [
      {
        sourceId: "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa",
        destinationId: "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb",
        survivorId: "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa",
        destinationName: "Work",
      },
    ],
  };
  invokeMock.mockResolvedValueOnce(snapshot);
  await expect(
    new TauriPlatform().mergeTags(
      "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa",
      "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb",
      "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa",
      []
    )
  ).resolves.toEqual({
    ...snapshot,
    tags: [
      {
        id: "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa",
        title: "Work",
        __kind: "tag",
      },
    ],
  });
  expect(invokeMock).toHaveBeenLastCalledWith("merge_tags", {
    sourceId: "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa",
    destinationId: "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb",
    losingId: "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa",
    smartFolderIds: [],
  });
});

it("parses hierarchical membership and forwards typed organization through the native boundary", async () => {
  const platform = new TauriPlatform();
  const favorites = [
    {
      type: "group",
      id: "g",
      title: "Research",
      children: [{ type: "entry", id: "article" }],
    },
  ];
  invokeMock.mockResolvedValueOnce({ favorites });
  expect(await platform.listFavorites(new AbortController().signal)).toEqual(
    favorites
  );
  const edit = {
    action: "move" as const,
    node: { type: "entry" as const, id: "article" },
    parent: "g",
  };
  await platform.organizeFavorites(edit);
  expect(invokeMock).toHaveBeenLastCalledWith("organize_favorites", { edit });
  const listener = vi.fn();
  const stop = await platform.onFavoriteChanged(listener);
  const { listen } = await import("@tauri-apps/api/event");
  const handler = vi
    .mocked(listen)
    .mock.calls.findLast(([name]) => name === "favorites:organized")![1];
  handler({ event: "favorites:organized", id: 0, payload: edit });
  expect(listener).toHaveBeenCalledWith({ edit });
  stop();
});

it("sends the filter to the View menu and delivers the item chosen there", async () => {
  const platform = new TauriPlatform();
  await platform.setCollectionFilterMenu("saved");
  expect(invokeMock).toHaveBeenLastCalledWith("set_collection_filter_menu", {
    value: "saved",
  });
  const listener = vi.fn();
  await platform.onCollectionFilterSelected(listener);
  const { listen } = await import("@tauri-apps/api/event");
  const handler = vi
    .mocked(listen)
    .mock.calls.findLast(([name]) => name === "menu:collection-filter")![1];
  handler({ event: "menu:collection-filter", id: 0, payload: "unread" });
  expect(listener).toHaveBeenCalledExactlyOnceWith("unread");
  handler({ event: "menu:collection-filter", id: 0, payload: "invalid" });
  expect(listener).toHaveBeenCalledTimes(1);
});

it("reads one count per History period and lists a period under the filter", async () => {
  const platform = new TauriPlatform();
  const signal = new AbortController().signal;
  const asOf = "2026-12-17T12:00:00Z";
  const periods = [
    { type: "today" as const },
    { type: "year" as const, year: 2025 },
  ];
  const counts = [3, 5];
  invokeMock.mockResolvedValueOnce(counts);
  expect(
    await platform.countHistoryEntries(signal, periods, asOf, "unread")
  ).toEqual(counts);
  expect(invokeMock).toHaveBeenLastCalledWith("count_history_entries", {
    periods,
    asOf,
    entityFilter: "unread",
  });
  invokeMock.mockResolvedValueOnce(counts.slice(1));
  await expect(
    platform.countHistoryEntries(signal, periods, asOf, "unread")
  ).rejects.toThrow();

  const entry = { ...samples.entry[0], id: "article" };
  invokeMock.mockResolvedValueOnce([
    { entry, visitedAt: asOf, articleView: "reader" },
    { entry, visitedAt: asOf, articleView: null },
  ]);
  const visited = await platform.listHistoryEntries(
    signal,
    periods[0],
    asOf,
    "unread",
    ""
  );
  expect(visited.map(({ articleView }) => articleView)).toEqual([
    "reader",
    null,
  ]);
  expect(visited[0]).toMatchObject({
    entry: { id: "article" },
    visitedAt: asOf,
  });
  expect(invokeMock).toHaveBeenLastCalledWith("list_history_entries", {
    period: periods[0],
    asOf,
    entityFilter: "unread",
    text: "",
  });

  invokeMock.mockResolvedValueOnce([{ entry, importedAt: asOf }]);
  expect(await platform.listImportedEntries(signal, "saved")).toMatchObject([
    { entry: { id: "article" }, importedAt: asOf },
  ]);
  expect(invokeMock).toHaveBeenLastCalledWith("list_imported_entries", {
    entityFilter: "saved",
  });
});

it("decodes typed per-feed refresh failures and successful empty passes", async () => {
  const failure = {
    id: "notes",
    title: "Field notes",
    code: "feed:http",
    message: "Couldn't reach this feed.",
  };
  invokeMock.mockResolvedValueOnce({ feeds: [], failures: [failure] });
  expect(
    await new TauriPlatform().refreshAllFeeds(new AbortController().signal)
  ).toEqual({ feeds: [], failures: [failure] });
  expect(invokeMock).toHaveBeenLastCalledWith("refresh_all_feeds", {});
  invokeMock.mockResolvedValueOnce({ feeds: [], failures: [] });
  expect(
    await new TauriPlatform().refreshAllFeeds(new AbortController().signal)
  ).toEqual({ feeds: [], failures: [] });
});

it("transports fetch limits as exact decimal strings without numeric conversion", async () => {
  const platform = new TauriPlatform();
  const settings = {
    refererAllowed: false,
    gzipAllowed: false,
    httpAllowed: false,
    connectNonstandardPortsAllowed: false,
    maxRedirects: "3",
    loaderTimeoutSecs: "18446744073709551615",
    feedTimeoutSecs: "0",
    feedMaxBodyBytes: "9007199254740993",
    easyPrivacyRefreshDays: "4",
  };
  invokeMock.mockResolvedValueOnce(settings);
  expect(await platform.getFetchSettings()).toEqual(settings);
  expect(invokeMock).toHaveBeenLastCalledWith("get_fetch_settings");
  invokeMock.mockResolvedValueOnce(undefined);
  await platform.setFetchSetting({
    setting: "feedMaxBodyBytes",
    value: "9007199254740993",
  });
  expect(invokeMock).toHaveBeenLastCalledWith("set_fetch_setting", {
    change: { setting: "feedMaxBodyBytes", value: "9007199254740993" },
  });
});

it("reads, toggles, and receives annotation assignments with both target IDs", async () => {
  const platform = new TauriPlatform();
  const tagId = "46fa4a27-1ddf-448a-a5e6-95691a29c602";
  const change = {
    entryId: "parent",
    annotationId: "annotation",
    tagId,
    assigned: true,
  };
  invokeMock.mockResolvedValueOnce([tagId]);
  expect(
    await platform.readAnnotationTags(
      new AbortController().signal,
      "parent",
      "annotation"
    )
  ).toEqual([tagId]);
  expect(invokeMock).toHaveBeenLastCalledWith("read_annotation_tags", {
    entryId: "parent",
    annotationId: "annotation",
  });
  invokeMock.mockResolvedValueOnce(change);
  expect(
    await platform.setAnnotationTag("parent", "annotation", tagId, true)
  ).toEqual(change);
  expect(invokeMock).toHaveBeenLastCalledWith("set_annotation_tag", {
    entryId: "parent",
    annotationId: "annotation",
    tagId,
    assigned: true,
  });
  const { listen } = await import("@tauri-apps/api/event");
  const callback = vi.fn();
  await platform.onAnnotationTagsChanged(callback);
  const handler = vi
    .mocked(listen)
    .mock.calls.findLast(([name]) => name === "annotation-tags:changed")![1];
  handler({ event: "annotation-tags:changed", id: 0, payload: change });
  expect(callback).toHaveBeenCalledWith(change);
});

it("maps tag browsing annotation results to their parent reference", async () => {
  const platform = new TauriPlatform();
  invokeMock.mockResolvedValueOnce([
    {
      id: "annotation",
      title: "Passage",
      reference: "parent",
      createdAt: "today",
      effectiveAt: "today",
      url: "https://example.org/a",
      isUnread: false,
      isFavorite: false,
      isSaved: true,
      tagIds: [],
      color: "blue",
    },
  ]);
  expect(
    await platform.listTagEntities(new AbortController().signal, [], "all")
  ).toEqual([
    {
      __kind: "annotation",
      isSaved: true,
      id: "annotation",
      title: "Passage",
      reference: "parent",
      createdAt: "today",
      effectiveAt: "today",
      url: "https://example.org/a",
      tagIds: [],
      color: "blue",
    },
  ]);
});

it("passes typed library status, selected upgrade path and restart through native IPC", async () => {
  const platform = new TauriPlatform();
  const status = {
    path: "/tmp/selected-library",
    appVersion: "0.16",
    storedVersion: "0.15",
    pendingTarget: null,
    readOnlyCause: "older",
    metadataError: null,
    openBlocked: false,
  };
  invokeMock.mockResolvedValueOnce(status);
  expect(await platform.getLibraryStatus()).toEqual(status);
  expect(invokeMock).toHaveBeenLastCalledWith("get_library_status");
  invokeMock.mockResolvedValueOnce({ state: "running", progress: null });
  await platform.startLibraryUpgrade(status.path, true);
  expect(invokeMock).toHaveBeenLastCalledWith("start_library_upgrade", {
    backup: true,
    path: status.path,
  });
  invokeMock.mockResolvedValueOnce({
    state: "succeeded",
    report: {
      converted: 0,
      unchanged: 0,
      reconciled: 0,
      skipped: [],
      errors: [],
    },
    restarting: false,
    readError: null,
  });
  expect((await platform.getLibraryUpgrade()).state).toBe("succeeded");
  invokeMock.mockResolvedValueOnce("Restart could not be started");
  expect(await platform.restartAfterLibraryUpgrade()).toBe(
    "Restart could not be started"
  );
  expect(invokeMock).toHaveBeenLastCalledWith("restart_after_library_upgrade");
});

it("opens the fixed Xaga releases page through the native browser opener", async () => {
  const platform = new TauriPlatform();
  await platform.openUrl("https://github.com/reedable/xaga/releases");
  expect(openUrlMock).toHaveBeenLastCalledWith(
    "https://github.com/reedable/xaga/releases"
  );
});

const nativeEntry = {
  ...samples.entry[0],
  id: "92cc55a3-4fad-43d7-b43e-c9f58b9fe30c",
  title: "Private document title",
  url: "https://example.com/private",
  isUnread: true,
};

it.each([
  {
    command: "list_entries",
    read: (platform: TauriPlatform, signal: AbortSignal) =>
      platform.listEntries(signal, nativeEntry.url),
  },
  {
    command: "search_by_entity",
    read: (platform: TauriPlatform, signal: AbortSignal) =>
      platform.queryByEntity(signal, nativeEntry.id),
  },
])(
  "keeps valid results and logs rejected items from $command",
  async ({ command, read }) => {
    const warn = vi.spyOn(console, "warn").mockImplementation(() => {});
    try {
      const valid = { ...nativeEntry, kind: "entry", similarity: 0.8 };
      const rejectedId = "07d9cfad-2334-485d-8534-bde46ea51331";
      invokeMock.mockResolvedValueOnce([
        { ...valid, id: rejectedId, title: { content: valid.title } },
        valid,
        { ...valid, id: valid.title, createdAt: null },
      ]);
      const platform = new TauriPlatform();
      const signal = new AbortController().signal;

      expect(await read(platform, signal)).toEqual([
        expect.objectContaining({ id: valid.id, title: valid.title }),
      ]);
      expect(warn).toHaveBeenCalledTimes(2);
      expect(warn).toHaveBeenNthCalledWith(
        1,
        "[TauriPlatform]",
        "Rejected native payload",
        { name: command, id: rejectedId, codes: [expect.any(String)] }
      );
      expect(warn).toHaveBeenNthCalledWith(
        2,
        "[TauriPlatform]",
        "Rejected native payload",
        { name: command, id: undefined, codes: [expect.any(String)] }
      );
      expect(JSON.stringify(warn.mock.calls)).not.toContain(valid.title);

      warn.mockClear();
      invokeMock.mockResolvedValueOnce([valid]);
      await read(platform, signal);
      expect(warn).not.toHaveBeenCalled();

      const failure = new Error("IPC failed");
      invokeMock.mockRejectedValueOnce(failure);
      await expect(read(platform, signal)).rejects.toBe(failure);
    } finally {
      warn.mockRestore();
    }
  }
);

it("logs a rejected unread event without delivering it", async () => {
  const { listen } = await import("@tauri-apps/api/event");
  const warn = vi.spyOn(console, "warn").mockImplementation(() => {});
  try {
    const callback = vi.fn();
    await new TauriPlatform().onUnreadChanged(callback);
    const handler = vi.mocked(listen).mock.lastCall![1];
    const event = { event: "unread:changed", id: 1 };

    await handler({
      ...event,
      payload: [nativeEntry, { ...nativeEntry, id: "second", isUnread: false }],
    });
    expect(callback).toHaveBeenCalledExactlyOnceWith([
      expect.objectContaining({ id: nativeEntry.id, isUnread: true }),
      expect.objectContaining({ id: "second", isUnread: false }),
    ]);
    expect(warn).not.toHaveBeenCalled();

    await handler({
      ...event,
      payload: [{ ...nativeEntry, isUnread: nativeEntry.title }],
    });
    expect(callback).toHaveBeenCalledTimes(1);
    expect(warn).toHaveBeenCalledExactlyOnceWith(
      "[TauriPlatform]",
      "Rejected native payload",
      { name: event.event, codes: ["invalid_type"] }
    );
    expect(JSON.stringify(warn.mock.calls)).not.toContain(nativeEntry.title);
  } finally {
    warn.mockRestore();
  }
});

it("preserves the failing command and entity without creating another notification", async () => {
  const platform = new TauriPlatform();
  const error = {
    code: "entry:io",
    message: "fixture refusal",
    detail: "fixture technical detail",
  };
  invokeMock.mockRejectedValueOnce(error);
  await expect(
    platform.markEntryRead(new AbortController().signal, "article-one")
  ).rejects.toMatchObject({
    ...error,
    operation: "mark_entry_read",
    target: "article-one",
  });
});

it("reads validated console groups and opens the requested retained group", async () => {
  const platform = new TauriPlatform();
  const snapshot = {
    revision: 3,
    selectedId: "group",
    groups: [
      {
        id: "group",
        code: "fixture:error",
        operation: "save",
        target: "article",
        message: "fixture failure",
        severity: "error",
        detail: "",
        diagnosticId: null,
        feedFailure: null,
        count: 2,
        firstAt: 1,
        lastAt: 2,
        truncated: false,
      },
    ],
  };
  invokeMock.mockResolvedValueOnce(snapshot);
  expect(await platform.readErrorConsole()).toEqual(snapshot);
  invokeMock.mockResolvedValueOnce(undefined);
  await platform.openErrorConsole("group");
  expect(invokeMock).toHaveBeenLastCalledWith("open_error_console", {
    groupId: "group",
  });
  invokeMock.mockResolvedValueOnce({
    ...snapshot,
    groups: [{ ...snapshot.groups[0], severity: "unrecognized" }],
  });
  await expect(platform.readErrorConsole()).rejects.toThrow();
});

it("preserves a whole-article comment from native article data", async () => {
  const data = {
    ...samples.article[0],
    id: "article",
    content: "Article body",
    comment: "First line\nSecond line",
  };
  const platform = new TauriPlatform();
  const signal = new AbortController().signal;
  invokeMock.mockResolvedValueOnce(data);
  expect((await platform.readArticle(signal, data.id)).comment).toBe(
    data.comment
  );
  invokeMock.mockResolvedValueOnce({ ...data, comment: null });
  expect((await platform.readArticle(signal, data.id)).comment).toBeNull();
  invokeMock.mockResolvedValueOnce(data);
  expect(
    (await platform.setArticleComment(data.id, undefined, data.comment)).comment
  ).toBe(data.comment);
  expect(invokeMock).toHaveBeenLastCalledWith("set_article_comment", {
    id: data.id,
    annotationId: undefined,
    comment: data.comment,
  });
  invokeMock.mockResolvedValueOnce({
    ...data,
    isSaved: true,
    annotations: [
      {
        id: "passage",
        isSaved: true,
        reference: data.id,
        title: "Article body",
        text: ["Article body"],
        occurrence: [0],
        color: "blue",
        comment: "Passage comment",
        createdAt: data.createdAt,
      },
    ],
  });
  const saved = await platform.setArticleComment(
    data.id,
    "passage",
    "Passage comment"
  );
  expect(saved.annotations[0].comment).toBe("Passage comment");
  expect(saved.isSaved).toBe(true);
  expect(saved.annotations[0].isSaved).toBe(true);
  expect(saved.comment).toBe(data.comment);
  expect(invokeMock).toHaveBeenLastCalledWith("set_article_comment", {
    id: data.id,
    annotationId: "passage",
    comment: "Passage comment",
  });
});

it("reads the saved author names of an article", async () => {
  invokeMock.mockResolvedValueOnce(["Jane Doe"]);
  expect(
    await new TauriPlatform().readArticleAuthors(
      new AbortController().signal,
      "article"
    )
  ).toEqual(["Jane Doe"]);
  expect(invokeMock).toHaveBeenLastCalledWith("read_article_authors", {
    id: "article",
  });
});

it("gives each embedding result its own kind", async () => {
  invokeMock.mockResolvedValueOnce([
    samples.embeddedTopic[0],
    samples.embeddedFeed[0],
    ...samples.embeddedEntry,
  ]);
  const results = await new TauriPlatform().queryByText(
    new AbortController().signal,
    "query"
  );
  expect(results).toMatchObject([
    { __kind: "topic", similarity: 0.5 },
    { __kind: "feed", similarity: 0.5 },
    { __kind: "entry", similarity: 0.5 },
    { __kind: "annotation", similarity: 0.5, reference: "parent" },
  ]);
  for (const result of results) expect(result).not.toHaveProperty("kind");
});

it("reads the message of a library upgrade that could not be read back", async () => {
  const failed = samples.libraryUpgrade.find(({ state }) => state === "failed");
  invokeMock.mockResolvedValueOnce(failed);
  expect(await new TauriPlatform().getLibraryUpgrade()).toEqual(failed);
});

const signal = new AbortController().signal;

it.each<[string, unknown, (platform: TauriPlatform) => Promise<unknown>]>([
  [
    "embedding_startup_state",
    samples.embeddingStartupStatus[1],
    (platform) => platform.embeddingStartupState(),
  ],
  [
    "get_library_status",
    samples.libraryStatus[1],
    (platform) => platform.getLibraryStatus(),
  ],
  [
    "get_library_upgrade",
    samples.libraryUpgrade[1],
    (platform) => platform.getLibraryUpgrade(),
  ],
  [
    "start_library_upgrade",
    samples.libraryUpgrade[1],
    (platform) => platform.startLibraryUpgrade("/library", true),
  ],
  [
    "load_article",
    samples.loadArticleResult[0],
    (platform) => platform.loadArticle(signal, "https://example.com/"),
  ],
  [
    "read_stored_pdf",
    samples.loadArticleResult[0],
    (platform) => platform.readStoredPdf(signal, "https://example.com/"),
  ],
  [
    "read_stored_pdf_by_id",
    samples.loadArticleResult[0],
    (platform) => platform.readStoredPdfById(signal, "entry"),
  ],
  [
    "get_fetch_settings",
    samples.fetchSettings[0],
    (platform) => platform.getFetchSettings(),
  ],
  [
    "get_html_reader_prefs",
    samples.htmlReaderPrefs[0],
    (platform) => platform.getHtmlReaderPrefs(),
  ],
])("checks the payload of %s", async (_command, payload, read) => {
  invokeMock.mockResolvedValueOnce(payload);
  expect(await read(new TauriPlatform())).toEqual(payload);
  invokeMock.mockResolvedValueOnce({});
  await expect(read(new TauriPlatform())).rejects.toThrow();
});

type Subscribe = (
  platform: TauriPlatform,
  callback: (payload: unknown) => void
) => Promise<unknown>;

it.each<[string, unknown, unknown, Subscribe]>([
  [
    "embedding:startup-changed",
    samples.embeddingStartupStatus[1],
    samples.embeddingStartupStatus[1],
    (platform, callback) => platform.onEmbeddingStartupChanged(callback),
  ],
  [
    "feeds:imported",
    samples.feedImportOutcome[0],
    {
      ...samples.feedImportOutcome[0],
      result: expect.objectContaining({
        added: [expect.objectContaining({ __kind: "feed", id: "feed" })],
      }),
    },
    (platform, callback) => platform.onFeedsImported(callback),
  ],
  [
    "feeds:exported",
    samples.exportOutcome[1],
    samples.exportOutcome[1],
    (platform, callback) => platform.onFeedsExported(callback),
  ],
  [
    "bookmarks:imported",
    samples.bookmarkImportOutcome[0],
    samples.bookmarkImportOutcome[0],
    (platform, callback) => platform.onBookmarksImported(callback),
  ],
  [
    "bookmarks:exported",
    samples.exportOutcome[0],
    samples.exportOutcome[0],
    (platform, callback) => platform.onBookmarksExported(callback),
  ],
  [
    "loader:closed",
    samples.loaderClosed[0],
    samples.loaderClosed[0],
    (platform, callback) => platform.onLoaderClosed(callback),
  ],
  [
    "favorite:changed",
    samples.favoriteStatusChange[0],
    samples.favoriteStatusChange[0],
    (platform, callback) => platform.onFavoriteChanged(callback),
  ],
  [
    "favorites:organized",
    samples.favoriteEdit[3],
    { edit: samples.favoriteEdit[3] },
    (platform, callback) => platform.onFavoriteChanged(callback),
  ],
])(
  "delivers %s only with a valid payload",
  async (name, payload, delivered, subscribe) => {
    const { listen } = await import("@tauri-apps/api/event");
    const warn = vi.spyOn(console, "warn").mockImplementation(() => {});
    try {
      const callback = vi.fn();
      await subscribe(new TauriPlatform(), callback);
      const handler = vi
        .mocked(listen)
        .mock.calls.findLast(([event]) => event === name)![1];
      await handler({ event: name, id: 0, payload: {} });
      expect(callback).not.toHaveBeenCalled();
      expect(warn).toHaveBeenCalledOnce();
      await handler({ event: name, id: 0, payload });
      expect(callback).toHaveBeenCalledExactlyOnceWith(delivered);
    } finally {
      warn.mockRestore();
    }
  }
);
