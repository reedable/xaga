import { act } from "react";
import { createRoot } from "react-dom/client";
import { expect, it, vi } from "vitest";
import { SmartFoldersContext } from "../../providers/SmartFoldersContext";
import { EMPTY_CRITERIA } from "../../smartFolders";
import SmartFolderDialog from "./SmartFolderDialog";

vi.mock("../../hooks/useLibraryReadOnly", () => ({
  useLibraryReadOnly: () => true,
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
