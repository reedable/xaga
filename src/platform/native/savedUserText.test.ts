// What Xaga saves of the text that the user types, and what it shows of it again. Both go
// through the native boundary, so these tests do not depend on where the app does it.
import { beforeEach, expect, it, vi } from "vitest";

const native = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: native.invoke }));
vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => ({ label: "main" }),
}));
vi.mock("@tauri-apps/api/event", () => ({ listen: async () => () => {} }));

import samples from "./generated/samples.json";
import { TauriPlatform } from "../TauriPlatform";

const signal = new AbortController().signal;
const id = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
const criteria = {
  topicIds: [],
  tagIds: [],
  topicMatch: "any" as const,
  tagMatch: "any" as const,
  readStatus: null,
  colors: [],
};
const TOPIC = {
  id: "topic",
  createdAt: "2026-01-01T00:00:00Z",
  updatedAt: null,
  threshold: null,
  isFavorite: false,
  entryCount: 0,
  unreadCount: 0,
  savedCount: 0,
  members: [],
};
const ANNOTATION = {
  id: "note",
  reference: "entry",
  occurrence: [0],
  color: "blue",
  createdAt: "2026-01-01T00:00:00Z",
  isSaved: true,
};
const ARTICLE = {
  ...TOPIC,
  id: "entry",
  title: "Entry",
  url: "https://example.com/",
  effectiveAt: "2026-01-01T00:00:00Z",
  publishedAt: null,
  summary: null,
  color: null,
  favicon: null,
  isSaved: false,
  isTrashed: false,
  isUnread: true,
  content: "",
};
const folder = (name: string) => ({ id: "folder", name, criteria });
const group = (title: string) => ({
  type: "group" as const,
  id: "group",
  title,
  children: [],
});

/** Saves `text` in each place that the user can type it, and returns what Rust receives. */
const SAVE: Record<
  string,
  (platform: TauriPlatform, text: string) => Promise<unknown>
> = {
  "Topic title": (platform, text) =>
    platform.createTopic(signal, { title: text, summary: text } as never),
  "saved Topic": (platform, text) =>
    platform.saveTopic(signal, {
      ...TOPIC,
      __kind: "topic",
      title: text,
      summary: text,
    } as never),
  "highlighted text": (platform, text) =>
    platform.addAnnotation(signal, {
      ...ANNOTATION,
      title: text,
      text: [text, text],
      comment: text,
    } as never),
  "replaced annotation": (platform, text) =>
    platform.replaceAnnotation(signal, "old", {
      ...ANNOTATION,
      title: text,
      text: [text, text],
      comment: text,
    } as never),
  "article comment": (platform, text) =>
    platform.setArticleComment("entry", undefined, text),
  "Tag name": (platform, text) => platform.createTag(text),
  "renamed Tag": (platform, text) => platform.renameTag(id, text),
  "Smart Folder name": (platform, text) =>
    platform.editSmartFolder({ action: "save", folder: folder(text) }),
  "new Favorite folder": (platform, text) =>
    platform.organizeFavorites({
      action: "createGroup",
      id: "group",
      title: text,
      parent: null,
    }),
  "Favorite folder": (platform, text) =>
    platform.organizeFavorites({
      action: "renameGroup",
      id: "group",
      title: text,
    }),
};

/** Reads each kind of value again from what Rust saved. */
const SHOW: Record<
  string,
  (platform: TauriPlatform, saved: string) => Promise<unknown[]>
> = {
  Topic: async (platform, saved) => {
    native.invoke.mockResolvedValue({ ...TOPIC, title: saved, summary: saved });
    const topic = await platform.readTopic(signal, "topic");
    return [topic.title, topic.summary];
  },
  "similar Topics": async (platform, saved) => {
    native.invoke.mockResolvedValue([{ id: "topic", title: saved }]);
    const topics = await platform.listSimilarTopics(signal, "entry");
    return topics!.map((topic) => topic.title);
  },
  "article comment and annotation": async (platform, saved) => {
    native.invoke.mockResolvedValue({
      ...ARTICLE,
      comment: saved,
      annotations: [
        { ...ANNOTATION, title: saved, text: [saved, saved], comment: saved },
      ],
    });
    const article = await platform.readArticle(signal, "entry");
    const [annotation] = article.annotations;
    return [
      article.comment,
      annotation.title,
      ...annotation.text,
      annotation.comment,
    ];
  },
  Tag: async (platform, saved) => {
    native.invoke.mockResolvedValue({
      tags: [{ id, name: saved }],
      renaming: [],
      deleting: [],
      merging: [
        {
          sourceId: id,
          destinationId: id,
          survivorId: id,
          destinationName: saved,
        },
      ],
    });
    const { tags, merging } = await platform.readTagStatus(signal);
    return [tags[0].title, merging[0].destinationName];
  },
  "Smart Folder": async (platform, saved) => {
    native.invoke.mockResolvedValue([folder(saved)]);
    const folders = [
      ...(await platform.listSmartFolders(signal)),
      ...(await platform.listSmartFoldersReferencing({ topicId: "topic" })),
    ];
    return folders.map(({ name }) => name);
  },
  "nested Favorite folder": async (platform, saved) => {
    native.invoke.mockResolvedValue({
      favorites: [{ ...group(saved), children: [group(saved)] }],
    });
    const [outer] = await platform.listFavorites(signal);
    if (outer.type !== "group") throw new Error("expected a folder");
    const [inner] = outer.children;
    return [outer.title, inner.type === "group" && inner.title];
  },
};

const TEXTS = [
  ["Using <canvas>", "Using &lt;canvas&gt;"],
  ["AT&T", "AT&amp;T"],
  ["&lt;video&gt;", "&amp;lt;video&amp;gt;"],
  ["<script>steal()</script>", "&lt;script&gt;steal()&lt;/script&gt;"],
  ['  "two"\n\u00a0 lines ', '  "two"\n\u00a0 lines '],
];

/** Every string in `value`, however deep. */
function strings(value: unknown): string[] {
  if (typeof value === "string") return [value];
  return value && typeof value === "object"
    ? Object.values(value).flatMap(strings)
    : [];
}

beforeEach(() => native.invoke.mockReset());

for (const [name, save] of Object.entries(SAVE))
  it.each(TEXTS)(`a ${name} %j is saved as %j`, async (typed, saved) => {
    native.invoke.mockResolvedValue(undefined);
    // The answer does not matter here.
    await save(new TauriPlatform(), typed).catch(() => {});
    const received = strings(native.invoke.mock.calls[0][1]);
    expect(received).toContain(saved);
    if (saved !== typed) expect(received).not.toContain(typed);
  });

for (const [name, show] of Object.entries(SHOW))
  it.each(TEXTS)(`a ${name} shows %j again`, async (typed, saved) => {
    const shown = await show(new TauriPlatform(), saved);
    expect(shown.length).toBeGreaterThan(0);
    expect(new Set(shown)).toEqual(new Set([typed]));
  });

it("removes markup that another editor wrote", async () => {
  const saved = "Kept<img src=x onerror=steal()><script>steal()</script>";
  for (const show of Object.values(SHOW))
    expect(new Set(await show(new TauriPlatform(), saved))).toEqual(
      new Set(["Kept"])
    );
});

it("an annotation in a list is shown as the user selected it", async () => {
  const [typed, saved] = TEXTS[2];
  const annotation = {
    ...samples.listEntity[0],
    reference: "entry",
    color: "blue",
    title: saved,
  };
  native.invoke.mockResolvedValue([annotation]);
  const [entity] = await new TauriPlatform().listAllEntities(signal, "all");
  expect(entity.title).toBe(typed);
});
