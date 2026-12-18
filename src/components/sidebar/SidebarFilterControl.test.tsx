import { act, useState } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { CollectionFilter } from "../../collectionFilter";
import { CollectionFilterContext } from "../../providers/CollectionFilterContext";
import SidebarFilterControl from "./SidebarFilterControl";

vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);

function Host() {
  const [filter, setFilter] = useState<CollectionFilter>("all");
  const [nameFilter, setNameFilter] = useState("");
  return (
    <CollectionFilterContext.Provider
      value={{ filter, setFilter, countKind: null }}
    >
      <SidebarFilterControl
        menuAnchor={() => null}
        nameFilter={nameFilter}
        onNameFilterChange={setNameFilter}
      />
    </CollectionFilterContext.Provider>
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
  await act(async () => trigger.click());

  const group = document.querySelector('[role="radiogroup"]')!;
  expect(
    document.getElementById(group.getAttribute("aria-labelledby")!)?.textContent
  ).toMatch(/\S/);
  const options = [
    ...group.querySelectorAll<HTMLInputElement>('input[type="radio"]'),
  ];
  const checked = () =>
    options.filter((option) => option.checked).map((option) => option.value);
  expect(options.map((option) => option.dataset.testid)).toEqual([
    "filter-unread",
    "filter-saved",
    "filter-all",
  ]);
  expect(checked()).toEqual(["all"]);
  expect(document.activeElement).toBe(options[2]);

  await act(async () => options[1].click());
  expect(checked()).toEqual(["saved"]);
  expect(trigger.getAttribute("aria-label")).not.toBe(inactiveName);
  await act(async () => options[2].click());
  expect(trigger.getAttribute("aria-label")).toBe(inactiveName);
});
