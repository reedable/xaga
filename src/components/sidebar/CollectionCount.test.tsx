import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, expect, it, vi } from "vitest";
import { formatCount } from "../../utils/collectionCounts";
import CollectionCount from "./CollectionCount";

const mocks = vi.hoisted(() => ({
  filter: { countKind: null, countAll: true } as {
    countKind: "unread" | "saved" | "match" | null;
    countAll: boolean;
  },
}));
vi.mock("../../hooks/useCollectionFilter", () => ({
  useCollectionFilter: () => mocks.filter,
}));
vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);

let root: ReturnType<typeof createRoot>;
let container: HTMLDivElement;

async function render(
  collection: Parameters<typeof CollectionCount>[0]["collection"]
) {
  container = document.createElement("div");
  document.body.append(container);
  root = createRoot(container);
  await act(async () =>
    root.render(<CollectionCount collection={collection} />)
  );
  return container.querySelector<HTMLElement>("[data-collection-count]");
}

afterEach(async () => {
  await act(async () => root.unmount());
  container.remove();
});

it("shows the article count under All, with a thousands separator", async () => {
  mocks.filter = { countKind: null, countAll: true };
  const count = await render({
    entryCount: 6191,
    unreadCount: 3,
    savedCount: 2,
  });
  expect(count?.dataset.collectionCount).toBe("6191");
  expect(count?.textContent).toBe(formatCount(6191));
  expect(formatCount(6191)).toBe((6191).toLocaleString());
});

it("shows nothing under All for a zero or unknown article count", async () => {
  mocks.filter = { countKind: null, countAll: true };
  expect(
    await render({ entryCount: 0, unreadCount: 0, savedCount: 0 })
  ).toBeNull();
  await act(async () => root.unmount());
  container.remove();
  expect(await render({ unreadCount: 3, savedCount: 2 })).toBeNull();
});

it("shows nothing while the index cannot supply counts", async () => {
  mocks.filter = { countKind: null, countAll: false };
  expect(
    await render({ entryCount: 9, unreadCount: 3, savedCount: 2 })
  ).toBeNull();
});

it("shows the Unread count, not the article count, under Unread", async () => {
  mocks.filter = { countKind: "unread", countAll: false };
  const count = await render({ entryCount: 9, unreadCount: 3, savedCount: 2 });
  expect(count?.textContent).toBe("3");
});
