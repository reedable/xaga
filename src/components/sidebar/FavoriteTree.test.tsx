import { act, useState, type ReactNode } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import FavoriteTree from "./FavoriteTree";
import FolderDialog from "../dialogs/FolderDialog";
import SmartFolderDialog from "../dialogs/SmartFolderDialog";
import {
  SmartFoldersContext,
  type SmartFoldersContextValue,
} from "../../providers/SmartFoldersContext";
import type { FavoriteNode, FavoriteTarget } from "../../favorites";
import type { ResolvedFavoriteNode } from "../../utils/projectFavoriteTree";

const mocks = vi.hoisted(() => ({
  tree: [] as FavoriteNode[],
  organizeFavorites: vi.fn(),
  setFavorite: vi.fn(),
  readOnly: false,
  onOpenFolder: vi.fn(),
  pushError: vi.fn(),
  getLibrary: vi.fn(),
  getViewState: vi.fn(),
  setViewState: vi.fn(),
}));
vi.mock("../../hooks/useCollectionFilter", () => ({
  useCollectionFilter: () => ({ countKind: null }),
}));
vi.mock("../../providers/FavoritesContext", () => ({
  useFavorites: () => mocks,
}));
vi.mock("../../platform/Platform", () => ({ usePlatform: () => mocks }));
vi.mock("../../hooks/useLibraryReadOnly", () => ({
  useLibraryReadOnly: () => mocks.readOnly,
}));
vi.mock("../../hooks/useErrorSink", () => ({ useErrorSink: () => mocks }));
vi.mock("../../storage/viewState", () => mocks);
vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
const leaf: ResolvedFavoriteNode = {
  reference: { type: "entry", id: "article" },
  title: "Article",
  unreadCount: 0,
  savedCount: 0,
};
const nodes: ResolvedFavoriteNode[] = [
  {
    reference: { type: "group", id: "outer" },
    title: "Research",
    unreadCount: 3,
    savedCount: 0,
    children: [
      {
        reference: { type: "group", id: "inner" },
        title: "Background",
        unreadCount: 3,
        savedCount: 0,
        children: [leaf],
      },
    ],
  },
];
let root: ReturnType<typeof createRoot>;
let container: HTMLDivElement;
let filter: string;
const render = (
  items: ResolvedFavoriteNode[] = nodes,
  openFolderId?: string
) => {
  const favoriteNodes = (items: ResolvedFavoriteNode[]): FavoriteNode[] =>
    items.map(({ reference, title, children }) =>
      reference.type === "group"
        ? { ...reference, title, children: favoriteNodes(children ?? []) }
        : reference
    );
  mocks.tree = favoriteNodes(items);
  return act(async () =>
    root.render(
      <FavoriteTree
        nodes={items}
        filter={filter}
        renderTarget={(node) => <button>{node.title}</button>}
        renderSection={(rows) => rows}
        openFolderId={openFolderId}
        onOpenFolder={mocks.onOpenFolder}
      />
    )
  );
};
const row = (label: string) =>
  document.querySelector<HTMLElement>(`[data-target-title="${label}"]`)!;
