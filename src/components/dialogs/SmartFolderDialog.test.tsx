import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, expect, it, vi } from "vitest";
import type { TagMerge } from "../../domain";
import { SmartFoldersContext } from "../../providers/SmartFoldersContext";
import { TagsContext } from "../../providers/TagsContext";
import TopicsContext from "../../providers/TopicsContext";
import {
  EMPTY_CRITERIA,
  type SmartFolder,
  type SmartFolderCriteria,
} from "../../smartFolders";
import SmartFolderDialog from "./SmartFolderDialog";

const state = vi.hoisted(() => ({
  readOnly: true,
  tree: [] as import("../../favorites").FavoriteNode[],
  setFavorite: vi.fn().mockResolvedValue(undefined),
  organizeFavorites: vi.fn().mockResolvedValue(undefined),
}));
vi.mock("../../providers/FavoritesContext", () => ({
  useFavorites: () => state,
}));
vi.mock("../../hooks/useLibraryReadOnly", () => ({
  useLibraryReadOnly: () => state.readOnly,
}));
vi.mock("../../hooks/useErrorSink", () => ({
  useErrorSink: () => ({ pushError: vi.fn() }),
}));
vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);

afterEach(() => {
  state.readOnly = true;
  state.tree = [];
  vi.clearAllMocks();
  document.body.replaceChildren();
});

it("shows saved criteria without allowing changes in a read-only library", async () => {
  const editSmartFolder = vi.fn();
  const root = createRoot(
    document.body.appendChild(document.createElement("div"))
  );
  await act(async () =>
    root.render(
      <SmartFoldersContext
        value={{
          folders: [],
          hasLoaded: true,
          status: new Map(),
          editing: {
            id: "folder",
            name: "fixture-name",
            criteria: EMPTY_CRITERIA,
          },
          setEditing: vi.fn(),
          editSmartFolder,
        }}
      >
        <SmartFolderDialog />
      </SmartFoldersContext>
    )
  );
  const input = document.querySelector<HTMLInputElement>(
    'input[name="smart-folder-name"]'
  )!;
  expect(input.value).toBe("fixture-name");
  expect(input.disabled).toBe(true);
  const save = document.querySelector<HTMLButtonElement>(
    '[data-testid="save"]'
  )!;
  expect(save.disabled).toBe(true);
  await act(async () =>
    document
      .querySelector("form")!
      .dispatchEvent(new Event("submit", { bubbles: true, cancelable: true }))
  );
  expect(editSmartFolder).not.toHaveBeenCalled();
  await act(async () => root.unmount());
});

const topics = [
  { id: "topic-a", title: "fixture-alpha" },
  { id: "topic-b", title: "fixture-beta" },
] as never[];
const tags = [
  { id: "tag-a", title: "fixture-red-tag", __kind: "tag" as const },
  { id: "tag-b", title: "fixture-blue-tag", __kind: "tag" as const },
];

async function open(
  criteria: Partial<SmartFolderCriteria> = {},
  merging: TagMerge[] = []
) {
  state.readOnly = false;
  const editSmartFolder = vi.fn().mockResolvedValue(undefined);
  const setEditing = vi.fn();
  const folder: SmartFolder = {
    id: "folder",
    name: "fixture-name",
    criteria: { ...EMPTY_CRITERIA, ...criteria },
  };
  const root = createRoot(
    document.body.appendChild(document.createElement("div"))
  );
  await act(async () =>
    root.render(
      <TopicsContext
        value={{
          topics,
          hasLoaded: true,
          favoriteTopicIds: [],
          setTopics: vi.fn(),
          setTopicFavorite: vi.fn(),
        }}
      >
        <TagsContext
          value={{ tags, hasLoaded: true, unreadCount: null, merging }}
        >
          <SmartFoldersContext
            value={{
              folders: [folder],
              hasLoaded: true,
              status: new Map(),
              editing: folder,
              setEditing,
              editSmartFolder,
            }}
          >
            <SmartFolderDialog />
          </SmartFoldersContext>
        </TagsContext>
      </TopicsContext>
    )
  );
  return { editSmartFolder, setEditing, root };
}

