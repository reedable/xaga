import { describe, expect, it } from "vitest";
import { MockPlatform } from "./MockPlatform";
import { favoriteTargets } from "../../favorites";
import { additionalFeedUrl, captureDate } from "./fixtures";

const signal = () => new AbortController().signal;

describe("capture platform", () => {
  it("keeps collection counts and committed events consistent after edits", async () => {
    const platform = new MockPlatform();
    const events: string[] = [];
    const stop = await platform.onUnreadChanged((entries) =>
      events.push(...entries.map((entry) => entry.id))
    );
    await platform.readArticle(signal(), "garden");
    expect(events).toEqual(["garden"]);
    expect(await platform.getAllEntitiesCounts()).toEqual({
      entryCount: 3,
      unreadCount: 1,
      savedCount: (await platform.listAllEntities(signal(), "saved")).length,
    });
    expect((await platform.listFeeds(signal()))[0].unreadCount).toBe(1);
    expect(
      (await platform.readTopic(signal(), "observations")).unreadCount
    ).toBe(0);
    expect(
      (await platform.listSites(signal())).find(
        (s) => s.id === "fieldnotes.example"
      )?.unreadCount
    ).toBe(1);
    expect(await platform.countTagUnread(signal(), ["outdoors"])).toBe(0);
    stop();
    await platform.markEntryUnread(signal(), "garden");
    expect(events).toHaveLength(1);
  });

  it("returns detached data and projects favorite membership from its central store", async () => {
    const platform = new MockPlatform();
    const article = await platform.readArticleScope(signal(), "garden");
    article.title = "Caller edit";
    expect((await platform.readEntry(signal(), "garden")).title).toBe(
      "A garden for every season"
    );
    await platform.setFavorite({ type: "entry", id: "garden" }, true);
    expect(
      (await platform.listFavoriteEntries(signal())).map((a) => a.id)
    ).toEqual(["garden"]);
    expect((await platform.readEntry(signal(), "garden")).isFavorite).toBe(
      true
    );
    await platform.setFavorite({ type: "entry", id: "garden" }, false);
    expect(await platform.listFavoriteEntries(signal())).toEqual([]);
  });

  it("projects nested fixture favorites and removes a nested target without losing its ancestors", async () => {
    const previous = location.href;
    history.replaceState(null, "", "/?scenario=sidebar-height");
    try {
      const platform = new MockPlatform();
      const before = await platform.listFavorites(signal());
      const target = favoriteTargets(before)[0];
      expect(target.type).toBe("topic");
      if (target.type !== "topic") throw new Error("Expected Topic fixture");
      expect((await platform.readTopic(signal(), target.id)).isFavorite).toBe(
        true
      );
      await platform.setFavorite(target, false);
      const after = await platform.listFavorites(signal());
      expect(
        after.map((node) => (node.type === "group" ? node.id : undefined))
      ).toEqual(
        before.map((node) => (node.type === "group" ? node.id : undefined))
      );
      expect(favoriteTargets(after)).toEqual(
        favoriteTargets(before).filter(
          (node) => node.type !== "topic" || node.id !== target.id
        )
      );
      expect((await platform.readTopic(signal(), target.id)).isFavorite).toBe(
        false
      );
    } finally {
      history.replaceState(null, "", previous);
    }
  });

  it("edits nested groups atomically, preserves idempotent favorites, and promotes children on removal", async () => {
    const platform = new MockPlatform();
    await platform.organizeFavorites({
      action: "createGroup",
      id: "outer",
      title: " Research ",
      parent: null,
    });
    await platform.organizeFavorites({
      action: "createGroup",
      id: "inner",
      title: "Sources",
      parent: "outer",
    });
    const target = { type: "topic" as const, id: "observations" };
    await platform.organizeFavorites({
      action: "move",
      node: target,
      parent: "inner",
    });
    const before = await platform.listFavorites(signal());
    await platform.setFavorite(target, true);
    expect(await platform.listFavorites(signal())).toEqual(before);
    await expect(
      platform.organizeFavorites({
        action: "move",
        node: { type: "group", id: "outer" },
        parent: "inner",
      })
    ).rejects.toMatchObject({ code: "app:error" });
    await expect(
      platform.organizeFavorites({
        action: "renameGroup",
        id: "outer",
        title: " ",
      })
    ).rejects.toMatchObject({ code: "app:error" });
    expect(await platform.listFavorites(signal())).toEqual(before);
    await platform.organizeFavorites({
      action: "renameGroup",
      id: "inner",
      title: " Background ",
    });
    await platform.organizeFavorites({ action: "deleteGroup", id: "outer" });
    const favorites = await platform.listFavorites(signal());
    expect(favorites).toEqual([
      { type: "group", id: "inner", title: "Background", children: [target] },
    ]);
    expect((await platform.readTopic(signal(), target.id)).isFavorite).toBe(
      true
    );
  });

  it("replays generated identities, dates, and edits from a fresh instance", async () => {
    async function replay() {
      const platform = new MockPlatform();
      const { feed } = await platform.addFeed(signal(), additionalFeedUrl);
      const topic = await platform.createTopic(signal(), {
        title: "Reading projects",
        threshold: null,
      });
      const tag = await platform.createTag("Ideas");
      await platform.setEntryTag("garden", tag.id, true);
      await platform.addBookmark(signal(), "garden", "blue");
      await platform.addAnnotation(signal(), {
        id: "new-annotation",
        reference: "garden",
        title: "Small changes",
        text: ["Small changes"],
        occurrence: [0],
        color: "blue",
        comment: "Remember this",
      });
      return {
        feed,
        topic: await platform.readTopic(signal(), topic.id),
        tag,
        entries: await platform.listTagEntities(signal(), [tag.id]),
        saved: await platform.listAllEntities(signal(), "saved"),
      };
    }
    expect(await replay()).toEqual(await replay());
    const platform = new MockPlatform();
    expect(await platform.getAllEntitiesCounts()).toEqual({
      entryCount: 3,
      unreadCount: 2,
      savedCount: (await platform.listAllEntities(signal(), "saved")).length,
    });
    expect(
      (await platform.readArticleScope(signal(), "garden")).createdAt
    ).toBe(captureDate);
    expect(await platform.listFeeds(signal())).toHaveLength(1);
  });

  it("updates saved annotations and tag assignments through replacement and merge", async () => {
    const platform = new MockPlatform();
    const annotation = (await platform.readArticleScope(signal(), "wood"))
      .annotations[0];
    await platform.replaceAnnotation(signal(), annotation.id, {
      ...annotation,
      id: "recolored",
      color: "blue",
    });
    const savedAnnotationIds = async () =>
      (await platform.readArticleScope(signal(), "wood")).annotations.map(
        (a) => a.id
      );
    expect(await savedAnnotationIds()).toEqual(["recolored"]);
    await platform.deleteAnnotation(signal(), {
      id: "recolored",
      reference: "wood",
    });
    expect(await savedAnnotationIds()).toEqual([]);
    await platform.mergeTags("outdoors", "projects", "outdoors", []);
    expect(await platform.readEntryTags(signal(), "garden")).toEqual([
      "projects",
    ]);
    expect(
      (await platform.readTagStatus(signal())).tags.map((t) => t.id)
    ).toEqual(["projects"]);
    await platform.deleteTag("projects", []);
    expect(await platform.readEntryTags(signal(), "garden")).toEqual([]);
    await platform.deleteBookmark(signal(), "wood");
    // Its comment keeps the article Saved without a bookmark.
    expect(
      (await platform.listAllEntities(signal(), "saved")).map(({ id }) => id)
    ).toEqual(["wood"]);
    await platform.setArticleComment("wood", undefined, null);
    expect(await platform.listAllEntities(signal(), "saved")).toEqual([]);
  });

  it("rejects native and arbitrary network operations instead of reporting success", async () => {
    const platform = new MockPlatform();
    await expect(platform.openFileDialog(true)).rejects.toMatchObject({
      code: "app:error",
    });
    await expect(platform.openUrl("https://example.com")).rejects.toMatchObject(
      { code: "app:error" }
    );
    await expect(
      platform.addFeed(signal(), "https://example.com/feed")
    ).rejects.toMatchObject({ code: "app:error" });
    const controller = new AbortController();
    controller.abort();
    await expect(
      platform.addFeed(controller.signal, additionalFeedUrl)
    ).rejects.toMatchObject({ name: "AbortError" });
  });
});