/** A secondary click on the row. Returns whether the browser's menu is kept away. */
async function contextMenu(label: string) {
  const event = new MouseEvent("contextmenu", {
    bubbles: true,
    cancelable: true,
    clientX: 12,
    clientY: 34,
  });
  await act(async () => row(label).dispatchEvent(event));
  return event.defaultPrevented;
}
const menuOpen = () => !!document.querySelector('[role="menu"]');
async function click(element: HTMLElement) {
  await act(async () => element.click());
}
async function groupAction(title: string, action: string) {
  await contextMenu(title);
  const item = [
    ...document.querySelectorAll<HTMLElement>('[role="menuitem"]'),
  ].find((item) => item.getAttribute("data-testid") === action)!;
  await click(item);
}
beforeEach(() => {
  vi.clearAllMocks();
  mocks.readOnly = false;
  mocks.getLibrary.mockResolvedValue("/library");
  mocks.getViewState.mockResolvedValue({});
  mocks.setViewState.mockResolvedValue(undefined);
  mocks.organizeFavorites.mockResolvedValue(undefined);
  filter = "";
  container = document.createElement("div");
  document.body.append(container);
  root = createRoot(container);
});
afterEach(async () => {
  await act(async () => root.unmount());
  document.body.innerHTML = "";
});
it("remembers collapse per library and temporarily reveals filtered descendants", async () => {
  await render();
  const group = container.querySelector<HTMLElement>("[aria-expanded]")!;
  await click(group);
  expect(group.getAttribute("aria-expanded")).toBe("false");
  expect(mocks.setViewState).toHaveBeenLastCalledWith(
    "favorites.groups./library",
    {
      outer: false,
    }
  );
  filter = "Article";
  await render();
  expect(
    container.querySelector("[aria-expanded]")?.getAttribute("aria-expanded")
  ).toBe("true");
  expect(container.textContent).toContain("Article");
  await click(container.querySelector<HTMLElement>("[aria-expanded]")!);
  expect(mocks.setViewState).toHaveBeenLastCalledWith(
    "favorites.groups./library",
    {
      outer: false,
    }
  );
  filter = "";
  await render();
  expect(
    container.querySelector("[aria-expanded]")?.getAttribute("aria-expanded")
  ).toBe("false");
});
it("offers root but excludes the moved group and descendants from keyboard destinations", async () => {
  await render();
  await groupAction("Research", "move-favorite");
  const select = document.querySelector<HTMLElement>('[role="combobox"]')!;
  expect(
    document.querySelector('input[aria-hidden="true"]')?.getAttribute("value")
  ).toBe("");
  await act(async () =>
    select.dispatchEvent(
      new MouseEvent("mousedown", { bubbles: true, button: 0 })
    )
  );
  expect(document.querySelectorAll('[role="option"]')).toHaveLength(1);
  expect(
    document.querySelector('[role="option"]')?.getAttribute("data-value")
  ).toBe("");
  const option = document.querySelector<HTMLElement>('[role="option"]')!;
  await click(option);
  expect(
    document.querySelector('input[aria-hidden="true"]')?.getAttribute("value")
  ).toBe("");
  const move = [...document.querySelectorAll<HTMLButtonElement>("button")].find(
    (button) => button.getAttribute("data-testid") === "confirm-move"
  )!;
  await click(move);
  expect(mocks.organizeFavorites).toHaveBeenCalledWith({
    action: "move",
    node: { type: "group", id: "outer" },
    parent: null,
  });
});
it("keeps failed mutations visible and disables organization in read-only mode", async () => {
  await render();
  const error = new Error("failed save");
  mocks.organizeFavorites.mockRejectedValueOnce(error);
  await groupAction("Research", "remove-node");
  expect(mocks.organizeFavorites).not.toHaveBeenCalled();
  await act(async () =>
    document
      .querySelector<HTMLButtonElement>('[data-testid="confirm-delete"]')!
      .click()
  );
  expect(mocks.pushError).toHaveBeenCalledWith(error);
  expect(container.textContent).toContain("Research");
  mocks.readOnly = true;
  await render();
  // The menu opens so that it can explain what the folder offers.
  expect(await contextMenu("Research")).toBe(true);
  expect(
    [...document.querySelectorAll('[role="menuitem"]')].every(
      (item) => item.getAttribute("aria-disabled") === "true"
    )
  ).toBe(true);
  await click(container.querySelector<HTMLElement>("[aria-expanded]")!);
  expect(
    container.querySelector("[aria-expanded]")?.getAttribute("aria-expanded")
  ).toBe("false");
});
it("saves a new root folder with a trimmed title and stable identity", async () => {
  await act(async () =>
    root.render(
      <FolderDialog
        draft={{ parent: null, title: " Research " }}
        onChange={vi.fn()}
      />
    )
  );
  const form = document.querySelector("form")!;
  await act(async () =>
    form.dispatchEvent(new Event("submit", { bubbles: true, cancelable: true }))
  );
  expect(mocks.organizeFavorites).toHaveBeenCalledWith({
    action: "createGroup",
    id: expect.any(String),
    title: "Research",
    parent: null,
  });
});

it("accepts a drop into a collapsed group, expands it after saving, and keeps root moves available", async () => {
  await render();
  await click(container.querySelector<HTMLElement>("[aria-expanded]")!);
  const groupRow = container.querySelector<HTMLElement>(
    "[data-group-heading]"
  )!;
  const transfer = {
    types: ["application/x-xaga-favorite"],
    getData: () => JSON.stringify({ type: "entry", id: "article" }),
    dropEffect: "none",
  };
  const event = new Event("drop", { bubbles: true, cancelable: true });
  Object.defineProperty(event, "dataTransfer", { value: transfer });
  await act(async () => groupRow.dispatchEvent(event));
  expect(mocks.organizeFavorites).toHaveBeenCalledWith({
    action: "move",
    node: { type: "entry", id: "article" },
    parent: "outer",
  });
  expect(
    container.querySelector("[aria-expanded]")?.getAttribute("aria-expanded")
  ).toBe("true");
});

