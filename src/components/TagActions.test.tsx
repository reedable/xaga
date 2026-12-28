import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { FavoritesContext } from "../providers/FavoritesContext";
import type { FavoriteNode, FavoriteTarget } from "../favorites";
import { EMPTY_CRITERIA } from "../smartFolders";
import { TagContextMenu } from "./TagActions";

const mocks = vi.hoisted(() => ({
  readTagStatus: vi.fn(),
  mergeTags: vi.fn(),
  renameTag: vi.fn(),
  deleteTag: vi.fn(),
  listSmartFoldersReferencing: vi.fn(),
  previewTagMerge: vi.fn(),
  exportTaggedArticles: vi.fn(),
  deleting: [] as string[],
  pushError: vi.fn(),
  readOnly: false,
  renaming: [] as string[],
}));
vi.mock("../platform/Platform", () => ({ usePlatform: () => mocks }));
vi.mock("../hooks/useCollectionFilter", () => ({
  useCollectionFilter: () => ({ filter: "all", libraryFiltering: false }),
}));
vi.mock("../hooks/useLibraryReadOnly", () => ({
  useLibraryReadOnly: () => mocks.readOnly,
}));
vi.mock("../providers/TagsContext", () => ({
  useTags: () => ({ renaming: mocks.renaming, deleting: mocks.deleting }),
}));
const sink = { pushError: mocks.pushError };
vi.mock("../hooks/useErrorSink", () => ({ useErrorSink: () => sink }));
vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
let root: ReturnType<typeof createRoot>;
let container: HTMLDivElement;
const tag = { id: "tag-a", title: "Research", __kind: "tag" as const };
const button = (text: string) =>
  [...document.querySelectorAll<HTMLButtonElement>("button")].find(
    (item) => item.getAttribute("data-testid") === text
  )!;
beforeEach(() => {
  vi.clearAllMocks();
  mocks.readOnly = false;
  mocks.renaming = [];
  mocks.deleting = [];
  mocks.listSmartFoldersReferencing.mockResolvedValue([]);
  mocks.previewTagMerge.mockResolvedValue(tag.id);
  mocks.exportTaggedArticles.mockResolvedValue(undefined);
  mocks.readTagStatus.mockResolvedValue({
    tags: [tag],
    renaming: [],
    deleting: [],
    merging: [],
  });
  mocks.mergeTags.mockResolvedValue({
    tags: [],
    renaming: [],
    deleting: [],
    merging: [],
  });
  mocks.deleteTag.mockResolvedValue({
    tags: [tag],
    renaming: [],
    deleting: [tag.id],
  });
  mocks.renameTag.mockResolvedValue({
    tags: [{ ...tag, name: "Changed" }],
    renaming: [tag.id],
  });
  container = document.createElement("div");
  document.body.append(container);
  root = createRoot(container);
});
afterEach(async () => {
  await act(async () => root.unmount());
  container.remove();
});
const noFavorites = {
  favorites: [],
  tree: [],
  setFavorite: vi.fn(),
  organizeFavorites: vi.fn(),
};
/** A secondary click on the Tag's row. */
async function openMenu() {
  await act(async () =>
    container
      .querySelector("button")!
      .dispatchEvent(
        new MouseEvent("contextmenu", { bubbles: true, cancelable: true })
      )
  );
}
const renderActions = () =>
  root.render(
    <FavoritesContext.Provider value={noFavorites}>
      <TagContextMenu tag={tag} counted={{ unreadCount: 0, savedCount: 0 }}>
        <button type="button">Row</button>
      </TagContextMenu>
    </FavoritesContext.Provider>
  );