const field = (name: string) =>
  document.querySelector<HTMLElement>(`[data-testid="smart-folder-${name}"]`)!;
const input = (name: string) =>
  field(name).querySelector<HTMLInputElement>('input[role="combobox"]')!;
const chips = (name: string) =>
  [...field(name).querySelectorAll("[data-item-index]")].map(
    (chip) => chip.textContent
  );
const suggestions = () =>
  [...document.querySelectorAll('[role="option"]')].map(
    (option) => option.textContent
  );
async function type(name: string, text: string) {
  await act(async () => {
    input(name).focus();
    Object.getOwnPropertyDescriptor(
      HTMLInputElement.prototype,
      "value"
    )!.set!.call(input(name), text);
    input(name).dispatchEvent(new Event("input", { bubbles: true }));
  });
}
async function press(name: string, key: string) {
  await act(async () => {
    input(name).dispatchEvent(
      new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true })
    );
  });
}
async function save(editSmartFolder: ReturnType<typeof vi.fn>) {
  await act(async () =>
    document
      .querySelector("form")!
      .dispatchEvent(new Event("submit", { bubbles: true, cancelable: true }))
  );
  return editSmartFolder.mock.calls.at(-1)?.[0].folder.criteria;
}

const pressedColors = () =>
  [...field("colors").querySelectorAll('[aria-pressed="true"]')].map((swatch) =>
    swatch.getAttribute("aria-label")
  );

it("marks Name required, every criterion optional, and says what an unset one does", async () => {
  const { root } = await open();
  expect(
    document.querySelector<HTMLInputElement>('input[name="smart-folder-name"]')!
      .required
  ).toBe(true);
  const help = document.getElementById("smart-folder-help")!.textContent!;
  expect(help).toContain("match every criterion you set");
  expect(help).toContain("empty to skip it");
  for (const name of ["topicIds", "tagIds"])
    expect(input(name).placeholder).toContain("Any");
  expect(pressedColors()).toEqual([]);
  expect(
    document.querySelector<HTMLInputElement>(
      'input[name="read-status"][value=""]'
    )!.checked
  ).toBe(true);
  await act(async () => root.unmount());
});

it("shows each selection as a chip and removes it with the keyboard", async () => {
  const { editSmartFolder, root } = await open({
    topicIds: ["topic-a"],
    tagIds: ["tag-a", "tag-b"],
    colors: ["red"],
  });
  expect(chips("topicIds")).toEqual(["fixture-alpha"]);
  expect(chips("tagIds")).toEqual(["fixture-red-tag", "fixture-blue-tag"]);
  expect(pressedColors()).toEqual(["Red"]);
  // A criterion with selections no longer shows its unset wording.
  expect(input("topicIds").placeholder).toBe("");
  await press("tagIds", "Backspace");
  expect(chips("tagIds")).toEqual(["fixture-red-tag"]);
  expect((await save(editSmartFolder)).tagIds).toEqual(["tag-a"]);
  await act(async () => root.unmount());
});

it("narrows suggestions as you type, excludes chips, and clears the text on choosing", async () => {
  const { editSmartFolder, root } = await open({ topicIds: ["topic-a"] });
  await type("topicIds", "FIXTURE");
  // The chosen Topic is not offered again.
  expect(suggestions()).toEqual(["fixture-beta"]);
  await type("topicIds", "zzz");
  expect(suggestions()).toEqual([]);
  await type("topicIds", "bet");
  expect(suggestions()).toEqual(["fixture-beta"]);
  await press("topicIds", "ArrowDown");
  await press("topicIds", "Enter");
  expect(chips("topicIds")).toEqual(["fixture-alpha", "fixture-beta"]);
  expect(input("topicIds").value).toBe("");
  // Choosing a suggestion does not save the folder.
  expect(editSmartFolder).not.toHaveBeenCalled();
  expect((await save(editSmartFolder)).topicIds).toEqual([
    "topic-a",
    "topic-b",
  ]);
  await act(async () => root.unmount());
});