it("opens a single group action menu with visible labels and keyboard dismissal", async () => {
  await render();
  const trigger =
    row("Research").querySelector<HTMLElement>("[aria-expanded]")!;
  trigger.focus();
  await act(async () =>
    trigger.dispatchEvent(
      new KeyboardEvent("keydown", {
        key: "ContextMenu",
        bubbles: true,
        cancelable: true,
      })
    )
  );
  expect(menuOpen()).toBe(true);
  expect(
    [...document.querySelectorAll('[role="menuitem"]')].map((item) =>
      item.getAttribute("data-testid")
    )
  ).toEqual([
    "add-group",
    "add-smart-folder",
    "rename-group",
    "collection-mark-all-read",
    "move-favorite",
    "remove-node",
  ]);
  const menu = document.querySelector<HTMLElement>('[role="menu"]')!;
  await act(async () =>
    menu.dispatchEvent(
      new KeyboardEvent("keydown", { key: "Escape", bubbles: true })
    )
  );
  expect(document.activeElement).toBe(trigger);
  await act(async () => new Promise((resolve) => setTimeout(resolve, 500)));
  expect(menuOpen()).toBe(false);
  expect(mocks.organizeFavorites).not.toHaveBeenCalled();
});
it("opens the group's rename dialog from its labeled action", async () => {
  await render();
  await groupAction("Research", "rename-group");
  expect(document.querySelector('[role="dialog"]')).not.toBeNull();
  expect(document.querySelector<HTMLInputElement>("input")?.value).toBe(
    "Research"
  );
});

it.each<FavoriteTarget>([
  { type: "feed", id: "feed" },
  { type: "topic", id: "topic" },
  { type: "entry", id: "article" },
  { type: "site", hostname: "example.com" },
])(
  "offers labeled actions and unpins the typed $type target",
  async (reference) => {
    mocks.setFavorite.mockResolvedValue(undefined);
    await render([
      { reference, title: "Pinned target", unreadCount: 3, savedCount: 0 },
    ]);
    expect(await contextMenu("Pinned target")).toBe(true);
    expect(menuOpen()).toBe(true);
    const items = [
      ...document.querySelectorAll<HTMLElement>('[role="menuitem"]'),
    ];
    expect(items.map((item) => item.getAttribute("data-testid"))).toEqual([
      "move-favorite",
      "remove-node",
    ]);
    await click(items[1]);
    if ((reference.type as string) === "smart-folder") {
      expect(mocks.setFavorite).not.toHaveBeenCalled();
      await click(
        document.querySelector<HTMLElement>('[data-testid="confirm-delete"]')!
      );
    }
    expect(mocks.setFavorite).toHaveBeenCalledWith(reference, false);
    expect(mocks.organizeFavorites).not.toHaveBeenCalled();
  }
);
it("moves a favorite through its menu and disables that menu when read-only", async () => {
  await render();
  await contextMenu("Article");
  await click(
    [...document.querySelectorAll<HTMLElement>('[role="menuitem"]')].find(
      (item) => item.getAttribute("data-testid") === "move-favorite"
    )!
  );
  const move = [...document.querySelectorAll<HTMLButtonElement>("button")].find(
    (item) => item.getAttribute("data-testid") === "confirm-move"
  )!;
  await click(move);
  expect(mocks.organizeFavorites).toHaveBeenCalledWith({
    action: "move",
    node: { type: "entry", id: "article" },
    parent: null,
  });
  mocks.readOnly = true;
  await render();
  expect(await contextMenu("Article")).toBe(false);
});

it("keeps descendant elements mounted when their group collapses and reopens", async () => {
  await render();
  const article = [...container.querySelectorAll("button")].find(
    (item) => item.textContent === "Article"
  )!;
  const group = container.querySelector<HTMLElement>("[aria-expanded]")!;
  await click(group);
  expect(group.getAttribute("aria-expanded")).toBe("false");
  expect(container.contains(article)).toBe(true);
  await click(group);
  expect(group.getAttribute("aria-expanded")).toBe("true");
  expect(
    [...container.querySelectorAll("button")].find(
      (item) => item.textContent === "Article"
    )
  ).toBe(article);
});

const nameButton = (label: string) =>
  row(label).querySelector<HTMLElement>("[aria-expanded] + [role=button]")!;

it("opens a folder from its name and toggles it only from its chevron", async () => {
  await render();
  const toggle = row("Research").querySelector<HTMLElement>("[aria-expanded]")!;
  expect(toggle.getAttribute("aria-label")).toContain("Research");
  await click(nameButton("Research"));
  expect(mocks.onOpenFolder).toHaveBeenCalledExactlyOnceWith(
    expect.objectContaining({ __kind: "folder", id: "outer" })
  );
  expect(toggle.getAttribute("aria-expanded")).toBe("true");
  await click(toggle);
  expect(toggle.getAttribute("aria-expanded")).toBe("false");
  expect(mocks.onOpenFolder).toHaveBeenCalledOnce();
});

