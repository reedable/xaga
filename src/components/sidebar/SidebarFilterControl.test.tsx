import { TagsContext } from "../../providers/TagsContext";
import { emptyLibraryFilter } from "../../libraryFilter";
import { act, useState } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { CollectionFilter } from "../../collectionFilter";
import { CollectionFilterContext } from "../../providers/CollectionFilterContext";
import SidebarFilterControl from "./SidebarFilterControl";
import SidebarFilterPanel from "./SidebarFilterPanel";

vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);

function Host() {
  const [filter, setFilter] = useState<CollectionFilter>("all");
  const [nameFilter, setNameFilter] = useState("");
  const [libraryFilter, setLibraryFilter] = useState(emptyLibraryFilter);
  return (
    <TagsContext.Provider value={{ tags: [], hasLoaded: true, unreadCount: 0 }}>
      <CollectionFilterContext.Provider
        value={{
          filter,
          setFilter,
          countKind: null,
          libraryFilter,
          setLibraryFilter,
          libraryFiltering: false,
        }}
      >
        <SidebarFilterControl
          nameFilter={nameFilter}
          open
          panelId="panel"
          onToggle={vi.fn()}
        />
        <SidebarFilterPanel
          id="panel"
          inputRef={null}
          nameFilter={nameFilter}
          onNameFilterChange={setNameFilter}
          onDismiss={vi.fn()}
        />
      </CollectionFilterContext.Provider>
    </TagsContext.Provider>
  );
}
let container: HTMLDivElement;
let root: ReturnType<typeof createRoot>;
beforeEach(async () => {
  container = document.createElement("div");
  document.body.append(container);
  root = createRoot(container);
  await act(async () => root.render(<Host />));
});
afterEach(async () => {
  await act(async () => root.unmount());
  container.remove();
});

it("offers one labeled group with exactly one selected option", async () => {
  const trigger = container.querySelector<HTMLElement>(
    '[data-testid="sidebar-filter-trigger"]'
  )!;
  const inactiveName = trigger.getAttribute("aria-label");
  expect(trigger.getAttribute("aria-controls")).toBe("panel");

  const group = container.querySelector('[role="radiogroup"]')!;
  expect(group.getAttribute("aria-label")).toMatch(/\S/);
  const options = [
    ...group.querySelectorAll<HTMLInputElement>('input[type="radio"]'),
  ];
  const checked = () =>
    options
      .filter((option) => option.checked)
      .map((option) => option.dataset.testid);
  expect(options.map((option) => option.dataset.testid)).toEqual([
    "filter-unread",
    "filter-saved",
    "filter-all",
  ]);
  expect(checked()).toEqual(["filter-all"]);

  await act(async () => options[1].click());
  expect(checked()).toEqual(["filter-saved"]);
  expect(trigger.getAttribute("aria-label")).not.toBe(inactiveName);
  await act(async () => options[2].click());
  expect(trigger.getAttribute("aria-label")).toBe(inactiveName);
});
