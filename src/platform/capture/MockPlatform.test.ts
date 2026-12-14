import { describe, expect, it } from "vitest";
import { MockPlatform } from "./MockPlatform";
import { pinTargets } from "../../pins";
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

  it("returns detached data and projects pin membership from its central store", async () => {
    const platform = new MockPlatform();
    const article = await platform.readArticleScope(signal(), "garden");
    article.title = "Caller edit";
    expect((await platform.readEntry(signal(), "garden")).title).toBe(
      "A garden for every season"
    );
    await platform.setPin({ type: "entry", id: "garden" }, true);
    expect(
      (await platform.listPinnedEntries(signal())).map((a) => a.id)
    ).toEqual(["garden"]);
    expect((await platform.readEntry(signal(), "garden")).isPinned).toBe(true);
    await platform.setPin({ type: "entry", id: "garden" }, false);
    expect(await platform.listPinnedEntries(signal())).toEqual([]);
  });

  it("projects nested fixture pins and removes a nested target without losing its ancestors", async () => {
    const previous = location.href;
    history.replaceState(null, "", "/?scenario=sidebar-height");
    try {
      const platform = new MockPlatform();
      const before = await platform.listPins(signal());
      const target = pinTargets(before)[0];
      expect(target.type).toBe("topic");
      if (target.type !== "topic") throw new Error("Expected Topic fixture");
      expect((await platform.readTopic(signal(), target.id)).isPinned).toBe(
        true
      );
      await platform.setPin(target, false);
      const after = await platform.listPins(signal());
      expect(
        after.map((node) => (node.type === "group" ? node.id : undefined))
      ).toEqual(
        before.map((node) => (node.type === "group" ? node.id : undefined))
      );
      expect(pinTargets(after)).toEqual(
        pinTargets(before).filter(
          (node) => node.type !== "topic" || node.id !== target.id
        )
      );
      expect((await platform.readTopic(signal(), target.id)).isPinned).toBe(
        false
      );
    } finally {
      history.replaceState(null, "", previous);
    }
  });

  it("edits nested groups atomically, preserves idempotent pins, and promotes children on removal", async () => {
    const platform = new MockPlatform();
    await platform.organizePins({
      action: "createGroup",
      id: "outer",
      title: " Research ",
      parent: null,
    });
    await platform.organizePins({
      action: "createGroup",
      id: "inner",
      title: "Sources",
      parent: "outer",
    });
    const target = { type: "topic" as const, id: "observations" };
    await platform.organizePins({
      action: "move",
      node: target,
      parent: "inner",
    });
    const before = await platform.listPins(signal());
    await platform.setPin(target, true);
    expect(await platform.listPins(signal())).toEqual(before);
    await expect(
      platform.organizePins({
        action: "move",
        node: { type: "group", id: "outer" },
        parent: "inner",
      })
    ).rejects.toMatchObject({ code: "app:error" });
    await expect(
      platform.organizePins({ action: "renameGroup", id: "outer", title: " " })
    ).rejects.toMatchObject({ code: "app:error" });
    expect(await platform.listPins(signal())).toEqual(before);
    await platform.organizePins({
      action: "renameGroup",
      id: "inner",
      title: " Background ",
    });
    await platform.organizePins({ action: "removeGroup", id: "outer" });
    const pins = await platform.listPins(signal());
    expect(pins).toEqual([
      { type: "group", id: "inner", title: "Background", children: [target] },
    ]);
    expect((await platform.readTopic(signal(), target.id)).isPinned).toBe(true);
  });

  it("replays generated identities, dates, and edits from a fresh instance", async () => {
    async function replay() {
      const platform = new MockPlatform();
      const { feed } = await platform.addFeed(signal(), additionalFeedUrl);
      const topic = await platform.createTopic(signal(), {
        title: "Reading projects",
      });
      const tag = await platform.createTag("Ideas");
      await platform.setEntryTag("garden", tag.id, true);
      await platform.addTopicEntity(
        signal(),
        topic.id,
        await platform.readEntry(signal(), "garden")
      );
      await platform.addBookmark(signal(), "garden", "blue");
      await platform.addAnnotation(signal(), {
        id: "new-annotation",
        reference: "garden",
        title: "Small changes",
        text: ["Small changes"],
        occurrence: [0],
        color: "blue",
        content: "Remember this",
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
    await platform.addTopicEntity(signal(), "observations", annotation);
    await platform.replaceAnnotation(signal(), annotation.id, {
      ...annotation,
      id: "recolored",
      color: "blue",
    });
    expect(
      (
        await platform.listTopicEntities(
          signal(),
          "observations",
          "saved",
          "timestamp"
        )
      ).map((a) => a.id)
    ).toContain("recolored");
    expect((await platform.listAnnotations(signal())).map((a) => a.id)).toEqual(
      ["recolored"]
    );
    await platform.removeAnnotation(signal(), {
      id: "recolored",
      reference: "wood",
    });
    expect(await platform.listAnnotations(signal())).toEqual([]);
    const remaining = await platform.listTopicEntities(
      signal(),
      "observations",
      "saved",
      "timestamp"
    );
    expect(remaining.map((entry) => entry.id)).toEqual(["garden"]);
    await platform.mergeTags("outdoors", "projects", "outdoors", []);
    expect(await platform.readEntryTags(signal(), "garden")).toEqual([
      "projects",
    ]);
    expect((await platform.listTags(signal())).map((t) => t.id)).toEqual([
      "projects",
    ]);
    await platform.deleteTag("projects", []);
    expect(await platform.readEntryTags(signal(), "garden")).toEqual([]);
    await platform.removeBookmark(signal(), "wood");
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