it("marks the open folder, and opens one while a filter keeps folders expanded", async () => {
  filter = "Article";
  await render(nodes, "inner");
  expect(nameButton("Background").getAttribute("aria-current")).toBe("true");
  expect(nameButton("Research").hasAttribute("aria-current")).toBe(false);
  const toggle = row("Research").querySelector<HTMLElement>("[aria-expanded]")!;
  expect(toggle.getAttribute("aria-disabled")).toBe("true");
  await click(nameButton("Research"));
  expect(mocks.onOpenFolder).toHaveBeenCalledOnce();
});

/** Holds the open editor, as SmartFoldersProvider does. */
function SmartFolders({
  editSmartFolder,
  children,
}: {
  editSmartFolder: SmartFoldersContextValue["editSmartFolder"];
  children: ReactNode;
}) {
  const [editor, setEditor] = useState<
    Pick<SmartFoldersContextValue, "editing" | "onCreated">
  >({ editing: undefined });
  return (
    <SmartFoldersContext
      value={{
        folders: [],
        hasLoaded: true,
        status: new Map(),
        ...editor,
        setEditing: (editing, onCreated) => setEditor({ editing, onCreated }),
        editSmartFolder,
      }}
    >
      {children}
      <SmartFolderDialog />
    </SmartFoldersContext>
  );
}
const smartFolderName = () =>
  document.querySelector<HTMLInputElement>('input[name="smart-folder-name"]');
/** Creates a Smart Folder from the menu of Research, which starts collapsed. */
async function createInResearch(
  editSmartFolder: SmartFoldersContextValue["editSmartFolder"]
) {
  mocks.getViewState.mockResolvedValue({ outer: false });
  await act(async () =>
    root.render(
      <SmartFolders editSmartFolder={editSmartFolder}>
        <FavoriteTree
          nodes={nodes}
          filter=""
          onOpenFolder={mocks.onOpenFolder}
          renderTarget={(node) => <button>{node.title}</button>}
          renderSection={(rows) => rows}
        />
      </SmartFolders>
    )
  );
  await groupAction("Research", "add-smart-folder");
  await act(async () => {
    Object.getOwnPropertyDescriptor(
      HTMLInputElement.prototype,
      "value"
    )!.set!.call(smartFolderName(), "Fixture");
    smartFolderName()!.dispatchEvent(new Event("input", { bubbles: true }));
  });
  await act(async () =>
    smartFolderName()!
      .closest("form")!
      .dispatchEvent(new Event("submit", { bubbles: true, cancelable: true }))
  );
}
const researchExpanded = () =>
  row("Research")
    .querySelector("[aria-expanded]")!
    .getAttribute("aria-expanded");

it("closes the dialog and reports a Smart Folder that could not be put in the folder", async () => {
  const cause = { code: "app:error", message: "fixture-cause", detail: "why" };
  mocks.organizeFavorites.mockRejectedValue(cause);
  const editSmartFolder = vi
    .fn<SmartFoldersContextValue["editSmartFolder"]>()
    .mockResolvedValue(undefined);
  await createInResearch(editSmartFolder);

  expect(editSmartFolder).toHaveBeenCalledOnce();
  const [created] = editSmartFolder.mock.calls[0];
  expect(created.action).toBe("create");
  expect(mocks.organizeFavorites).toHaveBeenCalledExactlyOnceWith({
    action: "move",
    node: {
      type: "smart-folder",
      id: created.action === "create" && created.folder.id,
    },
    parent: "outer",
  });
  await vi.waitFor(() => expect(smartFolderName()).toBeNull());
  expect(researchExpanded()).toBe("false");
  expect(mocks.pushError).toHaveBeenCalledOnce();
  const [reported] = mocks.pushError.mock.calls[0];
  expect(reported.detail).toBe("why");
  // It says more than why the move failed.
  expect(reported.message).toContain("fixture-cause");
  expect(reported.message).not.toBe("fixture-cause");
});

it("keeps the dialog open with its name when the Smart Folder cannot be created", async () => {
  const cause = new Error("fixture-cause");
  await createInResearch(vi.fn().mockRejectedValue(cause));
  expect(smartFolderName()!.value).toBe("Fixture");
  expect(mocks.organizeFavorites).not.toHaveBeenCalled();
  expect(researchExpanded()).toBe("false");
  expect(mocks.pushError).toHaveBeenCalledExactlyOnceWith(cause);
});