it("keeps unavailable saved identities as removable chips that are not suggested", async () => {
  const { editSmartFolder, root } = await open({
    topicIds: ["topic-gone"],
    tagIds: ["tag-gone", "tag-a"],
  });
  expect(chips("topicIds")).toEqual(["Unavailable Topic (topic-gone)"]);
  expect(chips("tagIds")).toEqual([
    "Unavailable Tag (tag-gone)",
    "fixture-red-tag",
  ]);
  expect(
    document.querySelector('[data-testid="smart-folder-unavailable"]')
  ).not.toBeNull();
  await type("tagIds", "gone");
  expect(suggestions()).toEqual([]);
  // Remove the unavailable Topic chip with its Delete key.
  await act(async () =>
    field("topicIds")
      .querySelector("[data-item-index]")!
      .dispatchEvent(
        new KeyboardEvent("keyup", {
          key: "Delete",
          bubbles: true,
          cancelable: true,
        })
      )
  );
  expect(chips("topicIds")).toEqual([]);
  expect(input("topicIds").placeholder).toBe("Any Topic");
  const criteria = await save(editSmartFolder);
  expect(criteria.topicIds).toEqual([]);
  expect(criteria.tagIds).toEqual(["tag-gone", "tag-a"]);
  await act(async () => root.unmount());
});

it("shows and saves the surviving Tag for a Tag that is being merged", async () => {
  const { editSmartFolder, root } = await open({ tagIds: ["tag-losing"] }, [
    {
      sourceId: "tag-losing",
      destinationId: "tag-a",
      survivorId: "tag-a",
      destinationName: "fixture-red-tag",
    },
  ]);
  expect(chips("tagIds")).toEqual(["fixture-red-tag"]);
  expect(
    document.querySelector('[data-testid="smart-folder-unavailable"]')
  ).toBeNull();
  const criteria = await save(editSmartFolder);
  expect(criteria.tagIds).toEqual(["tag-a"]);
  await act(async () => root.unmount());
});

it("chooses read status with a radio group that starts on Any", async () => {
  const { editSmartFolder, root } = await open({ readStatus: "read" });
  const radio = (value: string) =>
    document.querySelector<HTMLInputElement>(
      `input[name="read-status"][value="${value}"]`
    )!;
  expect(radio("read").checked).toBe(true);
  await act(async () => radio("unread").click());
  expect((await save(editSmartFolder)).readStatus).toBe("unread");
  await act(async () => radio("").click());
  expect((await save(editSmartFolder)).readStatus).toBeNull();
  await act(async () => root.unmount());
});

it("suggests tags sorted by name without reordering the registry", async () => {
  const { root } = await open();
  await type("tagIds", "fixture");
  expect(suggestions()).toEqual(["fixture-blue-tag", "fixture-red-tag"]);
  expect(tags.map(({ id }) => id)).toEqual(["tag-a", "tag-b"]);
  await act(async () => root.unmount());
});

it("chooses whether Topics and Tags match all or at least one, starting on all", async () => {
  const { editSmartFolder, root } = await open({ tagMatch: "any" });
  const radio = (name: string, value: string) =>
    document.querySelector<HTMLInputElement>(
      `input[name="${name}"][value="${value}"]`
    )!;
  expect(radio("topicMatch", "all").checked).toBe(true);
  expect(radio("tagMatch", "any").checked).toBe(true);
  // Each choice is a radio in a named group.
  expect(field("topicMatch").getAttribute("role")).toBe("radiogroup");
  expect(field("topicMatch").getAttribute("aria-label")).toBeTruthy();
  await act(async () => radio("topicMatch", "any").click());
  await act(async () => radio("tagMatch", "all").click());
  const criteria = await save(editSmartFolder);
  expect(criteria.topicMatch).toBe("any");
  expect(criteria.tagMatch).toBe("all");
  await act(async () => root.unmount());
});