async function menu() {
  await act(async () => renderActions());
  await openMenu();
}
async function dialog() {
  await menu();
  await act(async () =>
    (document.querySelector('[role="menuitem"]') as HTMLElement).click()
  );
}
async function deletion() {
  await dialog();
  await act(async () => button("delete-tag").click());
}
async function name(value: string) {
  await act(async () => {
    const input = document.querySelector<HTMLInputElement>("input")!;
    Object.getOwnPropertyDescriptor(
      HTMLInputElement.prototype,
      "value"
    )!.set!.call(input, value);
    input.dispatchEvent(new Event("input", { bubbles: true }));
  });
}
it("prefills the dialog, submits its form, and keeps a collision inline", async () => {
  await dialog();
  expect(document.querySelector<HTMLInputElement>("input")!.value).toBe(
    "Research"
  );
  await name(" Other ");
  mocks.renameTag.mockRejectedValueOnce({
    code: "tags:collision",
    message: "fixture-collision",
    detail: "",
  });
  await act(async () =>
    document
      .querySelector("form")!
      .dispatchEvent(new Event("submit", { bubbles: true, cancelable: true }))
  );
  expect(mocks.renameTag).toHaveBeenCalledWith(tag.id, "Other");
  expect(document.body.textContent).toContain("fixture-collision");
  expect(document.querySelector('[role="dialog"]')).not.toBeNull();
  await name("Changed");
  await act(async () => button("rename").click());
  expect(mocks.renameTag).toHaveBeenLastCalledWith(tag.id, "Changed");
  expect(mocks.pushError).not.toHaveBeenCalled();
});
it("cancels without mutation and returns focus to the actions control", async () => {
  await dialog();
  await act(async () => button("cancel").click());
  expect(mocks.renameTag).not.toHaveBeenCalled();
  await act(async () => {
    await new Promise((resolve) => setTimeout(resolve, 20));
  });
  expect(document.activeElement).toBe(container.querySelector("button"));
});
it("refuses another rename while transitioning and in read-only mode", async () => {
  mocks.renaming = [tag.id];
  await menu();
  const item = document.querySelector('[role="menuitem"]')!;
  expect(item.getAttribute("data-testid")).toBe("edit-tag");
  expect(item.getAttribute("aria-disabled")).toBe("true");
  await openMenu();
  mocks.renaming = [];
  mocks.readOnly = true;
  await act(async () => renderActions());
  expect(
    document.querySelector('[role="menuitem"]')?.getAttribute("aria-disabled")
  ).toBe("true");
});

it("enables another rename as soon as indexed work completes", async () => {
  mocks.renaming = [tag.id];
  await menu();
  expect(
    document.querySelector('[role="menuitem"]')?.getAttribute("aria-disabled")
  ).toBe("true");
  mocks.renaming = [];
  await act(async () => renderActions());
  const item = document.querySelector('[role="menuitem"]')!;
  expect(item.getAttribute("data-testid")).toBe("edit-tag");
  expect(item.getAttribute("aria-disabled")).not.toBe("true");
});

it("confirms deletion once, preserves the tag on cancellation, and restores focus", async () => {
  await deletion();
  expect(document.querySelector('[role="dialog"]')).not.toBeNull();
  await act(async () => button("cancel").click());
  expect(mocks.deleteTag).not.toHaveBeenCalled();
  await act(async () => {
    await new Promise((resolve) => setTimeout(resolve, 20));
  });
  expect(document.activeElement).toBe(container.querySelector("button"));
  await deletion();
  await act(async () => button("confirm-delete").click());
  expect(mocks.deleteTag).toHaveBeenCalledExactlyOnceWith(tag.id, []);
});

it("says what deleting the tag does to each affected folder's criteria", async () => {
  const folder = (id: string, name: string, criteria = {}) => ({
    id,
    name,
    criteria: { ...EMPTY_CRITERIA, tagIds: [tag.id], ...criteria },
  });
  mocks.listSmartFoldersReferencing.mockResolvedValue([
    folder("only", "fixture-only"),
    folder("more", "fixture-more", { colors: ["red"] }),
    folder("two", "fixture-two", { tagIds: [tag.id, "tag-b"] }),
  ]);
  await deletion();
  const impact = document.querySelector('[data-testid="smart-folder-impact"]')!;
  expect(impact.textContent).toContain("will no longer use “Research”");
  for (const name of ["fixture-only", "fixture-more", "fixture-two"])
    expect(impact.textContent).toContain(name);
  const emptied = impact.querySelector('[data-testid="smart-folder-emptied"]')!;
  expect(emptied.textContent).toContain("fixture-only");
  expect(emptied.textContent).not.toContain("fixture-more");
  expect(emptied.textContent).not.toContain("fixture-two");
  await act(async () => button("confirm-delete").click());
  expect(mocks.deleteTag).toHaveBeenCalledExactlyOnceWith(tag.id, [
    "only",
    "more",
    "two",
  ]);
});

it("disables conflicting actions while deleting", async () => {
  mocks.deleting = [tag.id];
  await menu();
  const items = [
    ...document.querySelectorAll<HTMLElement>('[role="menuitem"]'),
  ];
  // Editing is blocked, and so are marking, exporting, and changing the favorite.
  expect(items.map((item) => item.getAttribute("aria-disabled"))).toEqual([
    "true",
    "true",
    "true",
    "true",
  ]);
  expect(items[0].textContent).toContain("Deleting");
});

it("refuses deletion once the library becomes read-only", async () => {
  await dialog();
  mocks.readOnly = true;
  await act(async () => renderActions());
  expect((button("delete-tag") as HTMLButtonElement).disabled).toBe(true);
  expect(mocks.deleteTag).not.toHaveBeenCalled();
});

