import { act, useEffect } from "react";
import { createRoot } from "react-dom/client";
import { MemoryRouter } from "../../test/NavigationRouter";
import { afterEach, expect, it, vi } from "vitest";
import useRouter from "../../hooks/useRouter";
import { CollectionProviders } from "../../test/CollectionProviders";
import { TagCountsContext } from "../../providers/TagCountsContext";
import TagList from "./TagList";
vi.mock("react-virtuoso", () => import("../../test/mockVirtuoso"));

const mocks = vi.hoisted(() => ({
  countKind: null as "unread" | "saved" | null,
}));
vi.mock("../../hooks/useCollectionFilter", () => ({
  useCollectionFilter: () => ({ countKind: mocks.countKind }),
}));
vi.mock("../TagActions", () => ({
  TagContextMenu: ({ children }: { children?: React.ReactNode }) => children,
}));
vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
let root: ReturnType<typeof createRoot>;
let container: HTMLDivElement;
let router: ReturnType<typeof useRouter>;
function Host() {
  const current = useRouter();
  useEffect(() => {
    router = current;
  }, [current]);
  const tags = [
    { id: "a", title: "Research", __kind: "tag" as const },
    { id: "b", title: "Work", __kind: "tag" as const },
  ];
  return (
    <CollectionProviders lists={{ tags }}>
      <TagCountsContext.Provider
        value={
          new Map([
            ["a", { entryCount: 6, unreadCount: 1, savedCount: 5 }],
            ["b", { entryCount: 5, unreadCount: 2, savedCount: 4 }],
          ])
        }
      >
        <TagList tags={tags} isExpanded onClickHeader={() => {}} />
      </TagCountsContext.Provider>
    </CollectionProviders>
  );
}
afterEach(async () => {
  mocks.countKind = null;
  await act(async () => root.unmount());
  container.remove();
});
async function mount(selected: string[]) {
  container = document.createElement("div");
  document.body.append(container);
  root = createRoot(container);
  await act(async () =>
    root.render(
      <MemoryRouter
        initialEntries={[
          {
            pathname: "/",
            state:
              selected.length === 1
                ? { collectionId: selected[0] }
                : { tagIds: selected },
          },
        ]}
      >
        <Host />
      </MemoryRouter>
    )
  );
}
const rows = () => [
  ...container.querySelectorAll<HTMLElement>('[data-testid="tag-row"]'),
];
it("selects one tag at a time and shows it as the current collection", async () => {
  await mount(["a"]);
  // Rows are plain collection rows, not checkboxes.
  expect(container.querySelector('[role="checkbox"]')).toBeNull();
  expect(rows()[0].getAttribute("aria-current")).toBe("true");
  expect(rows()[1].getAttribute("aria-current")).toBeNull();
  await act(async () => rows()[1].click());
  expect(router.state).toEqual({ collectionId: "b" });
  expect(rows()[1].getAttribute("aria-current")).toBe("true");
  expect(rows()[0].getAttribute("aria-current")).toBeNull();
});
it("keeps the selected tag selected when it is clicked again", async () => {
  await mount(["a"]);
  await act(async () => rows()[0].click());
  expect(router.state).toEqual({ collectionId: "a" });
  expect(rows()[0].getAttribute("aria-current")).toBe("true");
});
it("replaces a route that already holds several tags with the clicked tag", async () => {
  await mount(["a", "b"]);
  await act(async () => rows()[1].click());
  expect(router.state).toEqual({ collectionId: "b" });
});
it("selects a tag from the keyboard", async () => {
  await mount([]);
  await act(async () => {
    rows()[1].focus();
    rows()[1].dispatchEvent(
      new KeyboardEvent("keydown", { key: "Enter", bubbles: true })
    );
  });
  expect(router.state).toEqual({ collectionId: "b" });
});
it.each([
  [null, ["Research", "Work"]],
  ["unread", ["Work2", "Research1"]],
  ["saved", ["Research5", "Work4"]],
] as const)("shows and sorts by the %s count", async (countKind, expected) => {
  mocks.countKind = countKind;
  await mount([]);
  expect(
    rows().map((row) => row.closest('[role="listitem"]')?.textContent)
  ).toEqual(expected);
});
