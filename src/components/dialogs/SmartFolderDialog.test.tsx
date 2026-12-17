import { act } from "react";
import { createRoot } from "react-dom/client";
import { expect, it, vi } from "vitest";
import { SmartFoldersContext } from "../../providers/SmartFoldersContext";
import { TagsContext } from "../../providers/TagsContext";
import { EMPTY_CRITERIA } from "../../smartFolders";
import SmartFolderDialog from "./SmartFolderDialog";

const library = vi.hoisted(() => ({ readOnly: true }));
vi.mock("../../hooks/useLibraryReadOnly", () => ({
  useLibraryReadOnly: () => library.readOnly,
}));
vi.mock("../../hooks/useErrorSink", () => ({
  useErrorSink: () => ({ pushError: vi.fn() }),
}));
vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);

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

it("lists the available tag options sorted by name and keeps unavailable saved tags after them", async () => {
  library.readOnly = false;
  const registry = [
    { id: "t1", name: "banana" },
    { id: "t2", name: "Apple" },
    { id: "t3", name: "apricot" },
  ];
  const root = createRoot(
    document.body.appendChild(document.createElement("div"))
  );
  await act(async () =>
    root.render(
      <TagsContext
        value={{ tags: registry, hasLoaded: true, unreadCount: null }}
      >
        <SmartFoldersContext
          value={{
            folders: [],
            hasLoaded: true,
            status: new Map(),
            editing: {
              id: "folder",
              name: "fixture-name",
              criteria: { ...EMPTY_CRITERIA, tagIds: ["gone"] },
            },
            setEditing: vi.fn(),
            editSmartFolder: vi.fn(),
          }}
        >
          <SmartFolderDialog />
        </SmartFoldersContext>
      </TagsContext>
    )
  );
  const select = document.querySelector<HTMLElement>(
    '[data-testid="smart-folder-tagIds"] [role="combobox"]'
  )!;
  await act(async () => {
    select.dispatchEvent(
      new MouseEvent("mousedown", { bubbles: true, button: 0 })
    );
  });
  const ids = [
    ...document.querySelectorAll<HTMLElement>('[role="option"]'),
  ].map((option) => option.dataset.value);
  expect(ids).toEqual(
    [...registry]
      .sort((a, b) => a.name.localeCompare(b.name))
      .map(({ id }) => id)
      .concat("gone")
  );
  expect(registry.map(({ id }) => id)).toEqual(["t1", "t2", "t3"]);
  await act(async () => root.unmount());
  library.readOnly = true;
});