async function collision() {
  mocks.readTagStatus.mockResolvedValue({
    tags: [tag, { id: "tag-b", title: "Work", __kind: "tag" as const }],
    renaming: [],
    deleting: [],
    merging: [],
  });
  mocks.renameTag.mockRejectedValueOnce({
    code: "tags:collision",
    message: "fixture-collision",
    detail: "",
  });
  await dialog();
  await name("Work");
  await act(async () => button("rename").click());
}
it("requires explicit merge confirmation after a collision", async () => {
  await collision();
  expect(document.querySelector('[role="dialog"]')).not.toBeNull();
  expect(document.querySelector('[role="dialog"] strong')?.textContent).toBe(
    "“Work”"
  );
  expect(mocks.mergeTags).not.toHaveBeenCalled();
  expect(mocks.mergeTags).not.toHaveBeenCalled();
  await act(async () => button("merge").click());
  expect(mocks.mergeTags).toHaveBeenCalledExactlyOnceWith(
    "tag-a",
    "tag-b",
    "tag-a",
    []
  );
});
it("cancels a proposed merge without mutation", async () => {
  await collision();
  await act(async () => button("cancel").click());
  expect(mocks.mergeTags).not.toHaveBeenCalled();
});
it("waits for a destination transition and keeps a racing busy response inline", async () => {
  await collision();
  mocks.renaming = ["tag-b"];
  await act(async () => renderActions());
  expect(button("merge").disabled).toBe(true);
  mocks.renaming = [];
  await act(async () => renderActions());
  mocks.mergeTags.mockRejectedValueOnce({
    code: "tags:busy",
    message: "fixture-busy",
    detail: "",
  });
  await act(async () => button("merge").click());
  expect(document.querySelector('[role="alert"]')?.textContent).toContain(
    "fixture-busy"
  );
  expect(mocks.pushError).not.toHaveBeenCalled();
});

it("names affected folders and confirms again when the impact changes", async () => {
  const folder = (id: string, name: string) => ({
    id,
    name,
    criteria: { ...EMPTY_CRITERIA, tagIds: ["tag-b"] },
  });
  mocks.listSmartFoldersReferencing.mockResolvedValue([
    folder("first", "fixture-first"),
  ]);
  await collision();
  expect(document.body.textContent).toContain("fixture-first");
  expect(document.body.textContent).toContain("will use the merged tag “Work”");
  mocks.mergeTags.mockRejectedValueOnce({
    code: "tags:impact-changed",
    message: "fixture-changed",
    detail: "",
  });
  mocks.previewTagMerge.mockResolvedValue("tag-b");
  mocks.listSmartFoldersReferencing.mockResolvedValue([
    folder("second", "fixture-second"),
  ]);
  await act(async () => button("merge").click());
  expect(document.body.textContent).toContain("fixture-second");
  expect(document.body.textContent).not.toContain("fixture-first");
  await act(async () => button("merge").click());
  expect(mocks.mergeTags).toHaveBeenLastCalledWith("tag-a", "tag-b", "tag-b", [
    "second",
  ]);
});