it("toggles colors with pressed swatch buttons", async () => {
  const { editSmartFolder, root } = await open({ colors: ["red"] });
  const swatch = (color: string) =>
    field("colors").querySelector<HTMLButtonElement>(
      `[data-color="${color}"]`
    )!;
  await act(async () => swatch("blue").click());
  await act(async () => swatch("red").click());
  expect(pressedColors()).toEqual(["Blue"]);
  expect((await save(editSmartFolder)).colors).toEqual(["blue"]);
  await act(async () => root.unmount());
});

const destination = () =>
  document.querySelector<HTMLSelectElement>(
    '[data-testid="favorite-location"]'
  )!;

it("moves the folder within Favorites from the Favorite destination, without offering No Favorite", async () => {
  state.tree = [
    { type: "smart-folder", id: "folder" },
    { type: "group", id: "reading", title: "Reading", children: [] },
  ];
  const { editSmartFolder, setEditing, root } = await open();
  expect(destination().value).toBe("root");
  expect([...destination().options].map((option) => option.value)).toEqual([
    "root",
    "group:reading",
  ]);
  await act(async () => {
    destination().value = "group:reading";
    destination().dispatchEvent(new Event("change", { bubbles: true }));
  });
  await save(editSmartFolder);
  expect(state.organizeFavorites).toHaveBeenCalledWith({
    action: "move",
    node: { type: "smart-folder", id: "folder" },
    parent: "reading",
  });
  expect(state.setFavorite).not.toHaveBeenCalled();
  expect(setEditing).toHaveBeenCalledWith(undefined);
  await act(async () => root.unmount());
});

it("does not move the folder when its destination is unchanged", async () => {
  state.tree = [{ type: "smart-folder", id: "folder" }];
  const { editSmartFolder, root } = await open();
  await save(editSmartFolder);
  expect(state.organizeFavorites).not.toHaveBeenCalled();
  await act(async () => root.unmount());
});

it("deletes the folder through its favorite and closes", async () => {
  state.tree = [{ type: "smart-folder", id: "folder" }];
  const { setEditing, root } = await open();
  await act(async () =>
    document.querySelector<HTMLButtonElement>('[data-testid="delete"]')!.click()
  );
  expect(state.setFavorite).not.toHaveBeenCalled();
  await act(async () =>
    document
      .querySelector<HTMLButtonElement>('[data-testid="confirm-delete"]')!
      .click()
  );
  expect(state.setFavorite).toHaveBeenCalledWith(
    { type: "smart-folder", id: "folder" },
    false
  );
  expect(setEditing).toHaveBeenCalledWith(undefined);
  await act(async () => root.unmount());
});

it("keeps Delete and the Favorite destination disabled in a read-only library", async () => {
  state.tree = [{ type: "smart-folder", id: "folder" }];
  const { root } = await open();
  await act(async () => root.unmount());
  state.readOnly = true;
  const folder = {
    id: "folder",
    name: "fixture-name",
    criteria: EMPTY_CRITERIA,
  };
  const view = createRoot(
    document.body.appendChild(document.createElement("div"))
  );
  await act(async () =>
    view.render(
      <SmartFoldersContext
        value={{
          folders: [folder],
          hasLoaded: true,
          status: new Map(),
          editing: folder,
          setEditing: vi.fn(),
          editSmartFolder: vi.fn(),
        }}
      >
        <SmartFolderDialog />
      </SmartFoldersContext>
    )
  );
  expect(
    document.querySelector<HTMLButtonElement>('[data-testid="delete"]')!
      .disabled
  ).toBe(true);
  expect(destination().disabled).toBe(true);
  await act(async () =>
    document.querySelector<HTMLButtonElement>('[data-testid="delete"]')!.click()
  );
  expect(state.setFavorite).not.toHaveBeenCalled();
  await act(async () => view.unmount());
});