const favoriteTarget: FavoriteTarget = { type: "tag", id: tag.id };
const setFavorite = vi.fn();
async function openWithFavorites(favorites: FavoriteNode[], testId: string) {
  setFavorite.mockReset();
  setFavorite.mockResolvedValue(undefined);
  await act(async () =>
    root.render(
      <FavoritesContext.Provider
        value={{
          favorites: favorites.filter((node) => node.type !== "group"),
          tree: favorites,
          setFavorite,
          organizeFavorites: vi.fn(),
        }}
      >
        <TagContextMenu tag={tag} counted={{ unreadCount: 0, savedCount: 0 }}>
          <button type="button">Row</button>
        </TagContextMenu>
      </FavoritesContext.Provider>
    )
  );
  await openMenu();
  await act(async () =>
    document.querySelector<HTMLElement>(`[data-testid="${testId}"]`)!.click()
  );
}
async function choose(value: string) {
  await act(async () => {
    const select = document.querySelector<HTMLSelectElement>(
      '[data-testid="favorite-location"]'
    )!;
    Object.getOwnPropertyDescriptor(
      HTMLSelectElement.prototype,
      "value"
    )!.set!.call(select, value);
    select.dispatchEvent(new Event("change", { bubbles: true }));
  });
}
it("favorites the tag at the chosen destination from its actions menu", async () => {
  await openWithFavorites([], "tag-favorite");
  expect(document.body.textContent).toContain("Add “Research” to Favorites");
  const select = document.querySelector<HTMLSelectElement>(
    '[data-testid="favorite-location"]'
  )!;
  // A tag with no favorite starts at No Favorite, and saving that changes nothing.
  expect(select.value).toBe("none");
  await choose("root");
  await act(async () => button("save-favorite").click());
  expect(setFavorite).toHaveBeenCalledWith(favoriteTarget, true, {
    parent: null,
    moveExisting: true,
  });
  expect(mocks.pushError).not.toHaveBeenCalled();
});
it("removes the favorite when No Favorite is chosen", async () => {
  await openWithFavorites([favoriteTarget], "tag-favorite");
  expect(document.body.textContent).toContain("Move “Research” in Favorites");
  expect(
    document.querySelector<HTMLSelectElement>(
      '[data-testid="favorite-location"]'
    )!.value
  ).toBe("root");
  await choose("none");
  await act(async () => button("save-favorite").click());
  expect(setFavorite).toHaveBeenCalledOnce();
  expect(setFavorite).toHaveBeenCalledWith(favoriteTarget, false);
});
it("leaves the favorite unchanged when the destination is not changed", async () => {
  await openWithFavorites([favoriteTarget], "tag-favorite");
  await act(async () => button("save-favorite").click());
  expect(setFavorite).not.toHaveBeenCalled();
});
it("does not offer favorite changes in a read-only library", async () => {
  mocks.readOnly = true;
  await menu();
  expect(
    document
      .querySelector('[data-testid="tag-favorite"]')
      ?.getAttribute("aria-disabled")
  ).toBe("true");
});
it("warns that a favorited tag's favorite stays after deletion", async () => {
  await openWithFavorites([favoriteTarget], "edit-tag");
  await act(async () => button("delete-tag").click());
  expect(
    document.querySelector('[data-testid="favorited-warning"]')
  ).not.toBeNull();
});
it("shows no favorited warning for a tag that is not favorited", async () => {
  await openWithFavorites([], "edit-tag");
  await act(async () => button("delete-tag").click());
  expect(document.querySelector('[role="dialog"]')).not.toBeNull();
  expect(
    document.querySelector('[data-testid="favorited-warning"]')
  ).toBeNull();
});
it("saves the Favorite destination chosen in the Edit dialog with the name", async () => {
  await openWithFavorites([], "edit-tag");
  await choose("root");
  await act(async () => button("rename").click());
  expect(setFavorite).toHaveBeenCalledWith(favoriteTarget, true, {
    parent: null,
    moveExisting: true,
  });
  expect(mocks.renameTag).toHaveBeenCalledWith("tag-a", "Research");
  expect(mocks.pushError).not.toHaveBeenCalled();
});
it("removes the favorite from the Edit dialog when No Favorite is chosen", async () => {
  await openWithFavorites([favoriteTarget], "edit-tag");
  await choose("none");
  await act(async () => button("rename").click());
  expect(setFavorite).toHaveBeenCalledWith(favoriteTarget, false);
});

it("exports the tag's articles from the dialog and from the menu", async () => {
  await dialog();
  const exportButton = button("export-tag");
  expect(exportButton.textContent).toBe("Export Articles…");
  expect(
    document.getElementById(exportButton.getAttribute("aria-describedby")!)
      ?.textContent
  ).toContain("all their tags");
  await act(async () => exportButton.click());
  expect(mocks.exportTaggedArticles).toHaveBeenCalledExactlyOnceWith(tag.id);
  // Unsaved edits in the dialog stay.
  expect(document.querySelector('[role="dialog"]')).not.toBeNull();
  await act(async () => button("cancel").click());

  const failure = new Error("fixture-export");
  mocks.exportTaggedArticles.mockRejectedValueOnce(failure);
  await openMenu();
  await act(async () =>
    document
      .querySelector<HTMLElement>(
        '[role="menuitem"][data-testid="export-tag"]'
      )!
      .click()
  );
  expect(mocks.exportTaggedArticles).toHaveBeenCalledTimes(2);
  expect(mocks.pushError).toHaveBeenCalledExactlyOnceWith(failure);
});

it("exports in a read-only library, but not a tag that is being deleted", async () => {
  mocks.readOnly = true;
  await menu();
  const item = () =>
    document.querySelector('[role="menuitem"][data-testid="export-tag"]')!;
  expect(item().getAttribute("aria-disabled")).not.toBe("true");
  mocks.readOnly = false;
  mocks.deleting = [tag.id];
  await act(async () => renderActions());
  expect(item().getAttribute("aria-disabled")).toBe("true");
});
